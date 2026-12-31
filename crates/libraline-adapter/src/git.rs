//! All ref traversal is confined to the interactive browser. Resolvers
//! use full object IDs and the original binding, never moving aliases.
use crate::{Failure, Result, binding::Bound, reader::Round};
use libraline_core::evidence::{Algorithm, EvidenceRef, Oid, RepoPath, Side, Target};
use std::{ffi::OsString, os::unix::ffi::OsStringExt};

pub struct Commit {
    pub oid: Oid,
    pub parents: Vec<Oid>,
    pub subject: String,
}
#[derive(Debug, PartialEq, Eq)]
pub enum Head {
    Unborn(Vec<u8>),
    Branch(Vec<u8>, Oid),
    Detached(Oid),
}
pub struct Snapshot {
    pub head: Head,
    pub commits: Vec<Commit>,
    pub more: bool,
    pub shallow: bool,
    pub status: Vec<u8>,
    pub unstaged: Vec<u8>,
    pub staged: Vec<u8>,
}
pub enum Resolved {
    Commit(Commit),
    Diff {
        /// NUL-delimited raw tree changes, including non-recursive gitlinks.
        changes: Vec<u8>,
        before: Option<Vec<u8>>,
        after: Option<Vec<u8>>,
    },
}
fn oid(algo: Algorithm, value: &[u8]) -> Result<Oid> {
    Oid::new(
        algo,
        std::str::from_utf8(value)
            .map_err(|_| Failure::Invalid)?
            .to_owned(),
    )
    .map_err(|_| Failure::Invalid)
}
fn plain(round: &Round<'_>, args: &[&str]) -> Result<Vec<u8>> {
    round.git(&args.iter().map(OsString::from).collect::<Vec<_>>())
}
fn verified(id: &Oid, kind: &str, data: &[u8]) -> Result<()> {
    use sha2::Digest;
    let header = format!("{kind} {}\0", data.len());
    let digest = match id.algorithm() {
        Algorithm::Sha1 => format!(
            "{:x}",
            sha1::Sha1::new()
                .chain_update(header)
                .chain_update(data)
                .finalize()
        ),
        Algorithm::Sha256 => format!(
            "{:x}",
            sha2::Sha256::new()
                .chain_update(header)
                .chain_update(data)
                .finalize()
        ),
        _ => return Err(Failure::Unsupported),
    };
    if digest != id.hex() {
        return Err(Failure::Changed);
    }
    Ok(())
}
fn read_commit(round: &Round<'_>, id: &Oid) -> Result<(Commit, Oid)> {
    if plain(round, &["cat-file", "-t", id.hex()])? != b"commit\n" {
        return Err(Failure::Invalid);
    }
    let data = plain(round, &["cat-file", "commit", id.hex()])?;
    verified(id, "commit", &data)?;
    let boundary = data
        .windows(2)
        .position(|b| b == b"\n\n")
        .ok_or(Failure::Invalid)?;
    let root = oid(
        id.algorithm(),
        data[..boundary]
            .split(|b| *b == 10)
            .next()
            .and_then(|line| line.strip_prefix(b"tree "))
            .ok_or(Failure::Invalid)?,
    )?;
    let mut parents = vec![];
    for line in data[..boundary].split(|b| *b == b'\n') {
        if let Some(value) = line.strip_prefix(b"parent ") {
            parents.push(oid(id.algorithm(), value)?)
        }
    }
    let subject = String::from_utf8_lossy(
        data[boundary + 2..]
            .split(|b| *b == b'\n')
            .next()
            .unwrap_or_default(),
    )
    .into_owned();
    Ok((
        Commit {
            oid: id.clone(),
            parents,
            subject,
        },
        root,
    ))
}
type Tree = std::collections::BTreeMap<Vec<u8>, (String, Oid)>;

// Reconstruct each directory in Git traversal order. Validate the chain from
// the signed-off commit bytes down to every entry before deriving a diff.
// Use a single bounded read so the checked tree is also the comparison input.
fn tree(round: &Round<'_>, commit: &Oid) -> Result<Tree> {
    let (_, root) = read_commit(round, commit)?;
    let data = plain(
        round,
        &["ls-tree", "--full-tree", "-r", "-t", "-z", root.hex()],
    )?;
    let mut dirs = std::collections::BTreeMap::from([(vec![], (root, Vec::<u8>::new()))]);
    let mut entries = Tree::new();
    if !data.is_empty() && data.last() != Some(&0) {
        return Err(Failure::Invalid);
    }
    for row in data.split(|v| *v == 0).take_while(|row| !row.is_empty()) {
        let tab = row.iter().position(|c| *c == 9).ok_or(Failure::Invalid)?;
        let path = &row[tab + 1..];
        RepoPath::new(path.to_vec()).map_err(|_| Failure::Invalid)?;
        let (parent, name) = path
            .iter()
            .rposition(|b| *b == b'/')
            .map_or((&path[..0], path), |i| (&path[..i], &path[i + 1..]));
        let mut meta = row[..tab].split(|v| *v == 32);
        let mode = meta.next().ok_or(Failure::Invalid)?;
        let kind = meta.next().ok_or(Failure::Invalid)?;
        let id = oid(commit.algorithm(), meta.next().ok_or(Failure::Invalid)?)?;
        if meta.next().is_some() || dirs.contains_key(path) || entries.contains_key(path) {
            return Err(Failure::Invalid);
        }
        let raw = &mut dirs.get_mut(parent).ok_or(Failure::Invalid)?.1;
        raw.extend_from_slice(mode.strip_prefix(b"0").unwrap_or(mode));
        raw.push(32);
        raw.extend_from_slice(name);
        raw.push(0);
        for i in (0..id.hex().len()).step_by(2) {
            raw.push(u8::from_str_radix(&id.hex()[i..i + 2], 16).map_err(|_| Failure::Invalid)?)
        }
        match (mode, kind) {
            (b"040000", b"tree") => {
                dirs.insert(path.to_vec(), (id, vec![]));
            }
            (b"100644" | b"100755" | b"120000", b"blob") | (b"160000", b"commit") => {
                entries.insert(
                    path.to_vec(),
                    (String::from_utf8_lossy(mode).into_owned(), id),
                );
            }
            _ => return Err(Failure::Invalid),
        }
    }
    for (id, raw) in dirs.values() {
        verified(id, "tree", raw)?
    }
    round.check()?;
    Ok(entries)
}
fn blob_at(entries: &Tree, path: &RepoPath) -> Result<Option<Oid>> {
    match entries.get(path.bytes()) {
        Some((mode, _)) if mode == "160000" => Err(Failure::Unsupported),
        Some((_, id)) => Ok(Some(id.clone())),
        None => Ok(None),
    }
}
fn compare(a: &Tree, b: &Tree, paths: &[&RepoPath]) -> Result<Vec<u8>> {
    let mut out = Vec::new();
    for path in a
        .keys()
        .chain(b.keys())
        .collect::<std::collections::BTreeSet<_>>()
    {
        if !paths.is_empty() && !paths.iter().any(|p| p.bytes() == path) {
            continue;
        }
        let left = a.get(path);
        let right = b.get(path);
        if left == right {
            continue;
        }
        let field = |x: Option<&(String, Oid)>| {
            x.map_or_else(|| "-".to_owned(), |(m, o)| format!("{m} {}", o.hex()))
        };
        out.extend_from_slice(format!("{} -> {}\\t", field(left), field(right)).as_bytes());
        out.extend_from_slice(path);
        out.push(0);
        if out.len() > 2 * 1024 * 1024 {
            return Err(Failure::Incomplete);
        }
    }
    Ok(out)
}
fn side(
    round: &Round<'_>,
    entries: &Tree,
    expected: &Option<Side>,
    other: &Option<Side>,
) -> Result<Option<Vec<u8>>> {
    let Some(path) = expected.as_ref().or(other.as_ref()).map(|s| &s.path) else {
        return Ok(None);
    };
    let actual = blob_at(entries, path)?;
    if actual.as_ref() != expected.as_ref().map(|s| &s.blob) {
        return Err(Failure::Changed);
    }
    let Some(s) = expected else { return Ok(None) };
    let data = plain(round, &["cat-file", "blob", s.blob.hex()])?;
    verified(&s.blob, "blob", &data)?;
    if let Some((first, last)) = s.lines {
        if data.contains(&0) {
            return Err(Failure::Invalid);
        }
        let mut lines = data.split_inclusive(|b| *b == b'\n');
        let low = usize::try_from(first.get() - 1).map_err(|_| Failure::Invalid)?;
        let mut bytes = lines.nth(low).ok_or(Failure::Invalid)?.to_vec();
        for _ in first.get()..last.get() {
            bytes.extend_from_slice(lines.next().ok_or(Failure::Invalid)?)
        }
        return Ok(Some(bytes));
    }
    Ok(Some(data))
}
fn diff(round: &Round<'_>, params: &[&str], paths: &[&RepoPath]) -> Result<Vec<u8>> {
    let mut args: Vec<OsString> = [
        "diff",
        "--no-color",
        "--no-ext-diff",
        "--no-textconv",
        "--no-renames",
        "--no-relative",
        "--ignore-submodules=all",
        "--diff-algorithm=myers",
        "--full-index",
    ]
    .into_iter()
    .map(Into::into)
    .collect();
    args.extend(params.iter().map(OsString::from));
    args.push("--".into());
    args.extend(paths.iter().map(|p| OsString::from_vec(p.bytes().to_vec())));
    round.git(&args)
}
// Only parse the leading headers. Raw paths in subsequent records must
// never be interpreted as headers, including the second path of a rename.
fn worktree(round: &Round<'_>, algo: Algorithm) -> Result<(Head, Vec<u8>)> {
    let raw = plain(
        round,
        &[
            "status",
            "--porcelain=v2",
            "--branch",
            "--no-ahead-behind",
            "--no-renames",
            "-z",
            "--ignore-submodules=all",
            "--untracked-files=normal",
        ],
    )?;
    let mut remaining = raw.as_slice();
    let mut header = |prefix: &[u8]| -> Result<&[u8]> {
        let end = remaining
            .iter()
            .position(|b| *b == 0)
            .ok_or(Failure::Invalid)?;
        let line = remaining[..end]
            .strip_prefix(prefix)
            .filter(|v| !v.is_empty())
            .ok_or(Failure::Invalid)?;
        remaining = &remaining[end + 1..];
        Ok(line)
    };
    let id = header(b"# branch.oid ")?;
    let name = header(b"# branch.head ")?;
    let head = if id == b"(initial)" {
        let mut symbolic = b"refs/heads/".to_vec();
        symbolic.extend(name);
        let mut line = symbolic.clone();
        line.push(b'\n');
        if plain(round, &["symbolic-ref", "HEAD"])? != line
            || !round
                .git(&[
                    "for-each-ref".into(),
                    "--count=1".into(),
                    "--format=%(objectname)".into(),
                    "--".into(),
                    OsString::from_vec(symbolic),
                ])?
                .is_empty()
        {
            return Err(Failure::Unverified);
        }
        Head::Unborn(name.to_vec())
    } else {
        let full = plain(round, &["rev-parse", "--symbolic-full-name", "HEAD"])?;
        let commit = oid(algo, id)?;
        if full == b"HEAD\n" && name == b"(detached)" {
            Head::Detached(commit)
        } else if full == [b"refs/heads/".as_slice(), name, b"\n"].concat() {
            Head::Branch(name.to_vec(), commit)
        } else {
            return Err(Failure::Unverified);
        }
    };
    while remaining.starts_with(b"# ") {
        let n = remaining
            .iter()
            .position(|b| *b == 0)
            .ok_or(Failure::Invalid)?;
        remaining = &remaining[n + 1..];
    }
    Ok((head, remaining.to_vec()))
}

impl Bound {
    fn git_round(&self) -> Result<Round<'_>> {
        let round = Round::start(self.selection())?;
        if round.describe()? != self.binding().algorithm {
            return Err(Failure::Changed);
        }
        Ok(round)
    }
    pub fn git_snapshot(&self, count: usize) -> Result<Snapshot> {
        let mut r = self.git_round()?;
        r.page(count)?;
        let algo = self.binding().algorithm;
        let (head, status) = worktree(&r, algo)?;
        let unstaged = diff(&r, &[], &[])?;
        let staged = diff(&r, &["--cached"], &[])?;
        let shallow = match plain(&r, &["rev-parse", "--is-shallow-repository"])?.as_slice() {
            b"true\n" => true,
            b"false\n" => false,
            _ => return Err(Failure::Invalid),
        };
        if matches!(head, Head::Unborn(_)) {
            let (after, observed) = worktree(&r, algo)?;
            if after != head || observed != status {
                return Err(Failure::Changed);
            }
            r.check()?;
            return Ok(Snapshot {
                head,
                commits: vec![],
                more: false,
                shallow,
                status,
                unstaged,
                staged,
            });
        }
        let rows = plain(
            &r,
            &[
                "log",
                "--no-show-signature",
                "--no-notes",
                "--no-patch",
                "--format=%H%x00%P%x00%s",
                "-z",
                &format!("-{}", count + 1),
                "HEAD",
                "--",
            ],
        )?;
        let fields = rows
            .strip_suffix(&[0])
            .ok_or(Failure::Invalid)?
            .split(|v| *v == 0)
            .collect::<Vec<_>>();
        if !fields.len().is_multiple_of(3) || fields.len() / 3 > count + 1 {
            return Err(Failure::Invalid);
        }
        let mut commits = vec![];
        for row in fields.as_chunks::<3>().0.iter().take(count) {
            let parents = if row[1].is_empty() {
                vec![]
            } else {
                row[1]
                    .split(|b| *b == 32)
                    .map(|v| oid(algo, v))
                    .collect::<Result<Vec<_>>>()?
            };
            commits.push(Commit {
                oid: oid(algo, row[0])?,
                parents,
                subject: String::from_utf8_lossy(row[2]).into_owned(),
            });
        }
        let (after, observed) = worktree(&r, algo)?;
        let expected = match &head {
            Head::Branch(_, id) | Head::Detached(id) => id,
            Head::Unborn(_) => return Err(Failure::Changed),
        };
        if after != head || observed != status || commits.first().is_none_or(|c| &c.oid != expected)
        {
            return Err(Failure::Changed);
        }
        r.check()?;
        Ok(Snapshot {
            head,
            commits,
            more: fields.len() / 3 > count,
            shallow,
            status,
            unstaged,
            staged,
        })
    }
    pub fn git_resolve(&self, e: &EvidenceRef) -> Result<Resolved> {
        let target = e
            .resolve_in(self.binding())
            .map_err(|_| Failure::Unverified)?;
        let r = self.git_round()?;
        match target {
            Target::Commit { oid } => Ok(Resolved::Commit(read_commit(&r, oid)?.0)),
            Target::ExactDiffV1 {
                base,
                tip,
                before,
                after,
            } => {
                let a = tree(&r, base)?;
                let b = tree(&r, tip)?;
                let left = side(&r, &a, before, after)?;
                let right = side(&r, &b, after, before)?;
                let mut paths = vec![];
                for item in before.iter().chain(after.iter()) {
                    if !paths.contains(&&item.path) {
                        paths.push(&item.path)
                    }
                }
                let changes = compare(&a, &b, &paths)?;
                r.check()?;
                Ok(Resolved::Diff {
                    changes,
                    before: left,
                    after: right,
                })
            }
            _ => Err(Failure::Unsupported),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::binding::{Scope, Selection};
    use libraline_core::{
        Id,
        evidence::{Anchor, Origin},
    };
    use std::{fs, num::NonZeroU64, os::unix::ffi::OsStrExt, path::Path, process::Command};

    fn git(path: &Path, args: &[&str]) -> String {
        let out = Command::new("/Applications/Xcode.app/Contents/Developer/usr/bin/git")
            .env_clear()
            .env("HOME", path.parent().unwrap())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .env("GIT_ALLOW_PROTOCOL", "")
            .env("PATH", "/usr/bin:/bin")
            .current_dir(path)
            .args([
                "-c",
                "user.name=Test",
                "-c",
                "user.email=test@example.invalid",
                "-c",
                "core.hooksPath=/dev/null",
            ])
            .args(args)
            .output()
            .unwrap();
        assert!(
            out.status.success(),
            "{:?}",
            String::from_utf8_lossy(&out.stderr)
        );
        String::from_utf8(out.stdout).unwrap().trim().to_string()
    }
    fn scope() -> Scope {
        Scope {
            workspace_generation: Id::encode([1; 12]),
            task: Anchor {
                document: Id::encode([2; 12]),
                block: Id::encode([3; 12]),
                revision: NonZeroU64::MIN,
            },
            request: 1,
            evidence_version: 0,
        }
    }
    fn reference(b: &Bound, t: Target) -> EvidenceRef {
        EvidenceRef::V1 {
            id: Id::encode([4; 12]),
            anchor: scope().task,
            observed_utc_ms: NonZeroU64::MIN,
            origin: Origin::Observed {
                binding: b.binding().clone(),
                target: Box::new(t),
            },
        }
    }
    #[test]
    fn ll49_unborn_staged_and_detached() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap();
        git(&root, &["init", "-b", "main"]);
        let probe = crate::tool::Probe::default();
        let tool = crate::tool::diagnose(crate::tool::Kind::Git, None, &probe.ticket())
            .tool
            .unwrap();
        let b = Selection::choose_git(&root, scope(), tool)
            .unwrap()
            .0
            .bind()
            .unwrap();
        let broken = root.join(".git/refs/heads/main");
        fs::write(&broken, "invalid\n").unwrap();
        assert!(b.git_snapshot(20).is_err());
        fs::remove_file(broken).unwrap();
        let initial = b.git_snapshot(20).unwrap();
        assert!(initial.commits.is_empty() && initial.status.is_empty());
        assert_eq!(initial.head, Head::Unborn(b"main".to_vec()));
        fs::write(root.join("a"), "first").unwrap();
        assert!(!b.git_snapshot(20).unwrap().status.is_empty());
        git(&root, &["add", "a"]);
        fs::write(root.join("a"), "second").unwrap();
        let dirty = b.git_snapshot(20).unwrap();
        assert!(!dirty.staged.is_empty() && !dirty.unstaged.is_empty());
        git(&root, &["commit", "-m", "one"]);
        let current = b.git_snapshot(20).unwrap();
        let id = current.commits[0].oid.clone();
        assert_eq!(current.head, Head::Branch(b"main".to_vec(), id.clone()));
        git(&root, &["checkout", "--detach", "HEAD"]);
        assert_eq!(b.git_snapshot(20).unwrap().head, Head::Detached(id));
        fs::write(root.join("a"), "line\n".repeat(500_000)).unwrap();
        assert!(b.git_snapshot(20).is_err());
        assert!(!root.join(".libra").exists());
    }

    #[test]
    fn git_fixed_merge_binary_and_raw_paths() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path().canonicalize().unwrap().join("sample");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-b", "main"]);
        let raw = std::ffi::OsStr::from_bytes(b"-a\xff");
        // APFS rejects invalid UTF-8 names. Build this tree directly with
        // Git and never materialize it in the working directory.
        fs::write(root.join("binary"), b"a\0b").unwrap();
        let hash = git(&root, &["hash-object", "-w", "binary"]);
        fs::remove_file(root.join("binary")).unwrap();
        let mut input = format!("100644 blob {hash}\t").into_bytes();
        input.extend_from_slice(raw.as_bytes());
        input.push(0);
        let mut child = Command::new("/Applications/Xcode.app/Contents/Developer/usr/bin/git")
            .current_dir(&root)
            .env_clear()
            .env("HOME", dir.path())
            .env("GIT_CONFIG_NOSYSTEM", "1")
            .args(["mktree", "-z"])
            .stdin(std::process::Stdio::piped())
            .stdout(std::process::Stdio::piped())
            .spawn()
            .unwrap();
        std::io::Write::write_all(&mut child.stdin.take().unwrap(), &input).unwrap();
        let out = child.wait_with_output().unwrap();
        assert!(out.status.success());
        let tree_id = String::from_utf8(out.stdout).unwrap();
        let raw_commit = Oid::new(
            Algorithm::Sha1,
            git(&root, &["commit-tree", tree_id.trim(), "-m", "raw"]),
        )
        .unwrap();

        fs::write(root.join("old"), b"line1\nline2\n").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-m", "first"]);
        let first = Oid::new(Algorithm::Sha1, git(&root, &["rev-parse", "HEAD"])).unwrap();
        git(&root, &["checkout", "-b", "side"]);
        fs::write(root.join("side"), "branch").unwrap();
        git(&root, &["add", "."]);
        git(&root, &["commit", "-m", "second"]);
        git(&root, &["checkout", "main"]);

        fs::rename(root.join("old"), root.join("new")).unwrap();
        git(&root, &["add", "-A"]);
        git(&root, &["commit", "-m", "third"]);
        git(&root, &["merge", "--no-edit", "side"]);
        fs::write(root.join("new"), "dirty\n").unwrap();
        git(&root, &["config", "diff.external", "disabled-external"]);
        fs::write(root.join(".gitattributes"), "new diff=never\n").unwrap();
        git(
            &root,
            &["config", "diff.never.textconv", "disabled-textconv"],
        );
        let (s, _) = Selection::choose(&root, false, scope()).unwrap();
        let bound = s.bind().unwrap();
        let index = fs::read(root.join(".git/index")).unwrap();
        let snap = bound.git_snapshot(2).unwrap();
        assert!(snap.more && !snap.shallow);
        assert_eq!(snap.commits[0].parents.len(), 2);
        assert!(snap.unstaged.windows(5).any(|x| x == b"dirty"));
        assert_eq!(fs::read(root.join(".git/index")).unwrap(), index);
        let merge = snap.commits[0].oid.clone();
        let r = bound.git_round().unwrap();
        let raw_path = RepoPath::new(raw.as_bytes().to_vec()).unwrap();
        let bin = blob_at(&tree(&r, &raw_commit).unwrap(), &raw_path)
            .unwrap()
            .unwrap();
        let deleted = reference(
            &bound,
            Target::ExactDiffV1 {
                base: raw_commit,
                tip: merge.clone(),
                before: Some(Side {
                    path: raw_path,
                    blob: bin,
                    lines: None,
                }),
                after: None,
            },
        );
        let old = RepoPath::new(b"old".to_vec()).unwrap();
        let new = RepoPath::new(b"new".to_vec()).unwrap();
        let blob = blob_at(&tree(&r, &first).unwrap(), &old).unwrap().unwrap();
        let renamed = reference(
            &bound,
            Target::ExactDiffV1 {
                base: first.clone(),
                tip: merge.clone(),
                before: Some(Side {
                    path: old,
                    blob: blob.clone(),
                    lines: None,
                }),
                after: Some(Side {
                    path: new,
                    blob,
                    lines: Some((NonZeroU64::new(2).unwrap(), NonZeroU64::new(2).unwrap())),
                }),
            },
        );
        git(&root, &["checkout", "-f", "side"]);
        let Resolved::Diff { before, after, .. } = bound.git_resolve(&deleted).unwrap() else {
            panic!()
        };
        assert_eq!(before.unwrap(), b"a\0b");
        assert!(after.is_none());
        let Resolved::Diff { before, after, .. } = bound.git_resolve(&renamed).unwrap() else {
            panic!()
        };
        assert_eq!(before.unwrap(), b"line1\nline2\n");
        assert_eq!(after.unwrap(), b"line2\n");
        let e = reference(&bound, Target::Commit { oid: merge });
        let Resolved::Commit(c) = bound.git_resolve(&e).unwrap() else {
            panic!()
        };
        assert_eq!(c.parents, snap.commits[0].parents);
        let other = Selection::choose(&root, false, scope())
            .unwrap()
            .0
            .bind()
            .unwrap();
        assert!(other.git_resolve(&e).is_err());
        assert!(
            bound
                .git_resolve(&reference(
                    &bound,
                    Target::Commit {
                        oid: Oid::new(Algorithm::Sha1, "a".repeat(40)).unwrap()
                    }
                ))
                .is_err()
        );
    }

    #[test]
    fn git_shallow_missing_and_unknown_format() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("shallow");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-b", "main"]);
        for name in ["first", "second"] {
            fs::write(root.join("tracked"), name).unwrap();
            git(&root, &["add", "tracked"]);
            git(&root, &["commit", "-m", name]);
        }
        let head = git(&root, &["rev-parse", "HEAD"]);
        fs::write(root.join(".git/shallow"), format!("{head}\n")).unwrap();
        let b = Selection::choose(&root, false, scope())
            .unwrap()
            .0
            .bind()
            .unwrap();
        let snap = b.git_snapshot(5).unwrap();
        assert!(snap.shallow && snap.commits.len() == 1);
        let e = reference(
            &b,
            Target::Commit {
                oid: snap.commits[0].oid.clone(),
            },
        );
        git(&root, &["config", "remote.origin.promisor", "true"]);
        git(
            &root,
            &[
                "config",
                "remote.origin.url",
                "https://example.invalid/never",
            ],
        );
        let file = root.join(".git/objects").join(&head[..2]).join(&head[2..]);
        fs::remove_file(&file).unwrap();
        assert!(b.git_resolve(&e).is_err());
        assert!(!file.exists() && !root.join(".git/FETCH_HEAD").exists());
        fs::write(
            root.join(".git/config"),
            "[core]\n repositoryFormatVersion = 1\n[extensions]\n objectFormat = unknown\n",
        )
        .unwrap();
        assert!(
            Selection::choose(&root, false, scope())
                .unwrap()
                .0
                .bind()
                .is_err()
        );
    }

    #[test]
    fn git_fixed_diff_includes_gitlinks_and_ignores_worktree_attributes() {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().canonicalize().unwrap().join("links");
        fs::create_dir(&root).unwrap();
        git(&root, &["init", "-b", "main"]);
        let mut ids = Vec::new();
        for value in ["1", "2"] {
            git(
                &root,
                &[
                    "update-index",
                    "--add",
                    "--cacheinfo",
                    &format!("160000,{},lib", value.repeat(40)),
                ],
            );
            fs::write(root.join("f"), value).unwrap();
            git(&root, &["add", "f"]);
            git(&root, &["commit", "-m", value]);
            ids.push(Oid::new(Algorithm::Sha1, git(&root, &["rev-parse", "HEAD"])).unwrap());
        }
        let b = Selection::choose(&root, false, scope())
            .unwrap()
            .0
            .bind()
            .unwrap();
        let pin = reference(
            &b,
            Target::ExactDiffV1 {
                base: ids[0].clone(),
                tip: ids[1].clone(),
                before: None,
                after: None,
            },
        );
        let resolve = || match b.git_resolve(&pin).unwrap() {
            Resolved::Diff { changes, .. } => changes,
            _ => panic!(),
        };
        let raw = resolve();
        assert!(raw.windows(4).any(|w| w == b"lib\0"));
        assert!(raw.windows(2).any(|w| w == b"f\0"));
        fs::write(root.join(".gitattributes"), "f -diff\n").unwrap();
        assert_eq!(raw, resolve());
        let loose = |rev: &str| {
            let hash = git(&root, &["rev-parse", rev]);
            root.join(".git/objects").join(&hash[..2]).join(&hash[2..])
        };
        let original = loose("HEAD~1^{tree}");
        fs::remove_file(&original).unwrap();
        fs::copy(loose("HEAD^{tree}"), original).unwrap();
        assert!(b.git_resolve(&pin).is_err());
    }
}
