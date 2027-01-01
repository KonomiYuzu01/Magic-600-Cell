//! The solver's own scripts in a practice copy (wiring round 2, W4): the files of the box, the versions that are active, and
//! whose each text is.
//!
//! - **The files** are the copy's own ([`c600_session::documents::COPIED`]), byte for byte, under the names that they have in
//!   the solve. So a name means the same script in both, and what is saved in the copy is not in the solver's file.
//! - **Whose a text is** goes along as the record of the solve knows it ([`c600_overlay::Known::copied`]), which also names the
//!   account: a folder that comes from somebody else says nothing of that. When the record does not read, no script comes,
//!   since each would be a stranger's in the copy.
//! - **The versions that are active** are what the window keeps in [`VERSIONS`]. The program checks each anew before it is
//!   active in the copy, as it does at every opening of the solve.
//!
//! The worker that makes the copy reads and writes all of it. The window's thread gives only what names it ([`Scripts`]).

use std::collections::{BTreeMap, BTreeSet};
use std::fs::File;
use std::io::{ErrorKind, Read};
use std::path::{Path, PathBuf};

use c600_command::things::Things;
use c600_digest::sha256_hex;
use c600_kernel::json::{self, Value};
use c600_overlay::{account_name, Came, Known, RECORD};
use c600_platform::compared_name;
use c600_session::documents::{Files, Folders, COPIED};
use c600_session::Fresh;

use super::super::{fail, text, Ground};
use super::Told;
use crate::overlay::practice::Count;
use crate::programs::Bench;
use crate::Failure;

/// The window's file with the versions that are active in a solve and the values of their controls. The host reads nothing in
/// it but how many there are.
const VERSIONS: &str = "scripts.json";
/// How the answer calls an active version.
const ACTIVE: &str = "active_script";
/// The largest file that is a script, and the largest [`VERSIONS`].
const MOST: usize = 16 << 20;

/// The bytes of [`VERSIONS`], and how many active versions and named values of controls are in it.
struct Versions {
    bytes: Vec<u8>,
    active: usize,
    values: usize,
}

impl Versions {
    fn counts(&self) -> [Count; 2] {
        [(ACTIVE, self.active), ("control_values", self.values)]
    }
}

/// The scripts of a solve as they stood at the request.
pub(in crate::lifecycle) struct Scripts {
    /// The folders of its documents, or why there are none.
    pub(in crate::lifecycle) folders: Result<Folders, String>,
    /// What the host knows of its texts, and their record.
    pub(in crate::lifecycle) bench: Bench,
    pub(in crate::lifecycle) texts: Option<Known>,
    /// The folder of the account's customisations, by which the copy tells whose it is.
    pub(in crate::lifecycle) account: Option<PathBuf>,
    pub(in crate::lifecycle) solve: PathBuf,
    /// The open scripts with a text that no file has for certain: the name of the file, or the name of an untitled one.
    pub(in crate::lifecycle) unsaved: Vec<(bool, String)>,
}

impl Scripts {
    /// Writes the scripts in the box of `things` into `fresh` and gives those that stay, each with the reason. `told` gets
    /// what the answer says of the versions and of the texts that have no file. It ends before the next file,
    /// which may lie on a drive that answers slowly, once the opening on `ground` is stopped.
    pub(super) fn write(
        &self,
        ground: &Ground,
        fresh: &Fresh,
        things: &Things,
        told: &mut Told,
    ) -> Result<Things, Failure> {
        let boxed: Vec<&str> = things.scripts().collect();
        let (versions, mut stay) = (self.versions(), BTreeMap::new());
        // Before a file is copied that would be nobody's.
        match self.record(&[]) {
            Ok(_) => {
                let texts = self.files(ground, fresh, &boxed, &mut stay)?;
                match versions {
                    Ok(None) => {}
                    Ok(Some(versions)) => {
                        fresh.file(VERSIONS, &versions.bytes).map_err(fail)?;
                        versions.counts().into_iter().for_each(|count| told.kind(count, true));
                    }
                    Err(why) => told.stays(ACTIVE, 0, Vec::new(), "unusable", &why),
                }
                // A text that was saved meanwhile is told of by now.
                let held = texts.into_iter().filter_map(|digest| self.bench.met(&digest).map(|came| (digest, came)));
                let record = self.record(&held.collect::<Vec<_>>()).map_err(fail)?;
                fresh.file(RECORD, record.as_bytes()).map_err(fail)?;
            }
            Err(why) => {
                stay.extend(boxed.iter().map(|name| ((*name).to_owned(), why.clone())));
                self.leave_versions(versions, "unusable", &why, told);
            }
        }
        let things = things.without(&stay);
        self.tell_unsaved(&things, told);
        Ok(things)
    }

    /// What the answer says when the solver leaves the scripts behind.
    pub(super) fn leave(&self, told: &mut Told) {
        self.leave_versions(self.versions(), "left_out", "it was left out", told);
        told.kind(("untitled_script", self.unsaved.iter().filter(|(file, _)| !file).count()), false);
    }

    fn leave_versions(&self, versions: Result<Option<Versions>, String>, reason: &str, why: &str, told: &mut Told) {
        match versions {
            Ok(versions) => {
                for (kind, count) in versions.iter().flat_map(Versions::counts).filter(|(_, count)| *count > 0) {
                    told.stays(kind, count, Vec::new(), reason, why);
                }
            }
            Err(why) => told.stays(ACTIVE, 0, Vec::new(), "unusable", &why),
        }
    }

    /// The record for the copy, with what the solve knows of each text, `held` among them.
    fn record(&self, held: &[(String, Came)]) -> Result<String, String> {
        let nobody = || "nothing tells here whose a script is".to_owned();
        let (texts, account) = self.texts.as_ref().zip(self.account.as_deref()).ok_or_else(nobody)?;
        let unread = |why: String| format!("nothing tells now whose a script is ({why})");
        texts.copied(&account_name(account).map_err(unread)?, held).map_err(unread)
    }

    /// Copies the file of each script in `boxed`, and gives the digests of their texts. One that does not read, or whose name
    /// the copy's folder takes for that of another one, goes to `stay`. That the copy cannot be written is no such reason:
    /// nothing is left half made.
    fn files(
        &self,
        ground: &Ground,
        fresh: &Fresh,
        boxed: &[&str],
        stay: &mut BTreeMap<String, String>,
    ) -> Result<Vec<String>, Failure> {
        let (mut made, mut names, mut texts) = (BTreeSet::new(), BTreeMap::new(), Vec::new());
        for (n, &name) in boxed.iter().enumerate() {
            if !ground.script(n) {
                return Err(fail("the copy was stopped"));
            }
            let text = match self.read(name) {
                Ok(text) => text,
                Err(why) => {
                    stay.insert(name.to_owned(), why);
                    continue;
                }
            };
            let parts: Vec<&str> = name.split('/').collect();
            // Every folder on the way counts too: of two that differ for the solve alone, the second would be in the first.
            let paths = (1..=parts.len()).map(|n| parts[..n].join("/"));
            let taken = |path: &String| names.get(&compared_name(path)).is_some_and(|had| had != path);
            if paths.clone().any(|path| taken(&path)) {
                stay.insert(
                    name.to_owned(),
                    "the folder of the copy takes its name for that of another file".to_owned(),
                );
                continue;
            }
            for path in paths {
                names.insert(compared_name(&path), path);
            }
            for n in 0..parts.len() {
                let folder = [&[COPIED], &parts[..n]].concat().join("/");
                if made.insert(folder.clone()) {
                    fresh.folder(&folder).map_err(fail)?;
                }
            }
            fresh.file(&format!("{COPIED}/{name}"), &text).map_err(fail)?;
            texts.push(sha256_hex(&text));
        }
        Ok(texts)
    }

    /// The bytes of the script `name`, or the reason of its kind why it stays.
    fn read(&self, name: &str) -> Result<Vec<u8>, String> {
        let folders = self.folders.as_ref().map_err(Clone::clone)?;
        folders.read_most(name, MOST).map_err(|error| {
            let why = match error.code {
                c600_command::code::NOT_GRANTED => "its folder is not open and is not where it was",
                _ if folders.exists(name) == Ok(false) => "its file is not there",
                _ => "its file does not read",
            };
            why.to_owned()
        })
    }

    /// The window's file with the active versions; `None` when it has none.
    fn versions(&self) -> Result<Option<Versions>, String> {
        let unread = |kind: ErrorKind| format!("the program's list of the active versions does not read ({kind})");
        let file = match File::open(self.solve.join(VERSIONS)) {
            Err(error) if error.kind() == ErrorKind::NotFound => return Ok(None),
            file => file.map_err(|error| unread(error.kind()))?,
        };
        let mut bytes = Vec::new();
        file.take(MOST as u64 + 1).read_to_end(&mut bytes).map_err(|error| unread(error.kind()))?;
        let listed = json::parse(&bytes).ok().filter(|_| bytes.len() <= MOST);
        let counted = listed.as_ref().and_then(|listed| {
            let sets = listed.get("sets")?.as_object()?.values();
            Some((
                listed.get("active")?.as_array()?.len(),
                sets.filter_map(Value::as_array).map(|sets| sets.len()).sum(),
            ))
        });
        let (active, values) = counted.ok_or("the program's list of the active versions is damaged")?;
        Ok(Some(Versions { bytes, active, values }))
    }

    /// The copy has each script of `came` as its file is, and no text that has none.
    fn tell_unsaved(&self, came: &Things, told: &mut Told) {
        let came: BTreeSet<&str> = came.scripts().collect();
        for (filed, kind, why) in [
            (true, "unsaved_script", "the copy has the script as it was saved: the changes since stay in the solve"),
            (false, "untitled_script", "it has no file yet, so it stays in the solve"),
        ] {
            let those = self.unsaved.iter().filter(|(file, name)| *file == filed && (!file || came.contains(&**name)));
            let names: Vec<_> = those.map(|(_, name)| text(name)).collect();
            if !names.is_empty() {
                told.stays(kind, names.len(), names, "of_the_solve", why);
            }
        }
    }
}

/// Whether the practice copy in `solve` has the file of each script in the box of `things`.
pub(in crate::lifecycle) fn there(solve: &Path, things: &Things) -> bool {
    things.scripts().all(|name| solve.join(COPIED).join(name).is_file())
}
