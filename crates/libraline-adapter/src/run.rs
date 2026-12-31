//! The upstream projection exposes no stable run or artifact contract.
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub enum State {
    Unsupported,
    Missing,
    Available,
}
#[derive(Clone, Copy, Debug, Eq, PartialEq)]
pub struct Run {
    pub review: State,
    pub investigate: State,
    pub manifest: State,
    pub findings: State,
}
pub const RFO_V1: Run = Run {
    review: State::Unsupported,
    investigate: State::Unsupported,
    manifest: State::Unsupported,
    findings: State::Unsupported,
};
