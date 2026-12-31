//! Owner-only, ephemeral projection. Revocation is checked at presentation,
//! not just when the rows were initially fetched.
use libraline_adapter::{
    Failure, Result, binding::Bound, capture::Observation, snapshot::Snapshot,
};
use libraline_core::evidence::Key;
use std::time::{Duration, Instant};

#[derive(Default)]
pub struct RepoEpisode {
    current: Option<(Snapshot, Instant)>,
}
impl RepoEpisode {
    pub fn clear(&mut self) {
        self.current = None
    }
    pub fn rebuild(&mut self, source: &Bound, session: Option<&Key>) -> Result<()> {
        self.clear();
        let started = Instant::now();
        let snapshot = source.episode(session)?;
        if started.elapsed() >= Duration::from_secs(15) {
            return Err(Failure::Expired);
        }
        source.check_provider(&snapshot.binding)?;
        self.current = Some((snapshot, started));
        Ok(())
    }
    pub fn rows<'a>(&'a self, source: &Bound) -> Result<&'a [Observation]> {
        let (snapshot, started) = self.current.as_ref().ok_or(Failure::Unavailable)?;
        source.check_provider(&snapshot.binding)?;
        if started.elapsed() >= Duration::from_secs(300) {
            return Err(Failure::Expired);
        }
        Ok(&snapshot.observations)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use libraline_adapter::binding::{Scope, Selection};
    use libraline_core::{Id, evidence::Anchor};
    #[test]
    #[ignore = "approved local redb fixture only"]
    fn real_redb_episode_rebuild() {
        let scope = Scope {
            workspace_generation: Id::encode([1; 12]),
            task: Anchor {
                document: Id::encode([2; 12]),
                block: Id::encode([3; 12]),
                revision: std::num::NonZeroU64::MIN,
            },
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
        let mut e = RepoEpisode::default();
        let id = Key::try_from("session01".to_string()).unwrap();
        e.rebuild(&b, Some(&id)).unwrap();
        let expected = e.rows(&b).unwrap().to_vec();
        assert_eq!(expected.len(), 2);
        e.clear();
        assert!(e.rows(&b).is_err());
        e.rebuild(&b, Some(&id)).unwrap();
        assert_eq!(expected, e.rows(&b).unwrap());
        e.current.as_mut().unwrap().1 -= Duration::from_secs(300);
        assert!(matches!(e.rows(&b), Err(Failure::Expired)));
        let absent = Key::try_from("absent".to_string()).unwrap();
        assert!(e.rebuild(&b, Some(&absent)).is_err());
        assert!(e.rows(&b).is_err());
        e.rebuild(&b, Some(&id)).unwrap();
        c.revoke();
        assert!(e.rows(&b).is_err());
        assert!(e.rebuild(&b, Some(&id)).is_err());
    }
}
