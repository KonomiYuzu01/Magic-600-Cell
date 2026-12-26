//! The rows that fill Prepare and Cleanup around the solver's Core (ADR-D01.68; K2; draft): `setup.row.use` with the
//! setup row that the solver picked, and `operation.cleanup.from_prepare` with the inverse of Prepare. **Not built
//! yet**: both answer [`code::ROW_NOT_BUILT`]. They write the draft's own records ([`solving`]), as one change that one
//! undo takes back, and they never fill Core.

use super::*;

const ROWS: [&str; 2] = ["setup.row.use", "operation.cleanup.from_prepare"];

pub(super) fn row(id: &str) -> bool {
    ROWS.contains(&id)
}

impl<S: Store> CommandLayer<S> {
    pub(super) fn setups_gate(&self, id: &str) -> Result<(), Error> {
        Err(not_built(id))
    }

    /// The check of a setup row's arguments, for its availability and before its write.
    pub(super) fn check_setup(&self, _id: &str, _args: &Value) -> Result<(), Error> {
        Ok(())
    }

    pub(super) fn write_setup(
        &mut self,
        _caller: &Caller,
        invocation: &Invocation,
        _request: &str,
    ) -> Result<(Option<u64>, Status), Error> {
        Err(not_built(&invocation.row))
    }
}
