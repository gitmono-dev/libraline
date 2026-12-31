//! Projection v1 covers only fields returned by RFO-01. It is never an
//! assertion about transcript content or about the completeness of a page.
use crate::{Failure, Result, binding::Bound, reader::Round};
use libraline_core::evidence::{Algorithm, EvidenceRef, Fact, FactVersion, Key, Oid, Target};
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Session {
    id: Key,
    revision: i64,
    time: i64,
}
#[derive(Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
struct Checkpoint {
    id: Key,
    revision: i64,
    time: i64,
    session: Key,
    #[serde(deserialize_with = "Deserialize::deserialize")]
    parent: Option<String>,
    tree: String,
    traces: String,
}
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Page<T> {
    best_effort: bool,
    rows: Vec<T>,
}
#[derive(Clone, PartialEq, Eq, Debug)]
pub struct Observation {
    pub target: Target,
    pub source_time: i64,
    pub source_revision: i64,
}
fn fact(kind: &str, key: &Key, value: &impl Serialize) -> Result<Fact> {
    let digest = Sha256::digest(
        serde_json::to_vec(&("rfo-projection-v1", kind, value)).map_err(|_| Failure::Invalid)?,
    );
    Ok(Fact {
        key: key.clone(),
        revision: FactVersion::ProjectionV1(digest.into()),
    })
}
fn page<T>(
    input: Page<T>,
    project: impl Fn(&T) -> Result<Observation>,
) -> Result<Vec<Observation>> {
    if !input.best_effort || input.rows.len() > 100 {
        return Err(Failure::Incomplete);
    }
    let mut seen = std::collections::BTreeSet::new();
    let mut previous = None;
    let mut output = Vec::new();
    for row in &input.rows {
        let o = project(row)?;
        let key = match &o.target {
            Target::Session(s) | Target::Checkpoint { checkpoint: s, .. } => s.key.as_str(),
            _ => return Err(Failure::Invalid),
        };
        let order = (std::cmp::Reverse(o.source_time), key.to_owned());
        if o.source_time < 0
            || o.source_revision < 0
            || !seen.insert(key.to_owned())
            || previous.is_some_and(|p| p >= order)
        {
            return Err(Failure::Invalid);
        }
        previous = Some(order);
        output.push(o);
    }
    Ok(output)
}
fn session(row: &Session) -> Result<Observation> {
    Ok(Observation {
        target: Target::Session(fact("session", &row.id, row)?),
        source_time: row.time,
        source_revision: row.revision,
    })
}
fn checkpoint(row: &Checkpoint, owner: &Key) -> Result<Observation> {
    let oid = |value: String| Oid::new(Algorithm::Blake3, value).map_err(|_| Failure::Invalid);
    if &row.session != owner {
        return Err(Failure::Changed);
    }
    oid(row.tree.clone())?;
    oid(row.traces.clone())?;
    Ok(Observation {
        target: Target::Checkpoint {
            checkpoint: fact("checkpoint", &row.id, row)?,
            session: row.session.clone(),
            parent: row.parent.clone().map(oid).transpose()?,
        },
        source_time: row.time,
        source_revision: row.revision,
    })
}
impl Bound {
    pub fn sessions_first_page(&self) -> Result<Vec<Observation>> {
        self.sessions_in(&Round::start(self.selection())?)
    }
    pub(crate) fn sessions_in(&self, r: &Round<'_>) -> Result<Vec<Observation>> {
        page(self.query_in(r, &["sessions"])?, session)
    }
    pub fn checkpoints_first_page(&self, owner: &Key) -> Result<Vec<Observation>> {
        self.children_in(&Round::start(self.selection())?, owner)
    }
    pub(crate) fn children_in(&self, r: &Round<'_>, owner: &Key) -> Result<Vec<Observation>> {
        page(self.query_in(r, &["checkpoints", owner.as_str()])?, |r| {
            checkpoint(r, owner)
        })
    }
    pub fn capture_resolve(&self, e: &EvidenceRef) -> Result<Observation> {
        let target = e
            .resolve_in(self.binding())
            .map_err(|_| Failure::Unverified)?;
        let rows = match target {
            Target::Session(_) => self.sessions_first_page()?,
            Target::Checkpoint { session, .. } => self.checkpoints_first_page(session)?,
            _ => return Err(Failure::Unsupported),
        };
        self.selection().check()?;
        rows.into_iter()
            .find(|r| &r.target == target)
            .ok_or(Failure::Unverified)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn row(id: &str, revision: i64) -> Session {
        Session {
            id: id.to_owned().try_into().unwrap(),
            revision,
            time: 42,
        }
    }
    fn rows(rows: Vec<Session>) -> Result<Vec<Observation>> {
        page(
            Page {
                best_effort: true,
                rows,
            },
            session,
        )
    }
    #[test]
    fn same_second_resume_partial_page_and_late_checkpoint() {
        let old = session(&row("a", 1)).unwrap();
        assert_ne!(old, session(&row("a", 2)).unwrap());
        assert!(rows(vec![row("b", 1), row("a", 1)]).is_err());
        assert!(rows(vec![row("a", 1), row("a", 2)]).is_err());
        assert!(rows(vec![row("a", -1)]).is_err());
        assert!(rows(vec![]).unwrap().is_empty());
        let mut seen = Vec::new();
        for chunk in (0..201).collect::<Vec<_>>().chunks(100) {
            seen.extend(rows(chunk.iter().map(|i| row(&format!("s{i:03}"), 1)).collect()).unwrap());
        }
        assert_eq!(seen.len(), 201);
        assert!(rows((0..101).map(|i| row(&format!("s{i:03}"), 1)).collect()).is_err());
        let mut late = Checkpoint {
            id: row("cp", 1).id,
            session: row("a", 1).id,
            revision: 2,
            time: 41,
            parent: None,
            tree: "1".repeat(64),
            traces: "2".repeat(64),
        };
        let cp = checkpoint(&late, &late.session).unwrap();
        assert!(checkpoint(&late, &row("b", 1).id).is_err());
        late.tree = "3".repeat(64);
        assert_ne!(cp, checkpoint(&late, &late.session).unwrap());
        assert!(matches!(cp.target, Target::Checkpoint { parent: None, .. }));
    }
}
#[cfg(test)]
mod native {
    use super::*;
    use crate::binding::{Scope, Selection};
    use libraline_core::{
        Id,
        evidence::{Anchor, Origin},
    };
    use std::num::NonZeroU64;
    #[test]
    #[ignore = "requires approved RFO-01 fixture"]
    fn real_redb_capture() {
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
        let (s, c) = Selection::choose(
            std::path::Path::new(&std::env::var("LL_FACTS_FIXTURE").unwrap()),
            true,
            scope,
        )
        .unwrap();
        let b = s.bind().unwrap();
        let id = Key::try_from("session01".to_string()).unwrap();
        let snap = b.episode(Some(&id)).unwrap();
        assert_eq!(snap.observations.len(), 2);
        assert!(
            matches!(&snap.observations[1].target,Target::Checkpoint{session,parent:Some(oid),..} if session==&id && oid.hex()==std::env::var("LL_TIP").unwrap())
        );
        assert_eq!(
            snap.observations,
            b.episode(Some(&id)).unwrap().observations
        );
        for o in snap.observations {
            let pin = EvidenceRef::V1 {
                id: Id::encode([4; 12]),
                anchor,
                observed_utc_ms: NonZeroU64::MIN,
                origin: Origin::Observed {
                    binding: b.binding().clone(),
                    target: Box::new(o.target.clone()),
                },
            };
            assert_eq!(b.capture_resolve(&pin).unwrap(), o);
        }
        c.revoke();
        assert!(b.episode(Some(&id)).is_err());
    }
}

#[cfg(test)]
mod partial {
    use super::*;
    #[test]
    fn no_cursor_or_artifact_contract() {
        for raw in [
            r#"{"rows":[],"best_effort":true,"cursor":"expired"}"#,
            r#"{"rows":[],"best_effort":true,"cursor":"replayed"}"#,
            r#"{"rows":[],"best_effort":true,"review":{"id":"same","findings":null}}"#,
            r#"{"rows":[],"best_effort":true,"review":{"id":"same","findings":"restored"}}"#,
            r#"{"rows":[],"best_effort":true,"investigate":{"id":"same","manifest":null}}"#,
        ] {
            assert!(serde_json::from_str::<Page<Session>>(raw).is_err());
        }
        let run = crate::run::RFO_V1;
        for field in [run.review, run.investigate, run.manifest, run.findings] {
            assert_eq!(field, crate::run::State::Unsupported)
        }
        assert_eq!(
            page(
                Page::<Session> {
                    best_effort: false,
                    rows: vec![]
                },
                session
            ),
            Err(Failure::Incomplete)
        );
    }
}
