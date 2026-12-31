//! Durable locators, never capabilities. Decoding verifies shape only.
//! The owner must resolve a pin against an authorized, current binding.
use crate::{Error, Id, Result};
use base64::{Engine, engine::general_purpose::STANDARD};
use serde::{Deserialize, Serialize};
use std::num::NonZeroU64;

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(rename_all = "lowercase")]
pub enum Algorithm {
    Sha1,
    Sha256,
    Blake3,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "RawOid")]
pub struct Oid {
    algorithm: Algorithm,
    hex: String,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct RawOid {
    algorithm: Algorithm,
    hex: String,
}

impl TryFrom<RawOid> for Oid {
    type Error = Error;
    fn try_from(raw: RawOid) -> Result<Self> {
        Self::new(raw.algorithm, raw.hex)
    }
}

impl Oid {
    pub fn new(algorithm: Algorithm, hex: String) -> Result<Self> {
        let length = if algorithm == Algorithm::Sha1 { 40 } else { 64 };
        if hex.len() != length
            || !hex.bytes().all(|b| matches!(b,b'0'..=b'9'|b'a'..=b'f'))
            || hex.bytes().all(|b| b == b'0')
        {
            return Err(Error::InvalidId);
        }
        Ok(Self { algorithm, hex })
    }
    pub fn algorithm(&self) -> Algorithm {
        self.algorithm
    }
    pub fn hex(&self) -> &str {
        &self.hex
    }
}

/// Repository-relative bytes. Never turn the display string into a path.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String", into = "String")]
pub struct RepoPath(Vec<u8>);
impl RepoPath {
    pub fn new(bytes: Vec<u8>) -> Result<Self> {
        if bytes.len() > 4096
            || bytes.contains(&0)
            || bytes
                .split(|&c| c == b'/')
                .any(|c| matches!(c, b"" | b"." | b".."))
        {
            return Err(Error::Range);
        }
        Ok(Self(bytes))
    }
    pub fn bytes(&self) -> &[u8] {
        &self.0
    }
}
impl TryFrom<String> for RepoPath {
    type Error = Error;
    fn try_from(value: String) -> Result<Self> {
        if value.len() > 5464 {
            return Err(Error::Range);
        }
        Self::new(STANDARD.decode(value).map_err(|_| Error::Range)?)
    }
}
impl From<RepoPath> for String {
    fn from(path: RepoPath) -> Self {
        STANDARD.encode(path.0)
    }
}

/// Opaque provider key, distinct from a locator, branch name or user label.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "String")]
pub struct Key(String);
impl TryFrom<String> for Key {
    type Error = Error;
    fn try_from(value: String) -> Result<Self> {
        if value.is_empty()
            || value.len() > 256
            || !value
                .bytes()
                .all(|c| c.is_ascii_alphanumeric() || matches!(c, b'-' | b'_' | b'.' | b':'))
            || value == "."
            || value == ".."
        {
            return Err(Error::InvalidId);
        }
        Ok(Self(value))
    }
}
impl Key {
    pub fn as_str(&self) -> &str {
        &self.0
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Provider {
    Git,
    Libra { repo: Key },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Binding {
    pub id: Id,
    pub generation: NonZeroU64,
    pub provider: Provider,
    pub worktree: Option<Key>,
    pub algorithm: Algorithm,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Fact {
    pub key: Key,
    pub revision: FactVersion,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum FactVersion {
    Native(NativeRevision),
    /// SHA-256 of a versioned, canonical public projection. Not a claim
    /// that the provider retains snapshots or that all fields were read.
    ProjectionV1([u8; 32]),
}

/// Provider-issued immutable revision token. Dynamic aliases cannot be
/// pinned. The adapter must additionally check native revision semantics.
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Key")]
pub struct NativeRevision(Key);
impl TryFrom<Key> for NativeRevision {
    type Error = Error;
    fn try_from(key: Key) -> Result<Self> {
        if ["HEAD", "latest", "current", "WORKTREE", "INDEX"]
            .iter()
            .any(|s| key.as_str().eq_ignore_ascii_case(s))
        {
            return Err(Error::InvalidId);
        }
        Ok(Self(key))
    }
}
impl NativeRevision {
    pub fn as_str(&self) -> &str {
        self.0.as_str()
    }
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Side {
    pub path: RepoPath,
    pub blob: Oid,
    pub lines: Option<(NonZeroU64, NonZeroU64)>,
}
#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Target {
    Commit {
        oid: Oid,
    },
    /// V1 compares exact bytes without text conversion or rename guessing.
    /// Both sides absent denotes a whole-tree diff. Otherwise absence
    /// denotes creation/deletion. The base is explicit even for merges.
    ExactDiffV1 {
        base: Oid,
        tip: Oid,
        before: Option<Side>,
        after: Option<Side>,
    },
    Change {
        change: Key,
        ordinal: NonZeroU64,
        commit: Oid,
    },
    Session(Fact),
    Checkpoint {
        checkpoint: Fact,
        session: Key,
        parent: Option<Oid>,
    },
    Run(Fact),
    Artifact {
        run: Key,
        artifact: Fact,
    },
}

impl Target {
    fn validate(&self, b: &Binding) -> Result<()> {
        let valid = |oid: &Oid| oid.algorithm == b.algorithm;
        let side = |s: &Side| valid(&s.blob) && s.lines.is_none_or(|(a, z)| a <= z);
        let libra = matches!(b.provider, Provider::Libra { .. });
        let ok = match self {
            Self::Commit { oid } => valid(oid),
            Self::ExactDiffV1 {
                base,
                tip,
                before,
                after,
            } => {
                valid(base)
                    && valid(tip)
                    && base != tip
                    && before.as_ref().is_none_or(side)
                    && after.as_ref().is_none_or(side)
            }
            Self::Change { commit, .. } => libra && valid(commit),
            Self::Checkpoint { parent, .. } => libra && parent.as_ref().is_none_or(valid),
            Self::Session(_) | Self::Run(_) | Self::Artifact { .. } => libra,
        };
        ok.then_some(()).ok_or(Error::Structure)
    }
}

#[derive(Clone, Copy, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Anchor {
    pub document: Id,
    pub block: Id,
    pub revision: NonZeroU64,
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub enum Origin {
    /// Label lives in the anchored Note, never in a provider key.
    Manual,
    Temporal {
        binding: Binding,
        fact: Fact,
    },
    Observed {
        binding: Binding,
        target: Box<Target>,
    },
}

#[derive(Clone, Debug, Eq, PartialEq, Serialize)]
pub enum EvidenceRef {
    V1 {
        id: Id,
        anchor: Anchor,
        observed_utc_ms: NonZeroU64,
        origin: Origin,
    },
}

#[derive(Deserialize)]
#[serde(remote = "EvidenceRef", deny_unknown_fields)]
enum WireRef {
    V1 {
        id: Id,
        anchor: Anchor,
        observed_utc_ms: NonZeroU64,
        origin: Origin,
    },
}
impl<'de> Deserialize<'de> for EvidenceRef {
    fn deserialize<D: serde::Deserializer<'de>>(decoder: D) -> std::result::Result<Self, D::Error> {
        let item = WireRef::deserialize(decoder)?;
        item.validate().map_err(serde::de::Error::custom)?;
        Ok(item)
    }
}

impl EvidenceRef {
    pub fn id(&self) -> Id {
        let Self::V1 { id, .. } = self;
        *id
    }
    pub fn anchor(&self) -> Anchor {
        let Self::V1 { anchor, .. } = self;
        *anchor
    }
    pub fn binding(&self) -> Option<&Binding> {
        let Self::V1 { origin, .. } = self;
        match origin {
            Origin::Manual => None,
            Origin::Temporal { binding, .. } | Origin::Observed { binding, .. } => Some(binding),
        }
    }
    /// A match permits re-resolution only. Neither an asserted timestamp
    /// nor a deserialized reference can authenticate an observation.
    pub fn resolve_in(&self, current: &Binding) -> Result<&Target> {
        let Self::V1 {
            origin: Origin::Observed { binding, target },
            ..
        } = self
        else {
            return Err(Error::Missing);
        };
        if current != binding {
            return Err(Error::Stale);
        }
        target.validate(binding)?;
        Ok(target)
    }
    pub fn validate(&self) -> Result<()> {
        let Self::V1 { origin, .. } = self;
        match origin {
            Origin::Manual => Ok(()),
            Origin::Temporal { binding, .. } if binding.provider == Provider::Git => {
                Err(Error::Structure)
            }
            Origin::Temporal { .. } => Ok(()),
            Origin::Observed { binding, target } => target.validate(binding),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    fn oid(algorithm: Algorithm, digit: &str) -> Oid {
        Oid::new(
            algorithm,
            digit.repeat(if algorithm == Algorithm::Sha1 { 40 } else { 64 }),
        )
        .unwrap()
    }
    fn binding() -> Binding {
        Binding {
            id: Id::encode([3; 12]),
            generation: NonZeroU64::MIN,
            provider: Provider::Libra {
                repo: "R".to_string().try_into().unwrap(),
            },
            worktree: None,
            algorithm: Algorithm::Blake3,
        }
    }
    fn pin(origin: Origin) -> EvidenceRef {
        EvidenceRef::V1 {
            id: Id::encode([9; 12]),
            anchor: Anchor {
                document: Id::encode([4; 12]),
                block: Id::encode([5; 12]),
                revision: NonZeroU64::MIN,
            },
            observed_utc_ms: NonZeroU64::MIN,
            origin,
        }
    }
    fn observe(target: Target) -> EvidenceRef {
        pin(Origin::Observed {
            binding: binding(),
            target: Box::new(target),
        })
    }
    #[test]
    fn native_revisions_cannot_be_moving_aliases() {
        let key = Key::try_from("HEAD".to_owned()).unwrap();
        assert!(NativeRevision::try_from(key).is_err());
        assert!(serde_json::from_str::<FactVersion>(r#"{"Native":"HEAD"}"#).is_err());
        let v = FactVersion::Native(
            NativeRevision::try_from(Key::try_from("revision:3".to_owned()).unwrap()).unwrap(),
        );
        assert_eq!(
            serde_json::from_str::<FactVersion>(&serde_json::to_string(&v).unwrap()).unwrap(),
            v
        );
    }
    #[test]
    fn fixed_diff_roundtrip_keeps_parent_bytes_binding_and_direction() {
        let b = binding();
        let parent = oid(b.algorithm, "a");
        let merge = oid(b.algorithm, "b");
        let side = Side {
            path: RepoPath::new(vec![b'a', b'/', 255]).unwrap(),
            blob: oid(b.algorithm, "c"),
            lines: None,
        };
        let target = Target::ExactDiffV1 {
            base: parent.clone(),
            tip: merge.clone(),
            before: None,
            after: Some(side.clone()),
        };
        let e = observe(target.clone());
        let bytes = serde_json::to_string(&e).unwrap();
        assert!(bytes.contains("YS//"));
        let decoded: EvidenceRef = serde_json::from_str(&bytes).unwrap();
        assert_eq!(decoded.resolve_in(&b), Ok(&target));
        assert_ne!(
            decoded,
            observe(Target::ExactDiffV1 {
                base: merge,
                tip: parent,
                before: Some(side),
                after: None
            })
        );
        let mut other = b.clone();
        other.id = Id::encode([11; 12]);
        assert_eq!(decoded.resolve_in(&other), Err(Error::Stale));
        other = b.clone();
        other.generation = NonZeroU64::new(2).unwrap();
        assert_eq!(decoded.resolve_in(&other), Err(Error::Stale));
        for bad in [
            bytes.replace("V1", "V2"),
            bytes.replace("YS//", "Li4="),
            bytes.replace("YS//", "abc!"),
        ] {
            assert!(serde_json::from_str::<EvidenceRef>(&bad).is_err());
        }
    }

    #[test]
    fn full_object_id_is_algorithm_specific() {
        for a in [Algorithm::Sha1, Algorithm::Sha256, Algorithm::Blake3] {
            let id = oid(a, "a");
            assert_eq!(
                serde_json::from_str::<Oid>(&serde_json::to_string(&id).unwrap()).unwrap(),
                id
            );
            for bad in [
                "HEAD".into(),
                "a".repeat(7),
                "a".repeat(41),
                id.hex().to_uppercase(),
                "0".repeat(id.hex().len()),
            ] {
                assert!(Oid::new(a, bad).is_err())
            }
        }
        assert!(
            observe(Target::Commit {
                oid: oid(Algorithm::Sha256, "a")
            })
            .validate()
            .is_err()
        );
        for bad in ["", "/abs", "a/../b", "a//b", "x/", "a/./b", "a\0b"] {
            assert!(RepoPath::new(bad.as_bytes().to_vec()).is_err())
        }
    }

    #[test]
    fn manual_and_temporal_are_never_resolved() {
        let fact = Fact {
            key: "session".to_owned().try_into().unwrap(),
            revision: FactVersion::ProjectionV1([1; 32]),
        };
        let b = binding();
        for e in [
            pin(Origin::Manual),
            pin(Origin::Temporal {
                binding: b.clone(),
                fact: fact.clone(),
            }),
        ] {
            assert!(e.validate().is_ok());
            assert_eq!(e.resolve_in(&b), Err(Error::Missing));
        }
        let e = observe(Target::Session(fact));
        let mut git = b;
        git.provider = Provider::Git;
        assert_eq!(e.resolve_in(&git), Err(Error::Stale));
    }
}
