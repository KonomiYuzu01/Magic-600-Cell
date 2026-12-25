//! Admission pins immutable buffers and a settled history basis. External writers
//! own a single public reservation. Private checkpoints have no destination input.
use super::*;
use crate::command_store::{io as storage, Basis};
use crate::persist::{
    backup::{Backup, BackupDisk, Folder, Fs, Progress, Publication, Snapshot, Tab, DOCUMENT_FILE},
    codes::{DIGEST, FORMAT},
    inventory,
};
use c600_kernel::IdentityBlock;
use std::collections::{hash_map::RandomState, BTreeSet};
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicBool, Ordering};

const SELECTED: &str = "recovery.json";
fn stale() -> Error {
    busy("the document or session generation changed")
}
fn check_stop(stop: &AtomicBool) -> Result<(), Error> {
    if stop.load(Ordering::Acquire) {
        Err(cancelled())
    } else {
        Ok(())
    }
}

/// The generation is local to this opening. Buffers survive later edits by
/// sharing immutable bytes. No I/O takes place during capture.
#[derive(Clone)]
pub struct Capture {
    history: Arc<HistoryReader>,
    opening: Weak<Mutex<DocumentStore>>,
    places: Places,
    kernel: Arc<Kernel>,
    generation: u64,
    basis: Basis,
    snapshot: Snapshot,
    workspace: Option<Arc<Vec<u8>>>,
}

impl SharedDocuments {
    /// The host returns the workspace envelope of the same turn, without
    /// opening a file. Never call host code with either store mutex held.
    pub fn capture(&self, workspace: impl FnOnce() -> Option<Arc<Vec<u8>>>) -> Result<Capture, Error> {
        let mut capture = self.with(|s| {
            if let Some(error) = &s.drafts.unread {
                return Err(error.clone());
            }
            let basis = s.history.basis()?;
            let mut ids = BTreeSet::new();
            let mut active = s.active.clone();
            let mut ordered: Vec<_> = s.documents.iter().collect();
            ordered.sort_by_key(|(_, doc)| doc.number);
            let mut tabs = Vec::new();
            for (key, doc) in ordered {
                let id = inventory::key(key, &mut ids);
                if s.active.as_ref() == Some(key) {
                    active = Some(id.clone());
                }
                let name = match &doc.file {
                    Some(file) => Some(
                        inventory::leaf(&file.name)
                            .ok_or_else(|| Error::new(FORMAT, format!("invalid name of document {id}")))?
                            .to_owned(),
                    ),
                    None => doc.detached.clone(),
                };
                tabs.push(Tab {
                    id,
                    name,
                    kind: doc.kind,
                    saved: doc.saved.clone(),
                    dirty: doc.dirty(),
                    contents: doc.contents.clone(),
                });
            }
            Ok(Capture {
                history: s.history.clone(),
                opening: Arc::downgrade(&self.0),
                places: s.places.clone(),
                kernel: s.model.kernel.clone(),
                generation: s.inventory,
                basis,
                snapshot: Snapshot { active, preferences: s.preferences.clone(), tabs },
                workspace: None,
            })
        })?;
        capture.workspace = workspace();
        if !capture.is_current() {
            return Err(stale());
        }
        Ok(capture)
    }

    /// Called on the new, locked opening. A selected generation takes
    /// precedence over staged tabs and any private native log.
    pub fn restore_with_menu(&self, menu: Option<&IdentityBlock>) -> Result<(), Error> {
        self.restore_stoppable(menu, &AtomicBool::new(false))
    }
    pub fn restore_stoppable(&self, menu: Option<&IdentityBlock>, stop: &AtomicBool) -> Result<(), Error> {
        check_stop(stop)?;
        in_turn(&mut self.clone(), 0, |held| {
            let (read, generation, history, kernel, places) = held.with(|s| {
                Ok((s.drafts.read, s.inventory, s.history.clone(), s.model.kernel.clone(), s.places.clone()))
            })?;
            if read {
                return Ok(());
            }
            let disk = Fs::new(places, crate::fresh::one_name);
            let loaded = load(&history, &Backup::new(&kernel, menu, &disk), stop);
            check_stop(stop)?;
            match loaded {
                Ok(None) => restore(held, false),
                Err(error) => held.with(|s| {
                    s.drafts.unread = Some(error.clone());
                    Err(error)
                }),
                Ok(Some(snapshot)) => {
                    claim(held, false)?;
                    let mut prepared = Vec::new();
                    for tab in snapshot.tabs {
                        let mut hash = c600_digest::Sha256::new();
                        for piece in tab.contents.chunks(4 << 20) {
                            check_stop(stop)?;
                            hash.update(piece);
                        }
                        let digest = c600_digest::hex(&hash.finish());
                        prepared.push((tab, digest));
                    }
                    held.with(|s| {
                        check_stop(stop)?;
                        if s.inventory != generation || !s.documents.is_empty() {
                            return Err(stale());
                        }
                        for (tab, digest) in prepared {
                            let number = s.number();
                            let sure = !tab.dirty || tab.saved.as_ref() != Some(&digest);
                            s.drafts.back.push(tab.id.clone());
                            s.documents.insert(
                                tab.id,
                                Doc {
                                    number,
                                    edit: number,
                                    kind: tab.kind,
                                    file: None,
                                    detached: tab.name,
                                    contents: tab.contents,
                                    saved: tab.saved,
                                    digest,
                                    sure,
                                },
                            );
                        }
                        s.active = snapshot.active;
                        s.drafts.read = true;
                        s.drafts.unread = None;
                        s.inventory += 1;
                        Ok(())
                    })
                }
            }
        })
    }
}

impl Capture {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
    pub fn is_current(&self) -> bool {
        self.opening.upgrade().is_some_and(|store| {
            let s = store.lock().unwrap_or_else(PoisonError::into_inner);
            self.generation == s.inventory && self.history.prefix().is_ok_and(|p| self.basis.matches(&self.history, &p))
        })
    }
    /// Pass this same snapshot to Meter::refresh.
    pub fn backup<'a>(&'a self, menu: Option<&'a IdentityBlock>, disk: &'a dyn BackupDisk) -> Backup<'a> {
        let b = Backup::new(&self.kernel, menu, disk).documents(&self.snapshot, &self.basis);
        match &self.workspace {
            Some(data) => b.workspace(data),
            None => b,
        }
    }
    pub fn reserve(&self, path: &Path, single: fn(&std::fs::File) -> io::Result<()>) -> Result<Writer, Error> {
        let disk = Fs::new(self.places.clone(), single);
        let held = disk.reserve(path)?;
        Ok(Writer { capture: self.clone(), disk, held, path: path.to_owned() })
    }

    /// Make and verify a unique, unselected archive. Import may retain it
    /// without changing restart selection. Exit explicitly calls select.
    pub fn checkpoint(
        &self,
        menu: Option<&IdentityBlock>,
        progress: &mut dyn FnMut(Progress),
        stop: &AtomicBool,
    ) -> Result<Checkpoint, Error> {
        check_stop(stop)?;
        if !self.is_current() {
            return Err(stale());
        }
        let folder = self.history.recovery_folder()?;
        let files = FsFiles::inside(&folder, "saves").map_err(storage)?;
        let root = files.root(true).map_err(storage)?.unwrap();
        crate::sync_directory(root.path.parent().unwrap()).map_err(storage)?;
        let disk = private_disk();
        let (name, mut out) = loop {
            check_stop(stop)?;
            let name = format!("recovery-{:016x}.zip", RandomState::new().hash_one(()));
            let path = root.file(&name).map_err(storage)?;
            match disk.create(&path) {
                Ok(out) => break (name, out),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(e) => return Err(storage(e)),
            }
        };
        let commitment = self.backup(menu, &disk).checkpoint(&self.history, &folder, out.as_mut(), progress, stop)?;
        drop(out);
        root.sync().and_then(|_| root.check()).map_err(storage)?;
        let checkpoint = Checkpoint { capture: self.clone(), menu: menu.cloned(), root, name, commitment };
        checkpoint.verify(stop)?;
        Ok(checkpoint)
    }
}

/// Ownership moves to the worker. A stop or drop releases the reservation.
pub struct Writer {
    capture: Capture,
    disk: Fs,
    path: PathBuf,
    held: Box<dyn Folder>,
}
impl Writer {
    pub fn write(
        self,
        menu: Option<&IdentityBlock>,
        progress: &mut dyn FnMut(Progress),
        stop: &AtomicBool,
        decide: impl FnOnce() -> bool,
    ) -> Publication {
        let c = &self.capture;
        let source = match c.history.source() {
            Ok(source) => source,
            Err(e) => return Publication::NotPublished(e),
        };
        c.backup(menu, &self.disk).write_reserved(
            &c.history,
            source.root().unwrap_or(Path::new("")),
            (self.path, self.held),
            progress,
            stop,
            decide,
        )
    }
}

fn private_disk() -> Fs {
    Fs::new(Places::default(), crate::fresh::one_name)
}

pub struct Checkpoint {
    capture: Capture,
    menu: Option<IdentityBlock>,
    root: Root,
    name: String,
    commitment: String,
}
impl Checkpoint {
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Reopen the named file. The canonical manifest commits to the exact
    /// stored and decoded digest of every member, including the journal.
    pub fn verify(&self, stop: &AtomicBool) -> Result<(), Error> {
        check_stop(stop)?;
        let disk = private_disk();
        let path = self.root.file(&self.name).map_err(storage)?;
        let m = self.capture.backup(self.menu.as_ref(), &disk).verify(&path, &mut |_| {}, stop)?;
        if sha256_hex(&crate::persist::codec::canonical(&m)) != self.commitment {
            return Err(Error::new(DIGEST, "checkpoint changed"));
        }
        self.root.check().map_err(storage)?;
        if !self.capture.is_current() {
            return Err(stale());
        }
        Ok(())
    }

    /// An empty catalogue is an explicit selection too. No earlier generation
    /// is removed, even on a lost rename acknowledgement or a failed barrier.
    pub fn select(self, stop: &AtomicBool) -> Result<(), Error> {
        let owner = self.capture.opening.upgrade().ok_or_else(stale)?;
        in_turn(&mut SharedDocuments(owner), 0, |_| {
            let files = FsFiles::of(self.root.clone());
            let place = self.capture.places.acquire(&files, SELECTED)?.ok_or_else(stale)?;
            let stamp = || c600_platform::legacy::entry_metadata(&self.root.file(&self.name)?);
            let before = stamp().map_err(storage)?;
            self.verify(stop)?;
            let selection = json::object([
                ("version", Value::Int(1)),
                ("file", text(&self.name)),
                ("manifest", text(&self.commitment)),
            ])
            .canonical();
            let mut rejected = None;
            let mut renamed = false;
            let done = self.root.whole(&place, selection.as_bytes(), |temp, path| {
                if stamp()? != before || !self.capture.is_current() {
                    rejected = Some(stale());
                }
                if let Err(e) = check_stop(stop) {
                    rejected = Some(e);
                }
                if rejected.is_some() {
                    return Err(io::ErrorKind::Interrupted.into());
                }
                std::fs::rename(temp, path)?;
                renamed = true;
                self.root.sync()?;
                self.root.check()
            });
            if let Some(e) = rejected {
                return Err(e);
            }
            done.map_err(|e| {
                if renamed {
                    Error::new(layer_code::COMMIT_FATE, "recovery selection durability is uncertain")
                } else {
                    storage(e)
                }
            })
        })
    }
}

fn load(reader: &HistoryReader, b: &Backup<'_>, stop: &AtomicBool) -> Result<Option<Snapshot>, Error> {
    let Ok(files) = reader.source() else { return Ok(None) };
    let Some(folder) = files.root() else { return Ok(None) };
    let saves = FsFiles::inside(folder, "saves").map_err(storage)?;
    let Some(root) = saves.root(false).map_err(storage)? else { return Ok(None) };
    let selected = root.file(SELECTED).map_err(storage)?;
    let snapshot = if selected.try_exists().map_err(storage)? {
        let bad = || Error::new(FORMAT, "unreadable recovery selection");
        let mut data = Vec::new();
        place::open(&selected, crate::fresh::one_name)
            .map_err(storage)?
            .take(1025)
            .read_to_end(&mut data)
            .map_err(storage)?;
        let v = json::parse(&data).map_err(|_| bad())?;
        let field = |key| v.get(key).and_then(Value::as_str).ok_or_else(bad);
        let name = field("file")?;
        let id = name.strip_prefix("recovery-").and_then(|s| s.strip_suffix(".zip")).ok_or_else(bad)?;
        if v.get("version") != Some(&Value::Int(1))
            || v.as_object().is_none_or(|o| o.len() != 3)
            || v.canonical().as_bytes() != data
            || id.len() != 16
            || !id.bytes().all(|b| b.is_ascii_hexdigit())
        {
            return Err(bad());
        }
        b.recover(reader, &root.file(name).map_err(storage)?, field("manifest")?, stop)?
    } else {
        let path = root.file(DOCUMENT_FILE.strip_prefix("saves/").unwrap()).map_err(storage)?;
        if !path.try_exists().map_err(storage)? {
            return Ok(None);
        }
        Snapshot::read_stoppable(&mut place::open(&path, crate::fresh::one_name).map_err(storage)?, stop)?
    };
    root.check().map_err(storage)?;
    Ok(Some(snapshot))
}
