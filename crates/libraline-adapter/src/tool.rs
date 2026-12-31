//! Discovery is not authorization. A version string is display-only.
use crate::{Failure, Result};
use sha2::{Digest, Sha256};
use std::{
    fs,
    os::unix::fs::{MetadataExt, OpenOptionsExt},
    path::{Path, PathBuf},
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicBool, Ordering},
    },
    time::{Duration, Instant},
};

const CLT: &str = "/Library/Developer/CommandLineTools/usr/bin/git";
const XCODE: &str = "/Applications/Xcode.app/Contents/Developer/usr/bin/git";
const CLT_SHA: &str = "5c5d6527325adcf024e229a9eb540cc0bdd21e1e23ce8f125cf3d8b3704e2659";
const XCODE_SHA: &str = "5a2701e55d3e440d1dea1ede8a5444eebdcd238fc620f205fe2b7b43269ddc65";

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Kind {
    Git,
    Libra,
}
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Status {
    Missing,
    Untrusted,
    Unsupported,
    Failed,
    Ready,
}
#[derive(Clone)]
pub struct Verified {
    path: PathBuf,
    identity: Stamp,
    live: Arc<AtomicBool>,
}
type Stamp = (u64, u64, i64, i64);
impl Status {
    fn rejected(self) -> Self {
        if self == Self::Missing {
            Self::Untrusted
        } else {
            self
        }
    }
}
pub struct Diagnostic {
    pub status: Status,
    pub tool: Option<Verified>,
    pub version: Option<String>,
}
impl Diagnostic {
    fn unavailable(status: Status) -> Self {
        Self {
            status,
            tool: None,
            version: None,
        }
    }
}
fn trusted(path: &Path) -> Option<&'static str> {
    if !cfg!(all(target_os = "macos", target_arch = "aarch64")) {
        return None;
    }
    match path.to_str()? {
        CLT => Some(CLT_SHA),
        XCODE => Some(XCODE_SHA),
        _ => None,
    }
}
fn stamp(path: &Path) -> Result<Stamp> {
    let m = path.symlink_metadata().map_err(|_| Failure::Changed)?;
    if !m.is_file()
        || m.nlink() != 1
        || m.uid() != 0
        || m.mode() & 0o022 != 0
        || m.len() > 256 * 1024 * 1024
    {
        return Err(Failure::Denied);
    }
    for parent in path.ancestors().skip(1) {
        let p = parent.symlink_metadata().map_err(|_| Failure::Changed)?;
        if !p.is_dir() || p.uid() != 0 || p.mode() & 0o022 != 0 {
            return Err(Failure::Denied);
        }
    }
    Ok((m.dev(), m.ino(), m.ctime(), m.ctime_nsec()))
}
impl Verified {
    pub(crate) fn executable(&self) -> &Path {
        &self.path
    }
    pub fn same_generation(&self, other: &Self) -> bool {
        Arc::ptr_eq(&self.live, &other.live)
    }
    pub fn active(&self) -> bool {
        self.live.load(Ordering::Acquire)
    }
    pub fn source(&self) -> &'static str {
        if self.path == Path::new(CLT) {
            "Command Line Tools"
        } else {
            "Xcode"
        }
    }

    pub fn revoke(&self) {
        self.live.store(false, Ordering::Release)
    }
    pub fn check(&self) -> Result<()> {
        if !self.live.load(Ordering::Acquire) {
            return Err(Failure::Denied);
        }
        if stamp(&self.path) != Ok(self.identity) {
            self.revoke();
            return Err(Failure::Changed);
        }
        Ok(())
    }
}
/// Dropping the owner closes the spawn gate and cancels existing probes.
#[derive(Default)]
pub struct Probe(std::sync::Arc<std::sync::Mutex<bool>>);
#[derive(Clone)]
pub struct Ticket(std::sync::Arc<std::sync::Mutex<bool>>);
impl Probe {
    pub fn ticket(&self) -> Ticket {
        Ticket(self.0.clone())
    }
}
impl Drop for Probe {
    fn drop(&mut self) {
        *self.0.lock().unwrap() = true;
    }
}
impl Ticket {
    /// In-memory cancellation check for the final owner confirmation permit.
    pub fn check(&self) -> Result<()> {
        if *self.0.lock().unwrap() {
            Err(Failure::Denied)
        } else {
            Ok(())
        }
    }
    pub(crate) fn spawn(&self, cmd: &mut Command) -> Result<std::process::Child> {
        let cancelled = self.0.lock().unwrap();
        if *cancelled {
            return Err(Failure::Denied);
        }
        cmd.spawn().map_err(|_| Failure::Unavailable)
    }
    fn status(&self, cmd: &mut Command, until: Instant) -> Result<std::process::ExitStatus> {
        if Instant::now() >= until {
            return Err(Failure::Expired);
        }
        let mut child = self.spawn(cmd)?;
        let error = loop {
            if let Err(e) = self.check() {
                break e;
            }
            if Instant::now() >= until {
                break Failure::Expired;
            }
            match child.try_wait() {
                Ok(Some(s)) => return Ok(s),
                Ok(None) => std::thread::sleep(Duration::from_millis(5)),
                Err(_) => break Failure::Unavailable,
            }
        };
        let _ = child.kill();
        let _ = child.wait();
        Err(error)
    }
}
fn verify(path: &Path, digest: &str, until: Instant, ticket: &Ticket) -> Result<Verified> {
    let identity = stamp(path)?;
    // Fail closed when an ACL grants the current caller additional write access.
    for node in path.ancestors() {
        if Instant::now() >= until {
            return Err(Failure::Expired);
        }
        let status = ticket.status(
            Command::new("/bin/test")
                .arg("-w")
                .arg(node)
                .env_clear()
                .current_dir("/"),
            until,
        )?;
        if status.code() != Some(1) {
            return Err(Failure::Denied);
        }
    }
    let mut file = fs::OpenOptions::new()
        .read(true)
        .custom_flags(libc::O_NOFOLLOW)
        .open(path)
        .map_err(|_| Failure::Denied)?;
    let mut hash = Sha256::new();
    std::io::copy(&mut file, &mut hash).map_err(|_| Failure::Unavailable)?;
    if format!("{:x}", hash.finalize()) != digest {
        return Err(Failure::Unsupported);
    }
    let home = tempfile::tempdir_in("/private/tmp").map_err(|_| Failure::Unavailable)?;
    let mut verify = Command::new("/usr/bin/sandbox-exec");
    verify
        .env_clear()
        .env("HOME", home.path())
        .current_dir(home.path())
        .args([
            "-p",
            "(version 1)(allow default)(deny network*)(deny file-write*)(deny process-fork)",
            "/usr/bin/codesign",
            "--verify",
            "--strict",
            "-R=anchor apple and identifier \"com.apple.git\"",
        ])
        .arg(path)
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null());
    if !ticket.status(&mut verify, until)?.success() {
        return Err(Failure::Denied);
    }
    let tool = Verified {
        path: path.to_owned(),
        identity,
        live: Arc::new(AtomicBool::new(true)),
    };
    tool.check()?;
    Ok(tool)
}

pub fn diagnose(kind: Kind, selected: Option<&Path>, ticket: &Ticket) -> Diagnostic {
    diagnose_until(kind, selected, ticket, crate::reader::request_deadline())
}
pub fn diagnose_until(
    kind: Kind,
    selected: Option<&Path>,
    ticket: &Ticket,
    end: Instant,
) -> Diagnostic {
    let paths = std::env::var_os("PATH").unwrap_or_default();
    let known = match kind {
        Kind::Git => vec![CLT, XCODE],
        Kind::Libra => vec!["/usr/local/bin/libra", "/opt/homebrew/bin/libra"],
    };
    let name = match kind {
        Kind::Git => "git",
        Kind::Libra => "libra",
    };
    let candidates = known.into_iter().map(PathBuf::from).chain(
        std::env::split_paths(&paths)
            .filter(|p| p.is_absolute())
            .take(64)
            .map(|p| p.join(name)),
    );
    let mut status = Status::Missing;
    let until = end.min(Instant::now() + Duration::from_secs(5));
    let choices = selected
        .map(|p| vec![p.to_owned()])
        .unwrap_or_else(|| candidates.collect());
    for path in choices {
        if ticket.check().is_err() || Instant::now() >= until {
            return Diagnostic::unavailable(Status::Failed);
        }
        if !path.is_absolute() {
            return Diagnostic::unavailable(Status::Untrusted);
        }
        if path
            .symlink_metadata()
            .is_err_and(|e| e.kind() == std::io::ErrorKind::NotFound)
        {
            continue;
        }
        let Some(digest) = trusted(&path).filter(|_| kind == Kind::Git) else {
            status = status.rejected();
            continue;
        };
        let tool = match verify(&path, digest, until, ticket) {
            Ok(tool) => tool,
            Err(Failure::Unsupported) => {
                status = Status::Unsupported;
                continue;
            }
            Err(Failure::Denied | Failure::Changed) => {
                status = status.rejected();
                continue;
            }
            Err(_) => return Diagnostic::unavailable(Status::Failed),
        };
        #[cfg(test)]
        STARTS.with(|n| n.set(n.get() + 1));
        let Ok(bytes) = crate::reader::version(&tool.path, until, ticket) else {
            return Diagnostic::unavailable(Status::Failed);
        };
        if tool.check().is_err() {
            return Diagnostic::unavailable(Status::Untrusted);
        }
        let version = String::from_utf8_lossy(&bytes)
            .chars()
            .filter(|c| c.is_ascii_graphic() || *c == ' ')
            .take(80)
            .collect();
        return Diagnostic {
            status: Status::Ready,
            tool: Some(tool),
            version: Some(version),
        };
    }
    Diagnostic::unavailable(status)
}

#[cfg(test)]
thread_local! {static STARTS: std::cell::Cell<usize> = const {std::cell::Cell::new(0)};}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn ll48_cancel_before_and_during_launch() {
        let owner = Probe::default();
        let token = owner.ticket();
        let worker = token.clone();
        let thread = std::thread::spawn(move || {
            worker.status(
                Command::new("/bin/sleep").arg("10"),
                Instant::now() + Duration::from_secs(5),
            )
        });
        std::thread::sleep(Duration::from_millis(80));
        drop(owner);
        assert_eq!(thread.join().unwrap(), Err(Failure::Denied));
        assert!(matches!(
            token.spawn(&mut Command::new("/usr/bin/true")),
            Err(Failure::Denied)
        ));
        assert_eq!(diagnose(Kind::Git, None, &token).status, Status::Failed);
    }
    #[test]
    fn ll48_priority() {
        assert_eq!(Status::Missing.rejected(), Status::Untrusted);
        assert_eq!(Status::Unsupported.rejected(), Status::Unsupported);
    }
    #[test]
    fn ll48_unknown_is_never_started() {
        use std::os::unix::fs::PermissionsExt;
        let dir = tempfile::tempdir().unwrap();
        STARTS.with(|n| n.set(0));
        let p = dir.path().join("libra");
        assert_eq!(
            diagnose(Kind::Libra, Some(&p), &Probe::default().ticket()).status,
            Status::Missing
        );
        fs::write(&p, b"#!/bin/sh\necho unknown\n").unwrap();
        fs::set_permissions(&p, fs::Permissions::from_mode(0o755)).unwrap();
        for k in [Kind::Git, Kind::Libra] {
            assert_eq!(
                diagnose(k, Some(&p), &Probe::default().ticket()).status,
                Status::Untrusted
            );
            assert_eq!(
                diagnose(k, Some(Path::new("git")), &Probe::default().ticket()).status,
                Status::Untrusted
            );
        }
        STARTS.with(|n| assert_eq!(n.get(), 0));
    }
    #[test]
    fn ll48_apple_git() {
        if !Path::new(CLT).is_file() {
            return;
        }
        STARTS.with(|n| n.set(0));
        let d = diagnose(Kind::Git, Some(Path::new(CLT)), &Probe::default().ticket());
        if d.status == Status::Unsupported {
            return;
        }
        assert_eq!(d.status, Status::Ready);
        STARTS.with(|n| assert_eq!(n.get(), 1));
        assert!(d.version.as_ref().is_some_and(|s| !s.is_empty()));
        let v = d.tool.unwrap();
        let copy = v.clone();
        v.revoke();
        assert_eq!(copy.check(), Err(Failure::Denied));
    }
}
