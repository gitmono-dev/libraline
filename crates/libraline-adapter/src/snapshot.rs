//! There is no snapshot token. A new read replaces the entire projection.
//! A missing row never proves erase, prune or expiry.
use crate::{Failure, Result, binding::Bound, capture::Observation};
use libraline_core::evidence::{Binding, Key, Target};

pub struct Snapshot {
    pub binding: Binding,
    pub observations: Vec<Observation>,
}
impl Bound {
    pub fn episode(&self, session: Option<&Key>) -> Result<Snapshot> {
        let r = crate::reader::Round::start(self.selection())?;
        let mut observations = self.sessions_in(&r)?;
        if let Some(key) = session {
            let current = observations
                .iter()
                .find(|r| matches!(&r.target,Target::Session(f) if f.key==*key))
                .ok_or(Failure::Unverified)?;
            let children = self.children_in(&r, key)?;
            if !self.sessions_in(&r)?.contains(current) {
                return Err(Failure::Changed);
            }
            observations.extend(children);
        }
        r.check()?;
        Ok(Snapshot {
            binding: self.binding().clone(),
            observations,
        })
    }
}
