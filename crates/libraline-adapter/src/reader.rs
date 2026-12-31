//! Only typed operations inside this crate can reach the runner.
use crate::{Failure, Result, binding::Selection};
use std::{
    ffi::OsString,
    io::Read,
    path::Path,
    process::{Command, Stdio},
    sync::{
        Arc,
        atomic::{AtomicUsize, Ordering},
    },
    thread,
    time::{Duration, Instant},
};

const LIMIT: usize = 2 * 1024 * 1024;
const CALL: Duration = Duration::from_secs(5);
const ROUND: Duration = Duration::from_secs(15);
const PROFILE: &str = r#"
(version 1)
(allow default)
(deny network*)
(deny file-read-data)
(allow file-read-data (literal "/") (literal (param "EXE"))
 (subpath "/System") (subpath "/usr/lib") (subpath "/usr/share")
 (literal "/dev/null") (literal "/dev/urandom")
 (subpath (param "HOME")) (subpath (param "ROOT")))
(deny file-write*)
(allow file-write* (subpath (param "HOME")) (literal "/dev/null"))
(deny process-exec)
(allow process-exec (literal (param "EXE")))
(deny process-fork)
"#;

/// One absolute limit per owner action. Child rounds can only shorten it.
pub fn request_deadline() -> Instant {
    Instant::now() + ROUND
}

pub struct Round<'a> {
    selection: &'a Selection,
    deadline: Instant,
    pages: u8,
}
impl<'a> Round<'a> {
    pub fn start(selection: &'a Selection) -> Result<Self> {
        selection.check()?;
        Ok(Self {
            selection,
            deadline: selection
                .deadline
                .map_or_else(request_deadline, |end| end.min(request_deadline())),
            pages: 0,
        })
    }
    pub fn check(&self) -> Result<()> {
        if Instant::now() >= self.deadline {
            return Err(Failure::Expired);
        }
        self.selection.check()
    }
    pub fn page(&mut self, count: usize) -> Result<()> {
        self.check()?;
        if self.pages >= 10 || count == 0 || count > 100 {
            return Err(Failure::Incomplete);
        }
        self.pages += 1;
        Ok(())
    }
    pub fn describe(&self) -> Result<libraline_core::evidence::Algorithm> {
        use libraline_core::evidence::Algorithm;
        let identity = self.git(&[
            "rev-parse".into(),
            "--show-toplevel".into(),
            "--absolute-git-dir".into(),
            "--show-object-format".into(),
        ])?;
        let root = self.selection.root().to_str().ok_or(Failure::Unsupported)?;
        for (name, algo) in [("sha1", Algorithm::Sha1), ("sha256", Algorithm::Sha256)] {
            if identity == format!("{root}\n{root}/.git\n{name}\n").as_bytes() {
                return Ok(algo);
            }
        }
        Err(Failure::Unverified)
    }
    // The helper is deliberately not discovered on PATH. Local acceptance
    // builds pin a trusted artifact and an isolated synthetic source root.
    pub(crate) fn facts(&self, args: &[&str]) -> Result<Vec<u8>> {
        use sha2::{Digest, Sha256};
        use std::os::unix::fs::MetadataExt;
        self.check()?;
        if !self.selection.is_libra() {
            return Err(Failure::Unsupported);
        }
        let (Some(exe), Some(digest), Some(root)) = (
            option_env!("LL_FACTS_EXE"),
            option_env!("LL_FACTS_SHA256"),
            option_env!("LL_FACTS_FIXTURE"),
        ) else {
            return Err(Failure::Unsupported);
        };
        let exe = Path::new(exe);
        if self.selection.root() != Path::new(root)
            || !exe.is_absolute()
            || exe.starts_with(root)
            || exe.canonicalize().as_deref().ok() != Some(exe)
        {
            return Err(Failure::Denied);
        }
        let mut file = std::fs::File::open(exe).map_err(|_| Failure::Unavailable)?;
        let m = file.metadata().map_err(|_| Failure::Unavailable)?;
        if !m.is_file() || m.nlink() != 1 || m.mode() & 0o022 != 0 || m.len() > 256 * 1024 * 1024 {
            return Err(Failure::Denied);
        }
        let mut h = Sha256::new();
        std::io::copy(&mut file, &mut h).map_err(|_| Failure::Unavailable)?;
        if format!("{:x}", h.finalize()) != digest {
            return Err(Failure::Unsupported);
        }
        self.run(
            exe,
            &args.iter().map(OsString::from).collect::<Vec<_>>(),
            CALL,
        )
    }
    pub(crate) fn git(&self, args: &[OsString]) -> Result<Vec<u8>> {
        use sha2::{Digest, Sha256};
        self.check()?;
        if self.selection.is_libra() {
            return Err(Failure::Unsupported);
        }
        let path = if let Some(tool) = self.selection.git_tool() {
            tool.check()?;
            tool.executable()
        } else {
            let path = Path::new("/Applications/Xcode.app/Contents/Developer/usr/bin/git");
            let mut file = std::fs::File::open(path).map_err(|_| Failure::Unavailable)?;
            let mut hash = Sha256::new();
            std::io::copy(&mut file, &mut hash).map_err(|_| Failure::Unavailable)?;
            if format!("{:x}", hash.finalize())
                != "5a2701e55d3e440d1dea1ede8a5444eebdcd238fc620f205fe2b7b43269ddc65"
            {
                return Err(Failure::Unsupported);
            }
            path
        };
        let mut fixed = vec![
            "--no-pager".into(),
            "--no-optional-locks".into(),
            "-c".into(),
            "core.fsmonitor=false".into(),
            "-c".into(),
            "core.hooksPath=/dev/null".into(),
        ];
        fixed.extend_from_slice(args);
        self.run(path, &fixed, CALL)
    }
}

fn collect(mut pipe: impl Read, total: Arc<AtomicUsize>) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    let mut bytes = [0; 16384];
    loop {
        let n = pipe.read(&mut bytes).map_err(|_| Failure::Unavailable)?;
        if n == 0 {
            return Ok(out);
        }
        if total.fetch_add(n, Ordering::Relaxed) + n > LIMIT {
            return Err(Failure::Incomplete);
        }
        out.extend_from_slice(&bytes[..n]);
    }
}

impl Round<'_> {
    fn run(&self, exe: &Path, args: &[OsString], limit: Duration) -> Result<Vec<u8>> {
        if !cfg!(target_os = "macos") {
            return Err(Failure::Unsupported);
        }
        let until = self.deadline.min(Instant::now() + limit.min(CALL));
        self.check()?;
        if Path::new("/private/tmp").starts_with(self.selection.root()) {
            return Err(Failure::Denied);
        }
        let scratch = tempfile::Builder::new()
            .prefix("ll-reader-")
            .tempdir_in("/private/tmp")
            .map_err(|_| Failure::Unavailable)?;
        let home = scratch.path();
        if home.starts_with(self.selection.root()) {
            return Err(Failure::Denied);
        }
        #[cfg(test)]
        let start = Instant::now();
        let result = execute(
            exe,
            args,
            self.selection.root(),
            home,
            until,
            self.selection.review.as_ref(),
            || self.check(),
        );
        #[cfg(test)]
        profile::ran(start.elapsed());
        result
    }
}

pub(crate) fn version(exe: &Path, until: Instant, ticket: &crate::tool::Ticket) -> Result<Vec<u8>> {
    let home = tempfile::tempdir_in("/private/tmp").map_err(|_| Failure::Unavailable)?;
    execute(
        exe,
        &["--version".into()],
        home.path(),
        home.path(),
        until,
        Some(ticket),
        || ticket.check(),
    )
}

fn execute(
    exe: &Path,
    args: &[OsString],
    root: &Path,
    home: &Path,
    until: Instant,
    ticket: Option<&crate::tool::Ticket>,
    check: impl Fn() -> Result<()>,
) -> Result<Vec<u8>> {
    if Instant::now() >= until {
        return Err(Failure::Expired);
    }
    let mut cmd = Command::new("/usr/bin/sandbox-exec");
    cmd.current_dir(root)
        .env_clear()
        .env("HOME", home)
        .env("TMPDIR", home)
        .env("PATH", "/usr/bin:/bin")
        .env("LANG", "C")
        .env("GIT_CONFIG_NOSYSTEM", "1")
        .env("GIT_CONFIG_GLOBAL", "/dev/null")
        .env("GIT_OPTIONAL_LOCKS", "0")
        .env("GIT_NO_LAZY_FETCH", "1")
        .env("GIT_NO_REPLACE_OBJECTS", "1")
        .env("GIT_TERMINAL_PROMPT", "0")
        .env("GIT_LITERAL_PATHSPECS", "1")
        .env("GIT_PAGER", "")
        .env("GIT_ALLOW_PROTOCOL", "")
        .env("GIT_ATTR_NOSYSTEM", "1");
    for (name, path) in [("HOME", home), ("ROOT", root), ("EXE", exe)] {
        let mut arg = OsString::from(name);
        arg.push("=");
        arg.push(path);
        cmd.arg("-D").arg(arg);
    }
    check()?;
    cmd.args(["-p", PROFILE])
        .arg(exe)
        .args(args)
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::piped());
    #[cfg(test)]
    let spawn_start = Instant::now();
    if Instant::now() >= until {
        return Err(Failure::Expired);
    }
    let mut child = match ticket {
        Some(t) => t.spawn(&mut cmd).map_err(|e| {
            if e == Failure::Denied {
                Failure::Cancelled
            } else {
                e
            }
        })?,
        None => cmd.spawn().map_err(|_| Failure::Unavailable)?,
    };
    #[cfg(test)]
    profile::spawned(spawn_start.elapsed());
    let total = Arc::new(AtomicUsize::new(0));
    let stdout = child.stdout.take().ok_or(Failure::Unavailable)?;
    let stderr = child.stderr.take().ok_or(Failure::Unavailable)?;
    let a = total.clone();
    let b = total.clone();
    let out = thread::spawn(move || collect(stdout, a));
    let err = thread::spawn(move || collect(stderr, b));
    let result = loop {
        if total.load(Ordering::Relaxed) > LIMIT {
            break Err(Failure::Incomplete);
        }
        if Instant::now() >= until {
            break Err(Failure::Expired);
        }
        if let Err(e) = check() {
            break Err(e);
        }
        match child.try_wait() {
            Ok(Some(status)) => break Ok(status),
            Ok(None) => thread::sleep(Duration::from_millis(5)),
            Err(_) => break Err(Failure::Unavailable),
        }
    };
    if result.is_err() {
        let _ = child.kill();
        let _ = child.wait();
    }
    let output = out.join();
    let errors = err.join();
    let status = result?;
    let bytes = output.map_err(|_| Failure::Unavailable)??;
    let diag = errors.map_err(|_| Failure::Unavailable)??;
    check()?;
    if Instant::now() >= until {
        return Err(Failure::Expired);
    }
    if !status.success() || !diag.is_empty() {
        return Err(Failure::Unavailable);
    }
    Ok(bytes)
}

/// Parse a provider's typed envelope. The data type must use named
/// fields (never Value) so duplicate required fields cannot be hidden.
#[derive(serde::Deserialize)]
#[serde(deny_unknown_fields)]
struct Envelope<T> {
    ok: bool,
    command: String,
    exit_code: i64,
    data: T,
}
pub fn decode<T: serde::de::DeserializeOwned>(bytes: &[u8], command: &str) -> Result<T> {
    if bytes.len() > LIMIT {
        return Err(Failure::Incomplete);
    }
    let reply: Envelope<T> = serde_json::from_slice(bytes).map_err(|_| Failure::Invalid)?;
    if !reply.ok || reply.command != command || reply.exit_code != 0 {
        return Err(Failure::Invalid);
    }
    Ok(reply.data)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::Scope;
    use libraline_core::{Id, evidence::Anchor};
    use std::fs;
    use std::num::NonZeroU64;
    #[test]
    fn typed_envelope_rejects_duplicate_mismatched_and_oversize() {
        #[derive(serde::Deserialize)]
        #[serde(deny_unknown_fields)]
        struct Data {
            repo: String,
        }
        let s = r#"{"command":"read","ok":true,"exit_code":0,"data":{"repo":"A"}}"#;
        assert_eq!(decode::<Data>(s.as_bytes(), "read").unwrap().repo, "A");
        for bad in [
            s.replace("read", "other"),
            s.replace("true", "true,\"ok\":true"),
            s.replace("\"A\"", "\"A\",\"repo\":\"B\""),
            s.replace("repo", "unknown"),
            s.replace('0', "1"),
        ] {
            assert!(decode::<Data>(bad.as_bytes(), "read").is_err())
        }
        assert!(decode::<Data>(&vec![0; LIMIT + 1], "read").is_err())
    }

    #[test]
    fn ll53_rounds_share_an_absolute_deadline() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap();
        fs::create_dir_all(root.join(".git/objects/info")).unwrap();
        fs::create_dir(root.join(".git/refs")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let scope = Scope {
            workspace_generation: Id::encode([1; 12]),
            task: Anchor {
                document: Id::encode([2; 12]),
                block: Id::encode([3; 12]),
                revision: NonZeroU64::MIN,
            },
            request: 1,
            evidence_version: 0,
        };
        let choose = || Selection::choose(&root, false, scope).unwrap().0;
        assert!(matches!(
            choose().bind_until(Instant::now()),
            Err(Failure::Expired)
        ));
        let end = Instant::now() + Duration::from_secs(4);
        let bound = choose().bind_until(end).unwrap();
        assert_eq!(bound.registration_deadline(), end);
        let page = bound.for_request(end);
        let first = Round::start(page.selection()).unwrap();
        assert_eq!(first.deadline, end);
        let panel = crate::tool::Probe::default();
        let nested = page
            .for_review(panel.ticket())
            .for_request(request_deadline());
        assert_eq!(
            Round::start(nested.selection()).unwrap().deadline,
            first.deadline
        );
        // Exhaust the shared budget between queries without a 15s sleep.
        let expired = nested.for_request(Instant::now());
        assert!(matches!(expired.git_snapshot(20), Err(Failure::Expired)));
        assert!(matches!(
            expired.for_request(request_deadline()).git_snapshot(20),
            Err(Failure::Expired)
        ));
        // The registered source is not a request view.
        assert!(Round::start(bound.selection()).unwrap().deadline > end);
    }

    #[test]
    fn isolated_runner_checks_limits_and_cancel() {
        let tmp = tempfile::tempdir().unwrap();
        let base = tmp.path().canonicalize().unwrap();
        let root = base.join("repo");
        fs::create_dir_all(root.join(".git/objects/info")).unwrap();
        fs::write(root.join("file"), "ok").unwrap();
        fs::write(base.join("private"), "unrelated").unwrap();
        let scope = Scope {
            workspace_generation: Id::encode([1; 12]),
            task: Anchor {
                document: Id::encode([2; 12]),
                block: Id::encode([3; 12]),
                revision: NonZeroU64::MIN,
            },
            request: 1,
            evidence_version: 0,
        };
        let (s, c) = Selection::choose(&root, false, scope).unwrap();
        // Use a minimal, valid empty Git checkout, no init hooks or shell.
        fs::create_dir(root.join(".git/refs")).unwrap();
        fs::write(root.join(".git/HEAD"), "ref: refs/heads/main\n").unwrap();
        let bound = s.bind().unwrap();
        let mut other = bound.binding().clone();
        other.generation = std::num::NonZeroU64::new(2).unwrap();
        assert_eq!(bound.check_provider(&other), Err(Failure::Changed));
        let mut r = Round::start(bound.selection()).unwrap();
        assert_eq!(r.describe(), Ok(libraline_core::evidence::Algorithm::Sha1));
        assert_eq!(
            r.run(Path::new("/bin/cat"), &["file".into()], CALL)
                .unwrap(),
            b"ok"
        );
        assert!(
            r.run(Path::new("/bin/cat"), &["../private".into()], CALL)
                .is_err()
        );
        assert!(
            r.run(Path::new("/usr/bin/touch"), &["file2".into()], CALL)
                .is_err()
        );
        assert!(
            r.run(Path::new("/bin/cat"), &["/private/etc/hosts".into()], CALL)
                .is_err()
        );
        for header in ["include", r#"INCLUDEIf "gitdir:*""#] {
            fs::write(
                root.join(".git/config"),
                format!("[{header}]\n path = /private/etc/hosts\n"),
            )
            .unwrap();
            assert_eq!(r.describe(), Err(Failure::Changed));
        }
        fs::remove_file(root.join(".git/config")).unwrap();
        assert!(!root.join("file2").exists());
        assert_eq!(
            r.run(
                Path::new("/bin/sleep"),
                &["2".into()],
                Duration::from_millis(100)
            ),
            Err(Failure::Expired)
        );
        assert_eq!(
            r.run(Path::new("/usr/bin/yes"), &[], CALL),
            Err(Failure::Incomplete)
        );
        assert!(r.page(101).is_err());
        for _ in 0..10 {
            r.page(100).unwrap();
        }
        assert_eq!(r.page(1), Err(Failure::Incomplete));
        thread::scope(|scope| {
            scope.spawn(|| {
                thread::sleep(Duration::from_millis(100));
                c.revoke()
            });
            assert_eq!(
                r.run(Path::new("/bin/sleep"), &["2".into()], CALL),
                Err(Failure::Denied)
            );
        });
    }
}

#[cfg(test)]
mod profile {
    use super::*;
    use crate::{
        binding::{Scope, Selection},
        tool::{Kind, Probe, diagnose},
    };
    use libraline_core::{
        Id,
        evidence::{Anchor, EvidenceRef, Oid, Origin, Target},
    };
    use std::{cell::Cell, fs, num::NonZeroU64};

    #[derive(Clone, Copy, Default)]
    struct Sample {
        calls: u32,
        spawn: Duration,
        run: Duration,
    }
    thread_local! {
        static CURRENT:Cell<Option<Sample>>=const{Cell::new(None)};
    }

    pub(super) fn spawned(duration: Duration) {
        if let Some(mut sample) = CURRENT.get() {
            sample.calls += 1;
            sample.spawn += duration;
            CURRENT.set(Some(sample))
        }
    }
    pub(super) fn ran(duration: Duration) {
        if let Some(mut sample) = CURRENT.get() {
            sample.run += duration;
            CURRENT.set(Some(sample))
        }
    }
    #[test]
    fn ll54_git_fixed_cost() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        let tool = diagnose(Kind::Git, None, &Probe::default().ticket())
            .tool
            .unwrap();
        let git = |args: &[&str]| {
            let out = Command::new("/Library/Developer/CommandLineTools/usr/bin/git")
                .current_dir(&root)
                .env_clear()
                .env("HOME", &root)
                .env("GIT_CONFIG_NOSYSTEM", "1")
                .args([
                    "-c",
                    "user.name=Synthetic",
                    "-c",
                    "user.email=test@example.invalid",
                    "-c",
                    "core.hooksPath=/dev/null",
                ])
                .args(args)
                .output()
                .unwrap();
            assert!(out.status.success());
            String::from_utf8(out.stdout).unwrap().trim().to_owned()
        };
        git(&["init", "--template=", "-q", "-b", "main"]);
        fs::create_dir_all(root.join(".git/objects/info")).unwrap();
        let ids = ["first", "second"].map(|value| {
            fs::write(root.join("policy"), value).unwrap();
            git(&["add", "policy"]);
            git(&["commit", "-qm", value]);
            git(&["rev-parse", "HEAD"])
        });
        let anchor = Anchor {
            document: Id::encode([1; 12]),
            block: Id::encode([2; 12]),
            revision: NonZeroU64::MIN,
        };
        let scope = Scope {
            workspace_generation: Id::encode([3; 12]),
            task: anchor,
            request: 1,
            evidence_version: 0,
        };
        let b = Selection::choose_git(&root, scope, tool)
            .unwrap()
            .0
            .bind()
            .unwrap();
        let [base, tip] = ids.map(|hex| Oid::new(b.binding().algorithm, hex).unwrap());
        let item = EvidenceRef::V1 {
            id: Id::encode([4; 12]),
            anchor,
            observed_utc_ms: NonZeroU64::MIN,
            origin: Origin::Observed {
                binding: b.binding().clone(),
                target: Box::new(Target::ExactDiffV1 {
                    base,
                    tip,
                    before: None,
                    after: None,
                }),
            },
        };
        for i in 1..=9 {
            CURRENT.set(Some(Sample::default()));
            let start = Instant::now();
            let proof = b.observe(&item).unwrap();
            let total = start.elapsed();
            let s = CURRENT.take().unwrap();
            assert!(proof.matches(&item, scope.workspace_generation));
            assert!(s.calls > 0 && s.spawn <= s.run && s.run <= total);
            eprintln!(
                "LL54 sample={i} calls={} total_ns={} spawn_ns={} execute_ns={} outside_ns={}",
                s.calls,
                total.as_nanos(),
                s.spawn.as_nanos(),
                s.run.as_nanos(),
                (total - s.run).as_nanos()
            );
        }
    }
}
