//! FP.23 framing shared with the session backup. FP.24 keeps its own member contract.
pub use c600_session::persist::zip::{read, write, Member};

pub(crate) fn require(condition: bool, code: &'static str) -> Result<(), c600_session::persist::Refusal> {
    if condition {
        Ok(())
    } else {
        Err(c600_session::persist::Refusal::new(code))
    }
}
