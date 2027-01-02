//! The texts while the program runs: what an exit keeps in the solve's own folder ([`generation`]) is written there while
//! the solver types, so that a crash or a power cut takes the last seconds and no more. It is one writer for every kind of
//! document: it knows the open documents only as the exit does, by [`DocumentStore::snapshot`], and a new kind hangs onto it
//! by being a document.
//!
//! [`Keeping`] is one look and, where something changed, one writing. [`Keeper`] does it on a thread of its own ([`Pace`]):
//! once the documents rest, at the latest some seconds after the first change that is not kept, at once when a text that is
//! kept is over ([`ended`]), and at once when somebody asks ([`Bell::ask`]): before a program runs, and when the window is
//! left.
//!
//! What must never happen (`tests/keeper.rs` has each by its number):
//!
//! 1. A kill takes more than the last seconds, or a kill during a writing takes the one before. A writing is a new file and
//!    then the one rename that an exit has, and the file before stays until the next one stands.
//! 2. A writing holds up the typing, the window or a turn, or is made for nothing. The store is held for a copy of references
//!    and never for the disk, and what is written is compared first with what stands.
//! 3. It touches a file of the solver's, or changes what the window shows: the marks, the question of the close, an undo. It
//!    writes in the solve's folder alone and changes no document.
//! 4. A text that is over comes back: thrown away, closed, saved, saved under another name, or given up for its file's. Or a
//!    document that went to another file comes back with the one before, and the next save writes over that. None of these
//!    acts tells the keeper: it compares what is selected with what is open, and so misses none. Where the program
//!    ends between a save and this writing, the older text does not stand over the newer file: the next opening finds other
//!    bytes there than the text rests on, and the solver chooses ([`links`]).
//! 5. An older writing follows a newer one or the exit's, or a text comes into another solve. A writing has the session's turn,
//!    as a save and an exit do, and gives it up between two steps as soon as one of them waits ([`Queue::is_awaited`]). It
//!    holds the store weakly, writes only into the folder of the store that it read, and is over when [`Keeper::stop`] returns,
//!    before that folder is let go.
//! 6. A disk that takes nothing stops the typing or is told again and again. It is tried again, and told once, when the
//!    second try fails too.
//! 7. A solve that is only looked at is written to. What stands is compared with what the opening gave, so that only what the
//!    solver changed is a reason to write. No row runs and no receipt is made for it.
use super::generation::{Head, Input, Opening};
use super::*;
use crate::persist::backup::{Snapshot as Tabs, Tab};
use std::thread;

/// When the keeper writes.
#[derive(Clone, Copy, Debug)]
pub struct Pace {
    /// How long the documents rest before they are written. A writing that failed is tried again after this time.
    pub quiet: Duration,
    /// How long a change waits at the most while others follow it, and each further try after one that failed.
    pub longest: Duration,
    /// How often the keeper looks whether something changed.
    pub look: Duration,
}

impl Default for Pace {
    fn default() -> Pace {
        Pace { quiet: Duration::from_secs(2), longest: Duration::from_secs(15), look: Duration::from_millis(200) }
    }
}

/// How soon it looks again after it gave way to a save or an exit.
const SOON: Duration = Duration::from_millis(25);
/// Trouble that ended is told again only when it comes back after this time.
const APART: Duration = Duration::from_secs(10 * 60);

/// What came of one look.
#[derive(Debug)]
pub enum Kept {
    /// The documents are written. These are the unsaved ones with a text that did not stand there before, by their ids.
    Written(Vec<(String, DocumentKind, Arc<Vec<u8>>)>),
    /// What is there is what the documents are.
    Same,
    /// A save or an exit has the session's turn or waits for it, and goes first.
    Later,
}

/// What stands in the solve's folder, as far as this opening knows. Where the documents' files are stands beside the texts,
/// and the store knows what is written of it ([`links::stand`]): a text knows its file by the name alone, so a document that
/// went to another file of that name is the same in [`Keeping::stands`].
pub struct Keeping {
    /// The store's count of changes that the texts are of.
    inventory: u64,
    /// The documents that stand there, and the selection that has them. Another selection is another one's writing.
    stands: Option<(Head, Tabs)>,
    /// Why the places of the files are not written, while that failed. The texts are kept without them.
    unplaced: Option<Error>,
}

fn unknown() -> Error {
    busy("the places of the documents' files are not written")
}

/// What may have to be written.
struct Waits {
    /// The store's count of changes, and whether the texts are written that it had at it.
    inventory: u64,
    written: bool,
    /// Whether a text is over or went to another file, which is written at once.
    over: bool,
}

impl Keeping {
    /// For a store that was just read ([`SharedDocuments::restore`]): what it has is what stands.
    pub fn of(docs: &SharedDocuments) -> Keeping {
        docs.with(|s| {
            let tabs = Input::take(s.0).ok().flatten().map(|input| input.snapshot);
            let stands = s.0.drafts.opening.ready().ok().cloned().zip(tabs);
            Keeping { inventory: s.0.inventory, stands, unplaced: None }
        })
    }

    /// Why the last look could not write where the documents' files are. Their texts are kept then all the same, each as one
    /// without a file where another file's place is beside it.
    pub fn unplaced(&self) -> Option<&Error> {
        self.unplaced.as_ref()
    }

    /// What waits, while something may have changed that is not written.
    fn waits(&mut self, docs: &SharedDocuments) -> Option<Waits> {
        docs.with(|s| {
            self.adopt(s.0);
            let (inventory, written, failed) =
                (s.0.inventory, s.0.inventory == self.inventory, self.unplaced.is_some());
            // Another one's writing may have the places by now: a text that was kept without its file gets it again.
            let placed = failed && links::stand(s.0);
            let (written, over) = (written && !placed, placed || ended(s.0, failed) || !failed && links::moved(s.0));
            (!written || failed).then_some(Waits { inventory, written, over })
        })
    }

    /// Takes it that an exit or a save of the session wrote the very documents that are open now.
    fn adopt(&mut self, s: &DocumentStore) {
        let Ok(head) = s.drafts.opening.ready() else { return };
        if s.inventory != self.inventory && s.drafts.saved_inventory == s.inventory {
            if let Ok(Some(Input { mut snapshot, .. })) = Input::take(s) {
                // Where it could not write the places, some of them stand there without their files.
                let open: BTreeMap<_, _> = s.keyed().into_iter().map(|(id, _, doc)| (id, doc)).collect();
                let selected = s.drafts.selected_tabs.iter().flat_map(|(_, tabs)| tabs);
                let parted = selected.filter(|tab| open.get(&tab.id).is_some_and(|doc| links::parted(tab, doc)));
                links::part(&mut snapshot.tabs, &parted.map(|tab| tab.id.clone()).collect());
                self.stands = Some((head.clone(), snapshot));
                // It goes on without the places where they take nothing, so these are still looked at.
                if links::stand(s) {
                    (self.inventory, self.unplaced) = (s.inventory, None);
                }
            }
        }
    }

    /// Writes the open documents where an exit does when they are not what stands there. `over` says that the work is to end.
    /// Nothing waits for a turn here, and nothing that waits for the turn waits longer than for one step of the writing.
    pub fn keep(&mut self, docs: &SharedDocuments, over: &dyn Fn() -> bool) -> Result<Kept, Error> {
        let turns = docs.with(|s| s.0.turns.clone());
        let Some(_turn) = turns.enter(0, |one, other| one == other, Duration::ZERO) else { return Ok(Kept::Later) };
        let go = || match over() || turns.is_awaited() {
            true => Err(busy("another one needs the session's turn")),
            false => Ok(()),
        };
        match self.write(&mut docs.clone(), &go) {
            Err(_) if go().is_err() => Ok(Kept::Later),
            done => done,
        }
    }

    fn write(&mut self, held: &mut SharedDocuments, go: &dyn Fn() -> Result<(), Error>) -> Result<Kept, Error> {
        let stop = AtomicBool::new(false);
        // A writing that did not know whether its selection lasts is read again first, as the host does after a save.
        let uncertain = |s: &mut DocumentStore| match &s.drafts.opening {
            Opening::Refused(error) => Ok(error.code == layer_code::COMMIT_FATE),
            _ => Ok(false),
        };
        let again = |held: &mut SharedDocuments| match Held::with(held, uncertain)? {
            true => generation::restore(held, None, &stop, false),
            false => Ok(()),
        };
        let all = Held::with(held, |s| {
            self.adopt(s);
            let Some(now) = Input::take(s)? else { return Ok(true) };
            let all = links::stand(s) && self.same(s, &now.snapshot);
            if all {
                (self.inventory, self.unplaced) = (s.inventory, None);
            }
            Ok(all)
        })?;
        if all {
            return Ok(Kept::Same);
        }
        again(held)?;
        generation::require(held, false)?;
        go()?;
        // The places are written first and then the texts, as at an exit. Each text waits for its own alone: one that they
        // name another file for is kept without a file.
        self.unplaced = match Held::with(held, |s| Ok(links::stand(s)))? {
            true => None,
            false => links::keep_alone(held).err(),
        };
        let unplaced = self.unplaced.is_some();
        let (input, ids, same) = Held::with(held, |s| {
            let ids: BTreeMap<_, _> = s.keyed().into_iter().map(|(key, id, _)| (key, id.clone())).collect();
            let Some(input) = Input::take(s)? else { return Ok((None, ids, true)) };
            let mut kept = input.snapshot.clone();
            if unplaced {
                let astray = links::astray(s, &kept.tabs, false);
                links::part(&mut kept.tabs, &astray);
            }
            let same = self.same(s, &kept);
            if same && (unplaced || links::stand(s)) {
                self.inventory = s.inventory;
            } else if same && self.inventory == s.inventory {
                self.unplaced = Some(unknown());
            }
            Ok((Some(input), ids, same))
        })?;
        let Some(input) = input.filter(|_| !same) else { return Ok(Kept::Same) };
        let (inventory, active) = (input.inventory, input.snapshot.active.clone());
        // Where the folder cannot confirm that a file lasts, nobody is told: this is no save that the solver asked for.
        let notice = Notice::default();
        let written = input.prepare_while(None, go).and_then(|ready| ready.commit_while(held, Some(&notice), go));
        if let Err(error) = written {
            // So that the next save or exit finds the store as it is on the disk. What fails here is kept in the drafts.
            let _ = again(held);
            return Err(error);
        }
        let (head, tabs) = Held::with(held, |s| {
            let tabs = s.drafts.selected_tabs.iter().flat_map(|(_, tabs)| tabs).cloned().collect();
            Ok((s.drafts.opening.ready().cloned()?, Tabs { active, preferences: None, tabs }))
        })?;
        let before = self.stands.replace((head, tabs.clone())).map(|(_, before)| before.tabs).unwrap_or_default();
        self.inventory = inventory;
        // Where they are not known any more, they are tried again like places that were not written.
        let lost = Held::with(held, |s| Ok(s.inventory == inventory && !links::stand(s)))?;
        if lost && !unplaced {
            self.unplaced = Some(unknown());
        }
        let new = |tab: &Tab| tab.dirty && !before.iter().any(|old| old.id == tab.id && old.contents == tab.contents);
        let told = |tab: Tab| (ids.get(&tab.id).cloned().unwrap_or(tab.id), tab.kind, tab.contents);
        Ok(Kept::Written(tabs.tabs.into_iter().filter(new).map(told).collect()))
    }

    /// Whether the selection that stands there has the documents `now`.
    fn same(&self, s: &DocumentStore, now: &Tabs) -> bool {
        let head = s.drafts.opening.ready().ok();
        self.stands.as_ref().is_some_and(|(at, tabs)| Some(at) == head && tabs == now)
    }
}

/// Whether a text that is selected in the solve's folder is over: its document is closed, no longer unsaved, or rests on
/// another text of its file than it did. This is the one place that says so, for every act that ends a text and every kind
/// of document. `unplaced` says that the places are not written: a text that is kept without its file is not over then.
fn ended(s: &DocumentStore, unplaced: bool) -> bool {
    let Some((_, selected)) = &s.drafts.selected_tabs else { return false };
    let open: BTreeMap<_, _> = s.keyed().into_iter().map(|(id, _, doc)| (id, doc)).collect();
    let over = |doc: &&Doc, tab: &Tab| {
        !(unplaced && links::parted(tab, doc)) && (doc.saved != tab.saved || tab.dirty && !doc.dirty())
    };
    selected.iter().any(|tab| open.get(&tab.id).is_none_or(|doc| over(doc, tab)))
}

/// What the keeper's thread and the others tell each other.
#[derive(Default)]
struct Told {
    asked: u64,
    answered: u64,
    stop: bool,
    ended: bool,
    writings: u64,
    news: u64,
    trouble: Option<Error>,
    kept: BTreeMap<String, String>,
}

#[derive(Default)]
struct Shared {
    told: Mutex<Told>,
    rung: Condvar,
}

impl Shared {
    fn told(&self) -> MutexGuard<'_, Told> {
        self.told.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn wait<'a>(
        &self,
        told: MutexGuard<'a, Told>,
        patience: Duration,
        more: impl Fn(&Told) -> bool,
    ) -> MutexGuard<'a, Told> {
        self.rung.wait_timeout_while(told, patience, |told| more(told)).unwrap_or_else(PoisonError::into_inner).0
    }
}

/// Says that the thread is over, whatever ended it. By then it holds nothing of the solve.
struct Ends(Arc<Shared>);

impl Drop for Ends {
    fn drop(&mut self) {
        self.0.told().ended = true;
        self.0.rung.notify_all();
    }
}

/// What others have of a [`Keeper`]: it holds nothing of the solve and never waits for the disk, unless it is asked to.
#[derive(Clone)]
pub struct Bell(Arc<Shared>);

impl Bell {
    /// Has the documents written now. The answer is for [`Bell::wait`].
    pub fn ask(&self) -> u64 {
        let mut told = self.0.told();
        told.asked += 1;
        self.0.rung.notify_all();
        told.asked
    }

    /// Waits until what was `asked` for was done, failed or is no more, for no longer than `patience`; whether it was.
    pub fn wait(&self, asked: u64, patience: Duration) -> bool {
        let over = |told: &Told| told.ended || told.stop || told.answered >= asked;
        over(&self.0.wait(self.0.told(), patience, |told| !over(told)))
    }

    /// Why the documents are not written, once the second try failed too; null again after one that did not.
    pub fn trouble(&self) -> Option<Error> {
        self.0.told().trouble.clone()
    }

    /// Another number each time that [`Bell::trouble`] changed or that the keeper changed what the store tells of its
    /// drafts, which is so when it could read what an opening could not.
    pub fn news(&self) -> u64 {
        self.0.told().news
    }
}

/// The thread that keeps the documents of one opened solve ([`Keeping`]).
pub struct Keeper(Bell);

impl Keeper {
    /// Keeps `docs`, which were just read, from now on. `digest` names the text of a script for [`Keeper::take_kept`]; it runs
    /// on the keeper's thread. Where no thread starts, the texts are written at the exit alone.
    pub fn start(docs: &SharedDocuments, pace: Pace, digest: fn(&[u8]) -> Option<String>) -> Keeper {
        let bell = Bell(Arc::default());
        let (shared, store, keeping) = (bell.0.clone(), Arc::downgrade(&docs.0), Keeping::of(docs));
        let started = thread::Builder::new().name("c600 texts".to_owned()).spawn(move || {
            let ends = Ends(shared);
            work(&ends.0, &store, keeping, pace, digest);
        });
        if started.is_err() {
            bell.0.told().ended = true;
        }
        Keeper(bell)
    }

    pub fn bell(&self) -> Bell {
        self.0.clone()
    }

    /// The unsaved scripts that a writing since the last call kept with a new text, each with the digest of it.
    pub fn take_kept(&self) -> BTreeMap<String, String> {
        std::mem::take(&mut self.0 .0.told().kept)
    }

    /// How often it wrote.
    pub fn writings(&self) -> u64 {
        self.0 .0.told().writings
    }

    /// Ends the thread: nothing is written after this, and it holds nothing of the solve. A writing that runs ends at its next
    /// step; a disk that does not answer is waited for as long as for a turn.
    pub fn stop(&mut self) {
        let shared = &self.0 .0;
        let mut told = shared.told();
        told.stop = true;
        shared.rung.notify_all();
        drop(shared.wait(told, PATIENCE, |told| !told.ended));
    }
}

impl Drop for Keeper {
    fn drop(&mut self) {
        self.stop();
    }
}

fn work(
    shared: &Shared,
    store: &Weak<Mutex<DocumentStore>>,
    mut keeping: Keeping,
    pace: Pace,
    digest: fn(&[u8]) -> Option<String>,
) {
    // The first and the last change that wait, since when it fails, when it is tried again, and when trouble was told. Where
    // the places fail alone, the texts go on at their own pace.
    let (mut first, mut last) = (None::<Instant>, (0, Instant::now()));
    let (mut failing, mut again, mut said) = (None::<Instant>, None::<Instant>, None::<Instant>);
    let mut gave_way = false;
    loop {
        let (asked, pressed) = {
            let pause = if gave_way { SOON } else { pace.look };
            let told =
                shared.wait(shared.told(), pause, |told| !told.stop && (gave_way || told.asked == told.answered));
            if told.stop {
                return;
            }
            (told.asked, told.asked != told.answered)
        };
        gave_way = false;
        let answer = || {
            shared.told().answered = asked;
            shared.rung.notify_all();
        };
        let Some(docs) = store.upgrade().map(SharedDocuments) else { return };
        let Some(Waits { inventory, written, over }) = keeping.waits(&docs) else {
            // Another one's writing ended the trouble too.
            (first, failing, again) = (None, None, None);
            let mut told = shared.told();
            told.news += u64::from(told.trouble.take().is_some());
            drop(told);
            answer();
            continue;
        };
        let now = Instant::now();
        if first.is_none() || last.0 != inventory {
            last = (inventory, now);
        }
        let rested = !written && {
            let since = *first.get_or_insert(now);
            over || now >= last.1 + pace.quiet || now >= since + pace.longest
        };
        let due = match again {
            Some(again) => now >= again || rested && keeping.unplaced().is_some(),
            None => rested,
        };
        if !(pressed || due) {
            continue;
        }
        let drafts =
            || docs.with(|s| (s.0.drafts.back.len(), s.0.drafts.kept.len(), s.0.drafts.opening.error().is_some()));
        let before = drafts();
        let kept = keeping.keep(&docs, &|| shared.told().stop);
        let read = drafts() != before;
        let mut scripts = Vec::new();
        if let Ok(Kept::Written(texts)) = &kept {
            let script = |(id, kind, text): &(String, DocumentKind, Arc<Vec<u8>>)| {
                let script = *kind == DocumentKind::Script;
                script.then(|| digest(text)).flatten().map(|digest| (id.clone(), digest))
            };
            scripts.extend(texts.iter().filter_map(script));
        }
        // Nothing of the solve is held while others are told.
        drop(docs);
        let mut told = shared.told();
        told.news += u64::from(read);
        let failed = match kept {
            Ok(Kept::Later) => {
                gave_way = true;
                continue;
            }
            Ok(kept) => {
                told.writings += u64::from(matches!(kept, Kept::Written(_)));
                told.kept.extend(scripts);
                first = None;
                keeping.unplaced().cloned()
            }
            Err(error) => Some(error),
        };
        match failed {
            None => {
                told.news += u64::from(told.trouble.take().is_some());
                (failing, again) = (None, None);
            }
            Some(error) => {
                let now = Instant::now();
                let begun = *failing.get_or_insert(now);
                let second = now >= begun + pace.quiet;
                again = Some(now + if second { pace.longest } else { pace.quiet });
                if second && told.trouble.is_none() && said.is_none_or(|said| now >= said + APART) {
                    (told.trouble, said) = (Some(error), Some(now));
                    told.news += 1;
                }
            }
        }
        drop(told);
        answer();
    }
}
