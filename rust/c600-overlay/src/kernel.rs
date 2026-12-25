//! The check of the kernel zone's files. The build writes their digests in one list ([`LIST`]) beside the program, and
//! its record ([`RECORD`]) holds the list's own digest; the program checks both before it opens a session.
//!
//! The list is `{"format": "magic600-kernel-files", "version": 1, "files": [{"part", "path", "sha256"}]}`, with paths
//! under the build's folder. The checkers and the policy table are compiled into the host, the editor and the runtime,
//! so those files' digests cover them.

use std::collections::{BTreeMap, BTreeSet};
use std::fs::{self, File};
use std::io::Read;
use std::path::{Component, Path, PathBuf};

use c600_digest::{hex, sha256_hex, Sha256};
use c600_kernel::json::{self, Value};

/// The build's list of the kernel zone's files.
pub const LIST: &str = "kernel.json";
/// The build's record of all its parts, whose identity covers the list.
pub const RECORD: &str = "product.json";
/// The format of the build's record.
pub const RECORD_FORMAT: &str = "magic600-c9-product-build-v1";
/// The list's name among the record's parts.
pub const LIST_PART: &str = "kernel:kernel.json";
/// The parts that a list names. One without a file of each is not whole.
pub const PARTS: [&str; 5] = ["engine", "host libraries", "language runtime", "model files", "twist menu"];
/// The specific kernel-zone files that every whole build must include.
pub const REQUIRED_FILES: [(&str, &str); 6] = [
    ("engine", "native/sa2_interop.dll"),
    ("host libraries", "host/c600_shell_host.dll"),
    ("host libraries", "lx4/c600_shell_lx4.dll"),
    ("host libraries", "editor/c600_shell_editor.dll"),
    ("language runtime", "runtime/c600-runtime.exe"),
    ("model files", "assets/manifest.json"),
];

/// A kernel zone that is not the one that was built: the part, and what is wrong with it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Changed {
    pub part: String,
    pub message: String,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct VerifiedFile {
    part: String,
    path: String,
    sha256: String,
}

/// The verified files of a checked build, indexed by their canonical paths so that session and runtime opens can prove
/// they consume a listed file and re-hash the bytes they read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Verified {
    files: BTreeMap<PathBuf, VerifiedFile>,
}

impl Verified {
    /// How many files were checked.
    pub fn count(&self) -> usize {
        self.files.len()
    }

    /// Reads `path`, verifying that it is a listed file of `part` and that the bytes read still match the checked
    /// SHA-256 digest.
    pub fn read_verified(&self, part: &str, path: &Path) -> Result<Vec<u8>, Changed> {
        let changed = |message: String| Changed { part: part.to_owned(), message };
        let canonical = fs::canonicalize(path).map_err(|error| changed(format!("cannot be read: {}", error.kind())))?;
        let Some(entry) = self.files.get(&canonical).filter(|entry| entry.part == part) else {
            return Err(changed("it is not in the checked list of kernel files".to_owned()));
        };
        let bytes = fs::read(&canonical)
            .map_err(|error| changed(format!("{} cannot be read: {}", entry.path, error.kind())))?;
        if sha256_hex(&bytes) != entry.sha256 {
            return Err(changed(format!("{} is not the file that was built", entry.path)));
        }
        Ok(bytes)
    }

    /// Verifies that `path` is a listed file of `part` and re-hashes its bytes on disk against the checked SHA-256.
    pub fn verify_file(&self, part: &str, path: &Path) -> Result<(), Changed> {
        let changed = |message: String| Changed { part: part.to_owned(), message };
        let canonical = fs::canonicalize(path).map_err(|error| changed(format!("cannot be read: {}", error.kind())))?;
        let Some(entry) = self.files.get(&canonical).filter(|entry| entry.part == part) else {
            return Err(changed("it is not in the checked list of kernel files".to_owned()));
        };
        match digest_of(&canonical) {
            Ok(found) if found == entry.sha256 => Ok(()),
            Ok(_) => Err(changed(format!("{} is not the file that was built", entry.path))),
            Err(error) => Err(changed(format!("{} cannot be read: {}", entry.path, error.kind()))),
        }
    }
}

/// Checks the program in the folder `build`. When `product` is true, both [`LIST`] and [`RECORD`] are required (a
/// product build without them is refused). When `product` is false, a development checkout with neither returns
/// `Ok(None)`.
pub fn check(build: &Path, product: bool) -> Result<Option<Verified>, Changed> {
    let of_list = |message: &str| Changed { part: "list of kernel files".to_owned(), message: message.to_owned() };
    let (list, record) = (fs::read(build.join(LIST)), fs::read(build.join(RECORD)));
    let missing = |read: &std::io::Result<Vec<u8>>| {
        read.as_ref().is_err_and(|error| error.kind() == std::io::ErrorKind::NotFound)
    };
    if !product && missing(&list) && missing(&record) {
        return Ok(None);
    }
    let list = list.map_err(|_| of_list("it cannot be read"))?;
    let record = record.ok().and_then(|bytes| json::parse(&bytes).ok());
    let Some(record) = record.as_ref() else {
        return Err(of_list("it is not the one that was built"));
    };
    if !record_covers_list(record, &sha256_hex(&list)) {
        return Err(of_list("it is not the one that was built"));
    }
    let list = json::parse(&list).map_err(|_| of_list("it does not read"))?;
    let format = (list.get("format").and_then(Value::as_str), list.get("version").and_then(Value::as_i64));
    let Some(files) = list.get("files").and_then(Value::as_array) else {
        return Err(of_list("it does not read"));
    };
    if format != (Some("magic600-kernel-files"), Some(1)) {
        return Err(of_list("it is not whole"));
    }
    let mut parts = BTreeSet::new();
    let mut seen_paths = BTreeSet::new();
    let mut present = BTreeSet::new();
    let mut has_shader = false;
    let mut has_menu = false;
    let mut verified = BTreeMap::new();
    for file in files {
        let text = |name: &str| file.get(name).and_then(Value::as_str);
        let (Some(part), Some(path), Some(digest)) = (text("part"), text("path"), text("sha256")) else {
            return Err(of_list("it does not read"));
        };
        if !relative_posix(path) || !seen_paths.insert(path) {
            return Err(of_list("it does not read"));
        }
        let changed = |message: String| Changed { part: part.to_owned(), message };
        let full = build.join(path);
        match digest_of(&full) {
            Ok(found) if found == digest => {
                let canonical = fs::canonicalize(&full)
                    .map_err(|error| changed(format!("{path} cannot be read: {}", error.kind())))?;
                parts.insert(part);
                present.insert((part, path));
                if part == "engine" && path.starts_with("native/") && path.to_ascii_lowercase().ends_with(".dxil") {
                    has_shader = true;
                }
                if part == "twist menu" && path.starts_with("menu/") {
                    has_menu = true;
                }
                verified.insert(
                    canonical,
                    VerifiedFile { part: part.to_owned(), path: path.to_owned(), sha256: digest.to_owned() },
                );
            }
            Ok(_) => return Err(changed(format!("{path} is not the file that was built"))),
            Err(error) => return Err(changed(format!("{path} cannot be read: {}", error.kind()))),
        };
    }
    let complete = has_shader
        && has_menu
        && PARTS.iter().all(|part| parts.contains(part))
        && REQUIRED_FILES.iter().all(|required| present.contains(required));
    if !complete {
        return Err(of_list("it is not whole"));
    }
    Ok(Some(Verified { files: verified }))
}

/// Whether `record` (`product.json`) has a valid build identity covering every part and pins `LIST_PART` to
/// `list_sha256` at `LIST`.
fn record_covers_list(record: &Value, list_sha256: &str) -> bool {
    if record.get("format").and_then(Value::as_str) != Some(RECORD_FORMAT) {
        return false;
    }
    let Some(given_id) = record.get("identity").and_then(Value::as_str) else {
        return false;
    };
    let Some(parts) = record.get("parts").and_then(Value::as_object) else {
        return false;
    };
    let Some(entry) = parts.get(LIST_PART) else {
        return false;
    };
    if entry.get("path").and_then(Value::as_str) != Some(LIST)
        || entry.get("sha256").and_then(Value::as_str) != Some(list_sha256)
    {
        return false;
    }
    let mut digests = BTreeMap::new();
    for (name, part) in parts {
        let Some(sha256) = part.get("sha256").and_then(Value::as_str) else {
            return false;
        };
        digests.insert(name.clone(), Value::String(sha256.to_owned()));
    }
    let canonical = Value::Object(digests).canonical();
    let expected_id = format!("c9-product-{}", &sha256_hex(canonical.as_bytes())[..16]);
    given_id == expected_id
}

/// Whether `path` is a clean relative POSIX path under the build folder (no root, no drive prefix, no `..`, no `\`).
fn relative_posix(path: &str) -> bool {
    !path.is_empty()
        && !path.starts_with('/')
        && !path.contains('\\')
        && Path::new(path).components().all(|component| matches!(component, Component::Normal(_)))
}

/// The SHA-256 digest of the file at `path`, read in pieces.
fn digest_of(path: &Path) -> std::io::Result<String> {
    let mut file = File::open(path)?;
    let mut digest = Sha256::new();
    let mut piece = vec![0; 1 << 20];
    loop {
        match file.read(&mut piece)? {
            0 => return Ok(hex(&digest.finish())),
            read => digest.update(&piece[..read]),
        }
    }
}
