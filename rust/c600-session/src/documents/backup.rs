//! Admission pins immutable buffers and a settled history basis. External writers
//! own a single public reservation. Private checkpoints have no destination input.
use super::*;
use crate::command_store::{io as storage, Basis};
use crate::persist::{
    backup::{pictures_in, Backup, BackupDisk, Folder, Fs, Progress, Publication, Snapshot, Tab},
    codec::Json,
    codes::{DIGEST, FORMAT},
    inventory,
};
use c600_kernel::IdentityBlock;
use std::collections::{hash_map::RandomState, BTreeSet};
use std::hash::BuildHasher;
use std::sync::atomic::{AtomicBool, Ordering};

/// "a, b and c", and of more than four the first three and how many more.
fn listed(names: &[&str]) -> String {
    let shown = if names.len() > 4 { 3 } else { names.len() - 1 };
    let last = if names.len() > 4 { format!("{} more", names.len() - shown) } else { names[shown].to_owned() };
    [names[..shown].join(", "), last].into_iter().filter(|said| !said.is_empty()).collect::<Vec<_>>().join(" and ")
}

pub(super) fn stale() -> Error {
    busy("the document or session generation changed")
}
pub(super) fn check_stop(stop: &AtomicBool) -> Result<(), Error> {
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
    current_workspace: Arc<dyn Fn() -> Option<Arc<Vec<u8>>> + Send + Sync>,
    head: generation::Head,
    /// The open notebooks, with their files.
    books: Vec<travel::Book>,
}

impl DocumentStore {
    /// The open documents in the order of their openings, each with the id that it has among the saved texts.
    pub(super) fn keyed(&self) -> Vec<(String, &String, &Doc)> {
        let mut ids = BTreeSet::new();
        let mut ordered: Vec<_> = self.documents.iter().collect();
        ordered.sort_by_key(|(_, doc)| doc.number);
        ordered.into_iter().map(|(key, doc)| (inventory::key(key, &mut ids), key, doc)).collect()
    }

    pub(super) fn snapshot(&self) -> Result<Snapshot, Error> {
        let mut active = self.active.clone();
        let mut tabs = Vec::new();
        for (id, key, doc) in self.keyed() {
            if self.active.as_ref() == Some(key) {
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

        Ok(Snapshot { active, preferences: self.preferences.clone(), tabs })
    }
}

impl SharedDocuments {
    /// The getter must return the current immutable envelope on every call.
    /// Bracket the document turn with workspace and journal samples. No call
    /// into the host or the journal occurs under the document lock.
    pub fn capture(
        &self,
        workspace: impl Fn() -> Option<Arc<Vec<u8>>> + Send + Sync + 'static,
    ) -> Result<Capture, Error> {
        let (history, inventory) = self.with(|s| (s.history.clone(), s.inventory));
        let basis = history.basis()?;
        let initial = workspace();
        let capture = self.with(|s| {
            if s.inventory != inventory {
                return Err(stale());
            }
            Ok(Capture {
                history,
                opening: Arc::downgrade(&self.0),
                places: s.places.clone(),
                kernel: s.model.kernel.clone(),
                generation: s.inventory,
                head: s.drafts.opening.ready()?.clone(),
                basis,
                snapshot: s.snapshot()?,
                books: travel::all(travel::open(s), BTreeSet::new()),
                workspace: initial,
                current_workspace: Arc::new(workspace),
            })
        })?;
        if !capture.is_current() {
            return Err(stale());
        }
        Ok(capture)
    }

    pub fn restore_with_menu(&self, menu: Option<&IdentityBlock>) -> Result<(), Error> {
        self.restore_stoppable(menu, &AtomicBool::new(false))
    }
    pub fn restore_stoppable(&self, menu: Option<&IdentityBlock>, stop: &AtomicBool) -> Result<(), Error> {
        in_turn(&mut self.clone(), 0, |held| generation::restore(held, menu, stop, false))
    }

    pub fn recover_with_menu(&self, menu: Option<&IdentityBlock>) -> Result<(), Error> {
        self.recover_stoppable(menu, &AtomicBool::new(false))
    }
    pub fn recover_stoppable(&self, menu: Option<&IdentityBlock>, stop: &AtomicBool) -> Result<(), Error> {
        self.recover_from(None, menu, stop)
    }
    pub fn recover_from(
        &self,
        file: Option<&str>,
        menu: Option<&IdentityBlock>,
        stop: &AtomicBool,
    ) -> Result<(), Error> {
        in_turn(&mut self.clone(), 0, |held| generation::recover(held, file, menu, stop))
    }
}

impl Capture {
    pub fn generation(&self) -> u64 {
        self.generation
    }
    pub fn snapshot(&self) -> &Snapshot {
        &self.snapshot
    }
    /// What the solver is told of the pictures that the texts of this moment name and that its backup has not, by the backup's
    /// `manifest`; nothing where it has them all. `pictures_left` is `[{"notebook", "folder", "pictures"}]`: the notebook by its
    /// name among the documents, the folder beside its file that has its pictures, which is null for one without a file, and how
    /// many they are. `message` is the sentence for the solver.
    pub fn pictures_left(&self, manifest: &Json) -> Vec<(&'static str, Value)> {
        let had = pictures_in(manifest);
        let mut left = Vec::new();
        for book in &self.books {
            let Some(Ok(all)) = book.text.as_ref().map(|text| pictures::named(text)) else { continue };
            let n = all.iter().filter(|one| !had.contains(&one.sha256)).count();
            let folder = book.file.as_deref().and_then(pictures::folder);
            left.extend((n > 0).then_some((&book.name, folder, n)));
        }
        if left.is_empty() {
            return Vec::new();
        }
        let sum = |beside: bool| left.iter().filter(|(_, folder, _)| folder.is_some() == beside).map(|one| one.2).sum();
        let (beside, own): (usize, usize) = (sum(true), sum(false));
        let mut said = Vec::new();
        if beside > 0 {
            let folders: Vec<&str> = left.iter().filter_map(|(_, folder, _)| folder.as_deref()).collect();
            let whose = if beside == 1 { "its" } else { "their" };
            let (s, folders) = (if folders.len() == 1 { "" } else { "s" }, listed(&folders));
            said.push(format!(
                "The backup lacks {}. Copy {whose} folder{s} {folders} too.",
                travel::counted(0, beside)
            ));
        }
        if own > 0 {
            let who = if said.is_empty() { "The backup" } else { "It" };
            let (lacks, are) = (travel::counted(0, own), if own == 1 { "is" } else { "are" });
            said.push(format!("{who} lacks {lacks} that {are} damaged, gone or too large for it."));
        }
        let one = |(notebook, folder, n): &(&String, Option<String>, usize)| {
            json::object([
                ("notebook", text(notebook)),
                ("folder", folder.as_deref().map_or(Value::Null, text)),
                ("pictures", Value::Int(*n as i64)),
            ])
        };
        vec![("pictures_left", Value::Array(left.iter().map(one).collect())), ("message", text(&said.join(" ")))]
    }
    /// Names the journal's settled bytes and the notes and handed-out words beside them ([`c600_command::TextsMoment`]).
    pub fn journal(&self) -> String {
        self.basis.name()
    }
    pub fn is_current(&self) -> bool {
        self.history.prefix().is_ok_and(|p| self.basis.matches(&self.history, &p))
            && (self.current_workspace)() == self.workspace
            && self.opening.upgrade().is_some_and(|store| {
                let s = store.lock().unwrap_or_else(PoisonError::into_inner);
                self.generation == s.inventory && s.drafts.opening.ready().ok() == Some(&self.head)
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
        if !self.head.matches(&root)? {
            return Err(stale());
        }
        place::sync_dir(root.path.parent().unwrap(), true).map_err(storage)?;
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
        let mut pending = generation::Pending::new(root.file(&name).map_err(storage)?)?;
        let commitment = self.backup(menu, &disk).checkpoint(&self.history, &folder, out.as_mut(), progress, stop)?;
        drop(out);
        pending.seal()?;
        root.sync().and_then(|_| root.check()).map_err(storage)?;
        let checkpoint = Checkpoint { capture: self.clone(), menu: menu.cloned(), root, name, commitment, pending };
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
    pending: generation::Pending,
}
impl Checkpoint {
    pub fn name(&self) -> &str {
        &self.name
    }
    /// Transfer a verified import checkpoint to the caller. Dropping an
    /// unselected checkpoint otherwise abandons just its own temporary file.
    pub fn retain(mut self, stop: &AtomicBool) -> Result<String, Error> {
        self.verify(stop)?;
        self.pending.retain();
        Ok(self.name)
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
        if !self.capture.is_current() || !self.capture.head.matches(&self.root)? {
            return Err(stale());
        }
        Ok(())
    }

    /// Selection is the same commit as a native save, including an empty set.
    pub fn select(mut self, stop: &AtomicBool) -> Result<(), Error> {
        let owner = self.capture.opening.upgrade().ok_or_else(stale)?;
        in_turn(&mut SharedDocuments(owner), 0, |held| {
            self.verify(stop)?;
            let artifact = generation::Artifact::archive(&self.name, &self.commitment, &self.root, stop)?;
            if let Err(error) = links::keep(held, &self.root) {
                // The texts in the archive cannot be written otherwise, and another file's place is beside one of them.
                if !held.with(|s| Ok(links::astray(s, &self.capture.snapshot.tabs, false)))?.is_empty() {
                    return Err(error);
                }
            }
            let paths = held.with(|s| Ok(links::paths(s)))?;
            let args = (
                (artifact, (self.capture.snapshot.tabs.clone(), paths)),
                (self.capture.generation, None),
                self.menu.as_ref(),
            );
            let mut ok_cur = || (check_stop(stop)?, self.capture.is_current().then_some(()).ok_or_else(stale)).1;
            generation::publish(held, &self.root, args, &mut ok_cur, &mut self.pending, stop)
        })
    }
}
