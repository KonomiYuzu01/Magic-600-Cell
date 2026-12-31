//! What the solver agreed to of a package of another author (ADR-D01.32): one file for each text, `modules/consents/<digest>.json`,
//! where the digest is the one of the text alone. Every version of that text holds by it, and no other text does.
//!
//! - **The file** is one line that names the archive, the text, what the package says of itself, what it may ask for and the
//!   two times, and a second line with the digest of the first. One that is cut, damaged or from another folder is no consent.
//! - **A consent that was taken back** keeps its file with the time, so that the text is still known as one that the solver
//!   does not let run. [`Archive::agree`] writes it anew.
//! - **Writing** is under the overlay's lock, synced under another name and renamed once: a stop leaves the state before or
//!   the one after.
//! - What a consent lets run is the host's to say; here it is only kept. A program from before the consents does not look into
//!   the folder.

use super::*;

/// The folder in [`MODULES`] that has the consents.
pub const CONSENTS: &str = "consents";
/// The most consents, those that were taken back too.
pub const MAX_CONSENTS: usize = 4096;
const CONSENT_FORMAT: &str = "magic600-consent";

/// What the solver agreed to, and when, in seconds since 1970.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Consent {
    /// The SHA-256 of the text that it is for.
    pub digest: String,
    /// What the package says of itself.
    pub id: String,
    pub title: String,
    pub author: String,
    /// What the text may ask for.
    pub words: BTreeSet<String>,
    pub agreed: i64,
    /// When the solver took it back. It holds for nothing from then on.
    pub withdrawn: Option<i64>,
}

/// Each consent of the archive by the digest of its text, or why its file is none.
pub type Consents = BTreeMap<String, Result<Consent, String>>;

/// What stands at the place of a consent.
enum Paper {
    Missing,
    Whole(Consent),
    /// No consent of this archive, and a new one may take its place.
    Damaged(String),
    /// Something that this program cannot judge now, and that stays.
    Bad(String),
}

fn consent_bytes(archive: &str, consent: &Consent) -> Vec<u8> {
    let text = |text: &str| Value::String(text.to_owned());
    let line = json::object([
        ("agreed", Value::Int(consent.agreed)),
        ("archive", text(archive)),
        ("author", text(&consent.author)),
        ("digest", text(&consent.digest)),
        ("format", text(CONSENT_FORMAT)),
        ("id", text(&consent.id)),
        ("title", text(&consent.title)),
        ("version", Value::Int(VERSION)),
        ("withdrawn", consent.withdrawn.map_or(Value::Null, Value::Int)),
        ("words", Value::Array(consent.words.iter().map(|word| text(word)).collect())),
    ])
    .canonical()
        + "\n";
    let digest = sha256_hex(line.as_bytes());
    (line + &digest + "\n").into_bytes()
}

/// The archive and the consent of `file`, when it is what [`consent_bytes`] gives for them.
fn parse_consent(file: &[u8]) -> Option<(String, Consent)> {
    let end = file.iter().position(|byte| *byte == b'\n')?;
    let line = json::parse(&file[..end]).ok()?;
    let word = |name: &str| Some(line.get(name)?.as_str()?.to_owned());
    let words = line.get("words")?.as_array()?.iter();
    let consent = Consent {
        digest: word("digest")?,
        id: word("id")?,
        title: word("title")?,
        author: word("author")?,
        words: words.map(|word| word.as_str().map(str::to_owned)).collect::<Option<_>>()?,
        agreed: line.get("agreed")?.as_i64()?,
        withdrawn: match line.get("withdrawn")? {
            Value::Null => None,
            at => Some(at.as_i64()?),
        },
    };
    let archive = word("archive")?;
    // Writing it again finds every other field, order and space, and the second line.
    (consent_bytes(&archive, &consent) == file).then_some((archive, consent))
}

/// Whether `file` says that a later version of the program wrote it.
fn is_later(file: &[u8]) -> bool {
    let line = file.split(|byte| *byte == b'\n').next().and_then(|line| json::parse(line).ok());
    let version = line.and_then(|line| {
        let ours = line.get("format")?.as_str() == Some(CONSENT_FORMAT);
        line.get("version")?.as_i64().filter(|_| ours)
    });
    version.is_some_and(|version| version > VERSION)
}

impl Archive {
    fn papers(&self) -> PathBuf {
        self.modules().join(CONSENTS)
    }

    fn paper(&self, digest: &str) -> Paper {
        let name = format!("{MODULES}/{CONSENTS}/{digest}.json");
        let bad = |why: String| Paper::Bad(format!("{name} {why}"));
        if !is_sha256_hex(digest) {
            return Paper::Bad("the digest of the package is not a SHA-256 digest".to_owned());
        }
        if self.stop.load(Ordering::Relaxed) {
            return bad("was not read, since the program is closing".to_owned());
        }
        // Neither a folder nor the file is a link to another place.
        let path = self.papers().join(format!("{digest}.json"));
        let folders = [self.modules(), self.papers()].map(|folder| (folder, fs::Metadata::is_dir as fn(&_) -> bool));
        for (path, is) in folders.into_iter().chain([(path.clone(), fs::Metadata::is_file as fn(&_) -> bool)]) {
            match fs::symlink_metadata(path) {
                Ok(meta) if is(&meta) => {}
                Ok(_) => return bad("is not a file of the archive".to_owned()),
                Err(error) if error.kind() == ErrorKind::NotFound => return Paper::Missing,
                Err(error) => return bad(format!("cannot be read ({})", error.kind())),
            }
        }
        let file = match read(&path) {
            Ok(Some(file)) => file,
            Ok(None) => return Paper::Missing,
            Err(fault) if fault.reason == Reason::Unreadable => return bad(format!("cannot be read ({fault})")),
            Err(_) => return Paper::Damaged(format!("{name} is damaged")),
        };
        if is_later(&file) {
            return bad("was written by a later version of the program".to_owned());
        }
        let Some((archive, consent)) = parse_consent(&file).filter(|(_, consent)| consent.digest == digest) else {
            return Paper::Damaged(format!("{name} is damaged"));
        };
        match self.identity() {
            Ok(Name::Known(id)) if id == archive => Paper::Whole(consent),
            Ok(Name::Known(_)) => Paper::Damaged(format!("{name} comes from another folder")),
            Ok(Name::Lost(what)) => bad(format!("does not count while {MODULES}/{IDENTITY} is {what}")),
            Err(why) => Paper::Bad(why),
        }
    }

    /// The consent for the text with `digest`, also one that was taken back; `None` when there never was one.
    pub fn consent(&self, digest: &str) -> Result<Option<Consent>, String> {
        match self.paper(digest) {
            Paper::Missing => Ok(None),
            Paper::Whole(consent) => Ok(Some(consent)),
            Paper::Damaged(why) | Paper::Bad(why) => Err(why),
        }
    }

    /// Every consent, those that were taken back too, each file checked. It takes no lock and changes nothing.
    pub fn consents(&self) -> Result<Consents, String> {
        let there = files(&self.papers());
        let there = there.map_err(|error| format!("your consents cannot be listed: {}", error.kind()))?;
        let digests =
            there.iter().filter_map(|(name, _)| name.strip_suffix(".json").filter(|name| is_sha256_hex(name)));
        // One that goes between the list and the look is as one that never was.
        Ok(digests.filter_map(|digest| Some((digest.to_owned(), self.consent(digest).transpose()?))).collect())
    }

    /// Writes down that the solver agrees to `consent` now, in the place of an earlier one for the same text: its two times are
    /// not looked at. The answer is what the solver is told beside it. A refusal leaves what was there.
    pub fn agree(&self, consent: &Consent) -> Result<Vec<String>, String> {
        self.agree_with_hook(consent, &mut |_| Ok(()))
    }

    /// As [`Archive::agree`], invoking `hook` before each [`KeepStep`].
    pub fn agree_with_hook(
        &self,
        consent: &Consent,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<Vec<String>, String> {
        let consent = Consent { agreed: seconds(), withdrawn: None, ..consent.clone() };
        let mut told = Vec::new();
        let written = self.begin(hook).and_then(|guard| {
            let archive = self.named(&mut told, hook)?;
            match self.paper(&consent.digest) {
                Paper::Bad(why) => return Err(why),
                Paper::Damaged(why) => told.push(format!("{why}; the new consent takes its place")),
                Paper::Whole(_) => {}
                Paper::Missing => {
                    if files(&self.papers()).map_err(|error| error.kind().to_string())?.len() >= MAX_CONSENTS {
                        return Err(format!("the archive holds up to {MAX_CONSENTS} consents"));
                    }
                }
            }
            let risk = self.publish(&archive, &consent, hook)?;
            drop(guard);
            Ok(risk)
        });
        match written {
            Ok(risk) => {
                told.extend(
                    risk.map(|why| format!("your consent was written down, but may not survive a power cut ({why})")),
                );
                Ok(told)
            }
            Err(why) => Err(stopped(&format!("your consent was not written down: {why}"), &told)),
        }
    }

    /// Takes the consent for the text with `digest` back, now. One that was taken back stays so with its time. The answer is
    /// what the solver is told beside it. After a refusal the consent on the disk is as it was.
    pub fn withdraw(&self, digest: &str) -> Result<Vec<String>, String> {
        self.withdraw_with_hook(digest, &mut |_| Ok(()))
    }

    /// As [`Archive::withdraw`], invoking `hook` before each [`KeepStep`].
    pub fn withdraw_with_hook(
        &self,
        digest: &str,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<Vec<String>, String> {
        let refused = |why: String| format!("your consent was not taken back: {why}");
        let _guard = self.begin(hook).map_err(refused)?;
        let consent = match self.paper(digest) {
            Paper::Whole(consent) if consent.withdrawn.is_some() => return Ok(Vec::new()),
            Paper::Whole(consent) => Consent { withdrawn: Some(seconds()), ..consent },
            Paper::Missing => return Err("you never agreed to this package".to_owned()),
            Paper::Damaged(why) => return Err(refused(format!("{why}, so it holds for nothing already"))),
            Paper::Bad(why) => return Err(refused(why)),
        };
        let archive = self.known().map_err(refused)?;
        let risk = self.publish(&archive, &consent, hook).map_err(refused)?;
        Ok(risk
            .map(|why| format!("your consent was taken back, but may come again after a power cut ({why})"))
            .into_iter()
            .collect())
    }

    /// Writes `consent`; the caller holds the lock. A refusal has changed nothing; once the file has its name, the answer is
    /// why it may not survive a power cut, if so.
    fn publish(
        &self,
        archive: &str,
        consent: &Consent,
        hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
    ) -> Result<Option<String>, String> {
        let (folder, file) = (self.papers(), consent_bytes(archive, consent));
        let is = parse_consent(&file).is_some_and(|(_, read)| read == *consent);
        if !is || file.len() as u64 > MAX_BYTES {
            return Err("what the package says of itself has not the form of the archive".to_owned());
        }
        if self.stop.load(Ordering::Relaxed) {
            return Err("the program is closing".to_owned());
        }
        let mut write = || {
            hook(KeepStep::MakeFolder).and_then(|()| fs::create_dir_all(&folder))?;
            // What a stop left of an earlier write, as in [`Archive::begin`].
            for (name, _) in files(&folder)?.iter().filter(|(name, _)| is_left(name)) {
                fs::remove_file(folder.join(name))?;
            }
            let mut temp = create_temp(&folder, "own")?;
            hook(KeepStep::WriteTemp)?;
            write_and_sync(&mut temp, &file)?;
            hook(KeepStep::Publish)?;
            temp.persist_as(&folder.join(format!("{}.json", consent.digest)))
        };
        write().map_err(|error: io::Error| error.kind().to_string())?;
        let safe = hook(KeepStep::SyncModules).and_then(|()| sync_directory(&folder));
        Ok(safe.and_then(|()| sync_directory(&self.modules())).err().map(|error| error.kind().to_string()))
    }
}
