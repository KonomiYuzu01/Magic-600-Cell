//! The texts while the program runs (`documents::keeper`), by the cases that must never happen: its module lists them by
//! these numbers. A kill is a copy of the solve's folder, of any moment, that another opening reads.
mod common;

use c600_command::{code, CommandLayer, DocumentKind, Documents, Secret, Table, SESSION_DOCUMENT};
use c600_digest::sha256_hex;
use c600_kernel::{
    json::{self, Value},
    ProtectedSet,
};
use c600_session::{
    disk::FsDisk,
    documents::{
        keeper::{Keeper, Keeping, Kept, Pace},
        on_durable_step, on_sync_directory, DocumentStore, Folders, FsFiles, Place, Places, SharedDocuments, Version,
    },
    JournalStore,
};
use std::{
    cell::{Cell, RefCell},
    collections::BTreeMap,
    fs, io,
    path::{Path, PathBuf},
    rc::Rc,
    sync::atomic::{AtomicBool, AtomicUsize, Ordering},
    time::{Duration, Instant, SystemTime},
};

const MS: Duration = Duration::from_millis(1);
/// How long a test waits for what comes: the machine may be busy.
const LONG: Duration = Duration::from_secs(60);

struct Temp(PathBuf);
impl Temp {
    fn new(tag: &str) -> Temp {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let base = std::env::current_exe().unwrap().parent().unwrap().to_path_buf();
        let path = base.join(format!("keeper-{tag}-{}-{}", std::process::id(), NEXT.fetch_add(1, Ordering::Relaxed)));
        fs::create_dir_all(&path).unwrap();
        Temp(path)
    }
    fn at(&self, name: &str) -> PathBuf {
        self.0.join(name)
    }
}
impl Drop for Temp {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

/// An open solve with its documents, as the host has them.
struct Solve {
    docs: SharedDocuments,
    folders: Folders,
    places: Places,
    dir: PathBuf,
    _layer: CommandLayer<JournalStore>,
}

impl Solve {
    fn new(dir: &Path) -> Solve {
        let k = common::kernel();
        let store = JournalStore::create(Box::new(FsDisk::new(dir).unwrap())).unwrap();
        let none = ProtectedSet::none();
        let layer = CommandLayer::new(k.clone(), Table::h08(), Secret::fixed([7; 32]), store, "s1", k.solved(), none);
        let places = Places::default();
        let (docs, folders) = documents(dir, layer.store(), &places);
        docs.restore().unwrap();
        Solve { docs, folders, places, dir: dir.to_owned(), _layer: layer }
    }

    fn add(&self, body: &str) -> String {
        let made = self.docs.clone().create(DocumentKind::Script).unwrap();
        let id = made.get("document").unwrap().as_str().unwrap().to_owned();
        self.edit(&id, body);
        id
    }

    /// Opens `file` of the folder `own`, where the solver has scripts.
    fn open(&self, own: &Path, file: &str) -> String {
        let folder = self.folders.grant(own).unwrap();
        let told = self.docs.clone().open(&format!("{folder}/{file}")).unwrap();
        told.get("document").unwrap().as_str().unwrap().to_owned()
    }

    fn edit(&self, id: &str, body: &str) {
        self.docs.with(|s| s.edit(id, body.as_bytes())).unwrap();
    }

    /// The texts that another start has after a kill at this moment.
    fn killed(&self, to: &Path) -> BTreeMap<String, String> {
        copy_tree(&self.dir, to);
        after(to)
    }

    fn files(&self) -> BTreeMap<String, (String, SystemTime)> {
        files(&self.dir)
    }
}

fn documents(dir: &Path, store: &JournalStore, places: &Places) -> (SharedDocuments, Folders) {
    let folders = Folders::new(dir).unwrap();
    let files = Box::new(folders.clone());
    let history = store.history_reader();
    let mut docs = DocumentStore::new(common::kernel(), Table::h08(), history, files, "session.c600log");
    docs.set_session_files(Box::new(FsFiles::inside(dir, "saves").unwrap()));
    docs.set_places(places.clone());
    docs.exit_by_journal();
    (SharedDocuments::new(docs), folders)
}

fn copy_tree(src: &Path, dst: &Path) {
    fs::create_dir_all(dst).unwrap();
    for entry in fs::read_dir(src).unwrap() {
        let (from, to) = {
            let entry = entry.unwrap();
            (entry.path(), dst.join(entry.file_name()))
        };
        if from.is_dir() {
            copy_tree(&from, &to);
        } else if let Err(error) = fs::copy(&from, &to) {
            // A temporary file that the writing took away meanwhile.
            assert_eq!(error.kind(), io::ErrorKind::NotFound, "{}", from.display());
        }
    }
}

/// Every file below `dir` with its digest and its time.
fn files(dir: &Path) -> BTreeMap<String, (String, SystemTime)> {
    let mut all = BTreeMap::new();
    let mut folders = vec![dir.to_owned()];
    while let Some(folder) = folders.pop() {
        for entry in fs::read_dir(folder).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                folders.push(path);
            } else {
                // The lock of the open solve does not read, and says nothing of what was written.
                let Ok(bytes) = fs::read(&path) else { continue };
                if bytes.is_empty() {
                    continue;
                }
                let told = (sha256_hex(&bytes), fs::metadata(&path).unwrap().modified().unwrap());
                all.insert(path.strip_prefix(dir).unwrap().to_string_lossy().into_owned(), told);
            }
        }
    }
    all
}

/// The texts by their ids, each of which is unsaved.
fn texts(docs: &SharedDocuments) -> BTreeMap<String, String> {
    docs.with(|s| {
        let of = |id: &str| {
            let told = s.document(id).unwrap();
            assert_eq!(told.get("dirty"), Some(&Value::Bool(true)), "{id} came back as saved");
            (id.to_owned(), told.get("contents").unwrap().as_str().unwrap().to_owned())
        };
        s.open_documents().into_iter().map(of).collect()
    })
}

/// Opens the solve in `dir` as the next start does.
fn opened(dir: &Path) -> (JournalStore, SharedDocuments) {
    let store = JournalStore::open(Box::new(FsDisk::new(dir).unwrap())).unwrap();
    let (docs, _) = documents(dir, &store, &Places::default());
    docs.restore().unwrap_or_else(|e| panic!("{}: {e:?}", dir.display()));
    (store, docs)
}

fn after(dir: &Path) -> BTreeMap<String, String> {
    texts(&opened(dir).1)
}

/// The open documents in order, each as its text, `*` while it is unsaved, and what the store says of its file.
fn shown(docs: &SharedDocuments) -> Vec<String> {
    docs.with(|s| {
        let of = |id: &str| {
            let told = s.document(id).unwrap();
            let unsaved = if told.get("dirty") == Some(&Value::Bool(true)) { "*" } else { "" };
            let place = told.get("place").and_then(|place| place.get("state")).and_then(Value::as_str);
            let text = told.get("contents").unwrap().as_str().unwrap();
            format!("{text}{unsaved}{}", place.map(|state| format!(" ({state})")).unwrap_or_default())
        };
        s.open_documents().into_iter().map(of).collect()
    })
}

fn one(id: &str, text: &str) -> BTreeMap<String, String> {
    BTreeMap::from([(id.to_owned(), text.to_owned())])
}

fn until(what: &str, mut so: impl FnMut() -> bool) -> Duration {
    let start = Instant::now();
    while !so() {
        assert!(start.elapsed() < LONG, "{what} did not come");
        std::thread::sleep(2 * MS);
    }
    start.elapsed()
}

fn digest(bytes: &[u8]) -> Option<String> {
    Some(sha256_hex(bytes))
}

fn start(docs: &SharedDocuments, quiet: Duration, longest: Duration) -> Keeper {
    Keeper::start(docs, Pace { quiet, longest, look: 10 * MS }, digest)
}

fn never() -> bool {
    false
}

// ----- 1: a kill loses no more than the last seconds -----

#[test]
fn case_1_a_text_stands_after_a_kill_once_the_typing_rests_and_while_it_goes_on() {
    assert_eq!(
        (Pace::default().quiet, Pace::default().longest),
        (Duration::from_secs(2), Duration::from_secs(15)),
        "what the program runs with"
    );
    let tmp = Temp::new("pace");
    let solve = Solve::new(&tmp.at("solve"));
    let (quiet, longest) = (400 * MS, 1600 * MS);
    let keeper = start(&solve.docs, quiet, longest);
    let id = solve.add("first");
    let typed = Instant::now();
    until("the writing after the typing", || keeper.writings() == 1);
    assert!(typed.elapsed() >= quiet, "written while it was typed: {:?}", typed.elapsed());
    assert_eq!(solve.killed(&tmp.at("rested")), one(&id, "first"));

    // Typing that never rests: a letter every 50 ms.
    let (start, mut number) = (Instant::now(), 0);
    while keeper.writings() == 1 {
        number += 1;
        solve.edit(&id, &format!("typed {number}"));
        std::thread::sleep(50 * MS);
        assert!(start.elapsed() < LONG, "nothing was written while the typing went on");
    }
    assert!(start.elapsed() >= longest, "{:?}", start.elapsed());
    let kept = solve.killed(&tmp.at("typing"));
    assert!(kept[&id].strip_prefix("typed ").is_some_and(|n| n.parse::<u32>().unwrap() >= 1), "{kept:?}");
}

#[test]
fn case_1_a_kill_at_every_step_of_a_writing_leaves_the_one_before_or_the_new_one() {
    let tmp = Temp::new("steps");
    let solve = Solve::new(&tmp.at("solve"));
    let mut keeping = Keeping::of(&solve.docs);
    let id = solve.add("text 0");
    let made = Rc::new(RefCell::new(Vec::new()));
    for number in 0..4 {
        solve.edit(&id, &format!("text {number}"));
        let (made, dir, root) = (made.clone(), solve.dir.clone(), tmp.at("copies"));
        on_durable_step(Some(Box::new(move |step, _| {
            let mut made = made.borrow_mut();
            let to = root.join(format!("{number}-{:03}-{step}", made.len()));
            copy_tree(&dir, &to);
            made.push((number, step.to_owned(), to));
        })));
        assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
        on_durable_step(None);
    }
    let made = made.take();
    for step in ["texts_write", "texts_sync", "recovery_rename", "numbered", "retire"] {
        assert!(made.iter().any(|(_, tag, _)| tag == step), "{step} was not passed");
    }
    for (number, step, dir) in made {
        let texts = after(&dir);
        let new = one(&id, &format!("text {number}"));
        let before = if number == 0 { BTreeMap::new() } else { one(&id, &format!("text {}", number - 1)) };
        assert!(texts == new || texts == before, "{}: {step}: {texts:?}", dir.display());
    }
}

// ----- 2: nothing waits for a writing, and none is made for nothing -----

#[test]
fn case_2_nothing_is_written_when_nothing_changed() {
    let tmp = Temp::new("same");
    let solve = Solve::new(&tmp.at("solve"));
    let id = solve.add("text");
    let keeper = start(&solve.docs, 20 * MS, 100 * MS);
    solve.edit(&id, "text and more");
    until("the writing", || keeper.writings() == 1);
    let stands = solve.files();
    std::thread::sleep(300 * MS);
    // Taken back before it was kept, and what only the log records.
    solve.edit(&id, "x");
    solve.edit(&id, "text and more");
    let asked = keeper.bell().ask();
    assert!(keeper.bell().wait(asked, LONG));
    std::thread::sleep(300 * MS);
    assert_eq!((solve.files(), keeper.writings()), (stands, 1));
    // An exit keeps the same store: nothing is left to write after it.
    solve.edit(&id, "at the exit");
    solve.docs.clone().exit().unwrap();
    let stands = solve.files();
    std::thread::sleep(300 * MS);
    assert_eq!(solve.files(), stands);
}

/// The times that the report gives: `cargo test -p c600-session --release --test keeper case_2_times -- --nocapture`.
#[test]
fn case_2_times_of_a_large_text_and_of_twenty_tabs() {
    let tmp = Temp::new("times");
    for (name, tabs, size) in [("one text of 1 MB", 1, 1 << 20), ("twenty tabs of 1 MB", 20, 1 << 20)] {
        let solve = Solve::new(&tmp.at(&format!("solve-{tabs}")));
        let body = "let word = [1, 2, 3];\n".repeat(size / 22);
        let ids: Vec<_> = (0..tabs).map(|n| solve.add(&format!("// {n}\n{body}"))).collect();
        let keeper = start(&solve.docs, Duration::ZERO, Duration::ZERO);
        // The first look is the one that the keeper began with, so each change after it is written at once.
        let (mut worst, mut calls) = (Duration::ZERO, 0u32);
        let begun = Instant::now();
        for n in 0..5 {
            solve.edit(&ids[0], &format!("// edit {n}\n{body}"));
            let asked = keeper.bell().ask();
            while !keeper.bell().wait(asked, Duration::ZERO) {
                // What a frame asks while the writing goes on.
                let call = Instant::now();
                let _ = solve.docs.with(|s| s.unsaved_marks());
                worst = worst.max(call.elapsed());
                calls += 1;
                std::thread::yield_now();
            }
        }
        let each = begun.elapsed() / 5;
        println!("{name}: {each:?} a writing; {calls} calls meanwhile, the longest {worst:?}");
        assert!(keeper.writings() >= 5 && worst < 500 * MS, "{name}: a call waited {worst:?}");
    }
}

// ----- 3: the solver's file, the mark and the question stay -----

#[test]
fn case_3_a_writing_changes_no_file_of_the_solver_and_nothing_that_the_window_shows() {
    let tmp = Temp::new("marks");
    let (solve, own) = (Solve::new(&tmp.at("solve")), tmp.at("scripts"));
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("mine.6cs"), "saved").unwrap();
    let mine = solve.open(&own, "mine.6cs");
    solve.edit(&mine, "changed");
    solve.add("untitled");
    let told = |docs: &SharedDocuments| {
        docs.with(|s| {
            let rows: Vec<_> = s.open_documents().into_iter().map(|id| s.document(id).unwrap().canonical()).collect();
            (s.unsaved_marks().canonical(), rows, s.active().map(str::to_owned), s.unsaved(), s.drafts().canonical())
        })
    };
    let (shown, file) = (told(&solve.docs), files(&own));
    let mut keeping = Keeping::of(&solve.docs);
    solve.add("one more");
    let (marks, ..) = told(&solve.docs);
    assert_ne!(marks, shown.0);
    let shown = told(&solve.docs);
    assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
    assert_eq!((told(&solve.docs), files(&own)), (shown, file));
    // After a kill it is the same text beside the same file, still unsaved.
    let back = solve.killed(&tmp.at("killed"));
    let named = |(id, _): &(&String, &String)| id.ends_with("mine.6cs");
    assert_eq!(back.iter().filter(named).map(|(_, text)| text.as_str()).collect::<Vec<_>>(), ["changed"], "{back:?}");
    assert_eq!(fs::read(own.join("mine.6cs")).unwrap(), b"saved");
}

// ----- 4: what was thrown away stays away -----

#[test]
fn case_4_a_text_that_was_thrown_away_does_not_come_back_after_a_kill() {
    let tmp = Temp::new("discard");
    let solve = Solve::new(&tmp.at("solve"));
    // Nothing but the closing itself is a reason to write in this test.
    let keeper = start(&solve.docs, LONG, LONG);
    let (kept, thrown) = (solve.add("kept"), solve.add("thrown away"));
    let asked = keeper.bell().ask();
    assert!(keeper.bell().wait(asked, LONG));
    assert_eq!(solve.killed(&tmp.at("before")).len(), 2);
    solve.docs.with(|s| s.close(&thrown, true)).unwrap();
    until("the writing without it", || keeper.writings() == 2);
    assert_eq!(solve.killed(&tmp.at("after")), one(&kept, "kept"));
    solve.docs.with(|s| s.close(&kept, true)).unwrap();
    until("the writing without any", || keeper.writings() == 3);
    assert_eq!(solve.killed(&tmp.at("none")), BTreeMap::new());
}

/// Every way out of an unsaved text that the store has, each on a text that is kept. The typing that goes before some of them
/// is no reason to write in this test, so only the end of the text is.
#[test]
fn case_4_every_act_that_ends_an_unsaved_text_is_written_at_once() {
    type Act = fn(&Solve, &Path, &str);
    fn save(solve: &Solve, _: &Path, id: &str) {
        solve.edit(id, "newer");
        solve.docs.clone().save(id).unwrap();
    }
    fn save_as(solve: &Solve, own: &Path, id: &str) {
        solve.edit(id, "newer");
        let folder = solve.folders.grant(own).unwrap();
        solve.docs.clone().save_as(id, &format!("{folder}/other.6cs")).unwrap();
    }
    fn choose(solve: &Solve, own: &Path, id: &str, version: Version) {
        fs::write(own.join("mine.6cs"), "theirs").unwrap();
        solve.docs.on_disk(id).unwrap();
        let mark = solve.docs.with(|s| s.mark(id)).unwrap();
        solve.docs.choose(&mark, &sha256_hex(b"theirs"), version).unwrap();
    }
    let of_a_file: [(&str, Act, &[&str]); 7] = [
        ("save", save, &["newer"]),
        ("save as", save_as, &["newer"]),
        (
            "save and close",
            |solve, own, id| (save(solve, own, id), solve.docs.with(|s| s.close(id, false)).unwrap()).0,
            &[],
        ),
        ("take the file's text", |solve, own, id| choose(solve, own, id, Version::File), &["theirs"]),
        ("keep the text against the file's", |solve, own, id| choose(solve, own, id, Version::Text), &["kept*"]),
        ("go back to the saved text", |solve, _, id| solve.edit(id, "saved"), &["saved"]),
        ("throw away", |solve, _, id| drop(solve.docs.with(|s| s.close(id, true)).unwrap()), &[]),
    ];
    let untitled: [(&str, Act, &[&str]); 2] = [
        ("save an untitled text", save_as, &["newer"]),
        ("throw an untitled text away", |solve, _, id| drop(solve.docs.with(|s| s.close(id, true)).unwrap()), &[]),
    ];
    let mut wrong = Vec::new();
    for (named, (what, act, stands)) in
        of_a_file.into_iter().map(|way| (true, way)).chain(untitled.into_iter().map(|way| (false, way)))
    {
        let tmp = Temp::new("ends");
        let (solve, own) = (Solve::new(&tmp.at("solve")), tmp.at("scripts"));
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("mine.6cs"), "saved").unwrap();
        let keeper = start(&solve.docs, 10 * LONG, 10 * LONG);
        let id = if named { solve.open(&own, "mine.6cs") } else { solve.add("") };
        solve.edit(&id, "kept");
        assert!(keeper.bell().wait(keeper.bell().ask(), LONG));
        copy_tree(&solve.dir, &tmp.at("before"));
        assert_eq!(shown(&opened(&tmp.at("before")).1), ["kept*"], "{what}");
        act(&solve, &own, &id);
        let ended = Instant::now();
        while keeper.writings() == 1 && ended.elapsed() < 10_000 * MS {
            std::thread::sleep(2 * MS);
        }
        copy_tree(&solve.dir, &tmp.at("after"));
        let after = shown(&opened(&tmp.at("after")).1);
        if keeper.writings() != 2 || after != stands {
            wrong.push(format!("{what}: {} writings, then {after:?}", keeper.writings()));
        }
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

/// A kill after the file has the new text and before the next writing, or while nothing can be written in the solve's folder:
/// the older text that is kept there is not the newer one. It asks, and it takes nothing from the file.
#[test]
fn case_4_a_kept_text_that_is_older_than_the_save_does_not_stand_over_the_file() {
    for typed in ["kept", "saved"] {
        let tmp = Temp::new("overtaken");
        let (solve, own) = (Solve::new(&tmp.at("solve")), tmp.at("scripts"));
        fs::create_dir_all(&own).unwrap();
        fs::write(own.join("mine.6cs"), "saved").unwrap();
        let mut keeping = Keeping::of(&solve.docs);
        let id = solve.open(&own, "mine.6cs");
        solve.edit(&id, typed);
        assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
        solve.edit(&id, "newer");
        solve.docs.clone().save(&id).unwrap();
        copy_tree(&solve.dir, &tmp.at("killed"));
        drop(solve);

        let (_store, docs) = opened(&tmp.at("killed"));
        assert_eq!(shown(&docs), [format!("{typed}* (changed)")]);
        let id = docs.with(|s| s.open_documents()[0].to_owned());
        assert_eq!(docs.clone().save(&id).unwrap_err().code, code::CONFIRMATION_REQUIRED);
        docs.clone().exit().unwrap();
        assert_eq!(fs::read(own.join("mine.6cs")).unwrap(), b"newer");
        let mark = docs.with(|s| s.mark(&id)).unwrap();
        docs.choose(&mark, &sha256_hex(b"newer"), Version::File).unwrap();
        assert_eq!(shown(&docs), ["newer"]);
    }
}

/// A document that changes its file and not its text: saved under the same name in another folder, and closed for a file of
/// that name there. After a kill it has the file that it had, so the next save writes there and not over the older one.
#[test]
fn case_4_a_document_that_changed_its_file_alone_has_that_one_after_a_kill() {
    for (what, text) in
        [("save as", "saved"), ("save as, unsaved before", "typed"), ("another file of the name", "saved")]
    {
        let tmp = Temp::new("moved");
        let (solve, old, new) = (Solve::new(&tmp.at("solve")), tmp.at("old"), tmp.at("new"));
        for own in [&old, &new] {
            fs::create_dir_all(own).unwrap();
        }
        fs::write(old.join("mine.6cs"), "saved").unwrap();
        // Nothing but the change of the file is a reason to write in this test.
        let keeper = start(&solve.docs, 10 * LONG, 10 * LONG);
        let id = solve.open(&old, "mine.6cs");
        solve.edit(&id, text);
        assert!(keeper.bell().wait(keeper.bell().ask(), LONG));
        let before = keeper.writings();
        if what == "another file of the name" {
            fs::write(new.join("mine.6cs"), "saved").unwrap();
            solve.docs.with(|s| s.close(&id, false)).unwrap();
            solve.open(&new, "mine.6cs");
        } else {
            let folder = solve.folders.grant(&new).unwrap();
            solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
        }
        let ended = Instant::now();
        while keeper.writings() == before && ended.elapsed() < 10_000 * MS {
            std::thread::sleep(2 * MS);
        }
        let moved = keeper.writings() > before;
        copy_tree(&solve.dir, &tmp.at("killed"));
        drop((keeper, solve));

        let (_store, docs) = opened(&tmp.at("killed"));
        assert_eq!(shown(&docs), [text], "{what}");
        let id = docs.with(|s| s.open_documents()[0].to_owned());
        docs.with(|s| s.edit(&id, b"after the kill")).unwrap();
        docs.clone().save(&id).unwrap();
        let on_disk = |own: &Path| fs::read_to_string(own.join("mine.6cs")).unwrap();
        assert_eq!((on_disk(&old), on_disk(&new)), ("saved".to_owned(), "after the kill".to_owned()), "{what}");
        assert!(moved, "{what}: nothing was written at once");
    }
}

/// The file of places takes nothing for a while: that the document has another file is tried again, and told as every text
/// that is not kept. The texts are kept meanwhile.
#[test]
fn case_6_a_changed_file_that_cannot_be_written_down_is_tried_again_and_told() {
    let tmp = Temp::new("moved-later");
    let (solve, old, new) = (Solve::new(&tmp.at("solve")), tmp.at("old"), tmp.at("new"));
    for own in [&old, &new] {
        fs::create_dir_all(own).unwrap();
    }
    fs::write(old.join("mine.6cs"), "saved").unwrap();
    let keeper = start(&solve.docs, 20 * MS, 40 * MS);
    let bell = keeper.bell();
    let id = solve.open(&old, "mine.6cs");
    assert!(bell.wait(bell.ask(), LONG));
    let places = solve.dir.join("saves/places.json");
    let before = fs::read(&places).unwrap();
    fs::remove_file(&places).unwrap();
    fs::create_dir(&places).unwrap();
    let folder = solve.folders.grant(&new).unwrap();
    solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
    until("the trouble", || bell.trouble().is_some());
    solve.edit(&id, "typed");
    until("the text", || {
        let _ = fs::remove_dir_all(tmp.at("meanwhile"));
        solve.killed(&tmp.at("meanwhile")).into_values().eq(["typed".to_owned()])
    });
    fs::remove_dir(&places).unwrap();
    until("the file's place", || fs::read(&places).is_ok_and(|now| now != before));
    until("the end of the trouble", || bell.trouble().is_none());
    assert!(String::from_utf8(fs::read(&places).unwrap()).unwrap().contains("new"));
}

/// Holds the file of places of `solve`, which then takes nothing and can still be read.
fn hold_places(solve: &Solve) -> Place {
    solve.places.acquire(&FsFiles::inside(&solve.dir, "saves").unwrap(), "places.json").unwrap().unwrap()
}

/// Two folders, and a file of one name in the first.
fn two_folders(tmp: &Temp) -> [PathBuf; 2] {
    let own = [tmp.at("old"), tmp.at("new")];
    own.iter().for_each(|own| fs::create_dir_all(own).unwrap());
    fs::write(own[0].join("mine.6cs"), "saved").unwrap();
    own
}

/// The solve after a kill at this moment, or after its exit, whose document has no file: a save of it writes nowhere.
fn opens_without_a_file(tmp: &Temp, solve: Solve, shows: &str, what: &str) {
    copy_tree(&solve.dir, &tmp.at("left"));
    drop(solve);
    let (_store, docs) = opened(&tmp.at("left"));
    assert_eq!(shown(&docs), [format!("{shows}* (unknown)")], "{what}");
    let id = docs.with(|s| s.open_documents()[0].to_owned());
    docs.with(|s| s.edit(&id, b"after the kill")).unwrap();
    assert!(docs.clone().save(&id).is_err(), "{what}");
    assert_eq!(fs::read_to_string(tmp.at("old").join("mine.6cs")).unwrap(), "saved", "{what}");
}

/// The file of places takes nothing and can be read: the document that went to another file of its name has that one beside
/// it there. It opens without a file, by a writing of the keeper and by an exit, and not with the one before.
#[test]
fn case_4_a_document_whose_place_is_not_written_opens_without_a_file() {
    for (what, text) in [("kept", "saved"), ("kept", "typed"), ("exit", "saved"), ("exit", "typed")] {
        let tmp = Temp::new("astray");
        let [old, new] = two_folders(&tmp);
        let solve = Solve::new(&tmp.at("solve"));
        let id = solve.open(&old, "mine.6cs");
        let mut keeping = Keeping::of(&solve.docs);
        solve.edit(&id, "first");
        assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
        let file = solve.dir.join("saves/places.json");
        let before = fs::read(&file).unwrap();
        let taken = hold_places(&solve);
        let folder = solve.folders.grant(&new).unwrap();
        solve.edit(&id, "saved");
        solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
        solve.edit(&id, text);
        match what {
            "kept" => drop(keeping.keep(&solve.docs, &never)),
            _ => drop(solve.docs.clone().exit().unwrap()),
        }
        assert_eq!(fs::read(&file).unwrap(), before, "{what}, {text}: the places were written");
        drop(taken);
        opens_without_a_file(&tmp, solve, text, &format!("{what}, {text}"));
    }
}

/// A document without a file never gets the one of another document that was closed and had its name.
#[test]
fn case_4_a_document_gets_no_file_of_the_one_that_had_its_name() {
    let tmp = Temp::new("namesake");
    let [old, new] = two_folders(&tmp);
    fs::write(new.join("mine.6cs"), "saved").unwrap();
    let solve = Solve::new(&tmp.at("solve"));
    let id = solve.open(&old, "mine.6cs");
    let mut keeping = Keeping::of(&solve.docs);
    solve.edit(&id, "first");
    assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
    let _taken = hold_places(&solve);
    solve.docs.with(|s| s.close(&id, true)).unwrap();
    solve.open(&new, "mine.6cs");
    let _ = keeping.keep(&solve.docs, &never);
    opens_without_a_file(&tmp, solve, "saved", "another document");
}

/// Once the places can be written again, they are, and the document has its file after a kill.
#[test]
fn case_4_a_place_that_is_written_later_gives_the_file_again() {
    for text in ["saved", "typed"] {
        let tmp = Temp::new("found");
        let [old, new] = two_folders(&tmp);
        let solve = Solve::new(&tmp.at("solve"));
        let id = solve.open(&old, "mine.6cs");
        let mut keeping = Keeping::of(&solve.docs);
        solve.edit(&id, "first");
        assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
        let taken = hold_places(&solve);
        let folder = solve.folders.grant(&new).unwrap();
        solve.edit(&id, "saved");
        solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
        solve.edit(&id, text);
        let _ = keeping.keep(&solve.docs, &never);
        let first = solve.files();
        let _ = keeping.keep(&solve.docs, &never);
        assert_eq!(solve.files(), first, "{text}: the same text was written again");
        drop(taken);
        keeping.keep(&solve.docs, &never).unwrap();
        copy_tree(&solve.dir, &tmp.at("killed"));
        drop(solve);
        let (_store, docs) = opened(&tmp.at("killed"));
        assert_eq!(shown(&docs), [if text == "saved" { "saved" } else { "typed*" }], "{text}");
        let id = docs.with(|s| s.open_documents()[0].to_owned());
        docs.with(|s| s.edit(&id, b"after the kill")).unwrap();
        docs.clone().save(&id).unwrap();
        let on_disk = [&old, &new].map(|own| fs::read_to_string(own.join("mine.6cs")).unwrap());
        assert_eq!(on_disk, ["saved", "after the kill"], "{text}");
    }
}

/// A "Save as" between the look at the files and the writing of their places: what was written is remembered and not what
/// was looked at, so a document that goes back to the file of the look is written down there again.
#[test]
fn case_4_the_places_that_were_written_are_the_ones_that_are_remembered() {
    for text in ["saved", "typed"] {
        let tmp = Temp::new("between");
        let [old, new] = two_folders(&tmp);
        let third = tmp.at("third");
        fs::create_dir_all(&third).unwrap();
        let solve = Solve::new(&tmp.at("solve"));
        let mut keeping = Keeping::of(&solve.docs);
        let id = solve.open(&old, "mine.6cs");
        assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
        let to = |own: &Path| {
            let folder = solve.folders.grant(own).unwrap();
            solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
        };
        to(&new);
        solve.edit(&id, text);
        let gone = Cell::new(0);
        let between = || {
            gone.set(gone.get() + 1);
            if gone.get() == 1 {
                to(&third);
                solve.edit(&id, text);
            }
            false
        };
        keeping.keep(&solve.docs, &between).unwrap();
        assert!(gone.get() > 0, "{text}: nothing came between");
        to(&new);
        solve.edit(&id, text);
        keeping.keep(&solve.docs, &never).unwrap();
        copy_tree(&solve.dir, &tmp.at("killed"));
        drop(solve);
        let (shows, there) = saved_after(&tmp.at("killed"), &[&old, &new, &third]);
        assert_eq!((shows, there), (vec![text.to_owned()], vec!["saved".into(), "after the kill".into(), text.into()]));
    }
}

/// While the places take nothing, the texts are written at their own pace, and not at every look.
#[test]
fn case_6_typing_while_the_places_take_nothing_is_written_at_its_own_pace() {
    let tmp = Temp::new("pace");
    let [old, new] = two_folders(&tmp);
    let solve = Solve::new(&tmp.at("solve"));
    let keeper = start(&solve.docs, 400 * MS, 800 * MS);
    let id = solve.open(&old, "mine.6cs");
    assert!(keeper.bell().wait(keeper.bell().ask(), LONG));
    let taken = hold_places(&solve);
    let folder = solve.folders.grant(&new).unwrap();
    solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
    let (before, begun) = (keeper.writings(), Instant::now());
    let mut typed = 0;
    while begun.elapsed() < 1600 * MS {
        typed += 1;
        solve.edit(&id, &format!("typed {typed}"));
        std::thread::sleep(15 * MS);
    }
    let writings = keeper.writings() - before;
    assert!((1..=5).contains(&writings), "{writings} writings for {typed} changes");
    until("the trouble", || keeper.bell().trouble().is_some());
    drop(taken);
    until("the end of the trouble", || keeper.bell().trouble().is_none());
}

/// What the next start after a kill shows of the one document, and then the files of this name in `folders` after a save.
fn saved_after(dir: &Path, folders: &[&Path]) -> (Vec<String>, Vec<String>) {
    let (_store, docs) = opened(dir);
    let shows = shown(&docs);
    let id = docs.with(|s| s.open_documents()[0].to_owned());
    docs.with(|s| s.edit(&id, b"after the kill")).unwrap();
    let _ = docs.clone().save(&id);
    (shows, folders.iter().map(|own| fs::read_to_string(own.join("mine.6cs")).unwrap()).collect())
}

/// A text was thrown away, and another document of its name was opened, whose file has what the first one's had. A kill at any
/// step before the next selection, or a selection that takes nothing: the text that comes back has not the other one's file.
#[test]
fn case_4_a_text_that_was_thrown_away_gets_no_other_documents_file() {
    let steps = ["places", "texts_write", "texts_sync", "recovery.json"];
    for (at, moved) in steps.into_iter().flat_map(|at| [(at, false), (at, true)]) {
        let what = format!("{at}, {}", if moved { "saved as" } else { "another document" });
        let tmp = Temp::new("owner");
        let [old, new] = two_folders(&tmp);
        let solve = Solve::new(&tmp.at("solve"));
        let id = solve.open(&old, "mine.6cs");
        let mut keeping = Keeping::of(&solve.docs);
        solve.edit(&id, "typed in old");
        assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
        if moved {
            solve.edit(&id, "saved");
            let folder = solve.folders.grant(&new).unwrap();
            solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
        } else {
            fs::write(new.join("mine.6cs"), "saved").unwrap();
            solve.docs.with(|s| s.close(&id, true)).unwrap();
            solve.open(&new, "mine.6cs");
        }
        let saves = FsFiles::inside(&solve.dir, "saves").unwrap();
        let taken = (at == "recovery.json").then(|| solve.places.acquire(&saves, at).unwrap().unwrap());
        let (from, to, once) = (solve.dir.clone(), tmp.at("killed"), Rc::new(Cell::new(false)));
        let done = once.clone();
        on_durable_step(Some(Box::new(move |step, _| {
            if (step == at || at == "places" && step == "sync_dir") && !done.replace(true) {
                copy_tree(&from, &to);
            }
        })));
        let kept = (0..3).map(|_| keeping.keep(&solve.docs, &never).is_ok()).collect::<Vec<_>>();
        on_durable_step(None);
        assert_eq!(kept, [taken.is_none(); 3], "{what}");
        if taken.is_some() {
            copy_tree(&solve.dir, &tmp.at("killed"));
        } else {
            assert!(once.get(), "{what}: no such step");
            copy_tree(&solve.dir, &tmp.at("after"));
        }
        drop((taken, solve));
        let (shows, there) = saved_after(&tmp.at("killed"), &[&old, &new]);
        assert_eq!(there[1], "saved", "{what}: {shows:?}");
        if at != "recovery.json" {
            fs::write(old.join("mine.6cs"), "saved").unwrap();
            let (shows, there) = saved_after(&tmp.at("after"), &[&old, &new]);
            assert_eq!((shows, there), (vec!["saved".into()], vec!["saved".into(), "after the kill".into()]), "{what}");
        }
    }
}

/// Whether the written places give a document the file with this end. By its parts: between them Windows has
/// a backslash, which JSON doubles.
fn names_a_file(places: &str, end: &str) -> bool {
    let places = json::parse(places.as_bytes()).unwrap();
    let documents = places.get("documents").unwrap().as_object().unwrap();
    documents.iter().any(|(_, path)| Path::new(path.as_str().unwrap()).ends_with(end))
}

/// A "Save as" while the keeper's thread writes the places of the one before: it is written down too, at once.
#[test]
fn case_4_a_save_as_during_the_writing_of_the_places_is_written_too() {
    static ARMED: AtomicBool = AtomicBool::new(false);
    type Act = Box<dyn Fn() + Send>;
    static ACT: std::sync::Mutex<Option<Act>> = std::sync::Mutex::new(None);
    // It runs on the keeper's thread, where the hook has to be set.
    fn hooked(bytes: &[u8]) -> Option<String> {
        on_sync_directory(Some(Box::new(|_| {
            if ARMED.swap(false, Ordering::SeqCst) {
                std::thread::spawn(ACT.lock().unwrap().take().unwrap()).join().unwrap();
            }
            None
        })));
        digest(bytes)
    }
    let tmp = Temp::new("during");
    let [old, new] = two_folders(&tmp);
    let third = tmp.at("third");
    fs::create_dir_all(&third).unwrap();
    let solve = Solve::new(&tmp.at("solve"));
    let pace = Pace { quiet: 50 * MS, longest: 200 * MS, look: 10 * MS };
    let keeper = Keeper::start(&solve.docs, pace, hooked);
    let id = solve.open(&old, "mine.6cs");
    solve.edit(&id, "x");
    until("the first writing", || keeper.writings() >= 1);
    solve.edit(&id, "saved");
    until("the second writing", || keeper.writings() >= 2);
    let folders = [&new, &third].map(|own| solve.folders.grant(own).unwrap());
    let (docs, moved, to) = (solve.docs.clone(), id.clone(), format!("{}/mine.6cs", folders[1]));
    *ACT.lock().unwrap() = Some(Box::new(move || drop(docs.clone().save_as(&moved, &to).unwrap())));
    ARMED.store(true, Ordering::SeqCst);
    solve.docs.clone().save_as(&id, &format!("{}/mine.6cs", folders[0])).unwrap();
    until("the second save", || !ARMED.load(Ordering::SeqCst) && third.join("mine.6cs").exists());
    let places = || fs::read_to_string(solve.dir.join("saves/places.json")).unwrap();
    let named = || names_a_file(&places(), "third/mine.6cs");
    let begun = Instant::now();
    while !named() && begun.elapsed() < 5_000 * MS {
        std::thread::sleep(5 * MS);
    }
    assert!(named(), "{}", places());
}

/// A save wrote what the keeper could not: its trouble is over, and it says so.
#[test]
fn case_6_trouble_that_a_save_ended_is_over() {
    let tmp = Temp::new("over");
    let [old, new] = two_folders(&tmp);
    let solve = Solve::new(&tmp.at("solve"));
    let keeper = start(&solve.docs, 20 * MS, LONG);
    let bell = keeper.bell();
    let id = solve.open(&old, "mine.6cs");
    assert!(bell.wait(bell.ask(), LONG));
    let taken = hold_places(&solve);
    let folder = solve.folders.grant(&new).unwrap();
    solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
    until("the trouble", || bell.trouble().is_some());
    drop(taken);
    let news = bell.news();
    solve.docs.clone().save(SESSION_DOCUMENT).unwrap();
    let begun = Instant::now();
    while bell.trouble().is_some() && begun.elapsed() < 5_000 * MS {
        std::thread::sleep(5 * MS);
    }
    assert!(bell.trouble().is_none() && bell.news() > news);
}

/// Another document of the name is opened while the text before it is written, and that text was thrown away.
#[test]
fn case_4_a_text_that_is_thrown_away_while_it_is_written_gets_no_other_documents_file() {
    for first in [true, false] {
        let tmp = Temp::new("meanwhile");
        let [old, new] = two_folders(&tmp);
        fs::write(new.join("mine.6cs"), "saved").unwrap();
        let solve = Rc::new(Solve::new(&tmp.at("solve")));
        let mut keeping = Keeping::of(&solve.docs);
        let id = solve.open(&old, "mine.6cs");
        if !first {
            keeping.keep(&solve.docs, &never).unwrap();
        }
        solve.edit(&id, "typed in old");
        let (acting, once, there) = (solve.clone(), Cell::new(false), new.clone());
        on_durable_step(Some(Box::new(move |step, _| {
            if step == "texts_sync" && !once.replace(true) {
                acting.docs.with(|s| s.close(&id, true)).unwrap();
                acting.open(&there, "mine.6cs");
            }
        })));
        keeping.keep(&solve.docs, &never).unwrap();
        on_durable_step(None);
        copy_tree(&solve.dir, &tmp.at("killed"));
        let (shows, there) = saved_after(&tmp.at("killed"), &[&old, &new]);
        assert!(shows[0].starts_with("typed in old*") && there[1] == "saved", "{first}: {shows:?} {there:?}");
    }
}

/// The first exit wrote its log and could select nothing, and then another document of the name was opened.
#[test]
fn case_4_a_text_of_a_log_that_nothing_selects_gets_no_other_documents_file() {
    let tmp = Temp::new("log");
    let [old, new] = two_folders(&tmp);
    fs::write(new.join("mine.6cs"), "saved").unwrap();
    let solve = Solve::new(&tmp.at("solve"));
    let mut keeping = Keeping::of(&solve.docs);
    let id = solve.open(&old, "mine.6cs");
    solve.edit(&id, "typed in old");
    fs::create_dir_all(solve.dir.join("saves")).unwrap();
    let saves = FsFiles::inside(&solve.dir, "saves").unwrap();
    let taken = solve.places.acquire(&saves, "recovery.json").unwrap().unwrap();
    assert!(solve.docs.clone().exit().is_err());
    solve.docs.with(|s| s.close(&id, true)).unwrap();
    solve.open(&new, "mine.6cs");
    assert!(keeping.keep(&solve.docs, &never).is_err());
    drop(taken);
    copy_tree(&solve.dir, &tmp.at("killed"));
    let (shows, there) = saved_after(&tmp.at("killed"), &[&old, &new]);
    assert_eq!((shows, &*there[1]), (vec!["typed in old* (unknown)".to_owned()], "saved"));
}

/// The selected texts are damaged, and the ones before them come back beside the places of the newer ones.
#[test]
fn case_4_a_text_that_is_recovered_gets_no_other_documents_file() {
    let tmp = Temp::new("recovered");
    let [old, new] = two_folders(&tmp);
    fs::write(new.join("mine.6cs"), "saved").unwrap();
    let solve = Solve::new(&tmp.at("solve"));
    let mut keeping = Keeping::of(&solve.docs);
    let id = solve.open(&old, "mine.6cs");
    solve.edit(&id, "typed in old");
    keeping.keep(&solve.docs, &never).unwrap();
    // The next sitting knows nothing of the first one's document.
    copy_tree(&solve.dir, &tmp.at("next"));
    drop(solve);
    let dir = tmp.at("next");
    let store = JournalStore::open(Box::new(FsDisk::new(&dir).unwrap())).unwrap();
    let (docs, folders) = documents(&dir, &store, &Places::default());
    docs.restore().unwrap();
    let mut keeping = Keeping::of(&docs);
    let id = docs.with(|s| s.open_documents()[0].to_owned());
    docs.with(|s| s.close(&id, true)).unwrap();
    let folder = folders.grant(&new).unwrap();
    let told = docs.clone().open(&format!("{folder}/mine.6cs")).unwrap();
    let id = told.get("document").unwrap().as_str().unwrap().to_owned();
    docs.with(|s| s.edit(&id, b"typed in new")).unwrap();
    keeping.keep(&docs, &never).unwrap();
    drop((docs, folders, store));
    let selected = json::parse(&fs::read(dir.join("saves/recovery.json")).unwrap()).unwrap();
    fs::write(dir.join("saves").join(selected.get("file").unwrap().as_str().unwrap()), b"damaged").unwrap();
    let store = JournalStore::open(Box::new(FsDisk::new(&dir).unwrap())).unwrap();
    let (docs, _) = documents(&dir, &store, &Places::default());
    assert!(docs.restore().is_err());
    docs.recover().unwrap();
    assert_eq!(shown(&docs), ["typed in old* (unknown)"]);
    drop((docs, store));
    let (shows, there) = saved_after(&dir, &[&old, &new]);
    assert_eq!((shows, &*there[1]), (vec!["typed in old* (unknown)".to_owned()], "saved"));
}

/// The next sitting at the session in `dir`.
fn sitting(dir: &Path) -> (JournalStore, SharedDocuments, Folders, Places) {
    let store = JournalStore::open(Box::new(FsDisk::new(dir).unwrap())).unwrap();
    let places = Places::default();
    let (docs, folders) = documents(dir, &store, &places);
    (store, docs, folders, places)
}

fn open_mine(docs: &SharedDocuments, folders: &Folders, own: &Path) -> String {
    let folder = folders.grant(own).unwrap();
    let told = docs.clone().open(&format!("{folder}/mine.6cs")).unwrap();
    told.get("document").unwrap().as_str().unwrap().to_owned()
}

/// What the files of the folders have when the program is killed with the session in `dir`, opens again and saves all.
fn all_saved_after(dir: &Path, folders: &[PathBuf]) -> Vec<String> {
    let (_store, docs, _, _) = sitting(dir);
    docs.restore().unwrap();
    let ids: Vec<_> = docs.with(|s| s.open_documents().into_iter().map(str::to_owned).collect());
    ids.iter().for_each(|id| drop(docs.clone().save(id)));
    folders.iter().map(|own| fs::read_to_string(own.join("mine.6cs")).unwrap()).collect()
}

fn folders_with_a_file<const N: usize>(tmp: &Temp, names: [&str; N]) -> [PathBuf; N] {
    names.map(|name| {
        fs::create_dir_all(tmp.at(name)).unwrap();
        fs::write(tmp.at(name).join("mine.6cs"), "saved").unwrap();
        tmp.at(name)
    })
}

/// The places read at no time of a sitting, and have the place of a document that was closed before it.
#[test]
fn case_4_a_new_document_gets_no_id_of_places_that_do_not_read() {
    let tmp = Temp::new("unread");
    let own = folders_with_a_file(&tmp, ["a", "b", "c"]);
    let solve = Solve::new(&tmp.at("solve"));
    let mut keeping = Keeping::of(&solve.docs);
    solve.open(&own[0], "mine.6cs");
    let closed = solve.open(&own[1], "mine.6cs");
    keeping.keep(&solve.docs, &never).unwrap();
    solve.docs.with(|s| s.close(&closed, true)).unwrap();
    keeping.keep(&solve.docs, &never).unwrap();
    copy_tree(&solve.dir, &tmp.at("second"));
    let dir = tmp.at("second");
    // A file with a second name is not read, and the place is taken.
    fs::hard_link(dir.join("saves/places.json"), tmp.at("second name")).unwrap();
    let (_store, docs, folders, places) = sitting(&dir);
    let _held = places.acquire(&FsFiles::inside(&dir, "saves").unwrap(), "places.json").unwrap().unwrap();
    docs.restore().unwrap();
    let mut keeping = Keeping::of(&docs);
    let id = open_mine(&docs, &folders, &own[2]);
    docs.with(|s| s.edit(&id, b"typed in c")).unwrap();
    let _ = keeping.keep(&docs, &never);
    copy_tree(&dir, &tmp.at("third"));
    assert_eq!(all_saved_after(&tmp.at("third"), &own), ["saved"; 3]);
}

/// The exit's log counts the documents of one name by their files, and the places by their opening. The log's texts are
/// recovered when the places do not read, or when nobody has looked at them.
#[test]
fn case_4_the_logs_texts_take_no_ids_of_places_that_nobody_read() {
    for how in ["readable", "unreadable", "not looked at"] {
        let tmp = Temp::new("counted");
        let own = folders_with_a_file(&tmp, ["a", "b"]);
        let solve = Solve::new(&tmp.at("solve"));
        for (at, text) in [(1, "typed in b"), (0, "typed in a")] {
            let id = solve.open(&own[at], "mine.6cs");
            solve.edit(&id, text);
        }
        solve.docs.clone().exit().unwrap();
        copy_tree(&solve.dir, &tmp.at("second"));
        let saves = tmp.at("second").join("saves");
        let selected = json::parse(&fs::read(saves.join("recovery.json")).unwrap()).unwrap();
        fs::write(saves.join(selected.get("file").unwrap().as_str().unwrap()), b"damaged").unwrap();
        if how == "unreadable" {
            fs::hard_link(saves.join("places.json"), tmp.at("second name")).unwrap();
        }
        let (_store, docs, _, _) = sitting(&tmp.at("second"));
        assert!(how == "not looked at" || docs.restore().is_err());
        docs.recover().unwrap();
        copy_tree(&tmp.at("second"), &tmp.at("third"));
        let has = all_saved_after(&tmp.at("third"), &own);
        assert!(
            ["typed in a", "saved"].contains(&&*has[0]) && ["typed in b", "saved"].contains(&&*has[1]),
            "{how}: {has:?}"
        );
        assert!(how == "unreadable" || has == ["typed in a", "typed in b"], "{how}: {has:?}");
    }
}

/// A log of an older save, without places, names a file by its folder's name, which another folder gets in the next sitting.
/// The program is killed when the places are written and the log is still what comes back.
#[test]
fn case_4_a_folder_with_the_name_of_a_lost_one_is_not_the_one_in_the_log() {
    for known in [true, false] {
        let tmp = Temp::new("lost");
        let own = folders_with_a_file(&tmp, ["x/own", "y/own"]);
        let solve = Solve::new(&tmp.at("solve"));
        let id = solve.open(&own[0], "mine.6cs");
        solve.edit(&id, "typed in x");
        let saves = FsFiles::inside(&solve.dir, "saves").unwrap();
        let taken = solve.places.acquire(&saves, "recovery.json").unwrap().unwrap();
        let _ = solve.docs.clone().exit();
        drop(taken);
        copy_tree(&solve.dir, &tmp.at("second"));
        let dir = tmp.at("second");
        assert!(dir.join("saves/session.c600log").exists() && !dir.join("saves/recovery.json").exists());
        if !known {
            fs::remove_file(dir.join("saves/places.json")).unwrap();
        }
        let (_store, docs, folders, _) = sitting(&dir);
        docs.restore().unwrap();
        let mut keeping = Keeping::of(&docs);
        open_mine(&docs, &folders, &own[1]);
        let (from, to, once) = (dir.clone(), tmp.at("third"), Cell::new(false));
        on_durable_step(Some(Box::new(move |step, _| {
            if step == "texts_sync" && !once.replace(true) {
                copy_tree(&from, &to);
            }
        })));
        keeping.keep(&docs, &never).unwrap();
        on_durable_step(None);
        let places = fs::read_to_string(tmp.at("third").join("saves/places.json")).unwrap();
        assert!(names_a_file(&places, "y/own/mine.6cs"), "{places}");
        let has = all_saved_after(&tmp.at("third"), &own);
        assert_eq!(has, [if known { "typed in x" } else { "saved" }, "saved"], "the folder is known: {known}");
    }
}

/// The name of a new folder is written down on the thread of a command, and the keeper writes the places meanwhile: neither
/// puts back what the other one read before.
#[test]
fn case_5_a_folders_name_and_the_places_are_never_written_over_each_other() {
    let tmp = Temp::new("names");
    let [old, new] = two_folders(&tmp);
    let solve = Solve::new(&tmp.at("solve"));
    let mut keeping = Keeping::of(&solve.docs);
    let id = solve.open(&old, "mine.6cs");
    keeping.keep(&solve.docs, &never).unwrap();
    let folder = solve.folders.grant(&new).unwrap();
    let (docs, done) = (solve.docs.clone(), Rc::new(RefCell::new(None)));
    let (thread, keeping) = (done.clone(), Cell::new(Some(keeping)));
    on_durable_step(Some(Box::new(move |step, _| {
        if let Some(mut keeping) = (step == "places_read").then(|| keeping.take()).flatten() {
            let docs = docs.clone();
            let writes = std::thread::spawn(move || keeping.keep(&docs, &never).map(drop));
            // It waits, or it is done before this one goes on.
            std::thread::sleep(300 * MS);
            *thread.borrow_mut() = Some(writes);
        }
    })));
    solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
    on_durable_step(None);
    done.borrow_mut().take().expect("the name is written down").join().unwrap().unwrap();
    copy_tree(&solve.dir, &tmp.at("killed"));
    let (shows, there) = saved_after(&tmp.at("killed"), &[&old, &new]);
    assert_eq!((shows, there), (vec!["saved".to_owned()], vec!["saved".to_owned(), "after the kill".to_owned()]));
}

/// The places can be written again while the selection takes nothing: once that does, nothing is left to write.
#[test]
fn case_6_the_keeper_tries_until_both_files_stand() {
    let tmp = Temp::new("both");
    let [old, new] = two_folders(&tmp);
    let solve = Solve::new(&tmp.at("solve"));
    let keeper = start(&solve.docs, 30 * MS, 60 * MS);
    let bell = keeper.bell();
    let id = solve.open(&old, "mine.6cs");
    solve.edit(&id, "first");
    assert!(bell.wait(bell.ask(), LONG));
    let taken = hold_places(&solve);
    let folder = solve.folders.grant(&new).unwrap();
    solve.edit(&id, "saved");
    solve.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
    solve.edit(&id, "typed");
    until("the trouble", || bell.trouble().is_some());
    let saves = FsFiles::inside(&solve.dir, "saves").unwrap();
    let selected = solve.places.acquire(&saves, "recovery.json").unwrap().unwrap();
    drop(taken);
    std::thread::sleep(300 * MS);
    drop(selected);
    until("the end of the trouble", || bell.trouble().is_none());
    assert!(bell.wait(bell.ask(), LONG));
    copy_tree(&solve.dir, &tmp.at("killed"));
    assert_eq!(saved_after(&tmp.at("killed"), &[&old, &new]).1, ["saved", "after the kill"]);
}

// ----- 5: the order, and the solve -----

#[test]
fn case_5_an_exit_goes_before_a_writing_that_runs_and_its_texts_stand() {
    for at in ["texts_write", "texts_sync", "sync_dir"] {
        let tmp = Temp::new("exit");
        let solve = Solve::new(&tmp.at("solve"));
        let mut keeping = Keeping::of(&solve.docs);
        let id = solve.add("older");
        let (docs, edited, leaves) = (solve.docs.clone(), id.clone(), Rc::new(Cell::new(None)));
        let (left, begun) = (leaves.clone(), Cell::new(false));
        on_durable_step(Some(Box::new(move |step, _| {
            if step == at && !begun.replace(true) {
                docs.with(|s| s.edit(&edited, b"newer")).unwrap();
                let mut docs = docs.clone();
                left.set(Some(std::thread::spawn(move || {
                    let asked = Instant::now();
                    (docs.exit(), asked.elapsed())
                })));
                // It waits for the session's turn by now.
                std::thread::sleep(300 * MS);
            }
        })));
        let kept = keeping.keep(&solve.docs, &never);
        on_durable_step(None);
        assert!(matches!(kept, Ok(Kept::Later)), "{at}: the writing went on before the exit");
        let (exit, took) = leaves.take().expect(at).join().unwrap();
        exit.unwrap_or_else(|e| panic!("{at}: {e:?}"));
        assert!(took < Duration::from_secs(2), "{at}: the exit waited {took:?}");
        assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Same)), "{at}: written again after the exit");
        assert_eq!(solve.killed(&tmp.at("left")), one(&id, "newer"), "{at}");
        // The writing that gave way left nothing.
        let texts = files(&solve.dir).into_keys().filter(|name| name.contains("texts-") || name.ends_with(".tmp"));
        assert_eq!(texts.count(), 1, "{at}");
    }
}

#[test]
fn case_5_an_older_writing_never_follows_a_newer_one() {
    let tmp = Temp::new("order");
    let solve = Solve::new(&tmp.at("solve"));
    let keeper = start(&solve.docs, Duration::ZERO, Duration::ZERO);
    let id = solve.add("0");
    for number in 1..=40 {
        solve.edit(&id, &number.to_string());
        if number % 8 == 0 {
            solve.docs.clone().exit().unwrap();
            let stands = solve.killed(&tmp.at(&format!("exit-{number}")))[&id].parse::<u32>().unwrap();
            assert_eq!(stands, number, "an older text stands after an exit");
        }
    }
    let asked = keeper.bell().ask();
    assert!(keeper.bell().wait(asked, LONG));
    assert_eq!(solve.killed(&tmp.at("end")), one(&id, "40"));
}

#[test]
fn case_5_after_its_end_nothing_is_written_and_the_next_opening_has_the_solve() {
    let tmp = Temp::new("end");
    let [one_dir, other_dir] = ["one", "other"].map(|name| tmp.at(name));
    let large = "x".repeat(4 << 20);
    for round in 0..3 {
        let solve = if round == 0 { Some(Solve::new(&one_dir)) } else { None };
        let back = solve.is_none().then(|| opened(&one_dir));
        let docs = solve.as_ref().map_or_else(|| back.as_ref().unwrap().1.clone(), |solve| solve.docs.clone());
        let mut keeper = start(&docs, Duration::ZERO, Duration::ZERO);
        let id = docs.with(|s| s.open_documents().first().map(|id| (*id).to_owned()));
        let id = id.unwrap_or_else(|| {
            let made = docs.clone().create(DocumentKind::Script).unwrap();
            made.get("document").unwrap().as_str().unwrap().to_owned()
        });
        docs.with(|s| s.edit(&id, format!("{round}{large}").as_bytes())).unwrap();
        // The end comes while it writes, or just before.
        std::thread::sleep(15 * MS * round);
        keeper.stop();
        let stands = files(&one_dir);
        docs.with(|s| s.edit(&id, b"after the end")).unwrap();
        keeper.bell().ask();
        std::thread::sleep(50 * MS);
        assert_eq!(files(&one_dir), stands);
        // Another solve begins at once, and then this one again, whose lock is free.
        drop((docs, back, solve));
        if round == 0 {
            let other = Solve::new(&other_dir);
            let keeper = start(&other.docs, Duration::ZERO, Duration::ZERO);
            let theirs = other.add("the other's");
            until("the other's writing", || keeper.writings() > 0);
            assert!(files(&one_dir) == stands && other.killed(&tmp.at("copy")).contains_key(&theirs));
        }
        let (_store, docs) = opened(&one_dir);
        assert!(texts(&docs).values().all(|text| text.ends_with('x')), "a text of after the end, or of another solve");
    }
}

// ----- 6: a disk that takes nothing -----

#[test]
fn case_6_a_place_that_takes_nothing_is_told_once_and_tried_again() {
    let tmp = Temp::new("trouble");
    let solve = Solve::new(&tmp.at("solve"));
    // A file where the folder of the texts belongs: nothing can be written there, as on a full or write-protected disk.
    let saves = solve.dir.join("saves");
    fs::write(&saves, b"in the way").unwrap();
    let keeper = start(&solve.docs, 30 * MS, 90 * MS);
    let id = solve.add("typed");
    let bell = keeper.bell();
    until("the news of the trouble", || bell.trouble().is_some());
    let news = bell.news();
    for n in 0..20 {
        solve.edit(&id, &format!("typed {n}"));
        std::thread::sleep(20 * MS);
    }
    bell.ask();
    std::thread::sleep(200 * MS);
    assert_eq!((bell.news(), keeper.writings()), (news, 0), "it was told again");
    fs::remove_file(&saves).unwrap();
    until("the writing that follows", || keeper.writings() == 1 && bell.trouble().is_none());
    assert_eq!(solve.killed(&tmp.at("killed")), one(&id, "typed 19"));
    // Trouble that comes again soon is no second sentence.
    #[cfg(windows)]
    {
        let (news, held) = (bell.news(), hold(&saves.join("recovery.json")));
        solve.edit(&id, "typed on");
        std::thread::sleep(400 * MS);
        assert_eq!((bell.news(), bell.trouble().is_some(), keeper.writings()), (news, false, 1));
        drop(held);
        until("the last writing", || keeper.writings() == 2);
    }
}

/// A scanner or a backup has the folder for a moment: the next try goes through, and nobody hears of it.
#[test]
fn case_6_one_writing_that_failed_is_not_told() {
    let tmp = Temp::new("moment");
    let solve = Solve::new(&tmp.at("solve"));
    let saves = solve.dir.join("saves");
    fs::write(&saves, b"in the way").unwrap();
    let keeper = start(&solve.docs, 1000 * MS, 1000 * MS);
    let (id, bell) = (solve.add("typed"), keeper.bell());
    assert!(bell.wait(bell.ask(), 30_000 * MS));
    assert_eq!((bell.news(), bell.trouble().is_some(), keeper.writings()), (0, false, 0));
    fs::remove_file(&saves).unwrap();
    until("the next try", || keeper.writings() == 1);
    assert_eq!((bell.news(), solve.killed(&tmp.at("killed"))), (0, one(&id, "typed")));
}

/// Lets others read the file, as a program that makes a backup does, and lets nobody replace it.
#[cfg(windows)]
fn hold(file: &Path) -> fs::File {
    use std::os::windows::fs::OpenOptionsExt;
    fs::OpenOptions::new().read(true).share_mode(1).open(file).unwrap()
}

#[cfg(windows)]
#[test]
fn case_6_a_file_that_another_program_holds_is_waited_for() {
    let tmp = Temp::new("held");
    let solve = Solve::new(&tmp.at("solve"));
    let mut keeping = Keeping::of(&solve.docs);
    let id = solve.add("first");
    assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
    let held = hold(&solve.dir.join("saves/recovery.json"));
    solve.edit(&id, "second");
    let before = files(&solve.dir);
    for _ in 0..3 {
        assert!(keeping.keep(&solve.docs, &never).is_err());
    }
    assert_eq!(files(&solve.dir), before, "a writing that failed left something");
    drop(held);
    assert!(matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Written(_))));
    assert_eq!(solve.killed(&tmp.at("killed")), one(&id, "second"));
}

#[test]
fn case_6_a_writing_whose_folder_did_not_sync_stops_no_exit() {
    let tmp = Temp::new("sync");
    let solve = Solve::new(&tmp.at("solve"));
    let mut keeping = Keeping::of(&solve.docs);
    let id = solve.add("first");
    // The folder fails to sync once the new selection has its name, and never before.
    let named = Rc::new(Cell::new(false));
    let (seen, fails) = (named.clone(), named.clone());
    on_durable_step(Some(Box::new(move |step, _| seen.set(seen.get() || step == "recovery_rename"))));
    on_sync_directory(Some(Box::new(move |_| fails.get().then(|| Err(io::Error::other("no sync"))))));
    let error = keeping.keep(&solve.docs, &never).expect_err("the folder did not sync");
    assert_eq!(error.code, code::COMMIT_FATE);
    on_durable_step(None);
    on_sync_directory(None);
    assert_eq!(texts(&solve.docs), one(&id, "first"), "the uncertain writing changed the open texts");
    solve.edit(&id, "second");
    solve.docs.clone().exit().unwrap();
    assert_eq!(solve.killed(&tmp.at("killed")), one(&id, "second"));
}

// ----- 7: a solve that is only looked at -----

#[test]
fn case_7_a_solve_that_is_only_looked_at_is_not_written_to() {
    let tmp = Temp::new("look");
    let dir = tmp.at("solve");
    let own = tmp.at("scripts");
    fs::create_dir_all(&own).unwrap();
    fs::write(own.join("mine.6cs"), "saved").unwrap();
    {
        let solve = Solve::new(&dir);
        let mine = solve.open(&own, "mine.6cs");
        solve.edit(&mine, "changed");
        solve.add("untitled");
        solve.docs.clone().exit().unwrap();
    }
    let (_store, docs) = opened(&dir);
    let stands = files(&dir);
    let keeper = start(&docs, Duration::ZERO, Duration::ZERO);
    let _ = docs.with(|s| (s.unsaved_marks(), s.drafts()));
    for _ in 0..3 {
        let asked = keeper.bell().ask();
        assert!(keeper.bell().wait(asked, LONG));
        std::thread::sleep(50 * MS);
    }
    assert_eq!((files(&dir), keeper.writings()), (stands, 0));
}

/// What the host writes down beside a writing: the unsaved scripts with a new text, by the digest of it.
#[test]
fn the_scripts_that_a_writing_kept_are_named_once() {
    let tmp = Temp::new("names");
    let solve = Solve::new(&tmp.at("solve"));
    let keeper = start(&solve.docs, LONG, LONG);
    let (one, two) = (solve.add("one"), solve.add("two"));
    let bell = keeper.bell();
    let keep = || assert!(bell.wait(bell.ask(), LONG));
    keep();
    let name = |id: &str, text: &str| (id.to_owned(), sha256_hex(text.as_bytes()));
    assert_eq!(keeper.take_kept(), BTreeMap::from([name(&one, "one"), name(&two, "two")]));
    solve.edit(&two, "two, changed");
    keep();
    assert_eq!(keeper.take_kept(), BTreeMap::from([name(&two, "two, changed")]));
    assert_eq!(keeper.take_kept(), BTreeMap::new());
}

// ----- any order -----

// Three folders with one file name, and a solver who opens, types, throws away, saves and saves as, while the places or the
// selection take nothing now and then. At every step of a writing another start is made, as after a kill: no unsaved text has
// the file of another one, and in the end the keeper rests and each text has its own.

struct Rng(u64);
impl Rng {
    fn below(&mut self, n: u64) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        (self.0 >> 11) % n
    }
}
struct Model {
    docs: SharedDocuments,
    folders: Folders,
    own: Vec<PathBuf>,
    open: Vec<(String, usize, String)>,
    from: BTreeMap<String, std::collections::BTreeSet<usize>>,
    next: u32,
    rng: Rng,
    log: Vec<String>,
}
impl Model {
    fn act(&mut self) {
        let n = self.own.len() as u64;
        let k = self.rng.below(n) as usize;
        let pick = (!self.open.is_empty()).then(|| self.rng.below(self.open.len() as u64) as usize);
        let held = self.open.iter().any(|(_, at, _)| *at == k);
        match (self.rng.below(8), pick) {
            (0 | 1, _) if !held => {
                let folder = self.folders.grant(&self.own[k]).unwrap();
                let told = self.docs.clone().open(&format!("{folder}/mine.6cs")).unwrap();
                let id = told.get("document").unwrap().as_str().unwrap().to_owned();
                let text = fs::read_to_string(self.own[k].join("mine.6cs")).unwrap();
                self.from.entry(text.clone()).or_default().insert(k);
                self.log.push(format!("open {k} as {id} ({text})"));
                self.open.push((id, k, text));
            }
            (2..=3, Some(i)) => {
                self.next += 1;
                let text = if self.rng.below(5) == 0 { "saved".to_owned() } else { format!("t{}", self.next) };
                let (id, at) = (self.open[i].0.clone(), self.open[i].1);
                self.docs.with(|s| s.edit(&id, text.as_bytes())).unwrap();
                self.from.entry(text.clone()).or_default().insert(at);
                self.log.push(format!("edit {id}@{at}: {text}"));
                self.open[i].2 = text;
            }
            (4 | 5, Some(i)) => {
                let (id, at, _) = self.open.remove(i);
                self.docs.with(|s| s.close(&id, true)).unwrap();
                self.log.push(format!("close {id}@{at}"));
            }
            (6, Some(i)) if !held => {
                let folder = self.folders.grant(&self.own[k]).unwrap();
                let (id, _, text) = self.open[i].clone();
                self.docs.clone().save_as(&id, &format!("{folder}/mine.6cs")).unwrap();
                self.from.entry(text).or_default().insert(k);
                self.log.push(format!("save {id} as {k}"));
                self.open[i].1 = k;
            }
            (7, Some(i)) => {
                let id = self.open[i].0.clone();
                self.docs.clone().save(&id).unwrap();
                self.log.push(format!("save {id}"));
            }
            _ => {}
        }
    }
    /// What the next start has after a kill now: (text, unsaved, state, folder).
    fn next_start(&self, dir: &Path, to: &Path) -> Vec<(String, bool, Option<String>, Option<usize>)> {
        let _ = fs::remove_dir_all(to);
        copy_tree(dir, to);
        let kept =
            fs::read(to.join("saves/places.json")).ok().and_then(|b| json::parse(&b).ok()).unwrap_or(Value::Null);
        let path = |id: &str| {
            let path = PathBuf::from(kept.get("documents")?.get(id)?.as_str()?);
            self.own.iter().position(|own| path.starts_with(own) || path.starts_with(own.canonicalize().unwrap()))
        };
        let (_store, docs) = opened(to);
        let all = docs.with(|s| {
            let of = |id: &str| {
                let t = s.document(id).unwrap();
                let state = t.get("place").and_then(|p| p.get("state")).and_then(Value::as_str).map(str::to_owned);
                let has = t.get("file").is_some_and(|f| f.as_str().is_some());
                (
                    t.get("contents").unwrap().as_str().unwrap().to_owned(),
                    t.get("dirty") == Some(&Value::Bool(true)),
                    state,
                    has.then(|| path(id)).flatten(),
                )
            };
            s.open_documents().into_iter().map(of).collect()
        });
        all
    }
    fn wrong(&self, dir: &Path, to: &Path) -> Option<String> {
        self.next_start(dir, to).into_iter().find_map(|(text, dirty, state, at)| {
            let at = at.filter(|_| dirty && state.is_none() && text != "saved")?;
            (!self.from[&text].contains(&at))
                .then(|| format!("{text} came back beside {at}, was at {:?}", self.from[&text]))
        })
    }
}

fn random(seeds: std::ops::Range<u64>, mid: bool, exits: bool) {
    let mut bad = Vec::new();
    for seed in seeds {
        let tmp = Temp::new("random");
        let solve = Solve::new(&tmp.at("solve"));
        let own: Vec<_> = ["a", "b", "c"].iter().map(|n| tmp.at(n)).collect();
        for own in &own {
            fs::create_dir_all(own).unwrap();
            fs::write(own.join("mine.6cs"), "saved").unwrap();
        }
        let rng = Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1);
        let (docs, folders) = (solve.docs.clone(), solve.folders.clone());
        let model = Model { docs, folders, own, open: vec![], from: BTreeMap::new(), next: 0, rng, log: vec![] };
        let model = Rc::new(RefCell::new(model));
        let mut keeping = Keeping::of(&solve.docs);
        let saves = FsFiles::inside(&solve.dir, "saves").unwrap();
        let (mut places, mut recovery) = (None, None);
        let found = Rc::new(RefCell::new(None::<String>));
        for round in 0..14 {
            let acts = 1 + model.borrow_mut().rng.below(4);
            (0..acts).for_each(|_| model.borrow_mut().act());
            let r = model.borrow_mut().rng.below(6);
            match r {
                0 => places = places.is_none().then(|| solve.places.acquire(&saves, "places.json").unwrap()).flatten(),
                1 => {
                    recovery =
                        recovery.is_none().then(|| solve.places.acquire(&saves, "recovery.json").unwrap()).flatten()
                }
                _ => {}
            }
            model.borrow_mut().log.push(format!(
                "-- keep {round}: places {} recovery {}",
                places.is_none(),
                recovery.is_none()
            ));
            let (m, f, dir, to) = (model.clone(), found.clone(), solve.dir.clone(), tmp.at("killed"));
            // An act is another thread's in the program, and waits while the places are written. Here it is the same thread,
            // so none comes then ([`case_5_a_folders_name_and_the_places_are_never_written_over_each_other`] has two).
            let turn = Cell::new(false);
            on_durable_step(Some(Box::new(move |step, _| {
                turn.set(step == "places_read" || turn.get() && ["temp_sync", "sync_dir"].contains(&step));
                let mut m = m.borrow_mut();
                if mid && !turn.get() && m.rng.below(4) == 0 {
                    m.log.push(format!("   during {step}:"));
                    m.act();
                }
                if f.borrow().is_none() {
                    if let Some(w) = m.wrong(&dir, &to) {
                        *f.borrow_mut() = Some(format!("at {step}: {w}"));
                    }
                }
            })));
            let exit = exits && model.borrow_mut().rng.below(6) == 0;
            let kept = if exit {
                format!("exit {:?}", solve.docs.clone().exit().map(drop))
            } else {
                format!("{:?}", keeping.keep(&solve.docs, &never).map(|k| matches!(k, Kept::Written(_))))
            };
            on_durable_step(None);
            let m = &mut *model.borrow_mut();
            m.log.push(format!("   kept {kept}"));
            if found.borrow().is_none() {
                *found.borrow_mut() = m.wrong(&solve.dir, &tmp.at("killed")).map(|w| format!("after: {w}"));
            }
            if let Some(found) = &*found.borrow() {
                bad.push(format!("seed {seed}: {found}\n{}", m.log.join("\n")));
                break;
            }
        }
        if found.borrow().is_none() {
            drop((places.take(), recovery.take()));
            let m = model.borrow();
            let kept: Vec<_> =
                (0..4).map(|_| keeping.keep(&solve.docs, &never).map(|k| matches!(k, Kept::Written(_)))).collect();
            let stands = solve.files();
            let same = matches!(keeping.keep(&solve.docs, &never), Ok(Kept::Same)) && stands == solve.files();
            let mut has: Vec<_> =
                m.next_start(&solve.dir, &tmp.at("killed")).into_iter().map(|(t, _, s, at)| (t, s, at)).collect();
            let mut want: Vec<_> = m.open.iter().map(|(_, at, t)| (t.clone(), None, Some(*at))).collect();
            (has.sort(), want.sort());
            if !same || has != want || keeping.unplaced().is_some() {
                bad.push(format!(
                    "seed {seed}: END {kept:?} rest {same} has {has:?} want {want:?} {:?}\n{}",
                    keeping.unplaced(),
                    m.log.join("\n")
                ));
            }
        }
        if bad.len() >= 3 {
            break;
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}
/// The acts come between the writings.
#[test]
fn in_any_order_a_text_has_its_own_file_or_none() {
    random(1..16, false, false);
}

/// Some of the writings are exits.
#[test]
fn in_any_order_with_exits_a_text_has_its_own_file_or_none() {
    random(1000..1015, false, true);
}

/// The acts come during the writings as well.
#[test]
fn in_any_order_during_a_writing_a_text_has_its_own_file_or_none() {
    random(2000..2015, true, false);
}

/// The same with the keeper's own thread.
#[test]
fn at_any_time_the_keepers_thread_leaves_what_is_open_with_its_files() {
    let mut bad = Vec::new();
    for seed in 1..25u64 {
        let tmp = Temp::new("thread");
        let solve = Solve::new(&tmp.at("solve"));
        let own: Vec<_> = ["a", "b", "c"].iter().map(|n| tmp.at(n)).collect();
        for own in &own {
            fs::create_dir_all(own).unwrap();
            fs::write(own.join("mine.6cs"), "saved").unwrap();
        }
        let (docs, folders) = (solve.docs.clone(), solve.folders.clone());
        let mut m = Model {
            docs,
            folders,
            own,
            open: vec![],
            from: BTreeMap::new(),
            next: 0,
            rng: Rng(seed.wrapping_mul(0x9E3779B97F4A7C15) | 1),
            log: vec![],
        };
        let keeper = start(&solve.docs, 20 * MS, 60 * MS);
        let mut places = None;
        for _ in 0..60 {
            m.act();
            if m.rng.below(12) == 0 {
                places = match places {
                    None => {
                        solve.places.acquire(&FsFiles::inside(&solve.dir, "saves").unwrap(), "places.json").unwrap()
                    }
                    Some(_) => None,
                };
                m.log.push(format!("-- places free {}", places.is_none()));
            }
            if m.rng.below(25) == 0 {
                let _ = solve.docs.clone().exit();
                m.log.push("-- exit".into());
            }
            std::thread::sleep(MS * m.rng.below(30) as u32);
        }
        drop(places);
        std::thread::sleep(700 * MS);
        let (w, f) = (keeper.writings(), solve.files());
        std::thread::sleep(300 * MS);
        let rest = w == keeper.writings() && f == solve.files();
        let mut has: Vec<_> =
            m.next_start(&solve.dir, &tmp.at("killed")).into_iter().map(|(t, _, s, at)| (t, s, at)).collect();
        let mut want: Vec<_> = m.open.iter().map(|(_, at, t)| (t.clone(), None, Some(*at))).collect();
        (has.sort(), want.sort());
        if !rest || has != want || keeper.bell().trouble().is_some() {
            bad.push(format!(
                "seed {seed}: rest {rest} has {has:?} want {want:?} trouble {:?} writings {w}\n{}",
                keeper.bell().trouble(),
                m.log.join("\n")
            ));
        }
        if bad.len() > 2 {
            break;
        }
    }
    assert!(bad.is_empty(), "{}", bad.join("\n\n"));
}
