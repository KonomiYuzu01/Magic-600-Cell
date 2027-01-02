//! A small file beside the solver's settings to which programs only add: the passed levels ([`crate::marks`]) and what of
//! the lessons was used and made ([`crate::uses`]).
//!
//! - **Reading** is a look at the whole small file each time, so that two program windows see what the other one added.
//! - **Writing** is on the caller's thread, under the file's own lock: the file is read again, the change is made to what
//!   stands there, and a synced temporary file takes its place by one rename. So two windows lose nothing of each other, and
//!   a crash leaves the old content or the new one. A change is never there in part.
//! - **A damaged file** is set aside beside a new one. One that does not read at the moment, and one of a later version,
//!   stays as it is, and the write says why.

use std::fs;
use std::io::{self, ErrorKind};
use std::path::{Path, PathBuf};
use std::thread;
use std::time::{Duration, Instant};

use c600_kernel::json::{self, Value};
use c600_platform::sync_directory;

use crate::file::{create_temp, over, read, set_aside_locked, write_and_sync, FolderLock};
use crate::read::Reason;

/// How long a write waits for the lock. The caller may be the one that draws, and the next look tries again.
const PATIENCE: Duration = Duration::from_millis(200);
const STEP: Duration = Duration::from_millis(5);

/// What such a file is called and how it is told from another.
pub(crate) struct Name {
    pub file: &'static str,
    pub lock: &'static str,
    /// The beginning of the names that it is set aside under, and of a temporary one.
    pub stem: &'static str,
    pub temp: &'static str,
    pub format: &'static str,
    pub version: i64,
}

/// The content of such a file. Nothing stands for what no file holds.
pub(crate) trait Content: Clone + Default + PartialEq {
    const NAME: Name;
    /// Reads the fields beside `format` and `version`, all of them and no others.
    fn read(fields: &[(&str, &Value)]) -> Option<Self>;
    fn fields(&self) -> Vec<(&'static str, Value)>;
}

pub(crate) enum Look<T> {
    None,
    Whole(T),
    Damaged,
    /// Nothing may be written over it, and this is why.
    Kept(String),
}

pub(crate) fn look<T: Content>(folder: &Path) -> Look<T> {
    match read(&path::<T>(folder)) {
        Ok(None) => Look::None,
        Ok(Some(bytes)) => parse(&bytes),
        Err(fault) if fault.reason == Reason::Unreadable => Look::Kept(format!("it cannot be read: {}", fault.message)),
        Err(_) => Look::Damaged,
    }
}

fn path<T: Content>(folder: &Path) -> PathBuf {
    folder.join(T::NAME.file)
}

fn parse<T: Content>(bytes: &[u8]) -> Look<T> {
    let Ok(file) = json::parse(bytes) else { return Look::Damaged };
    let version = file.get("version").and_then(Value::as_i64);
    let of = file.get("format").and_then(Value::as_str);
    if of != Some(T::NAME.format) || version.is_none_or(|version| version < T::NAME.version) {
        return Look::Damaged;
    }
    if version > Some(T::NAME.version) {
        return Look::Kept("it is from a later version of the program".to_owned());
    }
    let fields = file.as_object().into_iter().flatten();
    let fields =
        fields.map(|(name, value)| (name.as_str(), value)).filter(|(name, _)| !["format", "version"].contains(name));
    T::read(&fields.collect::<Vec<_>>()).map_or(Look::Damaged, Look::Whole)
}

fn bytes<T: Content>(content: &T) -> Vec<u8> {
    let mut fields = content.fields();
    fields.extend([("format", Value::String(T::NAME.format.to_owned())), ("version", Value::Int(T::NAME.version))]);
    Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect()).canonical().into()
}

/// The steps of a write, in order.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum WriteStep {
    MakeFolder,
    Lock,
    SetAside,
    WriteTemp,
    /// The one moment at which the new content is there.
    Publish,
    SyncFolder,
}

pub(crate) type Hook<'a> = &'a mut dyn FnMut(WriteStep) -> io::Result<()>;

/// Makes `change` to what stands in `folder`, or to `known`, which this program knows of it, where the file is damaged or
/// gone. Gives all that stands there then, and the new name of a damaged file. A change that changes nothing writes nothing.
pub(crate) fn write<T: Content>(
    folder: &Path,
    known: &T,
    change: impl Fn(&mut T),
    hook: Hook,
) -> Result<(T, Option<String>), String> {
    let failed = |error: io::Error| error.kind().to_string();
    hook(WriteStep::MakeFolder).and_then(|()| fs::create_dir_all(folder)).map_err(failed)?;
    let deadline = Instant::now() + PATIENCE;
    hook(WriteStep::Lock).map_err(failed)?;
    let _guard = loop {
        match FolderLock::try_acquire(folder, T::NAME.lock) {
            Ok(guard) => break guard,
            Err(error) if over(folder, deadline) => {
                let busy = error.kind() == ErrorKind::WouldBlock;
                return Err(if busy { "another program window holds its lock".to_owned() } else { failed(error) });
            }
            Err(_) => thread::sleep(STEP),
        }
    };
    let (stand, aside) = match look(folder) {
        Look::None => (None, None),
        Look::Whole(stand) => (Some(stand), None),
        Look::Kept(why) => return Err(why),
        Look::Damaged => {
            hook(WriteStep::SetAside).map_err(failed)?;
            let aside = set_aside_locked(folder, T::NAME.file, T::NAME.stem, &mut |_| Ok(()));
            (None, Some(aside.ok_or("the damaged one could not be renamed")?))
        }
    };
    let mut all = stand.as_ref().unwrap_or(known).clone();
    change(&mut all);
    if aside.is_none() && all == stand.unwrap_or_default() {
        return Ok((all, None));
    }
    let mut temp = create_temp(folder, T::NAME.temp).map_err(failed)?;
    hook(WriteStep::WriteTemp).map_err(failed)?;
    write_and_sync(&mut temp, &bytes(&all)).map_err(failed)?;
    hook(WriteStep::Publish).and_then(|()| temp.persist_as(&path::<T>(folder))).map_err(failed)?;
    // The new content is there. That the folder did not sync only means that a power cut may take it back.
    let _ = hook(WriteStep::SyncFolder).and_then(|()| sync_directory(folder));
    Ok((all, aside))
}
