//! Synthetic comparison only. These expected values come from the fixture,
//! not from the response under test. Never derive a provider grant from them.
use super::{Read, key, oid, sample};
use crate::{Failure, Result};
use libraline_core::evidence::{Oid, RepoPath, Target};
#[derive(Clone, Eq, PartialEq)]
struct Change {
    path: RepoPath,
    before: Option<(u32, Oid)>,
    after: Option<(u32, Oid)>,
}
#[derive(Clone, PartialEq, Eq)]
struct Comparison {
    read: Read,
    tip: Oid,
    parents: Vec<Oid>,
    base: Oid,
    trees: [Oid; 2],
    files: Vec<Change>,
}
impl Comparison {
    fn check(&self, expected: &Self, parent: usize) -> Result<Target> {
        if self.files.len() > 100 {
            return Err(Failure::Incomplete);
        }
        if self != expected || self.parents.get(parent) != Some(&self.base) || self.base == self.tip
        {
            return Err(Failure::Changed);
        }
        let algo = self.read.algorithm;
        if !self.read.redb
            || self
                .parents
                .iter()
                .chain(&self.trees)
                .chain([&self.tip])
                .any(|o| o.algorithm() != algo)
        {
            return Err(Failure::Invalid);
        }
        let mut paths = std::collections::BTreeSet::new();
        for file in &self.files {
            if !paths.insert(file.path.bytes())
                || file.before == file.after
                || file.before.iter().chain(&file.after).any(|(mode, id)| {
                    id.algorithm() != algo || !matches!(*mode, 0o100644 | 0o100755 | 0o120000)
                })
            {
                return Err(Failure::Invalid);
            }
        }
        Ok(Target::ExactDiffV1 {
            base: self.base.clone(),
            tip: self.tip.clone(),
            before: None,
            after: None,
        })
    }
}
fn fixture(n: usize) -> Comparison {
    Comparison {
        read: sample(),
        tip: oid(3),
        parents: vec![oid(1), oid(2)],
        base: oid(2),
        trees: [oid(4), oid(5)],
        files: (0..n)
            .map(|i| Change {
                path: RepoPath::new(vec![0xff, b'a' + (i / 10) as u8, b'0' + (i % 10) as u8])
                    .unwrap(),
                before: (i % 3 != 0).then(|| (0o100644, oid(6))),
                after: (i % 3 != 1).then(|| (0o100755, oid(7))),
            })
            .collect(),
    }
}
#[test]
fn ll51_same_bytes_other_repo_and_parent_order() {
    let truth = fixture(3);
    assert_eq!(
        truth.check(&truth, 1).unwrap(),
        Target::ExactDiffV1 {
            base: oid(2),
            tip: oid(3),
            before: None,
            after: None
        }
    );
    assert!(truth.check(&truth, 0).is_err());
    let mut other = truth.clone();
    other.read.repo = key("B");
    assert!(other.check(&truth, 1).is_err());
    let mut swapped = truth.clone();
    swapped.parents.reverse();
    assert!(swapped.check(&truth, 0).is_err());
    let mut reversed = truth.clone();
    reversed.trees.reverse();
    assert!(reversed.check(&truth, 1).is_err());
    let mut partial = truth.clone();
    partial.files.pop();
    assert!(partial.check(&truth, 1).is_err());
}
#[test]
fn ll51_raw_path_and_atomic_bounds() {
    let truth = fixture(100);
    truth.check(&truth, 1).unwrap();
    let mut changed = truth.clone();
    changed.files[0].path = RepoPath::new(vec![0xfe, b'a', b'0']).unwrap();
    assert!(changed.check(&truth, 1).is_err());
    let extra = fixture(101);
    assert_eq!(extra.check(&extra, 1), Err(Failure::Incomplete));
    let mut duplicate = truth.clone();
    duplicate.files[99] = duplicate.files[0].clone();
    assert_eq!(duplicate.check(&duplicate, 1), Err(Failure::Invalid));
    let mut unchanged = truth.clone();
    unchanged.files[0].after = None;
    assert_eq!(unchanged.check(&unchanged, 1), Err(Failure::Invalid));
}
