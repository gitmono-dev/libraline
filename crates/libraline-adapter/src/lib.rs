//! Local, owner-initiated repository reads. No path or command comes from MCP.
#![forbid(unsafe_code)]
pub mod binding;
pub mod change;
pub mod git;
pub mod libra;
pub mod reader;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Failure {
    Unavailable,
    Unsupported,
    Unverified,
    Changed,
    Denied,
    Expired,
    Incomplete,
    Invalid,
}
impl std::fmt::Display for Failure {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{self:?}")
    }
}
impl std::error::Error for Failure {}
pub type Result<T> = std::result::Result<T, Failure>;
