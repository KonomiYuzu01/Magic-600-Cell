//! The platform layer of RPI.52: windowing, file locking, process ownership, platform paths and Direct3D 12 sit
//! behind narrow platform interfaces, and this member is where Rust code may call an operating system's own API
//! (`tests/test_language_scans.py`, `PLATFORM_LAYER`). The engine, the session store, the command layer and the view
//! model call it through portable functions and contain no Windows-only code (RPI.51).
//!
//! Its first interface is the session lock file's open (the owner's reading of finding E1 of the KN5 boundary
//! attack, 18 November 2026, `docs/wiki/decisions/owner-decisions-2026-11-18.md`; the layer-boundary change approved
//! under PHS.52). Its second, under process ownership, keeps a console program that a caller starts from opening a
//! console window of its own ([`no_console_window`]), for the language runtime's child. The Windows directory
//! watch and child job use the six kernel32 calls approved by the owner on 1 December 2026.

#![deny(unsafe_code)]

pub mod fault;
#[cfg(windows)]
#[allow(unsafe_code)]
mod ffi;
mod job;
pub mod legacy;
#[cfg(windows)]
mod watch;

pub use job::ChildJob;

use std::fs::{File, OpenOptions};
use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

#[cfg(any(not(windows), test))]
fn resolve_xdg(xdg: Option<std::ffi::OsString>, home: Option<PathBuf>) -> Option<PathBuf> {
    xdg.map(PathBuf::from).filter(|path| path.is_absolute()).or_else(|| home.map(|home| home.join(".local/share")))
}

/// Per-user storage. Resolving the default never creates or opens a session.
pub fn sessions_root() -> io::Result<PathBuf> {
    #[cfg(windows)]
    let base = std::env::var_os("LOCALAPPDATA").map(PathBuf::from);
    #[cfg(not(windows))]
    let base = resolve_xdg(std::env::var_os("XDG_DATA_HOME"), std::env::home_dir());
    base.filter(|path| path.is_absolute())
        .map(|path| path.join("Magic 600 Cell").join("Sessions"))
        .ok_or_else(|| io::Error::new(io::ErrorKind::NotFound, "no absolute user data directory"))
}

/// OS random material for one trusted launch. Fails closed on an unavailable source or a short read.
///
/// On Windows this always refuses: the source there is a foreign call, which this workspace does not make, so the
/// host supplies its own (`BCryptGenRandom`).
pub fn random_bytes() -> io::Result<[u8; 32]> {
    #[cfg(windows)]
    return Err(io::Error::new(io::ErrorKind::Unsupported, "on Windows the host supplies the random source"));
    #[cfg(not(windows))]
    {
        use std::io::Read;
        let mut bytes = [0; 32];
        File::open("/dev/urandom")?.read_exact(&mut bytes)?;
        Ok(bytes)
    }
}

/// Opens the session lock file at `path` for reading and writing, creating it empty when `create` is set and it is
/// missing, for the caller to lock with `File::try_lock`.
///
/// On Windows the handle shares reading and writing and denies delete sharing, so while it is open nothing can delete
/// or rename the file: the lock keeps its name while it is held. A second open of the file for the lock still
/// succeeds and its `try_lock` is refused. Elsewhere the file opens as std opens any file, and the file can be removed
/// while it is held.
pub fn open_lock_file(path: &Path, create: bool) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true).write(true);
    if create {
        options.create(true).truncate(false);
    }
    keep_name_while_open(&mut options);
    options.open(path)
}

#[cfg(windows)]
fn keep_name_while_open(options: &mut OpenOptions) {
    use std::os::windows::fs::OpenOptionsExt;
    // `FILE_SHARE_READ | FILE_SHARE_WRITE`, without `FILE_SHARE_DELETE`; std's default shares all three.
    const SHARE_READ_WRITE: u32 = 0x1 | 0x2;
    options.share_mode(SHARE_READ_WRITE);
}

#[cfg(not(windows))]
fn keep_name_while_open(_: &mut OpenOptions) {}

/// Keeps another program's sweep ([`legacy::open_guarded`], then `File::try_lock`) from taking `file` while it is open
/// for writing.
///
/// On Windows there is nothing to do: the open file refuses that open, and a lock would stop whoever reads the file.
/// Elsewhere the file is locked, which stops no reader. Where the file system has no locks, nothing holds it.
pub fn hold_while_open(file: &File) {
    if !cfg!(windows) {
        let _ = file.try_lock();
    }
}

/// Opens the directory at `path` and holds it until the handle is closed, for a caller that must know that the path still
/// names the directory it opened (K2 P3). Anything but a directory is refused.
///
/// On Windows the handle denies delete sharing, as [`open_lock_file`]'s does, so while it is open nothing can rename or
/// delete the directory or rename a directory above it; files in it are made, replaced and deleted as before. Elsewhere
/// the directory can be renamed and deleted, but no other one gets its device and inode while the handle is open, so
/// these tell it from one that takes its name ([`legacy::entry_metadata`]).
pub fn hold_directory(path: &Path) -> io::Result<File> {
    let mut options = OpenOptions::new();
    options.read(true);
    keep_name_while_open(&mut options);
    openable_directory(&mut options);
    let held = options.open(path)?;
    match held.metadata()?.is_dir() {
        true => Ok(held),
        false => Err(io::ErrorKind::NotADirectory.into()),
    }
}

#[cfg(windows)]
fn openable_directory(options: &mut OpenOptions) {
    use std::os::windows::fs::OpenOptionsExt;
    // `FILE_FLAG_BACKUP_SEMANTICS`: required to open a directory at all.
    options.custom_flags(0x0200_0000);
}

#[cfg(not(windows))]
fn openable_directory(_: &mut OpenOptions) {}

/// `name` in the form in which the file system compares the names in one folder (K2 P3): two names with different forms are
/// two files, and two with one form may be one file.
///
/// Windows and macOS compare names without their case. A character's form there is the small letter of its capital, each
/// where it is one character: that joins every two characters that NTFS joins and some that it does not. macOS also joins
/// a letter written as one character with the same letter written as several, which this does not. Elsewhere a name is its
/// own form.
pub fn compared_name(name: &str) -> String {
    fn one(mut letters: impl Iterator<Item = char>, letter: char) -> char {
        match (letters.next(), letters.next()) {
            (Some(single), None) => single,
            _ => letter,
        }
    }
    if !cfg!(any(windows, target_os = "macos")) {
        return name.to_owned();
    }
    name.chars().map(|c| one(c.to_uppercase(), c)).map(|c| one(c.to_lowercase(), c)).collect()
}

/// Makes the directory entries in the directory at `path` durable: the barrier that FP.28 requires for a new file's
/// name before the active-pointer switch, and that the session store takes after every file it syncs (LP6-05).
///
/// On Windows this is `FlushFileBuffers` (std's `sync_all`) on a handle to the directory opened with
/// `FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY` and `FILE_FLAG_BACKUP_SEMANTICS`, the directory barrier that the migration
/// probe recorded on NTFS (`docs/progress/1.0/migration-probe-results.md` section 6.3); a read-only directory handle
/// cannot be flushed. Elsewhere it is `fsync` on the directory opened read-only. Whether either survives a real power
/// cut is the platform's guarantee, not a measurement here.
pub fn sync_directory(path: &Path) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.read(true);
    flushable_directory(&mut options);
    options.open(path)?.sync_all()
}

/// Whether `error`, an answer of [`sync_directory`], says that the file system has no such barrier, as a Windows network
/// share has none, and not that the barrier failed. What this means for a caller's promise is the caller's to decide.
pub fn no_directory_barrier(error: &io::Error) -> bool {
    // `ERROR_INVALID_FUNCTION` and `ERROR_NOT_SUPPORTED`; elsewhere `EINVAL`, which `fsync` gives for it.
    let codes: &[i32] = if cfg!(windows) { &[1, 50] } else { &[22] };
    error.raw_os_error().is_some_and(|code| codes.contains(&code))
}

#[cfg(windows)]
fn flushable_directory(options: &mut OpenOptions) {
    use std::os::windows::fs::OpenOptionsExt;
    // `FILE_ADD_FILE | FILE_ADD_SUBDIRECTORY`: the access a directory handle needs for `FlushFileBuffers`.
    const ADD_FILE_AND_SUBDIRECTORY: u32 = 0x2 | 0x4;
    // `FILE_FLAG_BACKUP_SEMANTICS`: required to open a directory at all.
    const BACKUP_SEMANTICS: u32 = 0x0200_0000;
    options.access_mode(ADD_FILE_AND_SUBDIRECTORY).custom_flags(BACKUP_SEMANTICS);
}

#[cfg(not(windows))]
fn flushable_directory(_: &mut OpenOptions) {}

/// The writing end of the pipe that this process inherited as the handle `number`, for its parent to read. No child of
/// this process inherits it. The caller names each handle once and uses the number no more.
///
/// Elsewhere than on Windows this always refuses: no program is started there with such a pipe.
pub fn inherited_pipe(number: usize) -> io::Result<File> {
    #[cfg(windows)]
    return if number == 0 { Err(io::ErrorKind::InvalidInput.into()) } else { ffi::inherited(number).map(File::from) };
    #[cfg(not(windows))]
    Err(io::Error::new(io::ErrorKind::Unsupported, format!("no pipe is inherited as {number} here")))
}

/// Keeps the console program that `command` starts from opening a console window of its own, and returns `command`.
///
/// On Windows a console program started by a program that has no console, such as the shell, gets a new console
/// window each time it starts. The language runtime's parent pipes its child's three streams and starts a new child
/// after every fault, so such a window would only open and close over the shell. Here the child starts with
/// `CREATE_NO_WINDOW`. Elsewhere `command` is unchanged.
pub fn no_console_window(command: &mut Command) -> &mut Command {
    hide_console_window(command);
    command
}

#[cfg(windows)]
fn hide_console_window(command: &mut Command) {
    use std::os::windows::process::CommandExt;
    // `CREATE_NO_WINDOW`: a console program runs without a console window.
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    command.creation_flags(CREATE_NO_WINDOW);
}

#[cfg(not(windows))]
fn hide_console_window(_: &mut Command) {}

#[cfg(test)]
mod tests {
    #[test]
    fn a_missing_barrier_is_no_failed_one() {
        let of = |code| super::no_directory_barrier(&std::io::Error::from_raw_os_error(code));
        let (none, failed) = if cfg!(windows) { (vec![1, 50], [5, 19, 112]) } else { (vec![22], [5, 13, 28]) };
        assert!(none.into_iter().all(of) && !failed.into_iter().any(of));
        assert!(!super::no_directory_barrier(&std::io::Error::other("a test's own")));
    }

    #[test]
    fn launch_material_is_fresh_and_sessions_have_a_user_root() {
        #[cfg(windows)]
        assert!(super::random_bytes().is_err(), "the host supplies the source on Windows");
        #[cfg(not(windows))]
        {
            let first = super::random_bytes().unwrap();
            assert!(first != super::random_bytes().unwrap());
        }
        assert!(super::sessions_root().unwrap().is_absolute());
    }

    #[test]
    fn xdg_sessions_root_ignores_empty_and_relative_values() {
        let home = std::env::temp_dir().join("c600-home");
        let fallback = home.join(".local/share");
        assert_eq!(super::resolve_xdg(Some("".into()), Some(home.clone())), Some(fallback.clone()));
        assert_eq!(super::resolve_xdg(Some("relative/data".into()), Some(home.clone())), Some(fallback.clone()));
        assert_eq!(super::resolve_xdg(None, Some(home.clone())), Some(fallback));
        let abs = std::env::temp_dir().join("c600-xdg");
        assert_eq!(super::resolve_xdg(Some(abs.as_os_str().to_os_string()), Some(home)), Some(abs));
    }

    use super::{compared_name, hold_directory, no_console_window, open_lock_file, sync_directory};
    use std::fs::{self, File};
    use std::io;
    use std::path::PathBuf;
    use std::process::{Command, Stdio};

    /// A program started without a console window still runs with its streams piped: the test binary lists its own
    /// tests to its parent. Whether a window opens is not visible here; a device run shows that.
    #[test]
    fn a_child_without_a_console_window_still_answers_through_its_pipes() {
        let mut command = Command::new(std::env::current_exe().expect("the test binary"));
        command.arg("--list").stdin(Stdio::null()).stdout(Stdio::piped()).stderr(Stdio::piped());
        let output = no_console_window(&mut command).output().expect("the child starts");
        assert!(output.status.success(), "{output:?}");
        let listed = String::from_utf8_lossy(&output.stdout);
        assert!(listed.contains("a_child_without_a_console_window_still_answers_through_its_pipes"), "{listed}");
    }

    fn directory(name: &str) -> PathBuf {
        let root = std::env::temp_dir().join(format!("c600-platform-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&root);
        fs::create_dir_all(&root).expect("a test directory");
        root
    }

    /// LP6-05: the directory barrier opens and flushes an existing directory, after a new file's name and after a
    /// replacement of one, and refuses a missing directory. On Windows this runs the flushable directory
    /// handle; only CI's Windows jobs run that branch.
    #[test]
    fn a_directory_barrier_flushes_an_existing_directory() {
        let root = directory("sync");
        sync_directory(&root).expect("an empty directory is flushed");
        fs::write(root.join("new"), b"new entry").expect("a new file");
        sync_directory(&root).expect("a new file's entry is flushed");
        fs::write(root.join("next"), b"replacement").expect("a replacement");
        fs::rename(root.join("next"), root.join("new")).expect("the replacement takes the name");
        sync_directory(&root).expect("a replaced entry is flushed");
        let missing = sync_directory(&root.join("missing")).expect_err("a missing directory");
        assert_eq!(missing.kind(), std::io::ErrorKind::NotFound);
        fs::remove_dir_all(&root).expect("the directory is removed");
    }

    /// K2 P3, P3-03: files are made, replaced, flushed and removed in a held directory as in any other. On Windows neither
    /// it nor a directory above it can be renamed or deleted until the handle is closed; elsewhere it can be, and the
    /// handle stays the directory that was opened. A file or a missing directory is not held.
    #[test]
    fn a_held_directory_keeps_its_name_on_windows() {
        let root = directory("hold");
        let (above, path) = (root.join("above"), root.join("above/held"));
        fs::create_dir_all(&path).expect("a directory");
        let held = hold_directory(&path).expect("the directory is held");
        let second = hold_directory(&path).expect("it is held twice");
        fs::write(path.join("new"), b"one").expect("a new file");
        fs::write(path.join("next"), b"two").expect("a replacement");
        fs::rename(path.join("next"), path.join("new")).expect("the replacement takes the name");
        sync_directory(&path).expect("its entries are flushed");
        fs::remove_file(path.join("new")).expect("the file is deleted");
        drop(second);
        assert_eq!(fs::remove_dir(&path).is_err(), cfg!(windows), "a held directory is deleted");
        if cfg!(windows) {
            assert!(fs::rename(&path, above.join("moved")).is_err(), "a held directory was renamed");
            assert!(fs::rename(&above, root.join("moved")).is_err(), "a directory above a held one was renamed");
            assert!(path.is_dir());
        }
        assert!(held.metadata().expect("the held directory").is_dir());
        drop(held);
        fs::rename(&above, root.join("moved")).expect("nothing is held any more");

        fs::write(root.join("file"), b"").expect("a file");
        let kind = |name: &str| hold_directory(&root.join(name)).err().map(|e| e.kind());
        assert_eq!(kind("file"), Some(std::io::ErrorKind::NotADirectory));
        assert_eq!(kind("missing"), Some(std::io::ErrorKind::NotFound));
        fs::remove_dir_all(&root).expect("the directory is removed");
    }

    /// Every character with a case, as a file's name: when the file system of this machine takes a name for one that is
    /// there, the two have one form.
    #[test]
    fn names_that_the_file_system_joins_have_one_form() {
        let folder = directory("compared-names");
        let cased = |c: &char| c.to_uppercase().ne([*c]) || c.to_lowercase().ne([*c]);
        let mut forms = std::collections::BTreeSet::new();
        for letter in ('\u{80}'..='\u{ffff}').chain('A'..='z').filter(cased) {
            let (name, form) = (letter.to_string(), compared_name(&letter.to_string()));
            match File::create_new(folder.join(&name)) {
                Ok(_) => _ = forms.insert(form),
                Err(e) if e.kind() == io::ErrorKind::AlreadyExists => {
                    assert!(forms.contains(&form), "`{name}` (U+{:04X}) is another file's name", u32::from(letter));
                }
                Err(e) => panic!("U+{:04X}: {e}", u32::from(letter)),
            }
        }
        assert_eq!(compared_name("Dir-é.6CS") == compared_name("dir-É.6cs"), cfg!(any(windows, target_os = "macos")));
        assert_ne!(compared_name("a.6cs"), compared_name("b.6cs"));
        fs::remove_dir_all(&folder).expect("the directory is removed");
    }

    #[test]
    fn a_missing_lock_file_is_created_only_when_asked() {
        let root = directory("create");
        let path = root.join("lock");
        assert_eq!(open_lock_file(&path, false).err().map(|e| e.kind()), Some(std::io::ErrorKind::NotFound));
        assert!(!path.exists());
        drop(open_lock_file(&path, true).expect("the lock file is created"));
        assert_eq!(fs::read(&path).expect("the lock file is read"), b"");
        drop(open_lock_file(&path, false).expect("the lock file opens"));
        fs::remove_dir_all(&root).expect("the directory is removed");
    }

    /// While a handle is open, a second open succeeds and its lock is refused; on Windows the file can be neither
    /// deleted nor renamed, and once the handle is closed it can.
    #[test]
    fn a_held_lock_file_keeps_its_name_on_windows() {
        let root = directory("held");
        let path = root.join("lock");
        let held = open_lock_file(&path, true).expect("the lock file is created");
        held.try_lock().expect("the lock is taken");
        let second = open_lock_file(&path, false).expect("a second handle opens");
        assert!(second.try_lock().is_err(), "a second handle took a held lock");
        drop(second);
        if cfg!(windows) {
            assert!(fs::remove_file(&path).is_err(), "a held lock file was deleted");
            assert!(fs::rename(&path, root.join("lock.old")).is_err(), "a held lock file was renamed");
            assert!(path.exists());
        }
        drop(held);
        fs::rename(&path, root.join("lock.old")).expect("a closed lock file is renamed");
        fs::remove_file(root.join("lock.old")).expect("a closed lock file is deleted");
        fs::remove_dir_all(&root).expect("the directory is removed");
    }
}
