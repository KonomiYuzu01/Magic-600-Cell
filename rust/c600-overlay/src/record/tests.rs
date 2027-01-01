//! The workspace record on a disk: its form, the class that stands, two windows on one folder, and a record that is
//! damaged, missing, locked, unreadable, full or cut off at any step of a write.

use std::sync::Barrier;

use c600_digest::sha256_hex;

use super::*;

/// A fresh folder under the build's own directory, never `%TEMP%`.
fn folder(name: &str) -> PathBuf {
    let folder = Path::new(env!("CARGO_MANIFEST_DIR")).join("../target/tmp/c600-overlay-record").join(name);
    let _ = fs::remove_dir_all(&folder);
    folder
}

fn digest(name: &str) -> String {
    sha256_hex(name.as_bytes())
}

fn imported(name: &str) -> Came {
    Came::Imported { origin: digest(name) }
}

fn forked(name: &str, lineage: &[&str]) -> Came {
    Came::Forked { origin: digest(name), lineage: lineage.iter().map(|name| (*name).to_owned()).collect() }
}

/// Ends `record` as a host's end does, and waits for its last write.
fn end(record: Record) {
    drop(record);
}

fn file(folder: &Path) -> Option<String> {
    fs::read_to_string(folder.join(RECORD)).ok()
}

fn names(folder: &Path) -> Vec<String> {
    let Ok(entries) = fs::read_dir(folder) else { return Vec::new() };
    let mut names: Vec<_> = entries.map(|entry| entry.unwrap().file_name().into_string().unwrap()).collect();
    names.sort();
    names
}

/// What a program that starts now finds of `name`.
fn found(folder: &Path, name: &str) -> Finding {
    Record::new(folder).find(&digest(name))
}

/// Waits until nothing waits to be written.
fn written(record: &Record) {
    let deadline = Instant::now() + Duration::from_secs(60);
    while !record.shared.lock().waiting.is_empty() {
        assert!(Instant::now() < deadline, "nothing is written");
        thread::sleep(Duration::from_millis(1));
    }
}

#[test]
fn each_class_comes_back_in_the_next_start_with_its_origin() {
    let folder = folder("classes").join("not there yet");
    let told = [
        ("own", Came::Own),
        ("fork", forked("shipped", &["mine", "std"])),
        ("import", imported("import")),
        ("changed import", imported("import")),
        ("mixed", Came::Unknown),
    ];
    let mut record = Record::new(&folder);
    assert_eq!(record.find(&digest("own")), Finding::Nothing);
    assert!(!folder.exists(), "a reading makes nothing");
    for (name, came) in &told {
        record.note(&digest(name), came);
        assert_eq!(record.find(&digest(name)), Finding::Came(came.clone()), "before it is written");
    }
    end(record);
    for (name, came) in &told {
        assert_eq!(found(&folder, name), Finding::Came(came.clone()));
    }
    assert_eq!(found(&folder, "own, and changed by another program"), Finding::Nothing);
    assert_eq!(names(&folder), [RECORD, RECORD_LOCK]);
    let entries = Entries::parse(file(&folder).unwrap().as_bytes()).unwrap().0;
    assert_eq!(entries.text(None), file(&folder).unwrap(), "one form");
}

/// Neither a path nor a text gets into the record: what is no digest is not taken, and a fork of something that is no
/// module's name is a text of unknown origin.
#[test]
fn the_record_takes_digests_and_module_names_only() {
    let folder = folder("no-text");
    let mut record = Record::new(&folder);
    record.note("export command go()", &Came::Own);
    let long = "m".repeat(MAX_NAME + 1);
    let many = vec!["mine"; MAX_LINEAGE + 1];
    let strange =
        [forked("a", &["C:\\\\Users\\\\solver"]), forked("a", &["a/b"]), forked("a", &[""]), forked("a", &[&long])];
    let bad = [forked("a", &[]), forked("a", &many), Came::Imported { origin: "scripts/mine.6cs".to_owned() }];
    let strange: Vec<_> = strange.into_iter().chain(bad).collect();
    for (at, came) in strange.iter().enumerate() {
        record.note(&digest(&at.to_string()), came);
    }
    end(record);
    for at in 0..strange.len() {
        assert_eq!(found(&folder, &at.to_string()), Finding::Came(Came::Unknown), "{:?}", strange[at]);
    }
    let text = file(&folder).unwrap();
    assert!(!["export", "Users", "a/b", "6cs", "mmm"].iter().any(|part| text.contains(part)), "{text}");
}

/// The same bytes have one class. What was once written here stays the solver's own when somebody sends it back, and an
/// import that is saved again stays an import. Only bytes that the solver wrote here as well are theirs from then on.
#[test]
fn the_more_trusted_class_of_the_same_bytes_stands() {
    let folder = folder("trust");
    let classes = [Came::Own, forked("shipped", &["std"]), imported("other"), Came::Unknown];
    for (i, first) in classes.iter().enumerate() {
        for (j, second) in classes.iter().enumerate() {
            let name = format!("{i} then {j}");
            for came in [first, second] {
                let mut record = Record::new(&folder);
                record.note(&digest(&name), came);
                end(record);
            }
            assert_eq!(found(&folder, &name), Finding::Came(classes[i.min(j)].clone()), "{name}");
        }
    }
    // Of two imports or forks of the same bytes the earlier one stands.
    let mut record = Record::new(&folder);
    for came in [imported("first"), imported("second")] {
        record.note(&digest("twice"), &came);
    }
    end(record);
    assert_eq!(found(&folder, "twice"), Finding::Came(imported("first")));
}

#[test]
fn two_windows_lose_nothing_of_each_other() {
    let folder = folder("two-windows");
    let (mut one, mut two) = (Record::new(&folder), Record::new(&folder));
    // In turn, and each sees what the other one wrote without a restart.
    for turn in 0..6 {
        let (writer, reader) = if turn % 2 == 0 { (&mut one, &mut two) } else { (&mut two, &mut one) };
        let name = format!("turn {turn}");
        assert_eq!(reader.find(&digest(&name)), Finding::Nothing);
        writer.note(&digest(&name), &Came::Own);
        written(writer);
        assert_eq!(reader.find(&digest(&name)), Finding::Came(Came::Own), "{name}");
    }
    // At once.
    let start = Barrier::new(2);
    thread::scope(|scope| {
        for (window, record) in [("one", &mut one), ("two", &mut two)] {
            let start = &start;
            scope.spawn(move || {
                start.wait();
                for n in 0..40 {
                    record.note(&digest(&format!("{window} {n}")), &imported(window));
                    if n % 8 == 0 {
                        written(record);
                    }
                }
            });
        }
    });
    end(one);
    end(two);
    let mut record = Record::new(&folder);
    for turn in 0..6 {
        assert_eq!(record.find(&digest(&format!("turn {turn}"))), Finding::Came(Came::Own));
    }
    for (window, n) in ["one", "two"].iter().flat_map(|window| (0..40).map(move |n| (window, n))) {
        let name = format!("{window} {n}");
        assert_eq!(record.find(&digest(&name)), Finding::Came(imported(window)), "{name}");
    }
    assert_eq!(names(&folder), [RECORD, RECORD_LOCK]);
}

/// Nothing is anybody's own from a record that is damaged or too large. The solver is told once, without a path or a text
/// of the file; the file is kept as it was beside a new one, and what is saved from then on is written down.
#[test]
fn a_damaged_record_says_nothing_and_is_kept_beside_a_new_one() {
    let own = digest("own");
    let whole =
        |entries: &str| format!("{{\"entries\":[{entries}],\"format\":\"{FORMAT}\",\"replaced\":0,\"version\":1}}\n");
    let good = whole(&format!("[\"{own}\",\"own\"]"));
    assert!(Entries::parse(good.as_bytes()).is_some());
    let twice = format!("[\"{own}\",\"own\"],[\"{own}\",\"own\"]");
    for (case, bytes) in [
        ("empty", Vec::new()),
        ("cut", good.as_bytes()[..good.len() / 2].to_vec()),
        ("no UTF-8", b"\xff\xfe\0".to_vec()),
        ("too large", (good.clone() + &" ".repeat(MAX_BYTES as usize)).into_bytes()),
        ("another version", good.replace("\"version\":1", "\"version\":2").into_bytes()),
        ("more replaced than there are", good.replace("\"replaced\":0", "\"replaced\":2").into_bytes()),
        ("another file", good.replace(FORMAT, "magic600-overlay").into_bytes()),
        ("a digest twice", whole(&twice).into_bytes()),
        ("another class", good.replace("\"own\"", "\"built_in\"").into_bytes()),
        ("an entry of another form", good.replace("\"own\"", "\"own\",\"x\"").into_bytes()),
        ("an import without its origin", good.replace("\"own\"", "\"imported\"").into_bytes()),
        ("no digest", good.replace(&own, "secret text").into_bytes()),
    ] {
        let folder = folder("damaged");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(RECORD), &bytes).unwrap();
        let mut record = Record::new(&folder);
        assert_eq!(record.find(&own), Finding::Nothing, "{case}");
        let line = record.take_line().expect(case);
        assert!(line.contains(RECORD) && line.contains("damaged") && !line.contains("secret"), "{case}: {line}");
        assert!(!line.contains("target") && !line.contains(&own), "{case}: {line}");
        record.note(&digest("saved now"), &Came::Own);
        written(&record);
        assert_eq!((record.find(&own), record.take_line()), (Finding::Nothing, None), "{case}: once");
        end(record);
        assert_eq!(found(&folder, "saved now"), Finding::Came(Came::Own), "{case}");
        assert_eq!(fs::read(folder.join("workspace-record.set-aside-1.json")).unwrap(), bytes, "{case}");
        assert_eq!(names(&folder), [RECORD, RECORD_LOCK, "workspace-record.set-aside-1.json"], "{case}");
    }
}

/// What the program knew before the file was damaged is in the new one.
#[test]
fn a_record_that_is_damaged_while_the_program_runs_loses_nothing_that_it_knew() {
    let folder = folder("damaged-late");
    let mut record = Record::new(&folder);
    for name in ["one", "two"] {
        record.note(&digest(name), &imported(name));
    }
    written(&record);
    fs::write(folder.join(RECORD), "damaged").unwrap();
    record.note(&digest("three"), &Came::Own);
    written(&record);
    assert!(record.take_line().is_some());
    end(record);
    for (name, came) in [("one", imported("one")), ("two", imported("two")), ("three", Came::Own)] {
        assert_eq!(found(&folder, name), Finding::Came(came));
    }
}

/// A record that is missing is an empty one, also when it goes while the program runs, and nobody is told.
#[test]
fn a_missing_record_is_an_empty_one() {
    let folder = folder("missing");
    let mut record = Record::new(&folder);
    assert_eq!((record.find(&digest("one")), record.take_line()), (Finding::Nothing, None));
    record.note(&digest("one"), &Came::Own);
    written(&record);
    fs::remove_file(folder.join(RECORD)).unwrap();
    assert_eq!(record.find(&digest("one")), Finding::Came(Came::Own), "this program still knows it");
    record.note(&digest("two"), &Came::Own);
    written(&record);
    assert_eq!(record.take_line(), None);
    end(record);
    assert_eq!(found(&folder, "two"), Finding::Came(Came::Own));
}

/// While another holder keeps the lock, nothing waits for it but the record's own thread: a text is known at once, and
/// it is written when the lock is free. The solver is told once.
#[test]
fn a_locked_record_is_written_when_the_lock_is_free() {
    let folder = folder("locked");
    let mut record = Record::new(&folder);
    record.note(&digest("before"), &Came::Own);
    written(&record);
    let before = file(&folder);
    let lock = FolderLock::try_acquire(&folder, RECORD_LOCK).unwrap();
    record.note(&digest("one"), &Came::Own);
    assert_eq!(record.find(&digest("one")), Finding::Came(Came::Own));
    let deadline = Instant::now() + Duration::from_secs(60);
    let line = loop {
        if let Some(line) = record.take_line() {
            break line;
        }
        assert!(Instant::now() < deadline, "nobody is told");
        thread::sleep(Duration::from_millis(5));
    };
    assert!(line.contains("another program window holds its lock"), "{line}");
    assert_eq!(file(&folder), before);
    assert_eq!(found(&folder, "before"), Finding::Came(Came::Own), "a reading needs no lock");
    record.note(&digest("two"), &Came::Own);
    drop(lock);
    end(record);
    for name in ["before", "one", "two"] {
        assert_eq!(found(&folder, name), Finding::Came(Came::Own), "{name}");
    }
}

/// A file that the system does not give is no empty record: nothing is known of a text meanwhile (BND.21). One that never
/// reads is set aside with the next write.
#[test]
fn an_unreadable_record_says_that_nothing_is_known() {
    let folder = folder("unreadable");
    // The system opens no folder as a file.
    fs::create_dir_all(folder.join(RECORD)).unwrap();
    let mut record = Record::new(&folder);
    assert_eq!(record.find(&digest("one")), Finding::Unreadable);
    let line = record.take_line().expect("a line");
    assert!(line.contains(RECORD) && line.contains("does not read"), "{line}");
    assert_eq!((record.find(&digest("one")), record.take_line()), (Finding::Unreadable, None));
    record.hold("s1", &digest("one"));
    record.preload();
    end(record);
    assert_eq!(names(&folder), [RECORD], "without anything to write it is left where it is");
    let mut record = Record::new(&folder);
    record.note(&digest("two"), &Came::Own);
    assert_eq!(record.find(&digest("two")), Finding::Came(Came::Own));
    written(&record);
    assert_eq!(record.find(&digest("one")), Finding::Nothing);
    end(record);
    assert_eq!(found(&folder, "two"), Finding::Came(Came::Own));
    assert_eq!(names(&folder), [RECORD, RECORD_LOCK, "workspace-record.set-aside-1.json"]);
}

/// The longest unused entries go first. A text that is used again stays, and so does the one of a script that is open,
/// also when another window fills the record.
#[test]
fn a_full_record_drops_the_longest_unused_and_never_an_open_script() {
    let folder = folder("full");
    let mut record = Record::new(&folder);
    for name in ["open", "used", "unused"] {
        record.note(&digest(name), &imported(name));
    }
    record.hold("s1", &digest("open"));
    written(&record);
    let mut other = Record::new(&folder);
    let fill = |other: &mut Record, part: usize, count: usize| {
        (0..count).for_each(|n| other.note(&digest(&format!("{part}/{n}")), &Came::Own));
        written(other);
    };
    fill(&mut other, 0, MAX_ENTRIES / 2 + 1);
    // An opening is a use, and is written down with the next write.
    assert_eq!(record.find(&digest("used")), Finding::Came(imported("used")));
    record.note(&digest("run"), &Came::Own);
    written(&record);
    fill(&mut other, 1, MAX_ENTRIES / 2);
    assert_eq!(found(&folder, "unused"), Finding::Nothing);
    assert_eq!(found(&folder, "used"), Finding::Came(imported("used")));
    fill(&mut other, 2, MAX_ENTRIES);
    assert_eq!([found(&folder, "used"), found(&folder, "open")], [Finding::Nothing, Finding::Nothing]);
    assert_eq!(record.find(&digest("open")), Finding::Came(imported("open")), "the window that has it open knows it");
    end(record);
    assert_eq!(found(&folder, "open"), Finding::Came(imported("open")), "its end puts it back");
    assert_eq!(found(&folder, &format!("2/{}", MAX_ENTRIES - 1)), Finding::Came(Came::Own));

    // A closed script is one of all.
    let mut record = Record::new(&folder);
    assert_eq!(record.find(&digest("open")), Finding::Came(imported("open")));
    record.hold("s1", &digest("open"));
    record.release(Some("s1"));
    fill(&mut other, 3, MAX_ENTRIES);
    end(record);
    assert_eq!(found(&folder, "open"), Finding::Nothing);
    let entries = Entries::parse(file(&folder).unwrap().as_bytes()).unwrap().0;
    assert_eq!(entries.came.len(), MAX_ENTRIES);
    end(other);
}

/// Each save of a script gives it another digest. The replaced ones go before a script that was only kept meanwhile.
#[test]
fn many_saves_of_one_script_push_no_other_one_out() {
    let folder = folder("replaced");
    let mut record = Record::new(&folder);
    record.note(&digest("kept"), &Came::Own);
    record.note(&digest("copy"), &Came::Own);
    record.hold("copied", &digest("copy"));
    record.hold("copied too", &digest("copy"));
    let saves = MAX_ENTRIES + 10;
    for n in 0..saves {
        record.note(&digest(&n.to_string()), &Came::Own);
        record.hold("busy", &digest(&n.to_string()));
        if n % 512 == 0 {
            written(&record);
        }
    }
    record.hold("copied", &digest("0"));
    record.release(None);
    end(record);
    for (name, finding) in [
        ("kept", Finding::Came(Came::Own)),
        ("copy", Finding::Came(Came::Own)),
        // Of the replaced ones the earliest went first.
        (&*(saves - 1).to_string(), Finding::Came(Came::Own)),
        (&*(saves - 2).to_string(), Finding::Came(Came::Own)),
        ("1", Finding::Nothing),
    ] {
        assert_eq!(found(&folder, name), finding, "{name}");
    }
}

/// The host has the file read before anybody asks, and hears then of a damaged one.
#[test]
fn a_preloaded_record_is_known_before_the_first_look() {
    let folder = folder("preloaded");
    let mut record = Record::new(&folder);
    record.preload();
    end(record);
    assert!(!folder.exists(), "a reading makes nothing");
    let mut record = Record::new(&folder);
    record.note(&digest("one"), &imported("one"));
    end(record);
    let mut record = Record::new(&folder);
    record.preload();
    let deadline = Instant::now() + Duration::from_secs(60);
    while record.shared.lock().known.get(&digest("one")).is_none() {
        assert!(Instant::now() < deadline, "the file is not read");
        thread::sleep(Duration::from_millis(1));
    }
    end(record);
    fs::write(folder.join(RECORD), "damaged").unwrap();
    let mut record = Record::new(&folder);
    record.preload();
    let line = loop {
        if let Some(line) = record.take_line() {
            break line;
        }
        assert!(Instant::now() < deadline, "nobody is told");
        thread::sleep(Duration::from_millis(1));
    };
    assert!(line.contains("damaged"), "{line}");
    end(record);
    assert_eq!(names(&folder), [RECORD, RECORD_LOCK, "workspace-record.set-aside-1.json"]);
}

/// The place of the solver's own record in `folder`.
fn own(folder: &Path) -> Place {
    Place { folder: folder.to_owned(), account: None }
}

/// A practice copy has each class as the solve has it, also of a text that is not written down yet, and so has a copy of
/// that copy. What is noted there is never known in the solve, and the copy may be moved.
#[test]
fn a_copy_knows_what_its_solve_knows_and_gives_nothing_back() {
    let (solve, first, second) = (folder("copied-solve"), folder("copied-first"), folder("copied-second"));
    let told = [
        ("own", Came::Own),
        ("fork", forked("shipped", &["mine", "std"])),
        ("import", imported("import")),
        ("mixed", Came::Unknown),
    ];
    let mut record = Record::new(&solve);
    for (name, came) in &told[1..] {
        record.note(&digest(name), came);
    }
    written(&record);
    // Another program window keeps the lock, so this one is known and not written.
    let lock = FolderLock::try_acquire(&solve, RECORD_LOCK).unwrap();
    record.note(&digest("own"), &Came::Own);
    let text = record.known().copied("account", &[]).unwrap();
    fs::create_dir_all(&first).unwrap();
    fs::write(first.join(RECORD), text).unwrap();
    let mut copy = Record::of_copy(&first, "account");
    for (name, came) in &told {
        assert_eq!(copy.find(&digest(name)), Finding::Came(came.clone()), "{name}");
    }
    assert_eq!(copy.find(&digest("nobody's")), Finding::Nothing);
    copy.note(&digest("typed in the copy"), &Came::Own);
    copy.note(&digest("import"), &imported("another origin"));
    written(&copy);

    let text = copy.known().copied("account", &[]).unwrap();
    fs::create_dir_all(&second).unwrap();
    fs::write(second.join(RECORD), text).unwrap();
    let read = Record::of_copy(&second, "account");
    read.read();
    let moved = second.with_file_name("copied-moved");
    let _ = fs::remove_dir_all(&moved);
    fs::rename(&second, &moved).unwrap();
    let mut read = read.goes_on_in(&moved);
    for (name, came) in told.iter().chain([&("typed in the copy", Came::Own)]) {
        assert_eq!(read.find(&digest(name)), Finding::Came(came.clone()), "{name}");
    }
    assert_eq!((copy.take_line(), read.take_line()), (None, None));
    read.note(&digest("after the move"), &Came::Own);
    end(read);
    assert!(!second.exists(), "nothing is written where the copy was");
    assert_eq!(Record::of_copy(&moved, "account").find(&digest("after the move")), Finding::Came(Came::Own));

    drop(lock);
    written(&record);
    end(copy);
    let mut again = Record::new(&solve);
    for of in [&mut record, &mut again] {
        for name in ["typed in the copy", "after the move"] {
            assert_eq!(of.find(&digest(name)), Finding::Nothing, "{name}");
        }
        assert_eq!(of.find(&digest("import")), Finding::Came(imported("import")));
    }
}

/// What somebody else wrote about their texts is not believed: in a copy that came from them, in one that does not say whose
/// it is, and in the place of the solver's own record. It is kept, and the solver is told once.
#[test]
fn a_strangers_list_says_nothing() {
    let theirs = folder("theirs");
    let mut record = Record::new(&theirs);
    record.note(&digest("stranger's"), &Came::Own);
    end(record);
    let plain = file(&theirs).unwrap();
    let named = Record::new(&theirs).known().copied("another", &[]).unwrap();
    for (case, text, account) in [
        ("another account", &named, Some("account")),
        ("no account", &plain, Some("account")),
        ("a copy's in the account", &named, None),
    ] {
        let folder = folder("strangers");
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(RECORD), text).unwrap();
        let open = || account.map_or_else(|| Record::new(&folder), |account| Record::of_copy(&folder, account));
        let known = open().known().copied("account", &[]).unwrap();
        assert!(!known.contains(&digest("stranger's")), "{case}: no copy of it has it");
        let mut record = open();
        assert_eq!(record.find(&digest("stranger's")), Finding::Nothing, "{case}");
        let line = record.take_line().expect(case);
        assert!(line.contains(RECORD) && line.contains("not made for you"), "{case}: {line}");
        record.note(&digest("typed here"), &Came::Own);
        written(&record);
        assert_eq!((record.find(&digest("stranger's")), record.take_line()), (Finding::Nothing, None), "{case}: once");
        end(record);
        let mut again = open();
        assert_eq!(again.find(&digest("typed here")), Finding::Came(Came::Own), "{case}");
        assert_eq!((again.find(&digest("stranger's")), again.take_line()), (Finding::Nothing, None), "{case}");
        assert_eq!(fs::read_to_string(folder.join("workspace-record.set-aside-1.json")).unwrap(), *text, "{case}");
        // A note of a worker follows the same rule.
        fs::write(folder.join(RECORD), text).unwrap();
        open().known().note_now(&digest("noted"), &Came::Own, &|| false).unwrap();
        let mut again = open();
        assert_eq!(again.find(&digest("noted")), Finding::Came(Came::Own), "{case}");
        assert_eq!(again.find(&digest("stranger's")), Finding::Nothing, "{case}");
    }
}

/// A record that does not read now says nothing of any class, so no copy is made of it. One that is damaged says as much
/// as in the solve: what the program knew before.
#[test]
fn a_copy_of_a_record_that_does_not_read() {
    let folder = folder("copied-unread");
    let mut record = Record::new(&folder);
    record.note(&digest("one"), &Came::Own);
    written(&record);
    fs::write(folder.join(RECORD), "damaged").unwrap();
    let text = record.known().copied("account", &[]).unwrap();
    assert!(text.contains(&digest("one")), "{text}");
    fs::remove_file(folder.join(RECORD)).unwrap();
    fs::create_dir(folder.join(RECORD)).unwrap();
    let before = names(&folder);
    Record::new(&folder).known().copied("account", &[]).unwrap_err();
    assert_eq!(names(&folder), before, "nothing is written or set aside");
}

/// Long entries fill the file before the number does. The file stays one that reads.
#[test]
fn the_file_never_gets_larger_than_what_is_read() {
    let long = "m".repeat(MAX_NAME);
    let came = forked("a", &[long.as_str(); MAX_LINEAGE]);
    let told: Vec<_> = (0..700).map(|n| (digest(&n.to_string()), came.clone())).collect();
    let mut entries = Entries::default();
    assert!(Load { told, held: vec![(digest("0"), came.clone())], replaced: Vec::new() }.apply(&mut entries));
    let text = entries.text(None);
    assert!(text.len() as u64 <= MAX_BYTES && text.len() as u64 > MAX_BYTES - 4_096, "{} bytes", text.len());
    assert!(entries.get(&digest("0")).is_some() && entries.get(&digest("1")).is_none());
    assert!(entries.get(&digest("699")).is_some());
}

/// A write that is cut off at any step leaves the record before it or the one after it, whole, and no file of its own;
/// the next write brings the rest.
#[test]
fn a_write_that_ends_at_any_step_leaves_a_whole_record() {
    use WriteStep::{Lock, MakeFolder, Publish, SetAside, SyncFolder, WriteTemp};
    for damaged in [false, true] {
        for step in [MakeFolder, Lock, SetAside, WriteTemp, Publish, SyncFolder] {
            let folder = folder("steps");
            let mut record = Record::new(&folder);
            record.note(&digest("before"), &Came::Own);
            end(record);
            if damaged {
                fs::write(folder.join(RECORD), "damaged").unwrap();
            }
            let load = Load { told: vec![(digest("one"), Came::Own)], held: Vec::new(), replaced: Vec::new() };
            let mut met = false;
            let done = write(&own(&folder), &load, &Entries::default, PATIENCE, &mut |at| {
                met |= at == step;
                if at == step {
                    return Err(io::Error::other("cut off"));
                }
                Ok(())
            });
            assert_eq!(met, damaged || step != SetAside, "{step:?}");
            let there = done.is_ok();
            assert_eq!(there, step == SyncFolder || !met, "{step:?}");
            assert!(!names(&folder).iter().any(|name| name.ends_with(".tmp")), "{step:?}: {:?}", names(&folder));
            let one = if there { Finding::Came(Came::Own) } else { Finding::Nothing };
            assert_eq!(found(&folder, "one"), one, "{step:?}, damaged: {damaged}");
            if !damaged {
                assert_eq!(found(&folder, "before"), Finding::Came(Came::Own), "{step:?}");
            }
            assert!(write(&own(&folder), &load, &Entries::default, PATIENCE, &mut |_| Ok(())).is_ok(), "{step:?}");
            assert_eq!(found(&folder, "one"), Finding::Came(Came::Own), "{step:?}");
        }
    }
}

/// A script that is run again and again, or saved unchanged, writes nothing: its entry is there.
#[test]
fn a_known_text_is_not_written_again() {
    let folder = folder("known");
    let mut record = Record::new(&folder);
    record.note(&digest("one"), &Came::Own);
    end(record);
    let load =
        Load { told: vec![(digest("one"), Came::Own)], held: vec![(digest("one"), Came::Own)], replaced: Vec::new() };
    let done = write(&own(&folder), &load, &Entries::default, PATIENCE, &mut |step| panic!("{step:?}")).unwrap();
    assert_eq!((done.entries.came.len(), done.aside), (1, None));
}

/// A question that is no use of a text finds the same and writes nothing, also where a use gives the entry a newer place.
#[test]
fn a_look_at_a_text_is_no_use_of_it() {
    let folder = folder("look");
    let mut record = Record::new(&folder);
    record.note(&digest("old"), &Came::Own);
    (0..=MAX_ENTRIES / 2).for_each(|n| record.note(&digest(&n.to_string()), &Came::Own));
    end(record);
    let before = file(&folder);
    let record = Record::new(&folder);
    assert_eq!(record.look(&digest("old")), Finding::Came(Came::Own));
    assert_eq!(record.look(&digest("never seen")), Finding::Nothing);
    end(record);
    assert_eq!(file(&folder), before);
    let mut record = Record::new(&folder);
    assert_eq!(record.find(&digest("old")), Finding::Came(Came::Own));
    end(record);
    assert_ne!(file(&folder), before, "a use is written down");
}

/// The costs on the caller's thread and of a write, for a full record. `cargo test --release -- --ignored --nocapture`.
#[test]
#[ignore = "a measurement"]
fn a_full_record_on_a_disk() {
    let folder = folder("measured");
    let mut record = Record::new(&folder);
    let name = |n: usize| digest(&n.to_string());
    (0..MAX_ENTRIES).for_each(|n| record.note(&name(n), &imported("somebody's")));
    end(record);
    println!("{} entries, {} bytes", MAX_ENTRIES, file(&folder).unwrap().len());
    let timed = |what: &str, runs: usize, work: &mut dyn FnMut(usize)| {
        let mut times: Vec<_> = (0..runs)
            .map(|n| {
                let start = Instant::now();
                work(n);
                start.elapsed()
            })
            .collect();
        times.sort();
        println!("{what}: median {:?}, longest {:?} of {runs}", times[runs / 2], times[runs - 1]);
    };
    let mut records: Vec<_> = (0..200).map(|_| Record::new(&folder)).collect();
    timed("the first look, which reads the file", 200, &mut |n| {
        assert!(matches!(records[n].find(&name(n)), Finding::Came(_)));
    });
    timed("a look at a known import", 200, &mut |n| {
        records[0].find(&name(n));
    });
    timed("a look at an unknown text", 200, &mut |n| {
        records[0].find(&name(MAX_ENTRIES + n));
    });
    timed("the first note, which starts the thread", 100, &mut |n| records[n].note(&name(n), &imported("x")));
    timed("a note", 200, &mut |n| records[0].note(&name(2 * MAX_ENTRIES + n), &Came::Own));
    records.drain(..).for_each(end);
    timed("a write", 100, &mut |n| {
        let load = Load { told: vec![(name(3 * MAX_ENTRIES + n), Came::Own)], held: Vec::new(), replaced: Vec::new() };
        write(&own(&folder), &load, &Entries::default, PATIENCE, &mut |_| Ok(())).unwrap();
    });
}
