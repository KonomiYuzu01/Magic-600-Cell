//! The research host's file grant (PS3.17, LB5.18): the files the session's user granted to the host, by name. A row
//! reads a granted file's bytes as the grant captured them and writes only a file granted for writing; a name the
//! grant does not hold is refused with `LG3:capability.not_granted`. The grant is the host's own: nothing here opens a
//! file dialog or reaches a path the grant does not name.

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use c600_command::{code, Error};
use c600_session::persist::codec::Json;

/// A file granted for reading: its bytes as the grant captured them, with their SHA-256.
#[derive(Clone, Debug)]
struct Held {
    sha256: String,
    bytes: Vec<u8>,
}

/// The files granted to the research host. A name is the file's name in the archive it belongs to, as the corpus
/// manifest and the claim bindings name it (a repository-relative path for the restoration corpus); the grant maps it
/// to a file on disk.
#[derive(Clone, Debug, Default)]
pub struct Grant {
    reads: BTreeMap<String, Held>,
    writes: BTreeMap<String, PathBuf>,
}

impl Grant {
    pub fn new() -> Grant {
        Grant::default()
    }

    /// Grants the file at `path` for reading under `name`. Its bytes are read once, here: a later change on disk is
    /// not seen until the file is granted again.
    pub fn read(mut self, name: &str, path: &Path) -> std::io::Result<Grant> {
        let bytes = std::fs::read(path)?;
        self.reads.insert(name.to_owned(), Held { sha256: c600_digest::sha256_hex(&bytes), bytes });
        Ok(self)
    }

    /// Grants the file at `path` for writing under `name`. Nothing is written until a row writes it.
    pub fn write(mut self, name: &str, path: &Path) -> Grant {
        self.writes.insert(name.to_owned(), path.to_owned());
        self
    }

    /// Adds the files of `granted` to the grant of a host that is open ([`Host::grant_mut`](super::Host::grant_mut)); a
    /// file granted again under its name replaces the earlier one.
    pub fn add(&mut self, granted: Grant) {
        self.reads.extend(granted.reads);
        self.writes.extend(granted.writes);
    }

    /// The bytes of the file granted for reading under `name`.
    pub fn bytes(&self, name: &str) -> Result<&[u8], Error> {
        self.reads.get(name).map(|held| held.bytes.as_slice()).ok_or_else(|| {
            Error::new(code::NOT_GRANTED, format!("`{name}` is not a file granted to the research host for reading"))
        })
    }

    /// The SHA-256 of the file granted for reading under `name`.
    pub fn digest(&self, name: &str) -> Option<&str> {
        self.reads.get(name).map(|held| held.sha256.as_str())
    }

    /// The bytes of a granted file with this SHA-256, if the grant holds one.
    pub fn by_digest(&self, sha256: &str) -> Option<&[u8]> {
        self.reads.values().find(|held| held.sha256 == sha256).map(|held| held.bytes.as_slice())
    }

    /// Whether `name` is granted for writing.
    pub fn writable(&self, name: &str) -> Result<(), Error> {
        if self.writes.contains_key(name) {
            Ok(())
        } else {
            Err(Error::new(
                code::NOT_GRANTED,
                format!("`{name}` is not a file granted to the research host for writing"),
            ))
        }
    }

    /// Writes `bytes` to the file granted for writing under `name`, whole. The caller builds the bytes in full first,
    /// so a refusal before this point writes nothing.
    pub(crate) fn put(&self, name: &str, bytes: &[u8]) -> Result<(), Error> {
        self.writable(name)?;
        std::fs::write(&self.writes[name], bytes).map_err(|error| {
            Error::new(code::NOT_GRANTED, format!("the granted file `{name}` was not written: {error}"))
        })
    }

    /// The grant as research data: each read's name and digest, and each write's name (never a path).
    pub fn json(&self) -> Json {
        let reads = self.reads.iter().map(|(name, held)| (name.clone(), Json::text(&held.sha256))).collect();
        let writes = self.writes.keys().map(|name| Json::text(name)).collect();
        Json::object([("reads", Json::Object(reads)), ("writes", Json::List(writes))])
    }
}

/// What a research session keeps in its own folder beside its journal, so that a reopen finds its evidence again: the
/// bytes of every published import and of every check's certificate and inputs, by SHA-256, and the list of the
/// imports. Every byte read back is checked against its digest; bytes that are gone or changed are never used.
///
/// | File | What it holds |
/// | --- | --- |
/// | `files/<sha256>` | The bytes with that SHA-256, whole. |
/// | `imports.json` | FP.5 JSON: `{format, imports}`, each import `{manifest, members}` with a name and a SHA-256 per file, in the order they were published. |
///
/// Each file is written beside its place, synced and renamed over it, so a crash leaves the earlier one.
pub(super) mod saved {
    use std::path::Path;

    use c600_archive::import::{GrantedFile, GrantedFiles};
    use c600_command::{code, Error};
    use c600_session::documents::{Files, FsFiles};
    use c600_session::persist::codec::{canonical, read_canonical, Json};

    use super::super::wire::{list, object};

    /// The format of `imports.json` (draft).
    const FORMAT: &str = "c600-research-imports-draft-1";
    const IMPORTS: &str = "imports.json";

    /// A research session's saved files.
    pub(crate) struct Saved {
        files: FsFiles,
        /// The listed imports, those that did not restore among them: their bytes may come back.
        imports: Vec<Json>,
    }

    /// Why a listed import was not restored: the names whose bytes are gone or changed, or the code of its refusal.
    pub(crate) struct Lost {
        pub(crate) code: &'static str,
        pub(crate) missing: Vec<String>,
    }

    /// A list entry of the granted files of an import.
    pub(crate) fn entry(files: &GrantedFiles) -> Json {
        let file = |file: &GrantedFile| {
            object(vec![
                ("name", Json::text(&file.name)),
                ("sha256", Json::text(&c600_digest::sha256_hex(&file.bytes))),
            ])
        };
        object(vec![("manifest", file(&files.manifest)), ("members", list(files.members.iter().map(file)))])
    }

    impl Saved {
        /// The saved files under `folder`, which is created when something is first saved. A list that does not read
        /// is an error beside an empty list.
        pub(crate) fn open(folder: &Path) -> (Saved, Option<Error>) {
            let mut files = FsFiles::new(folder);
            let listed = match folder.join(IMPORTS).try_exists() {
                Ok(false) => Ok(Vec::new()),
                _ => files.read(IMPORTS).and_then(|bytes| {
                    let unread =
                        || Error::new(code::PERSISTENCE_FORMAT, "the list of the session's imports does not read");
                    let value = read_canonical(&bytes).map_err(|_| unread())?;
                    match (value.get("format").and_then(Json::as_text), value.get("imports")) {
                        (Some(FORMAT), Some(Json::List(imports))) => Ok(imports.clone()),
                        _ => Err(unread()),
                    }
                }),
            };
            match listed {
                Ok(imports) => (Saved { files, imports }, None),
                Err(error) => (Saved { files, imports: Vec::new() }, Some(error)),
            }
        }

        pub(crate) fn imports(&self) -> &[Json] {
            &self.imports
        }

        /// Keeps `bytes` by its SHA-256.
        pub(crate) fn keep(&mut self, bytes: &[u8]) -> Result<(), Error> {
            let sha256 = c600_digest::sha256_hex(bytes);
            if self.bytes(&sha256).is_some() {
                return Ok(());
            }
            self.files.write(&format!("files/{sha256}"), bytes)
        }

        /// The kept bytes with this SHA-256; `None` when they are gone or changed.
        pub(crate) fn bytes(&mut self, sha256: &str) -> Option<Vec<u8>> {
            let bytes = self.files.read(&format!("files/{sha256}")).ok()?;
            (c600_digest::sha256_hex(&bytes) == sha256).then_some(bytes)
        }

        /// Lists the import `entry`, whose bytes are kept, as the newest one.
        pub(crate) fn list(&mut self, entry: &Json) -> Result<(), Error> {
            let mut imports: Vec<Json> = self.imports.iter().filter(|listed| *listed != entry).cloned().collect();
            imports.push(entry.clone());
            let value = object(vec![("format", Json::text(FORMAT)), ("imports", list(imports.iter().cloned()))]);
            self.files.write(IMPORTS, &canonical(&value))?;
            self.imports = imports;
            Ok(())
        }

        /// The files of the listed import `entry`, whole and unchanged.
        pub(crate) fn files(&mut self, entry: &Json) -> Result<GrantedFiles, Lost> {
            let malformed = || Lost { code: code::PERSISTENCE_FORMAT, missing: Vec::new() };
            let mut missing = Vec::new();
            let mut file = |value: &Json| {
                let text = |key: &str| value.get(key).and_then(Json::as_text).map(str::to_owned);
                let (Some(name), Some(sha256)) = (text("name"), text("sha256")) else { return Err(malformed()) };
                let bytes = self.bytes(&sha256).unwrap_or_else(|| {
                    missing.push(name.clone());
                    Vec::new()
                });
                Ok(GrantedFile { name, bytes })
            };
            let manifest = file(entry.get("manifest").ok_or_else(malformed)?)?;
            let Some(Json::List(members)) = entry.get("members") else { return Err(malformed()) };
            let members = members.iter().map(&mut file).collect::<Result<Vec<_>, _>>()?;
            if missing.is_empty() {
                Ok(GrantedFiles { manifest, members })
            } else {
                Err(Lost { code: c600_session::persist::run::codes::INPUT_MISSING, missing })
            }
        }
    }
}
