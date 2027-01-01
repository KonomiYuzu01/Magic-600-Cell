//! Read-only platform operations for the path B source stage (PS3.1, PS3.2).

use std::fs::{self, File, Metadata, OpenOptions};
use std::io;
use std::path::Path;

/// Opens the existing `engine.lock` for the caller to lock with `File::try_lock`.
/// On Windows this shares read and write access, denies delete sharing, and opens a reparse point itself.
///
/// The std lock covers the whole file. It conflicts with 0.4's byte-zero lock and on Windows also prevents
/// a starting 0.4 engine from appending its byte. Locking only byte zero awaits approval for a Windows API call.
pub fn open_legacy_lock(path: &Path) -> io::Result<File> {
    open_read_only(path, true)
}

/// Opens an existing file. On Windows this opens a reparse point itself and shares only read access.
/// A conflicting writable open fails with a sharing violation. Elsewhere this is an ordinary read-only open.
pub fn open_guarded(path: &Path) -> io::Result<File> {
    open_read_only(path, false)
}

/// Whether a Windows open failed with `ERROR_SHARING_VIOLATION`.
pub fn is_sharing_violation(error: &io::Error) -> bool {
    cfg!(windows) && error.raw_os_error() == Some(32)
}

fn open_read_only(path: &Path, share_writes: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    set_legacy_open_options(&mut options, share_writes);
    options.open(path)
}

#[cfg(windows)]
fn set_legacy_open_options(options: &mut OpenOptions, share_writes: bool) {
    use std::os::windows::fs::OpenOptionsExt;

    const FILE_SHARE_READ: u32 = 0x1;
    const FILE_SHARE_WRITE: u32 = 0x2;
    const FILE_FLAG_OPEN_REPARSE_POINT: u32 = 0x0020_0000;
    let share = if share_writes { FILE_SHARE_READ | FILE_SHARE_WRITE } else { FILE_SHARE_READ };
    options.share_mode(share).custom_flags(FILE_FLAG_OPEN_REPARSE_POINT);
}

#[cfg(not(windows))]
fn set_legacy_open_options(_: &mut OpenOptions, _: bool) {}

/// `FILE_ATTRIBUTE_REPARSE_POINT`.
const REPARSE_POINT: u32 = 0x400;

/// Whether what has the Windows attributes `attributes` and the reparse tag `tag` is a link: a name that leads to another
/// place, as a symbolic link and a junction do. Windows marks these tags as name surrogates, and nothing else is one. The
/// files of a synchronised folder and those of a volume that joins equal data are reparse points too, and are the files that
/// they seem to be.
pub fn is_link(attributes: u32, tag: u32) -> bool {
    const NAME_SURROGATE: u32 = 0x2000_0000;
    attributes & REPARSE_POINT != 0 && tag & NAME_SURROGATE != 0
}

/// Directory entry metadata for preservation checks. Times are in nanoseconds from the platform's epoch.
/// `id`, where available, is the device and inode. Last access time is deliberately excluded.
#[derive(Debug, Default, PartialEq, Eq)]
pub struct EntryMetadata {
    pub size: u64,
    pub directory: bool,
    pub link: bool,
    pub regular: bool,
    pub attributes: Option<u32>,
    pub created: Option<i128>,
    pub written: Option<i128>,
    pub changed: Option<i128>,
    pub id: Option<(u64, u64)>,
    pub links: Option<u64>,
}

impl EntryMetadata {
    /// Whether the entry is a Windows reparse point of any kind: a link, or a file that a synchronising program keeps. For
    /// a caller who may touch neither.
    pub fn reparse_point(&self) -> bool {
        cfg!(windows) && self.attributes.is_some_and(|attributes| attributes & REPARSE_POINT != 0)
    }
}

/// Records metadata for the entry itself. On Windows `link` is what [`is_link`] says, which is std's own rule for a path and
/// for a handle: std reads the reparse tag and does not tell it.
pub fn entry_metadata(path: &Path) -> io::Result<EntryMetadata> {
    Ok(describe_entry(&fs::symlink_metadata(path)?))
}

/// Records metadata for a listed directory entry without opening it, in the same units as [`entry_metadata`]: on
/// Windows from the enumeration's find data (std's `DirEntry::metadata`, no handle on the file), on Unix from `lstat`.
/// For a file that must never be opened, such as SQLite's `-shm` sidecar (FP.27, LP6-06). On Windows the directory's
/// record of an open file's size and times can lag behind the file.
pub fn listed_metadata(entry: &fs::DirEntry) -> io::Result<EntryMetadata> {
    Ok(describe_entry(&entry.metadata()?))
}

/// Records metadata from an open file in the same units as [`entry_metadata`].
pub fn handle_metadata(file: &File) -> io::Result<EntryMetadata> {
    Ok(describe_entry(&file.metadata()?))
}

fn describe_entry(metadata: &Metadata) -> EntryMetadata {
    let mut entry = EntryMetadata {
        size: metadata.len(),
        directory: metadata.is_dir(),
        link: metadata.is_symlink(),
        regular: metadata.is_file(),
        ..EntryMetadata::default()
    };
    set_platform_metadata(metadata, &mut entry);
    entry
}

#[cfg(windows)]
fn set_platform_metadata(metadata: &Metadata, entry: &mut EntryMetadata) {
    use std::os::windows::fs::MetadataExt;

    entry.attributes = Some(metadata.file_attributes());
    entry.created = Some(i128::from(metadata.creation_time()) * 100);
    entry.written = Some(i128::from(metadata.last_write_time()) * 100);
}

#[cfg(unix)]
fn set_platform_metadata(metadata: &Metadata, entry: &mut EntryMetadata) {
    use std::os::unix::fs::MetadataExt;

    let nanos = |secs: i64, fraction: i64| i128::from(secs) * 1_000_000_000 + i128::from(fraction);
    entry.attributes = Some(metadata.mode());
    entry.written = Some(nanos(metadata.mtime(), metadata.mtime_nsec()));
    entry.changed = Some(nanos(metadata.ctime(), metadata.ctime_nsec()));
    entry.id = Some((metadata.dev(), metadata.ino()));
    entry.links = Some(metadata.nlink());
}

#[cfg(not(any(windows, unix)))]
fn set_platform_metadata(_: &Metadata, _: &mut EntryMetadata) {}

#[derive(Debug, Default)]
pub struct WatchReport {
    /// True when coverage began at `arm` and continued through the drain without a gap.
    pub armed: bool,
    pub events: Vec<String>,
    pub overflows: u32,
    pub errors: Vec<String>,
}

/// A recursive watch spanning the first snapshot through the release of the source handles.
pub trait DirectoryWatch {
    fn arm(&mut self, dir: &Path) -> io::Result<()>;
    fn stop_and_drain(&mut self) -> WatchReport;
}

/// Returns a recursive directory watch on Windows.
#[cfg(windows)]
pub fn directory_watch() -> Option<Box<dyn DirectoryWatch>> {
    Some(Box::new(crate::watch::Watch::default()))
}

/// Directory watching for source preservation is unavailable on this platform.
#[cfg(not(windows))]
pub fn directory_watch() -> Option<Box<dyn DirectoryWatch>> {
    None
}
