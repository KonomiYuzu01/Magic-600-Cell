//! The pictures of the notebooks whose texts a backup carries (package P7-H1). A notebook without a file has them in the
//! session's own files alone, each under its digest ([`FOLDER`]), and there they lie again after a restore.
//!
//! The solve goes first: a picture that is not there whole, or for which the limits leave no room, stays out and stops no
//! backup. The manifest says [`LEFT_OUT`] then, as it does for the pictures that lie beside a notebook's own file. No
//! backup lacks a picture that one of its texts names and is silent about it.
//!
//! The manifest of a backup with a notebook is of version 3, which an earlier build names as such. Every other one stays at
//! 2.
use super::*;
use c600_command::DocumentKind;
use c600_editor::notebook::{self, Body, MAX_PICTURE_BYTES};

pub(super) const ROLE: &str = "pictures";
pub(super) const FOLDER: &str = "saves/pictures";
pub(super) const LEFT_OUT: &str = "pictures that a notebook names";

/// The digests of the pictures that these texts name. A text that is no notebook names none.
pub(super) fn named<'t>(texts: impl Iterator<Item = (&'t str, &'t [u8])>) -> BTreeSet<String> {
    let mut named = BTreeSet::new();
    for (_, contents) in texts.filter(|(kind, _)| *kind == DocumentKind::Notebook.name()) {
        let Ok(book) = notebook::read(contents) else { continue };
        named.extend(book.cells().iter().filter_map(|cell| match &cell.body {
            Body::Picture { sha256, .. } => Some(sha256.clone()),
            _ => None,
        }));
    }
    named
}
pub(super) fn named_in(tabs: &[Tab]) -> BTreeSet<String> {
    named(tabs.iter().map(|tab| (tab.kind.name(), &tab.contents[..])))
}

pub(super) fn has_notebook(log: &c600_log::Log) -> bool {
    log.documents.iter().any(|doc| doc.kind == DocumentKind::Notebook.name())
}

/// The digests of the pictures that the backup with this `manifest` has.
pub(crate) fn pictures_in(manifest: &Json) -> BTreeSet<String> {
    let Some(Json::List(members)) = manifest.get("payload").and_then(|payload| payload.get("members")) else {
        return BTreeSet::new();
    };
    let pictures = members.iter().filter(|member| member.get("role").and_then(Json::as_text) == Some(ROLE));
    pictures.filter_map(|one| sha_of(one.get("blob")?.get("decoded")?).map(str::to_owned)).collect()
}

/// What the members of a backup take before its pictures.
pub(super) struct Used {
    pub members: u64,
    pub stored: u64,
    pub decoded: u64,
}
impl Used {
    /// Takes a picture of `size` bytes in, if every limit allows it beside what is there and a manifest of `actions`.
    fn admits(&mut self, b: &Backup<'_>, actions: u64, size: u64) -> bool {
        let packed = codec::stored_size(size);
        let next = Used {
            members: self.members + 1,
            stored: self.stored + packed + zip::overhead(&"x".repeat(72)),
            decoded: self.decoded + size,
        };
        let manifest = Backup::manifest_room(next.members, actions);
        let rows = [
            ("record_decoded", size),
            ("record_stored", packed),
            ("bundle_members", next.members),
            ("bundle_stored", next.stored + manifest),
            ("bundle_decoded", next.decoded + manifest),
        ];
        let fits = rows.into_iter().all(|(row, n)| n <= b.limit(row));
        if fits {
            *self = next;
        }
        fits
    }
}

/// Takes a picture in: its place among them, its size and, but for a measure, its bytes.
type Take<'t> = dyn FnMut(u64, u64, &[u8], &mut Job<'_>) -> Result<()> + 't;

impl Source<'_> {
    /// The picture with this digest, whole, or `None`. A measure (`whole` is false) goes by its size alone, since it is made
    /// again at every change: so it counts a picture that was damaged, which the writer leaves out.
    fn picture(&self, b: &Backup<'_>, sha256: &str, whole: bool) -> Option<(u64, Vec<u8>)> {
        let mut file = self.files.open(&format!("{FOLDER}/{sha256}"), b.disk.single()).ok()?;
        let size = file.seek(SeekFrom::End(0)).ok().filter(|size| (1..=MAX_PICTURE_BYTES).contains(size))?;
        let bytes = if whole { slice(&mut *file, 0, size as usize).ok()? } else { Vec::new() };
        (!whole || sha256_hex(&bytes) == sha256).then_some((size, bytes))
    }
    /// The bytes of a picture that the plan has.
    pub(super) fn planned_picture(&self, b: &Backup<'_>, sha256: &str) -> Result<Vec<u8>> {
        let found = self.picture(b, sha256, true).map(|(_, bytes)| bytes);
        found.ok_or_else(|| Error::new(DIGEST, "a picture changed during backup"))
    }
    /// Gives `take` each picture that goes into the backup, in one order for the measure and the writer, and says what
    /// stays out.
    pub(super) fn pictures(
        &self,
        b: &Backup<'_>,
        (mut used, actions, whole): (Used, u64, bool),
        disclosure: &mut Disclosure,
        job: &mut Job<'_>,
        take: &mut Take<'_>,
    ) -> Result<()> {
        let mut index = 0;
        for sha256 in &self.named {
            job.check()?;
            let found = if self.with_pictures { self.picture(b, sha256, whole) } else { None };
            let Some((size, bytes)) = found.filter(|(size, _)| used.admits(b, actions, *size)) else {
                disclosure.omitted.insert(LEFT_OUT.into());
                continue;
            };
            take(index, size, &bytes, job)?;
            index += 1;
        }
        match self.files.names(FOLDER) {
            Ok(names) => names
                .into_iter()
                .filter(|name| !self.named.contains(name))
                .for_each(|name| disclosure.omit(format!("{FOLDER}/{name}"))),
            Err(e) if e.kind() == io::ErrorKind::NotFound => {}
            Err(_) => disclosure.omit(FOLDER.into()),
        }
        Ok(())
    }
}
