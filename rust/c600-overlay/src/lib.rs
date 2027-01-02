//! The solver's customisation overlay (owner decision of 11 December 2026; K2, package C1). The product zone's shipped
//! files are never edited: the solver's layouts, keys, theme values and tool replacements live in one versioned file of
//! the user zone, which the program lays over the product when it starts.
//!
//! - [`read`]: strict JSON that knows the place of every value, so that a refusal says where it is.
//! - [`form`]: the file's one format ([`Overlay`], [`FORMAT`], [`VERSION`]) and what the program tells of the product
//!   ([`Product`]). The JSON schema of the file is `schemas/customisation-overlay.schema.json`.
//! - [`lay`](mod@lay): the pure function of product and overlay, with its digest ([`lay()`]), and what differs between
//!   two of its results ([`changes`]).
//! - [`plan`](mod@plan): what a script's list of changes makes of the overlay, and what a step of the journal does,
//!   checked as a whole ([`plan()`], [`step()`]; K2's package C2).
//! - [`entry`](mod@entry): the file's entries by field and value, and what a write changes in them, in force or not
//!   ([`stored_changes()`]).
//! - [`file`](mod@file): the file on the disk ([`Store`]): a damaged one is set aside and never stops the start, safe
//!   mode reads and writes nothing, and a write is a preview first, atomic, with earlier versions kept.
//! - [`own`](mod@own): the solver's own modules in the same folder ([`Archive`]), and the entry that puts one in the
//!   place of a shipped module ([`replace()`], [`take_back()`]; K2's package C3b).
//! - [`record`](mod@record): the workspace record beside it, which knows how the text of each script came (BND.18), with
//!   the same safe write. Safe mode does not reach it: it changes nothing of the program ([`Record`]; K2's package P6).
//! - [`marks`](mod@marks): the levels of the lessons that the solver passed, in the same folder and by the same safe write
//!   ([`Marks`]; K2's wiring round 2, W9), and what they used and made of them is that of [`uses`](mod@uses) ([`Uses`]).
//!   Safe mode does not reach them either.
//! - [`kernel`]: the check of the kernel zone's files against the list that the build wrote.
//!
//! Two kinds of fault are kept apart. A file that breaks the format is set aside whole. An entry that is well formed
//! but does not fit the product (an unknown row, a key that commits, a value outside its range) is left out alone, with
//! its reason ([`Dropped`]), and the rest of the overlay holds.
//!
//! What no overlay changes, by ADR-D01.4: the format has no field for a commit, a preview's checks, a view's content,
//! the script frame, high contrast, or a role's shape, label or position; [`lay()`] refuses the keys of the rows that
//! commit, of undo and redo, of the held-seat twist gestures, and of the way to the settings ([`KEPT_ROWS`]) in every
//! context, and gives no protected row a new key; an arrangement keeps the Global and Local views in sight. Safe mode
//! has no row and no key binding: it is decided before this crate reads anything, so nothing in the file can reach it.

#![forbid(unsafe_code)]

pub mod entry;
pub mod file;
pub mod form;
pub mod kernel;
pub mod keys;
pub mod lay;
mod lasting;
pub mod marks;
pub mod own;
pub mod plan;
pub mod read;
pub mod record;
pub mod uses;

pub use entry::{one_each, stored_changes, StoredChange};
pub use file::{CommitError, Found, Prepared, SetAsideStep, Store, WriteStep, FILE, LOCK, VERSIONS};
pub use form::{shipped_seat_keys, Binding, Layout, Overlay, Product, Theme, Tool, FORMAT, VERSION};
pub use keys::{
    check as check_keys, name_of, own_keys, own_set, plan_keys, ways_out, KeyCheck, KeySet, RefusedKey, KEYS_FORMAT,
    KEYS_MAX_BYTES,
};
pub use lay::{changes, lay, Change, Dropped, Laid, KEPT_ROWS, LAYOUT_ORDER_PLACE};
pub use marks::{Marks, MARKS, MARKS_LOCK};
pub use own::{
    account_name, replace, take_back, versioned, Archive, Consent, Consents, Copied, Copies, Held, KeepStep, Library,
    Made, Own, Removed, Saved, Version, CONSENTS, IDENTITY, LIBRARY, MODULES, REMOVED,
};
pub use plan::{content, content_for, plan, sets, settings, step, with_parts, without_effect, Plan, LAYOUT_IN_USE};
pub use read::{Fault, Reason};
pub use record::{Came, Finding, Known, Record, RECORD, RECORD_LOCK};
pub use uses::{Uses, USES, USES_LOCK};
