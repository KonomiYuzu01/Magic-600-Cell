//! Path B: the 1.0 importer of a 0.4 session (chapter 05, PS3.1 to PS3.9; the format packet's FP.24 to FP.29; LP6).
//!
//! The importer copies `session.sqlite3` and its `-wal` under 0.4's own session lock, through read-only handles under
//! a write guard and a directory watch, and never opens the source as a database, never with `immutable=1`, and never
//! writes the source folder (PS3.1, PS3.2, FP.27). It reads the staged copy into PS3.3's targets, writes the
//! `C600-MIGRATE` package (FP.24), validates and replays it from the package alone with the oracle-matched kernel
//! (PS3.8), and publishes a new generation through the session store's publisher (PS3.9, FP.28). The plan is
//! `docs/progress/1.0/language-lp6-plan.md`.
//!
//! Modules:
//! - [`source`]: the source stage: discovery, the directory watch and snapshots, the write guard, the read-only lock
//!   of `engine.lock`, the locked byte copy and the preservation decision (PS3.1, PS3.2).
//! - [`sqlite`]: a read-only reader of the SQLite 3 file format and its WAL, over the staged copy only.
//! - [`zip`]: the stored ZIP framing of FP.24's package.
//! - [`package`]: FP.24's package writer and its reader from the package bytes alone.
//! - [`convert`]: the conversion of the staged 0.4 database into the package's logical content and its FP.29
//!   migration record (PS3.3 to PS3.7).
//! - [`replay`]: the kernel-backed [`package::Replay`] on the retained Full model (PS3.4, PS3.5, PS3.8).
//! - [`publish`]: FP.28's publication of a validated package through the session store's publisher (PS3.9).
//! - [`import`]: what every import does, for the command-line tool and for the product's host.
//! - [`report`]: the command-line importer's result and per-target outcomes (PS3.3).
//!
//! The crate adds no external crate (RTE.70).

#![forbid(unsafe_code)]

pub mod convert;
pub mod import;
pub mod package;
mod paths;
pub mod publish;
pub mod replay;
pub mod report;
pub mod source;
pub mod sqlite;
pub mod zip;
