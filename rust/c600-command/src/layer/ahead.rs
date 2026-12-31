//! An opening plays the words of its journal ahead of its replay. What the letters of a word do does not depend on the
//! state that they are applied to, so other threads have it ready when the replay comes to the action. States, digests,
//! permissions and records stay the replay's alone: one action after another, on the thread that opens.
//!
//! Which word comes next is a guess that decides the speed alone. The layer takes what was played only for a recipe equal
//! to the one that it derives ([`CommandLayer::derive`](super::CommandLayer)) and plays every other word itself, so a
//! wrong guess, an action that does not read or a thread that does not start changes no answer. Nothing outlives the
//! opening.

use std::collections::BTreeMap;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Condvar, Mutex, MutexGuard, PoisonError};
use std::thread;

use c600_kernel::json::Value;
use c600_kernel::{parallel, Kernel, Played, Recipe};

use super::steps_json;
use crate::store::{Transaction, TransactionKind};

/// The most words that are ready or being played, for each thread. One takes about 2 MB when it moves every sticker.
const WINDOW: usize = 4;

/// The threads that play ahead of an opening. More than a few find nothing to do: the replay has its own work with each
/// action, which takes about as long as its word.
pub(super) fn helpers() -> usize {
    parallel::helpers(4)
}

/// The words of `actions`, played by other threads ahead of the replay.
pub(super) struct Ahead<'a> {
    kernel: &'a Kernel,
    actions: &'a [Transaction],
    window: usize,
    words: Mutex<Words>,
    changed: Condvar,
    stopped: AtomicBool,
}

#[derive(Default)]
struct Words {
    /// The first action that nobody looked at yet.
    next: usize,
    /// By action: a word that is being played, and then what came of it.
    begun: BTreeMap<usize, Option<Option<Played>>>,
}

/// Stops the threads when the replay is over, also when it ends in a panic.
struct Over<'a, 'b>(&'a Ahead<'b>);

impl Drop for Over<'_, '_> {
    fn drop(&mut self) {
        self.0.stopped.store(true, Ordering::Relaxed);
        // Under the lock, so that no thread is between its look and its wait.
        drop(self.0.words());
        self.0.changed.notify_all();
    }
}

impl Ahead<'_> {
    /// Runs `replay` beside `threads` threads that play the words of `actions`, and ends them with it.
    pub(super) fn of<T>(
        kernel: &Kernel,
        actions: &[Transaction],
        threads: usize,
        replay: impl FnOnce(&Ahead) -> T,
    ) -> T {
        let ahead = Ahead {
            kernel,
            actions,
            window: WINDOW * threads,
            words: Mutex::default(),
            changed: Condvar::new(),
            stopped: AtomicBool::new(false),
        };
        thread::scope(|scope| {
            let over = Over(&ahead);
            for _ in 0..threads {
                if thread::Builder::new().spawn_scoped(scope, || ahead.work()).is_err() {
                    break;
                }
            }
            replay(over.0)
        })
    }

    /// The word of action `index` as it was played; the replay waits for one that is being played. `None` when the action
    /// has no word, when nobody has begun it, which is then the replay's, or when it could not be played.
    pub(super) fn take(&self, index: usize) -> Option<Played> {
        let mut words = self.words();
        words.next = words.next.max(index + 1);
        while let Some(None) = words.begun.get(&index) {
            words = self.changed.wait(words).unwrap_or_else(PoisonError::into_inner);
        }
        let played = words.begun.remove(&index)?.flatten();
        self.changed.notify_all();
        played
    }

    fn words(&self) -> MutexGuard<'_, Words> {
        self.words.lock().unwrap_or_else(PoisonError::into_inner)
    }

    fn work(&self) {
        while let Some((index, action)) = self.begin() {
            // A panic is the replay's to raise again: it plays the word itself.
            let played = catch_unwind(AssertUnwindSafe(|| {
                let recipe = self.recipe(action)?;
                self.kernel.play_while(recipe, &mut || !self.stopped.load(Ordering::Relaxed)).ok()?
            }));
            self.words().begun.insert(index, Some(played.unwrap_or(None)));
            self.changed.notify_all();
        }
    }

    /// The next action with a word, once there is room for it; `None` at the end.
    fn begin(&self) -> Option<(usize, &Transaction)> {
        let mut words = self.words();
        loop {
            if self.stopped.load(Ordering::Relaxed) {
                return None;
            }
            let index = words.next;
            let action = self.actions.get(index)?;
            if self.written(action).is_none() {
                words.next += 1;
            } else if words.begun.len() < self.window {
                words.next += 1;
                words.begun.insert(index, None);
                return Some((index, action));
            } else {
                words = self.changed.wait(words).unwrap_or_else(PoisonError::into_inner);
            }
        }
    }

    /// The commit whose word an action plays: its own, or the one that it undoes or repeats.
    fn written<'a>(&'a self, action: &'a Transaction) -> Option<&'a Transaction> {
        let commit = match action.kind {
            TransactionKind::Commit => action,
            TransactionKind::Undo | TransactionKind::Redo => {
                self.actions.get(usize::try_from(action.target?.checked_sub(1)?).ok()?)?
            }
            _ => return None,
        };
        (commit.kind == TransactionKind::Commit).then_some(commit)
    }

    fn recipe(&self, action: &Transaction) -> Option<Recipe> {
        let recipe = self.kernel.recipe(&self.written(action)?.recipe).ok()?;
        match action.kind {
            TransactionKind::Commit => Some(recipe),
            kind => {
                let steps = steps_json(&recipe, kind == TransactionKind::Undo);
                self.kernel.recipe(&Value::Array(steps)).ok()
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use std::path::Path;
    use std::sync::{mpsc, Arc, OnceLock};
    use std::time::Duration;

    use c600_kernel::{json, Derivation, ProtectedSet, ProtectionMode};

    use super::*;
    use crate::{
        draft_args, CommandLayer, Direction, Error, HeadlessFrames, MemoryStore, Secret, Shell, Status, Table,
        POLICY_ROW,
    };

    const SECRET: [u8; 32] = [7; 32];
    /// No help at all, one thread that the replay overtakes, and more threads than words.
    const HELPERS: [usize; 4] = [0, 1, 2, 9];

    fn kernel() -> Arc<Kernel> {
        static KERNEL: OnceLock<Arc<Kernel>> = OnceLock::new();
        let load =
            || Kernel::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../../assets")).expect("the model loads");
        KERNEL.get_or_init(|| Arc::new(load())).clone()
    }

    fn open(
        store: MemoryStore,
        helpers: usize,
        goes_on: &mut dyn FnMut(usize, usize) -> bool,
    ) -> Result<CommandLayer, Error> {
        CommandLayer::open_inner(kernel(), Table::h08(), Secret::fixed(SECRET), store, None, helpers, goes_on)
    }

    /// What an opening shows: every revision's part but the epoch, both histories, the policy, and why it is in recovery.
    fn shown(layer: &CommandLayer) -> String {
        let position = layer.position();
        let hints = [Direction::Undo, Direction::Redo].map(|direction| layer.undo_hint(direction));
        format!(
            "{} {} {} {hints:?} {:?} {:?} {:?}",
            position.order,
            layer.revision().head,
            layer.snapshot().digest(),
            layer.protected().orbits(),
            layer.policy(),
            layer.recovery()
        )
    }

    /// A solve with words that repeat and words that do not, undos, redos, a branch, a lock and Strict: its store, and
    /// what the live session showed.
    fn solve() -> &'static (MemoryStore, String) {
        static SOLVE: OnceLock<(MemoryStore, String)> = OnceLock::new();
        SOLVE.get_or_init(|| {
            let (k, secret) = (kernel(), || Secret::fixed(SECRET));
            let (start, none) = (k.solved(), ProtectedSet::none());
            let mut layer = CommandLayer::new(k, Table::h08(), secret(), MemoryStore::default(), "s1", start, none);
            layer.set_settle(Duration::ZERO);
            let (mut shell, mut frames) = (Shell::new(secret(), "ahead"), HeadlessFrames::new());
            let yes = ("confirm", Value::Bool(true));
            let done =
                |status: &Status| assert!(matches!(status, Status::Committed(_) | Status::Completed(_)), "{status:?}");
            for n in 0..11 {
                let mut press = |layer: &mut CommandLayer, row: &str, args| {
                    shell.invoke(layer, row, args).unwrap_or_else(|error| panic!("{row}: {error:?}")).status
                };
                match n {
                    4 | 5 | 9 => {
                        let hint = layer.undo_hint(Direction::Undo).unwrap().to_json();
                        done(&press(&mut layer, "session.undo", json::object([yes.clone(), ("hint", hint)])));
                    }
                    6 => {
                        let hint = layer.undo_hint(Direction::Redo).unwrap().to_json();
                        done(&press(&mut layer, "session.redo", json::object([yes.clone(), ("hint", hint)])));
                    }
                    7 => {
                        let strict = ("policy", Value::String("strict".into()));
                        done(&press(&mut layer, POLICY_ROW, json::object([yes.clone(), strict])));
                    }
                    10 => {
                        let orbits = ("orbits", Value::Array(vec![Value::Int(28)]));
                        done(&press(&mut layer, "protection.orbit.set", json::object([yes.clone(), orbits])));
                    }
                    _ => {
                        let turns =
                            (0..300 * (1 + n % 3)).map(|i| if n % 2 == 0 { 1 + i % 7 } else { 1 + (i * i) % 1_187 });
                        let moves = turns.map(Value::Int).collect();
                        let step =
                            json::object([("kind", Value::String("word".into())), ("moves", Value::Array(moves))]);
                        let previewed = press(&mut layer, "operation.preview", draft_args(&Value::Array(vec![step])));
                        let Status::Running(id) = previewed else { panic!("{previewed:?}") };
                        layer.run_jobs();
                        frames.present(&mut shell, &mut layer, id).unwrap();
                        let args = json::object([("preview", Value::Int(id as i64))]);
                        done(&shell.invoke(&mut layer, "operation.execute", args).unwrap().status);
                    }
                }
            }
            let kinds = |kind| layer.store().log.iter().filter(|action| action.kind == kind).count();
            let count = [TransactionKind::Commit, TransactionKind::Undo, TransactionKind::Redo].map(kinds);
            assert_eq!(count, [5, 3, 1]);
            (layer.store().clone(), shown(&layer))
        })
    }

    /// N1, N4: however many threads play the words ahead, the opening shows the session that was live, and keeps nothing of
    /// what they played.
    #[test]
    fn an_opening_is_the_live_session_however_its_words_were_played() {
        let (store, live) = solve();
        for helpers in HELPERS {
            let layer = open(store.clone(), helpers, &mut |_, _| true).unwrap();
            assert_eq!(shown(&layer), *live, "{helpers} threads");
            assert_eq!(layer.recovery(), None);
            assert!(layer.ahead.is_none(), "what was played ahead outlived the opening");
        }
    }

    /// N3: a journal with one letter that is another ends in recovery at that action, with the same words, however many
    /// threads played ahead of it; so does a word that does not read.
    #[test]
    fn a_wrong_word_ends_the_opening_at_its_action_however_it_was_played() {
        let commits = solve().0.log.iter().enumerate().filter(|(_, action)| action.kind == TransactionKind::Commit);
        for (index, _) in commits {
            for letter in [900, 1_201] {
                let mut store = solve().0.clone();
                let Value::Array(steps) = &mut store.log[index].recipe else { panic!("a recipe is a list") };
                let Value::Object(step) = &mut steps[0] else { panic!("a step is an object") };
                let Some(Value::Array(moves)) = step.get_mut("moves") else { panic!("a word has moves") };
                let last = moves.len() - 1;
                moves[last] = Value::Int(letter);
                let shows = HELPERS.map(|helpers| {
                    let layer = open(store.clone(), helpers, &mut |_, _| true).unwrap();
                    assert!(layer.recovery().is_some(), "action {index}: it opened with letter {letter}");
                    assert_eq!(layer.position().order, index as u64, "it did not end at the action");
                    shown(&layer)
                });
                assert!(shows.iter().all(|show| *show == shows[0]), "{shows:#?}");
            }
        }
    }

    /// N1: what was played for one word is never taken for another.
    #[test]
    fn a_word_that_was_not_the_one_played_is_played_by_the_replay() {
        let mut layer = open(solve().0.clone(), 0, &mut |_, _| true).unwrap();
        layer.policy = ProtectionMode::Net;
        let word = |moves: &str| {
            let steps = format!(r#"[{{"kind": "word", "moves": {moves}}}]"#);
            kernel().recipe(&json::parse(steps.as_bytes()).unwrap()).unwrap()
        };
        let (wanted, other) = (word("[5, 9, -3]"), word("[5, 9, 3]"));
        let end = |layer: &CommandLayer| match layer.derive(&layer.current, &wanted, &ProtectedSet::none()).unwrap() {
            Derivation::Derived(derived) => (derived.state.digest().to_owned(), derived.word),
            refused => panic!("{refused:?}"),
        };
        let right = end(&layer);
        for played in [&other, &wanted] {
            layer.ahead = kernel().play_while(played.clone(), &mut || true).unwrap();
            assert_eq!(end(&layer), right);
        }
    }

    /// N7: a stop, an end in recovery and a panic each end the threads with the replay, whatever they play or wait for.
    #[test]
    fn the_threads_end_with_the_replay() {
        let (told, ended) = mpsc::channel();
        thread::spawn(move || {
            for helpers in HELPERS {
                for last in [0, 1, 5] {
                    let stopped = open(solve().0.clone(), helpers, &mut |done, _| done < last);
                    assert_eq!(stopped.err().map(|error| error.code), Some(crate::receipt::code::BY_USER));
                }
                let actions = &solve().0.log;
                let raised = || {
                    Ahead::of(&kernel(), actions, helpers, |words| -> () { panic!("{:?}", words.take(0).is_some()) })
                };
                assert!(catch_unwind(AssertUnwindSafe(raised)).is_err());
            }
            // A thread that waits for room, since the replay took nothing.
            Ahead::of(&kernel(), &solve().0.log, 1, |words| {
                while words.words().begun.values().flatten().count() < WINDOW {
                    thread::yield_now();
                }
                thread::sleep(Duration::from_millis(50));
            });
            told.send(()).unwrap();
        });
        ended.recv_timeout(Duration::from_secs(60)).expect("the threads did not end with the replay");
    }

    /// The threads do play the words, each once: with room for all of them, the replay finds every word played, also those
    /// of undos and redos, and the words are the ones that the actions apply.
    #[test]
    fn every_word_is_there_when_it_is_asked_for_late() {
        let actions = &solve().0.log;
        Ahead::of(&kernel(), actions, 9, |words| {
            while words.words().next < actions.len() {
                thread::yield_now();
            }
            for (index, action) in actions.iter().enumerate() {
                assert_eq!(words.take(index).is_some(), !action.literal.is_empty(), "action {index}");
                assert!(words.take(index).is_none(), "action {index} was given twice");
            }
        });
    }
}
