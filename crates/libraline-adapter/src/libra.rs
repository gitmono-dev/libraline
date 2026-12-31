//! Private, versioned RFO-01 projection. No CLI fallback.
use crate::{Failure, Result, binding::Bound, reader::Round};
use libraline_core::evidence::{Algorithm, EvidenceRef, Key, Oid, Provider, RepoPath, Target};
use serde::{Deserialize, de::DeserializeOwned};

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Reply<T> {
    version: u8,
    repo: Key,
    algorithm: Algorithm,
    args: Vec<String>,
    data: T,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Identity {
    fixed: bool,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Commit {
    pub tree: String,
    pub parents: Vec<String>,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Entry {
    pub mode: String,
    pub oid: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct File {
    pub path: RepoPath,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub before: Option<Entry>,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    pub after: Option<Entry>,
}
pub enum Resolved {
    Commit(Commit),
    Diff(Vec<File>),
}
fn decode<T: DeserializeOwned>(
    bytes: &[u8],
    args: &[&str],
    expected: Option<&Key>,
) -> Result<Reply<T>> {
    let reply: Reply<T> = serde_json::from_slice(bytes).map_err(|_| Failure::Invalid)?;
    if reply.version != 1
        || reply.args != args
        || reply.algorithm != Algorithm::Blake3
        || expected.is_some_and(|repo| *repo != reply.repo)
    {
        return Err(Failure::Changed);
    }
    Ok(reply)
}
pub(crate) fn identify(round: &Round<'_>) -> Result<(Provider, Algorithm)> {
    let args = ["describe"];
    let reply = decode::<Identity>(&round.facts(&args)?, &args, None)?;
    if !reply.data.fixed {
        return Err(Failure::Unsupported);
    }
    Ok((Provider::Libra { repo: reply.repo }, reply.algorithm))
}
pub(crate) fn fixed(target: &Target) -> Result<Vec<&str>> {
    match target {
        Target::Commit { oid } => Ok(vec!["commit", oid.hex()]),
        Target::ExactDiffV1 {
            base,
            tip,
            before: None,
            after: None,
        } => Ok(vec!["diff", base.hex(), tip.hex()]),
        _ => Err(Failure::Unsupported),
    }
}
fn valid(value: &str) -> Result<()> {
    Oid::new(Algorithm::Blake3, value.to_owned())
        .map(|_| ())
        .map_err(|_| Failure::Invalid)
}
impl Bound {
    pub(crate) fn query<T: DeserializeOwned>(&self, args: &[&str]) -> Result<T> {
        self.query_in(&Round::start(self.selection())?, args)
    }
    pub(crate) fn query_in<T: DeserializeOwned>(&self, r: &Round<'_>, args: &[&str]) -> Result<T> {
        let Provider::Libra { repo } = &self.binding().provider else {
            return Err(Failure::Unsupported);
        };
        let mut input = args.to_vec();
        input.insert(1, repo.as_str());

        let data = decode::<T>(&r.facts(&input)?, &input, Some(repo))?.data;
        r.check()?;
        Ok(data)
    }
    pub fn libra_resolve(&self, e: &EvidenceRef) -> Result<Resolved> {
        let target = e
            .resolve_in(self.binding())
            .map_err(|_| Failure::Unverified)?;
        let args = fixed(target)?;
        if let Target::Commit { .. } = target {
            let c: Commit = self.query(&args)?;
            valid(&c.tree)?;
            if c.parents.len() > 100 {
                return Err(Failure::Incomplete);
            }
            for p in &c.parents {
                valid(p)?;
            }
            Ok(Resolved::Commit(c))
        } else {
            let files: Vec<File> = self.query(&args)?;
            if files.len() > 100 {
                return Err(Failure::Incomplete);
            }
            let mut paths = std::collections::HashSet::new();
            for f in &files {
                if !paths.insert(f.path.bytes()) || f.before.is_none() && f.after.is_none() {
                    return Err(Failure::Invalid);
                }
                for item in f.before.iter().chain(f.after.iter()) {
                    valid(&item.oid)?;
                    if !matches!(item.mode.as_str(), "100644" | "100755" | "120000") {
                        return Err(Failure::Invalid);
                    }
                }
            }
            Ok(Resolved::Diff(files))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn reject_history_or_operation_as_object_proof() {
        use serde_json::json;
        let oid = |i: usize| format!("{i:064x}");
        let key = Key::try_from("A".to_string()).unwrap();
        let id = oid(2);
        let args = ["commit", "A", &id];
        let reject = |data: serde_json::Value| {
            let bytes = serde_json::to_vec(
                &json!({"version":1,"repo":"A","algorithm":"blake3","args":args,"data":data}),
            )
            .unwrap();
            assert!(matches!(
                decode::<Commit>(&bytes, &args, Some(&key)),
                Err(Failure::Invalid)
            ));
        };
        let pin = Target::Change {
            change: key.clone(),
            ordinal: 2.try_into().unwrap(),
            commit: Oid::new(Algorithm::Blake3, id.clone()).unwrap(),
        };
        for history in [
            vec![oid(1), oid(202), oid(3)], // amend
            vec![oid(2), oid(3), oid(1)],   // rebase
            vec![oid(1), oid(3)],           // hidden v2
        ] {
            reject(json!({"history":history,"ordinal":2}));
            assert_eq!(fixed(&pin), Err(Failure::Unsupported));
        }
        reject(json!({"operation":null,"commit":id}));
        reject(json!({"operation":"op1","cause":null,"commit":id}));
        for (i, page) in (1..=201)
            .map(oid)
            .collect::<Vec<_>>()
            .chunks(100)
            .enumerate()
        {
            reject(json!({"history":page,"cursor":i}));
        }
    }

    #[test]
    fn mismatched_unversioned_and_incomplete_rejected() {
        let good = r#"{"version":1,"repo":"A","algorithm":"blake3","args":["describe"],"data":{"fixed":true}}"#;
        let check = |s: &str| {
            decode::<Identity>(
                s.as_bytes(),
                &["describe"],
                Some(&Key::try_from("A".to_owned()).unwrap()),
            )
            .is_ok()
        };
        assert!(check(good));
        for bad in [
            good.replace('1', "2"),
            good.replace("describe", "sessions"),
            good.replace('A', "B"),
            good.replace("blake3", "sha1"),
            good.replace("true", "true,\"fixed\":true"),
            good.replace("fixed", "unsupported"),
        ] {
            assert!(!check(&bad))
        }
        assert!(serde_json::from_str::<File>(r#"{"path":"YQ==","before":null}"#).is_err());
    }

    #[test]
    #[ignore = "requires the approved redb fixture and locally pinned RFO-01 executable"]
    fn real_redb_commit_and_diff() {
        use crate::binding::{Scope, Selection};
        use libraline_core::{
            Id,
            evidence::{Anchor, Origin},
        };
        use std::num::NonZeroU64;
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
        let b = Selection::choose(
            std::path::Path::new(&std::env::var("LL_FACTS_FIXTURE").unwrap()),
            true,
            scope,
        )
        .unwrap()
        .0
        .bind()
        .unwrap();
        let pin = |target| EvidenceRef::V1 {
            id: Id::encode([4; 12]),
            anchor,
            observed_utc_ms: NonZeroU64::MIN,
            origin: Origin::Observed {
                binding: b.binding().clone(),
                target: Box::new(target),
            },
        };
        let oid = |name| Oid::new(Algorithm::Blake3, std::env::var(name).unwrap()).unwrap();
        let base = oid("LL_BASE");
        let tip = oid("LL_TIP");
        let Resolved::Commit(c) = b
            .libra_resolve(&pin(Target::Commit { oid: tip.clone() }))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(c.parents, [base.hex()]);
        let Resolved::Diff(files) = b
            .libra_resolve(&pin(Target::ExactDiffV1 {
                base,
                tip,
                before: None,
                after: None,
            }))
            .unwrap()
        else {
            panic!()
        };
        assert_eq!(files.len(), 1);
        assert_eq!(files[0].path.bytes(), b"policy");
        assert_ne!(
            files[0].before.as_ref().unwrap().oid,
            files[0].after.as_ref().unwrap().oid
        );
    }
}

#[cfg(test)]
mod contract;
