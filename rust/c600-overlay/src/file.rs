//! The overlay file on the disk: read once at the start, and written behind a preview.
//!
//! Every file is in one folder of the user zone. [`FILE`] is the overlay in force and [`LAST`] the one before the last
//! write, for [`Store::undo`]. A file that cannot be used is renamed to `overlay.set-aside-<n>.json`, byte for byte, and
//! the program starts without it. A write goes to a new file that is flushed and then takes the old one's name, so that
//! a crash leaves the old overlay or the new one.

use std::fs::{self, File};
use std::io::{ErrorKind, Read, Write};
use std::path::{Path, PathBuf};

use c600_digest::sha256_hex;
use c600_platform::sync_directory;

use crate::form::Overlay;
use crate::read::{Fault, Reason};

/// The overlay in force.
pub const FILE: &str = "overlay.json";
/// The overlay before the last write.
pub const LAST: &str = "overlay.last.json";
/// The largest file that is read, in bytes.
pub const MAX_BYTES: u64 = 1 << 20;

/// What the start found.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Found {
    /// Safe mode: the file was not looked for.
    SafeMode,
    /// There is no overlay.
    None,
    /// The overlay is in force.
    Used,
    /// The overlay is not used. `name` is its new name, or none when the system refused to rename it.
    SetAside { fault: Fault, name: Option<String> },
}

impl Found {
    /// The line that the program says once, or none when there is nothing to say. It names the file and no folder.
    pub fn line(&self) -> Option<String> {
        let Found::SetAside { fault, name } = self else { return None };
        let kept = match name {
            Some(name) => format!("It was kept as {name}."),
            None => format!("It could not be renamed and is still {FILE}."),
        };
        Some(format!("Your customisations are not in use: {FILE} is {} ({fault}). {kept}", fault.reason.name()))
    }
}

/// A write that waits for the solver's word.
#[derive(Clone, Debug, PartialEq)]
pub struct Prepared {
    overlay: Overlay,
    /// The digest of the file that the preview was made over; none for no file.
    base: Option<String>,
}

impl Prepared {
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }
}

/// The overlay of one run of the program.
#[derive(Debug)]
pub struct Store {
    folder: PathBuf,
    found: Found,
    overlay: Overlay,
    /// The digest of [`FILE`]'s bytes as this run last read or wrote them.
    base: Option<String>,
}

impl Store {
    /// Reads the overlay in `folder`. This never fails: whatever is wrong with the file, the program starts. In safe
    /// mode nothing is read, and nothing can be written.
    pub fn open(folder: &Path, safe_mode: bool) -> Store {
        let store = |found, overlay, base| Store { folder: folder.to_owned(), found, overlay, base };
        if safe_mode {
            return store(Found::SafeMode, Overlay::default(), None);
        }
        let path = folder.join(FILE);
        let read = match read(&path) {
            Ok(None) => return store(Found::None, Overlay::default(), None),
            Ok(Some(bytes)) => Overlay::parse(&bytes).map(|overlay| (overlay, sha256_hex(&bytes))),
            Err(fault) => Err(fault),
        };
        match read {
            Ok((overlay, digest)) => store(Found::Used, overlay, Some(digest)),
            Err(fault) => {
                let name = set_aside(folder, FILE);
                store(Found::SetAside { fault, name }, Overlay::default(), None)
            }
        }
    }

    pub fn found(&self) -> &Found {
        &self.found
    }

    /// The overlay in force: the empty one when there is none.
    pub fn overlay(&self) -> &Overlay {
        &self.overlay
    }

    /// Prepares a write of `overlay`. Nothing is written before [`Store::commit`].
    pub fn prepare(&self, overlay: Overlay) -> Result<Prepared, String> {
        match self.found {
            Found::SafeMode => Err("safe mode does not change your customisations".to_owned()),
            _ => Ok(Prepared { overlay, base: self.base.clone() }),
        }
    }

    /// Prepares the way back to the overlay before the last write. Undoing twice is a redo.
    pub fn undo(&self) -> Result<Prepared, String> {
        let kept = self.prepare(Overlay::default())?;
        match read(&self.folder.join(LAST)).and_then(|bytes| bytes.map(|bytes| Overlay::parse(&bytes)).transpose()) {
            Ok(Some(overlay)) => Ok(Prepared { overlay, ..kept }),
            Ok(None) => Err("there is no earlier version of your customisations".to_owned()),
            Err(fault) => Err(format!("{LAST} cannot be used: {fault}")),
        }
    }

    /// Writes `prepared` once the solver has confirmed it, and keeps the overlay before it as [`LAST`]. A file that
    /// changed since the preview refuses it.
    pub fn commit(&mut self, prepared: Prepared) -> Result<(), String> {
        if self.found == Found::SafeMode {
            return Err("safe mode does not change your customisations".to_owned());
        }
        let failed = |error: std::io::Error| format!("your customisations were not saved: {}", error.kind());
        let now = read(&self.folder.join(FILE)).map_err(|fault| format!("{FILE} cannot be read: {fault}"))?;
        if now.as_deref().map(sha256_hex) != prepared.base || prepared.base != self.base {
            return Err(format!("{FILE} changed after this preview was made"));
        }
        fs::create_dir_all(&self.folder).map_err(failed)?;
        let last = match now {
            Some(bytes) => bytes,
            None => {
                // An earlier version that this write does not follow is kept under a name of its own.
                if self.folder.join(LAST).exists() && set_aside(&self.folder, LAST).is_none() {
                    return Err(format!("{LAST} could not be renamed"));
                }
                Overlay::default().text().into_bytes()
            }
        };
        write(&self.folder, LAST, &last).map_err(failed)?;
        let text = prepared.overlay.text();
        write(&self.folder, FILE, text.as_bytes()).map_err(failed)?;
        self.base = Some(sha256_hex(text.as_bytes()));
        self.overlay = prepared.overlay;
        self.found = Found::Used;
        Ok(())
    }
}

/// The bytes of `path`; none when there is no such file.
fn read(path: &Path) -> Result<Option<Vec<u8>>, Fault> {
    let mut bytes = Vec::new();
    let read = File::open(path).and_then(|file| file.take(MAX_BYTES + 1).read_to_end(&mut bytes));
    match read {
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(None),
        Err(error) => Err(Fault::unreadable(error.kind())),
        Ok(_) if bytes.len() as u64 > MAX_BYTES => Err(Fault {
            reason: Reason::Damaged,
            path: String::new(),
            line: 0,
            column: 0,
            message: format!("larger than {MAX_BYTES} bytes"),
        }),
        Ok(_) => Ok(Some(bytes)),
    }
}

/// Renames `name` in `folder` to the first free `overlay.set-aside-<n>.json`; none when the system refuses.
fn set_aside(folder: &Path, name: &str) -> Option<String> {
    let names = (1u32..).map(|n| format!("overlay.set-aside-{n}.json"));
    let free = names.into_iter().find(|name| fs::symlink_metadata(folder.join(name)).is_err())?;
    fs::rename(folder.join(name), folder.join(&free)).ok()?;
    let _ = sync_directory(folder);
    Some(free)
}

/// Replaces `name` in `folder` whole.
fn write(folder: &Path, name: &str, bytes: &[u8]) -> std::io::Result<()> {
    let partial = folder.join(format!("{name}.partial"));
    let result = (|| -> std::io::Result<()> {
        let mut file = File::create(&partial)?;
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&partial, folder.join(name))?;
        sync_directory(folder)
    })();
    if result.is_err() {
        let _ = fs::remove_file(&partial);
    }
    result
}
