//! The customisations of a practice copy (wiring round 2, W4): the solver's keys, layouts, appearance and own modules as they
//! were in force at the request, in the folder [`COPY`] of the copy.
//!
//! - **The copy has its own** ([`Carried`]). The worker that makes it writes them as its first version: there is no earlier one
//!   that an undo in the copy could go back to. They are in force while the copy is open ([`Theirs`], [`enter`]), and so is
//!   every change that is made there. The solver's own come back with the next solve.
//! - **The library and the consents** for the texts of other authors come as the modules do. What is saved, removed, agreed to or
//!   taken back in the copy is in force there alone ([`super::copies::Memory`]). What ended in the solve and is not on the disk
//!   yet has ended in the copy.
//! - **Nothing of it gets into the solve.** While a copy is open, no call writes the file of the account or its modules, but for
//!   the name of an archive that has none yet ([`Store::of_copy`]).
//! - **The frame reads nothing of it at the change.** The worker that replays the solve reads and lays them, and the window's
//!   thread takes them over as they are.
//!
//! A copy without the folder, which an earlier version of the program made, or which practises a fixture, has the account's
//! customisations as before.

use std::collections::{BTreeMap, BTreeSet};
use std::io::ErrorKind;
use std::path::{Path, PathBuf};
use std::sync::Arc;

use c600_input::BindingSpec;
use c600_module::fork::Stands;
use c600_overlay::{account_name, lay, Archive, Copied, Found, Laid, Product, Record, Store, FILE};
use c600_session::fresh::Fresh;

use super::copies::{write_ends, Judged, Memory};
use super::{built_in, gate, tools_of, File, Overlay};
use crate::results::Refusal;
use crate::turns::{Puzzle, Turns};
use crate::ShellHost;

/// The folder in a practice copy with its customisations.
const COPY: &str = "overlay";

/// The customisations in force at the request of a practice copy.
pub(crate) struct Carried {
    file: File,
    archive: Option<Archive>,
    /// The texts whose consent ended, as [`Archive::copied`] takes them.
    ended: BTreeMap<String, bool>,
    /// Safe mode reads none, so the copy begins with the built-in ones.
    pub(crate) safe_mode: bool,
}

/// How many customisations of one kind there are, by the kind's name in the answer.
pub(crate) type Count = (&'static str, usize);

impl Carried {
    /// What is in force now, without a look at any file; `None` before the window has opened the customisations.
    pub(crate) fn of(overlay: Option<&Overlay>) -> Option<Carried> {
        let overlay = overlay?;
        let store = overlay.store.as_ref()?;
        Some(Carried {
            file: store.overlay().clone(),
            archive: store.archive().ok(),
            ended: overlay.jobs.memory.ended(),
            safe_mode: *store.found() == Found::SafeMode,
        })
    }

    /// The customisations of the copy: all, or without the `keys`, the `layouts` or the modules (`tools`) of the solver.
    pub(crate) fn file(&self, keys: bool, layouts: bool, tools: bool) -> File {
        let mut file = self.file.clone();
        if !keys {
            file.keymap.clear();
        }
        if !layouts {
            file.layouts.clear();
        }
        if !tools {
            file.tools.clear();
        }
        file
    }

    pub(crate) fn keys(&self) -> Count {
        ("key_binding", self.file.keymap.len())
    }

    pub(crate) fn layouts(&self) -> Count {
        ("named_layout", self.file.layouts.len())
    }

    /// The modules of the solver's own in the place of shipped ones.
    pub(crate) fn tools(&self) -> Count {
        ("module_in_use", self.file.tools.len())
    }

    /// The values of the appearance that the solver has set.
    pub(crate) fn theme(&self) -> Count {
        let theme = &self.file.theme;
        let words = [&theme.family, &theme.density, &theme.scene, &theme.character];
        let one = words.into_iter().flatten().count() + usize::from(theme.scale.is_some());
        let knobs: usize = theme.knobs.values().map(|knobs| knobs.len()).sum();
        ("theme", one + knobs + theme.colours.values().map(|roles| roles.len()).sum::<usize>())
    }

    /// Writes `file` into the new copy, and the solver's own modules with the library and the consents, whole and byte for byte,
    /// when they `come`. Tells how many those are, also when they stay, and what does not read.
    pub(crate) fn write(&self, fresh: &Fresh, file: &File, come: bool) -> std::io::Result<Copied> {
        fresh.folder(COPY)?;
        fresh.file(&format!("{COPY}/{FILE}"), file.text_with_previous(None).as_bytes())?;
        let mut folders = BTreeSet::new();
        let put = &mut |name: &str, bytes: &[u8]| {
            if !come {
                return Ok(());
            }
            for (at, _) in name.match_indices('/') {
                if folders.insert(name[..at].to_owned()) {
                    fresh.folder(&format!("{COPY}/{}", &name[..at]))?;
                }
            }
            fresh.file(&format!("{COPY}/{name}"), bytes)
        };
        self.archive.as_ref().map_or(Ok(Copied::default()), |archive| archive.copied(&self.ended, put))
    }
}

/// The customisations of the account, also while those of a practice copy are in force.
fn account(overlay: Option<&Overlay>) -> Option<&Store> {
    let overlay = overlay?;
    overlay.account.as_ref().map(|account| &account.store).or(overlay.store.as_ref())
}

/// The folder of [`account`].
pub(crate) fn account_folder(overlay: Option<&Overlay>) -> Option<PathBuf> {
    account(overlay).map(|store| store.folder().to_owned())
}

/// What a worker needs to read the customisations of a practice copy as this program lays them.
pub(crate) struct Reader {
    /// The folder of the account's.
    account: PathBuf,
    safe_mode: bool,
    product: Option<Product>,
    judged: Judged,
}

/// Customisations that are not in force now, with what they lay.
pub(crate) struct Theirs {
    store: Store,
    laid: Option<Laid>,
    /// The copies of shipped modules in use.
    stands: Arc<Stands>,
    /// The library and the consents of their archive, as they were read last.
    pub(super) memory: Memory,
}

impl Theirs {
    /// Whether these are `file`, unchanged since it was written.
    pub(crate) fn are(&self, file: &File) -> bool {
        *self.store.found() == Found::SafeMode || self.store.overlay() == file
    }

    /// Goes on in `solve`, the place that the copy has got.
    pub(crate) fn goes_on_in(&mut self, solve: &Path) {
        self.store.goes_on_in(&solve.join(COPY));
        self.memory.goes_on_in(self.store.archive().ok());
    }
}

impl Reader {
    pub(crate) fn of(overlay: Option<&Overlay>) -> Option<Reader> {
        let account = account(overlay)?;
        let overlay = overlay?;
        Some(Reader {
            account: account.folder().to_owned(),
            safe_mode: *account.found() == Found::SafeMode,
            product: overlay.product.clone(),
            judged: overlay.judged.clone(),
        })
    }

    /// The record of the texts in the practice copy in `solve`, read. The account gets its name for it, also in safe mode,
    /// where that changes nothing of the program. Without one there is no record, since nothing tells whether it is the solver's.
    pub(crate) fn texts(&self, solve: &Path) -> Option<Record> {
        let record = Record::of_copy(solve, &account_name(&self.account).ok()?);
        record.read();
        Some(record)
    }

    /// The customisations that the practice copy in `solve`, replayed in `turns`, has of its own, if any.
    pub(crate) fn read(&self, solve: &Path, turns: &mut Turns) -> Result<Option<Theirs>, String> {
        let folder = solve.join(COPY);
        // A link would lead a change somewhere else.
        match std::fs::symlink_metadata(&folder) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            Err(error) => return Err(format!("the customisations of this copy cannot be read ({})", error.kind())),
            Ok(there) if !there.is_dir() => return Err(format!("`{COPY}` in this copy is no folder")),
            Ok(_) => {}
        }
        let store = Store::of_copy(&folder, &self.account, self.safe_mode);
        let mut one = Overlay { store: Some(store), judged: self.judged.clone(), ..Overlay::default() };
        if let Some(product) = &self.product {
            let tools = tools_of(turns, Vec::new(), Default::default());
            let file = one.store.as_ref().map(Store::overlay).cloned().unwrap_or_default();
            one.laid = Some(lay(&one.with(product, &tools, &file), &file));
        }
        // This reads the library and the consents as well.
        let stands = Arc::new(one.stands().0);
        let (store, laid, memory) = (one.store.take(), one.laid.take(), std::mem::take(&mut one.jobs.memory));
        Ok(store.map(|store| Theirs { store, laid, stands, memory }))
    }
}

/// The built-in `specs` of `puzzle` as the next session has them: with `theirs`, or with the solver's own.
pub(crate) fn specs_for(
    overlay: &Overlay,
    theirs: Option<&Theirs>,
    puzzle: Puzzle,
    specs: &[BindingSpec],
) -> Result<Vec<BindingSpec>, Refusal> {
    let _gate = gate(overlay)?;
    let laid = match (theirs, &overlay.account) {
        (Some(theirs), _) => theirs.laid.as_ref(),
        (None, Some(account)) => account.laid.as_ref(),
        (None, None) => overlay.laid.as_ref(),
    };
    Ok(laid.map_or_else(|| specs.to_vec(), |laid| built_in(laid, puzzle)))
}

/// Puts the customisations of the next session in force: `theirs`, which a practice copy has of its own, or the solver's.
/// It looks at no file: the next read of the state does ([`super::m6h_overlay_state`]), and hands them to the window.
pub(crate) fn enter(shell: &mut ShellHost, theirs: Option<Theirs>) {
    // What ended in the scripts until now is for the archive that was in force.
    write_ends(shell);
    let Some(overlay) = shell.overlay.as_mut() else { return };
    let next = match (theirs, overlay.account.take()) {
        (None, None) => return,
        (None, Some(account)) => *account,
        (Some(theirs), account) => {
            // Without an open file of the account nothing is in force that could come back.
            let Some(store) = overlay.store.take() else { return };
            let memory = std::mem::take(&mut overlay.jobs.memory);
            let now = Theirs { store, laid: overlay.laid.take(), stands: shell.bench.stands(), memory };
            overlay.account = Some(account.unwrap_or_else(|| Box::new(now)));
            theirs
        }
    };
    let Theirs { store, laid, stands, memory } = next;
    let (stands, permits) = memory.over(&stands);
    (overlay.store, overlay.jobs.memory) = (Some(store), memory);
    // A preview of another session is refused by its place.
    overlay.delivery = None;
    let stood = overlay.laid.take();
    if let Some(laid) = laid {
        overlay.enforce(laid, true);
    }
    if overlay.laid.is_some() || stood.is_some() {
        overlay.unseen = Some(None);
    }
    shell.bench.stand(stands, permits);
}
