//! The host's provenance reader on `c600-command` (KN5's stage 3): the command layer reads a record's block with it
//! before `workspace.set` writes the record (PS1.16), and admits a draft that names a record, `{"record": name}`, with
//! it before the record's word is previewed (KN5.26, BND.84, BND.85). It lists a block's parts that the host keeps,
//! which the layer keeps with the action that writes the record, and it admits a record's word with the part blocks
//! the session keeps as well as its own (CT-BND-27; LP2 draft).
//!
//! Admission reads policy table version 1 (overlay OV-5; K2 P3), the reading of the owner's boundary of 6 December 2026:
//! the word of the solver's own tool, or of a fork of a built-in tool, is admitted as a preview that names its source; an
//! imported or unknown author's word and research output are refused at any depth of the word's parts; and a picked word
//! takes the class of its list's producer. The output of a tool-authoring run stays refused: such a run is not held to
//! the base tier, and its `propose` is a capture that no engine preview follows (BND.60).

use std::collections::{BTreeMap, BTreeSet};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use c600_command::{CommandLayer, Error, PickOrigin, Provenance, Store, Table};
use c600_module::HostPolicy;
use c600_run::boundary::{self, admit_preview_under, BoundaryPolicy, Pins, Store as RunStore};
use c600_run::provenance::{self, field};

use crate::tool;

/// The provenance reader of a host of these tools. [`Provenance::check`] reads a block with
/// `c600_run::provenance::read`; [`Provenance::admit`] is `c600_run::boundary::admit_preview_under` policy table version
/// 1 over the block and the blocks the host keeps, under the pins the policy in force holds, and
/// [`Provenance::admit_kept`] reads the part blocks the session keeps as well. Clones share the kept blocks, so a host
/// keeps a run's blocks through its clone after the layer took the reader.
#[derive(Clone, Debug)]
pub struct Reader {
    pins: Pins,
    policy: Arc<BoundaryPolicy>,
    /// Only the store's blocks and pick records are read, each by its content digest.
    kept: Arc<Mutex<RunStore>>,
}

impl Reader {
    /// A reader under `pins` and policy table version 1 that keeps no block yet.
    pub fn new(pins: Pins) -> Reader {
        Reader { pins, policy: Arc::new(HostPolicy::v1().boundary()), kept: Arc::default() }
    }

    /// Keeps block bytes, readable or not, under their content digest (PS1.33) and returns the digest, so that a word
    /// whose block lists them as a part finds them at admission (BND.85).
    pub fn keep(&self, block: &[u8]) -> [u8; 32] {
        self.kept().keep(block)
    }

    /// Keeps every block a run's store holds, the blocks of the run's inputs and of what it proposed or stored, and its
    /// pick records. Kept blocks and records are never dropped.
    pub fn keep_run(&self, run: &RunStore) {
        let mut kept = self.kept();
        for (digest, block) in &run.blocks {
            kept.blocks.entry(*digest).or_insert_with(|| block.clone());
        }
        for (digest, record) in &run.picks {
            kept.picks.entry(*digest).or_insert_with(|| record.clone());
        }
    }

    fn kept(&self) -> MutexGuard<'_, RunStore> {
        self.kept.lock().unwrap_or_else(PoisonError::into_inner)
    }

    /// `answer` over what the word of `block` reaches: its parts at any depth, from the blocks that the host keeps and the
    /// part blocks that the session keeps (`kept`, by the SHA-256 hex of their bytes), and the pick records that these and
    /// `block` name. Nothing else is copied. A long solve keeps a block for each word of a program, and a window that asks
    /// for the places of a macro waits for this in its frame. A block that `kept` has under another digest than its own is
    /// not taken, so its word reads unknown.
    fn over<T>(&self, block: &[u8], kept: &BTreeMap<String, String>, answer: impl FnOnce(&RunStore) -> T) -> T {
        let held = self.kept();
        if kept.is_empty() {
            return answer(&held);
        }
        let mut store = RunStore::default();
        let mut pending = Vec::new();
        let take = |block: &[u8], pending: &mut Vec<[u8; 32]>, store: &mut RunStore| {
            let Ok(read) = provenance::read(block) else { return };
            let pick = field::pick_record(&read).and_then(|digest| held.picks.get_key_value(&digest));
            store.picks.extend(pick.map(|(digest, record)| (*digest, record.clone())));
            pending.extend(field::parts(&read));
        };
        take(block, &mut pending, &mut store);
        while let Some(digest) = pending.pop() {
            if store.blocks.contains_key(&digest) {
                continue;
            }
            let session = || kept.get(&provenance::hex(&digest)).map(String::as_bytes);
            let own = |part: &&[u8]| c600_digest::sha256(part) == digest;
            let part = held.blocks.get(&digest).map(Vec::as_slice).or_else(|| session().filter(own));
            let Some(part) = part else { continue };
            take(part, &mut pending, &mut store);
            store.blocks.insert(digest, part.to_vec());
        }
        answer(&store)
    }
}

/// Whether the word of `block`, or one it took in, was picked from a list and `store` has no record of the pick. A
/// reopened session has none: the journal keeps a word's part blocks, and no frozen record kind has room for a
/// `c600-pick` record beside them (K2 P3), so such a word is refused until its tool runs and the solver picks again.
fn pick_lost(block: &[u8], store: &RunStore) -> bool {
    let (mut seen, mut pending) = (BTreeSet::new(), vec![block]);
    while let Some(bytes) = pending.pop() {
        let Ok(read) = provenance::read(bytes) else { continue };
        if field::pick_record(&read).is_some_and(|record| !store.picks.contains_key(&record)) {
            return true;
        }
        let parts = field::parts(&read).into_iter().filter(|part| seen.insert(*part));
        pending.extend(parts.filter_map(|part| store.blocks.get(&part).map(Vec::as_slice)));
    }
    false
}

/// Refuses a word that a tool-authoring run made, or that took one in at any depth, whoever wrote the tool. Policy table
/// version 1 admits the author class, but the boundary's point 1 counts a module as the solver's own tool only when it
/// calls the base tier alone, which a tool-authoring run does not check, and BND.60 gives such a run no preview, a
/// built-in tool's included. `store` holds every part: the version's own admission passed before.
fn no_authoring_run(block: &[u8], store: &RunStore) -> Result<(), Error> {
    let (mut seen, mut pending) = (BTreeSet::new(), vec![("the word's block".to_owned(), block.to_vec())]);
    while let Some((what, bytes)) = pending.pop() {
        let Ok(read) = provenance::read(&bytes) else { continue };
        if field::producer(&read) == "program" && field::profile(&read) == "tool_authoring" {
            let detail = format!("{what} is the output of a tool-authoring run, which prepares no preview (BND.60)");
            return Err(Error::new(c600_command::code::NOT_GRANTED, detail));
        }
        for part in field::parts(&read).into_iter().filter(|part| seen.insert(*part)) {
            let what = format!("part {}", provenance::hex(&part));
            pending.extend(store.blocks.get(&part).map(|bytes| (what, bytes.clone())));
        }
    }
    Ok(())
}

impl Provenance for Reader {
    /// A record's block must read as a canonical FP.17 block (PS1.16); anything else reads `unknown` (BND.21) and is
    /// refused with `PS1:capability.provenance_incompatible`. The pins and the producer are admission's.
    fn check(&self, block: &[u8]) -> Result<(), Error> {
        provenance::read(block).map(|_| ()).map_err(|code| {
            Error::new(code, "the record's provenance does not read as a canonical FP.17 block (PS1.16, BND.21)")
        })
    }

    /// Preview admission of a record's word in a solving session (KN5.26), the only profile of this host: the word's
    /// block and every part, read recursively from the blocks the host keeps, refused with `admit_preview_under`'s code
    /// and detail.
    fn admit(&self, block: &[u8]) -> Result<(), Error> {
        self.admit_kept(block, &BTreeMap::new())
    }

    /// The blocks of `block`'s parts, recursively, among the blocks the host keeps, as text (BND.24, BND.85). The layer
    /// keeps them durably with the action that writes a record with `block`, so a reopened session admits the record's
    /// word without the host keeping the run's blocks again (CT-BND-27; LP2 draft). A part the host does not keep is
    /// not listed, nor is one whose block is not UTF-8 (such a block does not read, so it has no parts); each block is
    /// listed once.
    fn parts(&self, block: &[u8]) -> Vec<String> {
        let kept = self.kept();
        let (mut found, mut seen, mut pending) = (Vec::new(), BTreeSet::new(), parts_of(block));
        while let Some(digest) = pending.pop() {
            let Some(part) = kept.blocks.get(&digest).filter(|_| seen.insert(digest)) else { continue };
            found.extend(String::from_utf8(part.clone()));
            pending.extend(parts_of(part));
        }
        found
    }

    /// [`Provenance::admit`] with the part blocks the session keeps (`kept`) as well as the host's: a part is read
    /// from either, and a part that neither holds reads `unknown` and fails closed (BND.21, BND.85).
    fn admit_kept(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Result<(), Error> {
        self.over(block, kept, |store| {
            admit_preview_under(block, store, &self.pins, &self.policy).map_err(|refusal| {
                let again = if pick_lost(block, store) { "; run its tool and pick again" } else { "" };
                Error::new(refusal.code, format!("{}{again}", refusal.detail))
            })?;
            no_authoring_run(block, store)
        })
    }

    /// The producer of the list a picked word was picked from, as admission resolves it, so that the word's preview
    /// names its source (BND.85; OV-5's decision 9).
    fn pick_origin(&self, block: &[u8], kept: &BTreeMap<String, String>) -> Option<PickOrigin> {
        match self.over(block, kept, |store| boundary::pick_origin(block, store, &self.policy))? {
            boundary::PickOrigin::Producer(bytes) => String::from_utf8(bytes).ok().map(PickOrigin::Producer),
            boundary::PickOrigin::ObjectSet => Some(PickOrigin::ObjectSet),
        }
    }

    /// The block of a recording's conversion (EV4.23, BND.24; LP4-9 draft), under the first contract the pins hold:
    /// target `draft` is the solver's own word, a `manual` block; target `source` is a program's, the generated module
    /// (its source text's SHA-256) with entry `replay`, author `own`, profile `solving` and `read_state: no`. Its record
    /// holds the module's text and no word, so no draft previews it. Both list every contributing word's block in
    /// `parts` by content digest, and the reader keeps those blocks, so admission reads them (BND.85). A target with no
    /// source text, or `draft` with one, is refused with `KN5:input.argument_form`; pins with no contract with
    /// `KN5:input.row_not_built`.
    fn assemble(&self, target: &str, source: Option<&str>, parts: &[String]) -> Result<String, Error> {
        let Some(contract) = self.pins.contracts.first().cloned() else {
            return Err(Error::new(c600_command::code::ROW_NOT_BUILT, "the reader's pins hold no contract"));
        };
        let digests: Vec<[u8; 32]> = parts.iter().map(|part| self.keep(part.as_bytes())).collect();
        let block = match (target, source) {
            ("draft", None) => {
                let mut block = provenance::manual(&contract);
                if let provenance::Json::Object(fields) = &mut block {
                    let refs = digests.iter().map(|digest| provenance::digest_ref("content", digest)).collect();
                    fields.insert("parts".to_owned(), provenance::Json::List(refs));
                }
                block
            }
            ("source", Some(text)) => {
                let producer = provenance::Producer {
                    contract,
                    checker: None,
                    author: provenance::Author::Own,
                    module: c600_digest::sha256(text.as_bytes()),
                    entry: "replay".to_owned(),
                    profile: provenance::Profile::Solving,
                };
                provenance::program(&producer, false, &digests)
            }
            _ => {
                let detail = format!("no block for target `{target}` with that source");
                return Err(Error::new(c600_command::code::ARGUMENT_FORM, detail));
            }
        };
        let bytes = provenance::canonical(&block);
        provenance::read(&bytes).map_err(|code| Error::new(code, "the conversion's block does not read (FP.17)"))?;
        Ok(String::from_utf8(bytes).expect("canonical JSON is UTF-8"))
    }
}

/// The content digests of a block's direct parts; a block that does not read has none.
fn parts_of(block: &[u8]) -> Vec<[u8; 32]> {
    provenance::read(block).map(|read| field::parts(&read)).unwrap_or_default()
}

/// The command table of a host of these tools: H-08 with the command layer's draft rows it does not hold
/// ([`Table::with_drafts`]); H-08 holds `workspace.set` since the command table's freeze (CM.17).
pub fn table() -> Table {
    Table::h08().with_drafts()
}

/// Installs a reader under the pins of these tools' runs ([`tool::pins`]) on `layer` and returns a clone of it, through
/// which the host keeps the blocks its runs leave.
pub fn install<S: Store>(layer: &mut CommandLayer<S>) -> Reader {
    let reader = Reader::new(tool::pins());
    layer.set_provenance(Box::new(reader.clone()));
    reader
}
