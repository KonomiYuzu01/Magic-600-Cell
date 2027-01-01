# The seams of the ADR round: what the tests between the packages found

The tests are `renderer/bridge/host/tests/seams.rs` (branch `claude/k2-adr-seam-tests`). One solve holds everything that the
round adds and goes through each way out of a solve and back into one; afterwards every record and every reading of the
window is compared with what stood before. All of it is headless: no window, no Windows, no frame rate.

## Faults

None so far.

## Ways

| Way | Test | State |
| --- | --- | --- |
| The solve holds every kind of record | `the_solve_holds_everything` | green |
| Closed and opened again | `closed_and_opened_again` | green |
| A backup, and bringing it back | `a_backup_brought_back` | green |
