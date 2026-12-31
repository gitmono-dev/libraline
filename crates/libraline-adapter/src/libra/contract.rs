//! Synthetic acceptance oracle for ADR-21. No wire format, trust decision,
//! subprocess or conversion to a production capability is defined here.
use crate::{Failure, Result};
use libraline_core::evidence::{Algorithm, Key, Oid, RepoPath};

#[derive(Clone, Debug, Eq, PartialEq)]
pub(super) struct Read {
    pub redb: bool,
    pub repo: Key,
    pub workspace: Key,
    pub generation: Key,
    pub request: Key,
    pub algorithm: Algorithm,
}
#[derive(Clone, PartialEq, Eq)]
enum Head {
    Empty(Vec<u8>),
    Branch(Vec<u8>, Oid),
    Detached(Oid),
}
#[derive(Clone)]
struct Page {
    read: Read,
    before: Head,
    head: Head,
    after: Head,
    // None means unavailable. An empty list requires affirmative evidence.
    status: Option<Vec<(RepoPath, bool, bool)>>,
    history: Option<Vec<(Oid, Vec<Oid>)>>,
    partial: bool,
}
impl Page {
    fn check(&self, expected: &Read, after: &Read) -> Result<()> {
        if !expected.redb {
            return Err(Failure::Unsupported);
        }
        if self.read != *expected
            || after != expected
            || self.before != self.head
            || self.after != self.head
        {
            return Err(Failure::Changed);
        }
        if let Head::Branch(name, _) | Head::Empty(name) = &self.head
            && (name.is_empty() || name.len() > 4096 || name.contains(&0))
        {
            return Err(Failure::Invalid);
        }
        let head = match &self.head {
            Head::Empty(_) => None,
            Head::Branch(_, id) | Head::Detached(id) => Some(id),
        };
        if head.is_some_and(|h| h.algorithm() != expected.algorithm) {
            return Err(Failure::Invalid);
        }
        if let Some(rows) = &self.status {
            let mut seen = std::collections::BTreeSet::new();
            for (path, index, worktree) in rows {
                if (!index && !worktree) || !seen.insert(path.bytes()) {
                    return Err(Failure::Invalid);
                }
            }
        }
        if let Some(rows) = &self.history {
            if rows.len() > 20
                || rows.first().map(|r| &r.0) != head
                || (head.is_none() && self.partial)
            {
                return Err(Failure::Incomplete);
            }
            let mut seen = std::collections::BTreeSet::new();
            // The synthetic history fixture uses child-before-parent order.
            for (id, parents) in rows {
                let mut unique = std::collections::BTreeSet::new();
                if !seen.insert(id.hex())
                    || id.algorithm() != expected.algorithm
                    || parents.iter().any(|p| {
                        !unique.insert(p.hex())
                            || seen.contains(p.hex())
                            || p.algorithm() != expected.algorithm
                    })
                {
                    return Err(Failure::Invalid);
                }
            }
            if !self.partial
                && rows
                    .iter()
                    .flat_map(|r| &r.1)
                    .any(|p| !seen.contains(p.hex()))
            {
                return Err(Failure::Incomplete);
            }
        }
        Ok(())
    }
}
pub(super) fn key(s: &str) -> Key {
    s.to_owned().try_into().unwrap()
}
pub(super) fn oid(n: u64) -> Oid {
    Oid::new(Algorithm::Blake3, format!("{n:064x}")).unwrap()
}
pub(super) fn sample() -> Read {
    Read {
        redb: true,
        repo: key("A"),
        workspace: key("work"),
        generation: key("gen1"),
        request: key("read1"),
        algorithm: Algorithm::Blake3,
    }
}
fn page() -> Page {
    Page {
        read: sample(),
        before: Head::Branch(b"main".to_vec(), oid(2)),
        head: Head::Branch(b"main".to_vec(), oid(2)),
        after: Head::Branch(b"main".to_vec(), oid(2)),
        status: Some(vec![(RepoPath::new(b"path".to_vec()).unwrap(), true, true)]),
        history: Some(vec![(oid(2), vec![oid(1)]), (oid(1), vec![])]),
        partial: false,
    }
}

#[test]
fn ll50_scope_and_stale_response() {
    let p = page();
    let a = sample();
    p.check(&a, &a).unwrap();
    for other in [
        Read {
            repo: key("B"),
            ..sample()
        },
        Read {
            generation: key("gen2"),
            ..sample()
        },
        Read {
            workspace: key("another"),
            ..sample()
        },
        Read {
            request: key("read2"),
            ..sample()
        },
        Read {
            algorithm: Algorithm::Sha256,
            ..sample()
        },
    ] {
        assert_eq!(p.check(&other, &other), Err(Failure::Changed));
        assert_eq!(p.check(&a, &other), Err(Failure::Changed));
    }
}
#[test]
fn ll50_partial_and_missing_are_distinct() {
    let a = sample();
    let check = |p: &Page| p.check(&a, &a);
    let mut p = page();
    p.status = None;
    p.head = Head::Detached(oid(2));
    p.before = p.head.clone();
    p.after = p.head.clone();
    p.history.as_mut().unwrap().pop();
    assert_eq!(check(&p), Err(Failure::Incomplete));
    p.partial = true;
    check(&p).unwrap();
    p.history = None;
    check(&p).unwrap();
    p.history = Some(vec![]);
    assert!(check(&p).is_err());
    p.head = Head::Empty(b"main".to_vec());
    p.before = p.head.clone();
    p.after = p.head.clone();
    p.partial = false;
    check(&p).unwrap();
    let mut p = page();
    p.history = Some((1..=21).rev().map(|i| (oid(i), vec![])).collect());
    p.head = Head::Detached(oid(21));
    p.before = p.head.clone();
    p.after = p.head.clone();
    assert_eq!(check(&p), Err(Failure::Incomplete));
    let mut p = page();
    p.status
        .as_mut()
        .unwrap()
        .push((RepoPath::new(b"path".to_vec()).unwrap(), false, true));
    assert_eq!(check(&p), Err(Failure::Invalid));
}

#[test]
fn ll50_reject_non_redb_and_inconsistent_ancestry() {
    let a = sample();
    let mut p = page();
    p.read.redb = false;
    assert_eq!(p.check(&p.read, &p.read), Err(Failure::Unsupported));
    p.read = sample();
    for parents in [
        vec![oid(1), oid(1)],
        vec![oid(2)],
        vec![Oid::new(Algorithm::Sha256, "1".repeat(64)).unwrap()],
    ] {
        p.history.as_mut().unwrap()[0].1 = parents;
        assert_eq!(p.check(&a, &a), Err(Failure::Invalid));
    }
    let mut p = page();
    p.history.as_mut().unwrap()[1].1.push(oid(2));
    assert_eq!(p.check(&a, &a), Err(Failure::Invalid));
}

#[test]
fn ll50_head_changes_without_generation_change() {
    let a = sample();
    for changed in [
        Head::Branch(b"main".to_vec(), oid(3)),
        Head::Detached(oid(2)),
        Head::Empty(b"main".to_vec()),
    ] {
        let mut p = page();
        p.after = changed.clone();
        assert_eq!(p.check(&a, &a), Err(Failure::Changed));
        let mut p = page();
        p.before = changed;
        assert_eq!(p.check(&a, &a), Err(Failure::Changed));
    }
}
mod comparison;
mod relations;
