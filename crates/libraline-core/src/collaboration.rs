//! Immutable task children. These are never editable document rows.
use crate::{Id, access::Grant, revision::Versions};
use serde::{Deserialize, Serialize};
pub type Vector = Vec<(Id, u64)>;
#[derive(Clone, Copy, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(rename_all = "snake_case")]
pub enum Report {
    Rationale,
    Progress,
    Question,
    Result,
}

#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Append {
    pub parent_block_id: Id,
    pub expected_rev: u64,
    pub kind: Report,
    pub text: String,
    pub op_id: String,
    pub dependency_vector: Vector,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Propose {
    /// Names only this delegation's entire pinned dependency set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub evidence_handle: Option<Id>,
    pub block_id: Id,
    pub expected_rev: u64,
    pub suggestion: String,
    pub next_step: String,
    pub read_set: Vector,
    pub op_id: String,
    pub dependency_vector: Vector,
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub enum Submission {
    Append(Append),
    Propose(Propose),
}
fn text(s: &str) -> bool {
    !s.trim().is_empty()
        && s.len() <= 8192
        && !s
            .chars()
            .any(|c| c.is_control() && !matches!(c, '\n' | '\t'))
}
impl Submission {
    pub fn op(&self) -> &str {
        match self {
            Self::Append(a) => &a.op_id,
            Self::Propose(p) => &p.op_id,
        }
    }
    pub fn valid_namespace(&self, grant: Id) -> bool {
        self.op().split_once('.').is_some_and(|(prefix, suffix)| {
            prefix == grant.as_str()
                && (1..=64).contains(&suffix.len())
                && suffix
                    .bytes()
                    .all(|b| b.is_ascii_alphanumeric() || matches!(b, b'-' | b'_'))
        })
    }
    pub fn validate(&self, g: &Grant) -> Result<(), &'static str> {
        if !g.write || !self.valid_namespace(g.id) {
            return Err("NOT_FOUND_OR_FORBIDDEN");
        }
        let (task, revision, vector) = match self {
            Self::Append(a) => {
                if a.text.len() > 8192 {
                    return Err("LIMIT_EXCEEDED");
                }
                if !text(&a.text) {
                    return Err("INVALID_INPUT");
                }
                (a.parent_block_id, a.expected_rev, &a.dependency_vector)
            }
            Self::Propose(p) => {
                if p.evidence_handle.is_some_and(|id| id != g.id) {
                    return Err("NOT_FOUND_OR_FORBIDDEN");
                }
                if p.suggestion.len() + p.next_step.len() > 8192 {
                    return Err("LIMIT_EXCEEDED");
                }
                if !text(&p.suggestion) || !text(&p.next_step) {
                    return Err("INVALID_INPUT");
                }
                if p.read_set != p.dependency_vector {
                    return Err("STALE_DEPENDENCY");
                }
                (p.block_id, p.expected_rev, &p.dependency_vector)
            }
        };
        if task != g.task {
            return Err("NOT_FOUND_OR_FORBIDDEN");
        }
        if g.clips[0].revision != revision {
            return Err("REV_CONFLICT");
        }
        if *vector != g.vector() {
            return Err("STALE_DEPENDENCY");
        }
        Ok(())
    }
}
impl Grant {
    pub fn vector(&self) -> Vector {
        self.clips.iter().map(|c| (c.block, c.revision)).collect()
    }
    pub fn stale(&self, v: &Versions) -> bool {
        self.clips.iter().any(|c| {
            v.block(c.block) != Some(c.revision)
                && !self
                    .clips
                    .iter()
                    .any(|o| o.block == c.block && o.revision > c.revision)
        })
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
#[serde(deny_unknown_fields)]
pub struct Child {
    pub id: Id,
    pub revision: u64,
    pub grant: Id,
    pub actor: Id,
    pub task: Id,
    pub at: u64,
    pub submission: Submission,
    pub hash: String,
    pub stale_at_commit: bool,
}
impl Child {
    pub fn stale(&self, g: &Grant, v: &Versions) -> bool {
        self.stale_at_commit || g.stale(v)
    }
}
