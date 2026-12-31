//! No trustworthy native Change or Operation revision contract in v1.
//! A commit is never evidence of an ordinal or an operation edge.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum Availability {
    FixedObject,
    BestEffort,
    Unsupported,
}
pub struct Capabilities {
    pub status: Availability,
    pub history: Availability,
    pub commit: Availability,
    pub diff: Availability,
    pub change: Availability,
    pub operation: Availability,
}
pub const V1: Capabilities = Capabilities {
    status: Availability::Unsupported,
    history: Availability::Unsupported,
    commit: Availability::FixedObject,
    diff: Availability::FixedObject,
    change: Availability::Unsupported,
    operation: Availability::Unsupported,
};

#[cfg(test)]
mod tests {
    use super::*;
    use crate::libra::fixed;
    use libraline_core::evidence::{Algorithm, Oid, Target};

    #[test]
    fn unsupported_revisions_never_guess_from_history() {
        let oid = |n: usize| Oid::new(Algorithm::Blake3, format!("{n:064x}")).unwrap();
        let pin = Target::Change {
            change: "change".to_owned().try_into().unwrap(),
            ordinal: 2.try_into().unwrap(),
            commit: oid(2),
        };
        assert_eq!(fixed(&pin), Err(crate::Failure::Unsupported));
        assert_eq!(V1.operation, Availability::Unsupported);
        assert_eq!(V1.change, Availability::Unsupported);
    }
}
