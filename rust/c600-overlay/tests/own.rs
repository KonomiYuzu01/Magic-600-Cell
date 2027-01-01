//! The solver's own modules in the overlay's folder (K2's package C3b). What must never happen, by its number:
//!
//! 1. A module that is damaged, cut, exchanged or from another folder is used, or is repaired without a word.
//! 2. An entry names a module that is not wholly on the disk, wherever a write stops.
//! 3. A copy is in force without the confirmed entry, or after its undo, after the way back or in safe mode.
//! 4. A copy's record is another one than the host gave, a copy of a copy loses its line, or two lines are mixed.
//! 5. An entry holds that the program did not find fit.
//! 6. A module goes that something needs, or the folder grows over its bound.
//! 7. Of two windows that write at the same time one loses a module.
//! 8. A refusal does not name the module, what is wrong and what still works.

mod common;

use std::collections::BTreeSet;
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier};
use std::time::{Duration, Instant};

use c600_command::customisation::{Operation, OverlayStep, Run};
use c600_overlay::own::{MAX_ARCHIVE_BYTES, MAX_FILES, MAX_LINE};
use c600_overlay::{
    changes, content, lay, plan, replace, step, take_back, Archive, Copies, Held, KeepStep, Laid, Overlay, Own,
    Product, Store, Tool, WriteStep, FILE, IDENTITY, LOCK, MODULES, VERSIONS,
};
use common::{folder, PRODUCT};

fn own(module: &str, text: &str) -> Own {
    let record = format!("{{\"class\":\"forked_built_in\",\"module\":\"{module}\"}}\n");
    Own { module: module.into(), record, text: format!("module {module} requires [];\n{text}\n") }
}

fn tool(replaces: &str, module: &str, digest: &str) -> Tool {
    Tool { replaces: replaces.into(), module: module.into(), digest: digest.into() }
}

fn with(tools: &[Tool]) -> Overlay {
    Overlay { tools: tools.to_vec(), ..Overlay::default() }
}

fn path(folder: &Path, digest: &str) -> PathBuf {
    folder.join(MODULES).join(format!("{digest}.txt"))
}

fn product(copies: Copies) -> Product {
    Product { copies: Some(copies), ..Product::parse(PRODUCT.as_bytes()).unwrap() }
}

/// What a start or a preview lays: the archive is read, and `fits` is the program's judgement, which refuses each text
/// with the word `unfit`.
fn laid(archive: &Archive, overlay: &Overlay) -> Laid {
    let mut fits = |tool: &Tool, line: &[Own]| match line[0].text.contains("unfit") {
        true => Err(format!("{} does not give what {} gives", tool.module, tool.replaces)),
        false => Ok(()),
    };
    lay(&product(archive.found(&[overlay], &mut fits)), overlay)
}

fn dropped(laid: &Laid) -> Vec<(&str, &str)> {
    laid.dropped.iter().map(|one| (one.place.as_str(), one.code)).collect()
}

/// Writes the overlay with `tools` in `folder`, confirmed.
fn confirm(folder: &Path, tools: &[Tool]) -> Result<(), String> {
    let mut store = Store::open(folder, false);
    let prepared = store.prepare(Overlay { tools: tools.to_vec(), ..store.overlay().clone() })?;
    store.commit(prepared)
}

/// Everything under `folder`, by its path in it.
fn tree(folder: &Path) -> Vec<(String, Vec<u8>)> {
    let mut all = Vec::new();
    let mut next = vec![folder.to_owned()];
    while let Some(at) = next.pop() {
        for entry in std::fs::read_dir(at).unwrap().map(Result::unwrap) {
            match entry.path().is_dir() {
                true => next.push(entry.path()),
                false => all.push((
                    entry.path().strip_prefix(folder).unwrap().to_string_lossy().replace('\\', "/"),
                    std::fs::read(entry.path()).unwrap_or_default(),
                )),
            }
        }
    }
    all.sort();
    all
}

#[test]
fn n1_a_damaged_cut_exchanged_or_foreign_module_is_not_used_nor_repaired_silently() {
    let away = folder("own-n1-away");
    let foreign = Store::open(&away, false).archive().unwrap().keep(&[own("mine", "one")]).unwrap().digest;
    type Harm = fn(&Path, &Path);
    let harms: [(&str, Harm); 6] = [
        ("damaged", |file, _| {
            let mut bytes = std::fs::read(file).unwrap();
            let at = bytes.len() - 3;
            bytes[at] ^= 1;
            std::fs::write(file, bytes).unwrap();
        }),
        ("cut", |file, _| {
            let bytes = std::fs::read(file).unwrap();
            std::fs::write(file, &bytes[..bytes.len() / 2]).unwrap();
        }),
        ("empty", |file, _| std::fs::write(file, "").unwrap()),
        ("exchanged", |file, other| std::fs::write(file, std::fs::read(other).unwrap()).unwrap()),
        ("a folder", |file, _| {
            std::fs::remove_file(file).unwrap();
            std::fs::create_dir(file).unwrap();
        }),
        ("gone", |file, _| std::fs::remove_file(file).unwrap()),
    ];
    for (what, harm) in harms {
        let folder = folder("own-n1");
        let archive = Store::open(&folder, false).archive().unwrap();
        let mine = archive.keep(&[own("mine", "one")]).unwrap().digest;
        let other = archive.keep(&[own("other", "two")]).unwrap().digest;
        let tools = [tool("words", "mine", &mine), tool("trees", "other", &other)];
        confirm(&folder, &tools).unwrap();
        harm(&path(&folder, &mine), &path(&folder, &other));
        let before = tree(&folder);

        let archive = Store::open(&folder, false).archive().unwrap();
        let why = archive.line("mine", &mine).err().unwrap_or_else(|| panic!("a module that is {what} was read"));
        assert!(why.starts_with("your module mine cannot be used: "), "{what}: {why}");
        let laid = laid(&archive, &with(&tools));
        assert_eq!(dropped(&laid), [("tools[0]", "does-not-fit")], "{what}");
        assert!(laid.dropped[0].message.ends_with("; words stays the built-in module"), "{}", laid.dropped[0].message);
        assert_eq!(laid.tools.keys().collect::<Vec<_>>(), ["trees"], "{what}: the other one stays in force");
        assert_eq!(tree(&folder), before, "{what}: reading repairs nothing");
        if ["gone", "a folder"].contains(&what) {
            continue;
        }
        // The solver keeps the same module again: the damaged file stays beside it, and the answer says so.
        let harmed = std::fs::read(path(&folder, &mine)).unwrap();
        let saved = archive.keep(&[own("mine", "one")]).unwrap();
        let aside = format!("{mine}.set-aside-1.json");
        assert_eq!((saved.digest.as_str(), saved.told.len()), (mine.as_str(), 1), "{what}");
        assert!(saved.told[0].contains(&aside), "{}", saved.told[0]);
        assert_eq!(std::fs::read(folder.join(MODULES).join(aside)).unwrap(), harmed);
        assert_eq!(archive.line("mine", &mine).unwrap(), [own("mine", "one")]);
    }

    // A file of another folder's archive, an entry with another name, and a digest that is a path.
    let folder = folder("own-n1");
    let archive = Store::open(&folder, false).archive().unwrap();
    let mine = archive.keep(&[own("mine", "one")]).unwrap().digest;
    assert_ne!(mine, foreign, "two folders give one module two digests");
    std::fs::copy(path(&away, &foreign), path(&folder, &foreign)).unwrap();
    assert!(archive.line("mine", &foreign).unwrap_err().contains("another folder"));
    assert!(archive.line("other", &mine).unwrap_err().contains("holds mine"));
    std::fs::write(folder.join("loose.txt"), std::fs::read(path(&folder, &mine)).unwrap()).unwrap();
    assert!(archive.line("mine", "../loose").is_err());
    assert!(archive.line("mine", &mine.to_uppercase()).is_err());
    // Without the archive's own name nothing says whose the files are.
    std::fs::remove_file(folder.join(MODULES).join(IDENTITY)).unwrap();
    assert!(archive.line("mine", &mine).is_err());
    assert!(archive.keep(&[own("new", "x")]).unwrap_err().contains(IDENTITY));
}

/// A write that stops after it renamed a damaged file still tells the new name.
#[test]
fn n1_a_write_that_fails_tells_what_it_set_aside() {
    let folder = folder("own-n1-aside");
    let archive = Store::open(&folder, false).archive().unwrap();
    let mine = archive.keep(&[own("mine", "one")]).unwrap().digest;
    let mut n = 0;
    for stop in [KeepStep::WriteTemp, KeepStep::Publish, KeepStep::SyncModules] {
        std::fs::write(path(&folder, &mine), "cut").unwrap();
        let mut hook = |step| if step == stop { Err(io::Error::from(io::ErrorKind::StorageFull)) } else { Ok(()) };
        let why = archive.keep_with_hook(&[own("mine", "one")], &mut hook).unwrap_err();
        n += 1;
        let aside = format!("{MODULES}/{mine}.set-aside-{n}.json");
        assert!(why.contains(&aside), "{stop:?}: {why}");
        assert_eq!(std::fs::read(folder.join(aside)).unwrap(), b"cut");
    }
    // The name of the archive as well.
    std::fs::write(folder.join(MODULES).join(IDENTITY), "cut").unwrap();
    let mut hook = |step| if step == KeepStep::WriteTemp { Err(io::ErrorKind::StorageFull.into()) } else { Ok(()) };
    let why = archive.keep_with_hook(&[own("mine", "one")], &mut hook).unwrap_err();
    assert!(why.contains("archive.set-aside-1.json"), "{why}");
    assert_eq!(std::fs::read(folder.join(MODULES).join("archive.set-aside-1.json")).unwrap(), b"cut");
    archive.keep(&[own("mine", "one")]).unwrap();
    archive.line("mine", &mine).unwrap();
}

/// The archive's own name is made again only out of what every whole module says, with a word, and never guessed.
#[test]
fn n1_the_name_of_the_archive_is_made_again_only_when_all_modules_agree() {
    let away = folder("own-n1-name-away");
    let foreign = Store::open(&away, false).archive().unwrap().keep(&[own("far", "one")]).unwrap().digest;
    type Lose = fn(&Path);
    let losses: [(&str, Lose); 2] = [
        ("missing", |file| std::fs::remove_file(file).unwrap()),
        ("damaged", |file| std::fs::write(file, "{\"id\":").unwrap()),
    ];
    for (what, lose) in losses {
        let folder = folder("own-n1-name");
        let archive = Store::open(&folder, false).archive().unwrap();
        // Before there is a module there is nothing to do, and nothing is written.
        assert_eq!(archive.mend().unwrap(), Vec::<String>::new());
        assert!(!folder.join(MODULES).exists());
        let [mine, other] = ["mine", "other"].map(|name| archive.keep(&[own(name, "one")]).unwrap().digest);
        let name = folder.join(MODULES).join(IDENTITY);
        let had = std::fs::read(&name).unwrap();
        assert_eq!(archive.mend().unwrap(), Vec::<String>::new());

        // Reading repairs nothing, and says what does.
        lose(&name);
        let before = tree(&folder);
        let why = archive.line("mine", &mine).unwrap_err();
        assert!(why.contains(IDENTITY) && why.contains(what) && why.contains("next start"), "{why}");
        assert_eq!(tree(&folder), before);
        // A damaged module says nothing, and the whole one is enough.
        std::fs::write(path(&folder, &other), "cut").unwrap();
        let told = archive.mend().unwrap().join("; ");
        assert!(told.contains(IDENTITY) && told.contains(what) && told.contains("made again"), "{told}");
        assert_eq!(std::fs::read(&name).unwrap(), had);
        assert_eq!(told.contains("archive.set-aside-1.json"), what == "damaged", "{told}");
        archive.line("mine", &mine).unwrap();
        assert_eq!(archive.mend().unwrap(), Vec::<String>::new());
        // The next write does it as well.
        lose(&name);
        let saved = archive.keep(&[own("new", "two")]).unwrap();
        assert!(saved.told.iter().any(|told| told.contains("made again")), "{:?}", saved.told);
        assert_eq!(std::fs::read(&name).unwrap(), had);

        // Modules of two folders: nothing says which are the solver's.
        lose(&name);
        std::fs::copy(path(&away, &foreign), path(&folder, &foreign)).unwrap();
        let refused = |why: &str| {
            let before = tree(&folder);
            for told in [archive.mend().unwrap_err(), archive.keep(&[own("more", "x")]).unwrap_err()] {
                assert!(told.contains(IDENTITY) && told.contains(what) && told.contains(why), "{told}");
            }
            assert_eq!(tree(&folder), before);
        };
        refused("more than one folder");
        refused("move the modules that are not yours out of modules");
        // No whole module at all: nothing says the name.
        for (file, _) in tree(&folder).iter().filter(|(file, _)| file.ends_with(".txt")) {
            std::fs::write(folder.join(file), "cut").unwrap();
        }
        refused("every module in modules is damaged");
        refused("move the folder modules away");
        // A module that cannot be judged by this program.
        let text = "{\"form\":2}\nx\n";
        std::fs::write(path(&folder, &c600_digest::sha256_hex(text.as_bytes())), text).unwrap();
        refused("a form that this version of the program does not know");
    }
}

#[test]
fn n2_a_stop_at_any_step_leaves_the_state_before_or_after() {
    let old = |archive: &Archive| tool("words", "mine", &archive.keep(&[own("mine", "one")]).unwrap().digest);
    let line = [own("later", "three"), own("next", "two")];
    let mut stops = 0;
    for stop in 0_usize.. {
        let folder = folder("own-n2");
        let mut store = Store::open(&folder, false);
        // Every other run starts in a folder that has no archive yet.
        let before = match stop % 2 {
            0 => with(&[old(&store.archive().unwrap())]),
            _ => Overlay::default(),
        };
        if stop % 2 == 0 {
            store.commit(store.prepare(before.clone()).unwrap()).unwrap();
        }
        let left = std::cell::Cell::new(stop / 2);
        let step = || match left.replace(left.get().wrapping_sub(1)) {
            0 => Err(io::Error::from(io::ErrorKind::StorageFull)),
            _ => Ok(()),
        };
        let kept = store.archive().unwrap().keep_with_hook(&line, &mut |_| step());
        let written = kept.and_then(|saved| {
            let after = with(&[tool("words", "later", &saved.digest)]);
            let prepared = store.prepare(after.clone())?;
            store.commit_with_hook(prepared, &mut |_| step()).map(|()| after.clone()).or_else(|error| {
                match error.published {
                    true => Ok(after),
                    false => Err(error.message),
                }
            })
        });
        let ran_through = written.is_ok() && left.get() < usize::MAX / 2;

        let reopened = Store::open(&folder, false);
        assert_eq!(reopened.overlay(), written.as_ref().unwrap_or(&before), "stop {stop}");
        let archive = reopened.archive().unwrap();
        for tool in &reopened.overlay().tools {
            archive.line(&tool.module, &tool.digest).unwrap_or_else(|why| panic!("stop {stop}: {why}"));
        }
        assert!(tree(&folder).iter().all(|(name, _)| !name.ends_with(".tmp")), "stop {stop}");
        // The same act goes through afterwards.
        let saved = archive.keep(&line).unwrap();
        assert_eq!(archive.line("later", &saved.digest).unwrap(), line);
        if ran_through {
            break;
        }
        stops += 1;
    }
    assert!(stops > 30, "the hook sees every step of both writes, and saw {stops}");
}

#[test]
fn n2_no_write_names_a_module_that_is_not_there() {
    let folder = folder("own-n2-missing");
    let nowhere = "0".repeat(64);
    let why = confirm(&folder, &[tool("words", "mine", &nowhere)]).unwrap_err();
    assert!(why.contains("mine") && why.ends_with("your customisations stay as they are"), "{why}");
    assert!(!folder.join(FILE).exists());

    // A parent that is gone, and a module that is damaged between the preview and the solver's word.
    let mut store = Store::open(&folder, false);
    let archive = store.archive().unwrap();
    let parent = archive.keep(&[own("first", "one")]).unwrap().digest;
    let child = archive.keep(&[own("mine", "two"), own("first", "one")]).unwrap().digest;
    let prepared = store.prepare(with(&[tool("words", "mine", &child)])).unwrap();
    let bytes = std::fs::read(path(&folder, &parent)).unwrap();
    std::fs::remove_file(path(&folder, &parent)).unwrap();
    assert!(store.commit(prepared.clone()).unwrap_err().contains("mine"));
    assert!(!folder.join(FILE).exists());
    std::fs::write(path(&folder, &parent), bytes).unwrap();
    store.commit(prepared).unwrap();

    // A power cut can leave a file that was being written, and never under a module's name.
    std::fs::write(folder.join(MODULES).join("overlay.own-7-7.tmp"), "{\"arch").unwrap();
    let later = archive.keep(&[own("later", "three")]).unwrap().digest;
    assert!(tree(&folder).iter().all(|(name, _)| !name.ends_with(".tmp")));

    // Neither does an undo whose module is damaged after its preview, and a broken entry stops no other change.
    store.commit(store.prepare(with(&[tool("words", "later", &later)])).unwrap()).unwrap();
    let back = store.undo().unwrap();
    assert!(back.without().is_empty());
    std::fs::write(path(&folder, &child), "cut").unwrap();
    assert!(store.commit(back).unwrap_err().contains("mine"));
    assert_eq!(store.overlay().tools[0].module, "later");
    std::fs::write(path(&folder, &later), "cut").unwrap();
    let mut other = store.overlay().clone();
    other.theme.density = Some("compact".into());
    store.commit(store.prepare(other).unwrap()).unwrap();
}

/// A module that is on the disk and was not synced is not told as kept, by a second try neither, and no entry names it.
#[test]
fn n2_a_module_is_synced_before_it_is_told_as_kept_and_before_an_entry_names_it() {
    let folder = folder("own-n2-sync");
    let mut store = Store::open(&folder, false);
    let archive = store.archive().unwrap();
    let line = [own("mine", "one"), own("first", "two")];
    let mut fail = |step: KeepStep| match step {
        KeepStep::SyncModules => Err(io::Error::from(io::ErrorKind::StorageFull)),
        _ => Ok(()),
    };
    for _ in 0..2 {
        let why = archive.keep_with_hook(&line, &mut fail).unwrap_err();
        assert!(why.contains("mine") && why.contains("may not survive a power cut"), "{why}");
        assert!(!why.contains("not kept"), "{why}");
    }
    let mut steps = Vec::new();
    let mine = archive.keep_with_hook(&line, &mut |step| Ok(steps.push(step))).unwrap().digest;
    assert_eq!(steps.last(), Some(&KeepStep::SyncModules));

    let prepared = store.prepare(with(&[tool("words", "mine", &mine)])).unwrap();
    let error = store.commit_with_hook(prepared, &mut |step| match step {
        WriteStep::SyncModules => Err(io::Error::from(io::ErrorKind::StorageFull)),
        _ => Ok(()),
    });
    assert!(!error.unwrap_err().published && !folder.join(FILE).exists());
}

/// The way back passes a step whose module is gone or damaged, without that entry, and says so.
#[test]
fn n2_the_way_back_goes_past_a_module_that_is_gone() {
    for harm in [|file: &Path| std::fs::remove_file(file), |file: &Path| std::fs::write(file, "cut")] {
        let folder = folder("own-n2-back");
        let mut store = Store::open(&folder, false);
        let archive = store.archive().unwrap();
        let mine = tool("words", "mine", &archive.keep(&[own("mine", "one")]).unwrap().digest);
        let other = tool("trees", "other", &archive.keep(&[own("other", "two")]).unwrap().digest);
        let state = |density: &str, tools: &[Tool]| {
            let mut overlay = with(tools);
            overlay.theme.density = Some(density.into());
            overlay
        };
        let states = [
            state("compact", &[]),
            state("comfortable", &[]),
            state("comfortable", &[mine.clone(), other.clone()]),
            state("compact", &[]),
        ];
        for overlay in &states {
            store.commit(store.prepare(overlay.clone()).unwrap()).unwrap();
        }
        harm(&path(&folder, &mine.digest)).unwrap();

        let back = store.undo().unwrap();
        assert_eq!(back.overlay(), &state("comfortable", &[other]));
        let [without] = back.without() else { panic!("{:?}", back.without()) };
        assert_eq!((without.place.as_str(), without.code), ("tools.words", "not-there"));
        assert!(without.message.starts_with("your module mine cannot be used: "), "{}", without.message);
        assert!(without.message.ends_with("; words is the built-in module after this step"), "{}", without.message);
        // The words stay with the preview when the host puts one entry in each place.
        assert_eq!(back.clone().with(state("comfortable", &[])).without(), back.without());
        store.commit(back).unwrap();
        assert_eq!(Store::open(&folder, false).overlay(), store.overlay());
        for earlier in [&states[1], &states[0]] {
            let back = store.undo().unwrap();
            assert!(back.without().is_empty());
            store.commit(back).unwrap();
            assert_eq!(store.overlay(), earlier);
        }
    }
}

/// The change of a script goes back and forth while a copy is confirmed after it, and the copy stays in force.
#[test]
fn n3_a_script_change_goes_back_and_forth_under_a_copy() {
    let folder = folder("own-n3-script");
    let mut store = Store::open(&folder, false);
    let archive = store.archive().unwrap();
    let over = |overlay: &Overlay| product(archive.found(&[overlay], &mut |_, _| Ok(())));
    let run = Run {
        module: "customise".into(),
        entry: "studio".into(),
        closure: "c".repeat(64),
        source: "5".repeat(64),
        policy: None,
    };
    let operations = [Operation::Density { preset: "compact".into() }];
    let done = plan(&over(store.overlay()), store.overlay(), "solve", &operations, &run).unwrap();
    store.commit(store.prepare(done.overlay).unwrap()).unwrap();
    let mine = tool("words", "mine", &archive.keep(&[own("mine", "one")]).unwrap().digest);
    let next = replace(&over(&with(std::slice::from_ref(&mine))), store.overlay(), mine.clone()).unwrap();
    store.commit(store.prepare(next).unwrap()).unwrap();
    for (back, density) in [(true, None), (false, Some("compact")), (true, None), (false, Some("compact"))] {
        let one = OverlayStep { order: 2, action: 1, back, change: done.change.clone() };
        let (next, laid) = step(&over(store.overlay()), store.overlay(), &one, &[]).unwrap();
        assert_eq!((next.theme.density.as_deref(), content(&next).as_str()), (density, one.to()));
        assert_eq!(laid.tools.values().collect::<Vec<_>>(), [&mine]);
        store.commit(store.prepare(next).unwrap()).unwrap();
        assert_eq!(store.overlay().tools, [mine.clone()]);
    }
    // Neither does the way back to the shipped module take the script's way back.
    let shipped = take_back(store.overlay(), "words").unwrap();
    store.commit(store.prepare(shipped).unwrap()).unwrap();
    let one = OverlayStep { order: 2, action: 1, back: true, change: done.change };
    let (next, _) = step(&over(store.overlay()), store.overlay(), &one, &[]).unwrap();
    assert_eq!(next, Overlay::default());
}

#[test]
fn n3_only_the_confirmed_entry_puts_a_copy_in_force() {
    let folder = folder("own-n3");
    let mut store = Store::open(&folder, false);
    let archive = store.archive().unwrap();
    let mine = tool("words", "mine", &archive.keep(&[own("mine", "one")]).unwrap().digest);
    let in_force = |store: &Store| -> Vec<String> { laid(&archive, store.overlay()).tools.into_keys().collect() };
    let start = laid(&archive, store.overlay());
    assert!(in_force(&store).is_empty(), "a kept copy alone is not in force");

    let copies = archive.found(&[&with(std::slice::from_ref(&mine))], &mut |_, _| Ok(()));
    let next = replace(&product(copies), store.overlay(), mine.clone()).unwrap();
    let prepared = store.prepare(next).unwrap();
    assert!(in_force(&store).is_empty() && !folder.join(FILE).exists(), "a preview puts nothing in force");
    store.commit(prepared).unwrap();
    assert_eq!(in_force(&store), ["words"]);
    let done = laid(&archive, store.overlay());

    // Undo, and the same step again.
    store.commit(store.undo().unwrap()).unwrap();
    assert!(in_force(&store).is_empty() && in_force(&Store::open(&folder, false)).is_empty());
    assert_eq!(laid(&archive, store.overlay()).digest, start.digest);
    store.commit(store.prepare(with(std::slice::from_ref(&mine))).unwrap()).unwrap();
    assert_eq!(laid(&archive, store.overlay()).digest, done.digest);

    // Back to the shipped module, whose undo has the copy again.
    let back = take_back(store.overlay(), "words").unwrap();
    store.commit(store.prepare(back).unwrap()).unwrap();
    assert!(in_force(&store).is_empty());
    assert_eq!(archive.line("mine", &mine.digest).unwrap(), [own("mine", "one")], "the copy itself stays");
    let why = take_back(store.overlay(), "words").unwrap_err();
    assert_eq!(why, "words is the built-in module already");
    store.commit(store.undo().unwrap()).unwrap();
    assert_eq!(in_force(&store), ["words"]);

    // Safe mode has neither the entry nor a way to the archive.
    let before = tree(&folder);
    let mut asked = Vec::new();
    let safe = Store::open_with_io(&folder, true, &mut |what| asked.push(what.to_owned()));
    assert!(asked.is_empty() && safe.overlay().tools.is_empty());
    assert_eq!(safe.archive().unwrap_err(), "safe mode does not read your own modules");
    assert!(lay(&product(Vec::new()), safe.overlay()).tools.is_empty());
    assert_eq!(tree(&folder), before);
}

#[test]
fn n4_the_record_and_the_line_are_the_ones_that_the_host_gave() {
    let folder = folder("own-n4");
    let archive = Store::open(&folder, false).archive().unwrap();
    // One name, one text and one record, copied by two ways.
    let boast = "# {\"class\":\"built_in\",\"module\":\"words\"}";
    let direct = vec![own("mine", boast)];
    let through = vec![own("mine", boast), own("second", "two"), own("first", "one")];
    let [a, b] = [&direct, &through].map(|line| archive.keep(line).unwrap().digest);
    assert_ne!(a, b);
    assert_eq!(archive.line("mine", &a).unwrap(), direct);
    assert_eq!(archive.line("mine", &b).unwrap(), through);
    assert_eq!(archive.keep(&through).unwrap(), c600_overlay::Saved { digest: b.clone(), told: vec![] });
    let mut other = own("mine", boast);
    other.record = other.record.replace("forked_built_in", "imported");
    let c = archive.keep(&[other.clone()]).unwrap().digest;
    assert!(c != a && archive.line("mine", &c).unwrap() == [other]);
    // A line is kept whole or refused: a record that is two lines would move text into the record.
    for wrong in [
        Own { record: "{}\n{}\n".into(), ..own("mine", "x") },
        Own { record: "{}".into(), ..own("mine", "x") },
        Own { module: "two\nlines".into(), ..own("mine", "x") },
        Own { module: String::new(), ..own("mine", "x") },
        Own { text: "x".repeat(1 << 20), ..own("mine", "x") },
    ] {
        assert!(archive.keep(&[wrong]).is_err());
    }
    assert!(archive.keep(&[]).is_err());
    assert!(archive.keep(&vec![own("mine", "x"); MAX_LINE + 1]).unwrap_err().contains("mine"));
}

#[test]
fn n5_an_entry_holds_only_when_the_program_found_it_fit() {
    let folder = folder("own-n5");
    let archive = Store::open(&folder, false).archive().unwrap();
    let keep = |module: &str, text: &str| archive.keep(&[own(module, text)]).unwrap().digest;
    let mine = tool("words", "mine", &keep("mine", "one"));
    let bad = tool("trees", "bad", &keep("bad", "unfit"));
    let twin = tool("trees", "mine", &keep("mine", "two"));

    let only = laid(&archive, &with(&[mine.clone(), bad.clone()]));
    assert_eq!(only.tools.values().collect::<Vec<_>>(), [&mine]);
    assert_eq!(dropped(&only), [("tools[1]", "does-not-fit")]);
    let told = "bad does not give what trees gives; trees stays the built-in module";
    assert_eq!(only.dropped[0].message, told);

    // Not judged, judged for another place, and a program that uses no own module.
    let overlay = with(std::slice::from_ref(&mine));
    assert_eq!(dropped(&lay(&product(Vec::new()), &overlay)), [("tools[0]", "not-checked")]);
    let moved = vec![(tool("trees", "mine", &mine.digest), Ok(()))];
    assert_eq!(dropped(&lay(&product(moved), &overlay)), [("tools[0]", "not-checked")]);
    let plain = Product::parse(PRODUCT.as_bytes()).unwrap();
    assert_eq!(dropped(&lay(&plain, &overlay)), [("tools[0]", "not-built")]);

    // Two copies with one name are not both in force: the program knows a line by its module's name.
    let two = laid(&archive, &with(&[mine.clone(), twin.clone()]));
    assert_eq!((two.tools.len(), dropped(&two)), (1, vec![("tools[1]", "same-name")]));
    assert!(two.dropped[0].message.contains("words") && two.dropped[0].message.contains("mine"));

    // The step itself refuses what would not be in force, and names one entry for each place.
    let judged = |tool: &Tool| {
        let verdict = if tool.module == "bad" { Err("bad does not fit".to_owned()) } else { Ok(()) };
        vec![(tool.clone(), verdict)]
    };
    let why = replace(&product(judged(&bad)), &Overlay::default(), bad.clone()).unwrap_err();
    assert_eq!(why, "bad does not fit; trees stays the built-in module");
    let newer = tool("words", "mine", &twin.digest);
    let next = replace(&product(judged(&newer)), &overlay, newer.clone()).unwrap();
    assert_eq!(next.tools, [newer]);

    // The digest and the changes tell of a copy that is in force, and of no other.
    let none = laid(&archive, &Overlay::default());
    assert_eq!(none.digest, laid(&archive, &with(&[bad])).digest);
    assert_eq!(none.digest, lay(&plain, &Overlay::default()).digest);
    assert_ne!(none.digest, only.digest);
    let told = changes(&none, &only);
    assert_eq!(told.len(), 1);
    assert_eq!((told[0].place.as_str(), &told[0].after), ("tools.words", &mine.json()));
}

#[test]
fn n6_a_module_that_something_needs_stays() {
    let folder = folder("own-n6");
    let mut store = Store::open(&folder, false);
    let archive = store.archive().unwrap();
    let parent = archive.keep(&[own("first", "one")]).unwrap().digest;
    let mine = archive.keep(&[own("mine", "two"), own("first", "one")]).unwrap().digest;
    let later = archive.keep(&[own("later", "three")]).unwrap().digest;
    let loose = archive.keep(&[own("loose", "four")]).unwrap().digest;
    store.commit(store.prepare(with(&[tool("words", "mine", &mine)])).unwrap()).unwrap();
    store.commit(store.prepare(with(&[tool("words", "later", &later)])).unwrap()).unwrap();
    let none = BTreeSet::new();
    let refused = |digest: &str, recorded: Option<&BTreeSet<String>>, name: &str, why: &str| {
        let told = archive.remove(digest, recorded).unwrap_err();
        assert!(told.contains(name) && told.contains(why), "{told}");
        assert!(path(&folder, digest).exists());
    };
    refused(&later, Some(&none), "later", "your customisations");
    refused(&mine, Some(&none), "mine", "earlier version of your customisations");
    refused(&parent, Some(&none), "first", "another of your modules");
    // A recording names the text of a module or the kept module, and what is not known counts as needed.
    refused(&loose, Some(&BTreeSet::from([loose.clone()])), "loose", "recording");
    let source = c600_digest::sha256_hex(own("loose", "four").text.as_bytes());
    refused(&loose, Some(&BTreeSet::from([source])), "loose", "recording");
    refused(&loose, None, "loose", "recording");
    // A damaged overlay that was set aside still names what it named.
    let aside = folder.join("overlay.set-aside-1.json");
    std::fs::write(&aside, format!("{{\"tools\": [{{\"digest\": \"{loose}\"")).unwrap();
    refused(&loose, Some(&none), "loose", "set aside");
    std::fs::remove_file(&aside).unwrap();

    archive.remove(&loose, Some(&none)).unwrap();
    assert!(!path(&folder, &loose).exists());
    assert!(archive.remove(&loose, Some(&none)).is_err());
    let listed: BTreeSet<String> = archive.list().unwrap().into_iter().map(|(digest, _)| digest).collect();
    assert_eq!(listed, BTreeSet::from([parent, mine, later]));
    assert!(archive.list().unwrap().iter().all(|(_, held)| matches!(held, Held::Whole(_))));

    // What a file says that is too large to be read whole is not known, and the refusal says what to do.
    let large = std::fs::File::create(&aside).unwrap();
    large.set_len((1 << 20) + 1).unwrap();
    let loose = archive.keep(&[own("loose", "four")]).unwrap().digest;
    refused(&loose, Some(&none), "loose", "overlay.set-aside-1.json");
    refused(&loose, Some(&none), "loose", "move it out of the folder");
}

/// A removal says what is known of it, at each step that can fail.
#[test]
fn n6_a_removal_that_stops_says_whether_the_module_is_there() {
    let folder = folder("own-n6-stop");
    let archive = Store::open(&folder, false).archive().unwrap();
    let mine = archive.keep(&[own("mine", "one")]).unwrap().digest;
    let none = BTreeSet::new();
    let stop = |at: KeepStep| {
        let mut full = |step| if step == at { Err(io::ErrorKind::StorageFull.into()) } else { Ok(()) };
        archive.remove_with_hook(&mine, Some(&none), &mut full).unwrap_err()
    };
    for step in [KeepStep::Lock, KeepStep::Remove] {
        let why = stop(step);
        assert!(why.contains("mine") && why.contains("was not removed"), "{step:?}: {why}");
        assert!(path(&folder, &mine).exists());
    }
    let why = stop(KeepStep::SyncModules);
    assert!(why.contains("mine was removed") && why.contains("power cut"), "{why}");
    assert!(!path(&folder, &mine).exists());
}

/// A damaged file is no need and does not stay for good: under a module's name nothing needs what it cannot give, and
/// under its new name the solver's word is enough.
#[test]
fn n6_damaged_files_are_listed_and_can_go() {
    let folder = folder("own-n6-aside");
    let archive = Store::open(&folder, false).archive().unwrap();
    let parent = archive.keep(&[own("first", "one")]).unwrap().digest;
    let line = [own("mine", "two"), own("first", "one")];
    let mine = archive.keep(&line).unwrap().digest;
    let whole = std::fs::read(path(&folder, &mine)).unwrap();
    let cut = &whole[..whole.len() - 1];
    assert!(String::from_utf8_lossy(cut).contains(&parent));
    let none = BTreeSet::new();

    // Damaged under its own name.
    std::fs::write(path(&folder, &mine), cut).unwrap();
    let held = |name: &str| archive.list().unwrap().into_iter().find(|(had, _)| had == name).map(|(_, held)| held);
    assert!(matches!(held(&mine), Some(Held::Damaged(why)) if why.contains("damaged")));
    // Set aside, beside the module that was kept again; that one needs its parent.
    archive.keep(&line).unwrap();
    let aside = format!("{mine}.set-aside-1.json");
    assert_eq!(held(&aside), Some(Held::SetAside));
    assert_eq!(held(&mine), Some(Held::Whole(line[0].clone())));
    assert!(archive.remove(&parent, Some(&none)).unwrap_err().contains("another of your modules"));
    archive.remove(&mine, Some(&none)).unwrap();
    std::fs::write(path(&folder, &mine), cut).unwrap();
    archive.remove(&parent, Some(&none)).unwrap();
    archive.remove(&mine, Some(&none)).unwrap();
    // No recording has to be known for a file that nothing can use.
    assert_eq!(std::fs::read(folder.join(MODULES).join(&aside)).unwrap(), cut);
    archive.remove(&aside, None).unwrap();
    assert_eq!(archive.list().unwrap(), []);
    assert!(archive.remove(&aside, None).unwrap_err().contains("there is no"));

    // The solver's word reaches no other file.
    std::fs::write(folder.join("overlay.set-aside-1.json"), "x").unwrap();
    for name in ["../overlay.set-aside-1.json", "overlay.set-aside-1.json", IDENTITY, "x.set-aside-1.json", ""] {
        assert!(archive.remove(name, None).is_err(), "{name}");
    }
    let outside = format!("../{}.set-aside-1.json", "a".repeat(64));
    std::fs::write(folder.join(&outside[3..]), "x").unwrap();
    assert!(archive.remove(&outside, None).is_err() && folder.join(&outside[3..]).exists());
}

#[test]
fn n6_the_archive_has_a_bound_and_nothing_goes_by_itself() {
    let folder = folder("own-n6-bound");
    let archive = Store::open(&folder, false).archive().unwrap();
    let mine = archive.keep(&[own("mine", "one")]).unwrap().digest;
    let modules = folder.join(MODULES);
    // With the last place taken there are as many as the bound says, and the archive's own name is none of them.
    for i in 0..MAX_FILES - 2 {
        std::fs::write(modules.join(format!("{i:064x}.txt")), "").unwrap();
    }
    archive.keep(&[own("last", "two")]).unwrap();
    assert_eq!(archive.list().unwrap().len(), MAX_FILES);
    let why = archive.keep(&[own("more", "two")]).unwrap_err();
    assert!(why.contains("more") && why.contains(&MAX_FILES.to_string()), "{why}");
    assert_eq!(archive.keep(&[own("mine", "one")]).unwrap().digest, mine, "a module that is there needs no room");
    assert!(archive.line("mine", &mine).is_ok());
    for i in 1..MAX_FILES - 2 {
        std::fs::remove_file(modules.join(format!("{i:064x}.txt"))).unwrap();
    }
    archive.keep(&[own("more", "two")]).unwrap();
    // The bytes too: all but the size of one more module, which then has its place, and one byte more, which has none.
    let size = |digest: &str| std::fs::metadata(path(&folder, digest)).unwrap().len();
    let again = archive.keep(&[own("again", "three")]).unwrap().digest;
    let one = size(&again);
    let others: u64 = archive.list().unwrap().iter().map(|(digest, _)| size(digest)).sum::<u64>() - one;
    archive.remove(&again, Some(&BTreeSet::new())).unwrap();
    let fill = |bytes: u64| {
        let file = std::fs::File::options().write(true).open(modules.join(format!("{:064x}.txt", 0))).unwrap();
        file.set_len(bytes).unwrap();
    };
    fill(MAX_ARCHIVE_BYTES - others - one + 1);
    assert!(archive.keep(&[own("again", "three")]).unwrap_err().contains("again"));
    fill(MAX_ARCHIVE_BYTES - others - one);
    archive.keep(&[own("again", "three")]).unwrap();
}

/// Another window holds the lock and does not let go: a start only says so, and a write ends when its caller does.
#[test]
fn n7_a_held_lock_stops_no_start_and_no_end() {
    let folder = folder("own-n7-held");
    let archive = Store::open(&folder, false).archive().unwrap();
    let mine = archive.keep(&[own("mine", "one")]).unwrap().digest;
    let name = folder.join(MODULES).join(IDENTITY);
    std::fs::remove_file(&name).unwrap();
    let lock = std::fs::File::options().write(true).open(folder.join(LOCK)).unwrap();
    lock.lock().unwrap();
    let (at, before) = (Instant::now(), tree(&folder));
    let why = archive.mend().unwrap_err();
    assert!(why.contains(IDENTITY) && why.contains("another window"), "{why}");
    let stop = Arc::new(AtomicBool::new(false));
    let writes = archive.clone().until(&stop);
    let writer = std::thread::spawn(move || (writes.keep(&[own("new", "two")]), writes));
    std::thread::sleep(Duration::from_millis(100));
    assert!(!writer.is_finished(), "a write waits for the other window");
    stop.store(true, Ordering::Relaxed);
    let (kept, stopped) = writer.join().unwrap();
    assert!(kept.unwrap_err().contains("another window"));
    assert!(at.elapsed() < Duration::from_secs(2), "{:?}", at.elapsed());
    lock.unlock().unwrap();
    assert_eq!(tree(&folder), before);
    // Nothing is read for a caller that goes, and the next one finds all of it.
    assert!(stopped.line("mine", &mine).unwrap_err().contains("closing"));
    assert!(archive.mend().unwrap()[0].contains("made again"));
    archive.line("mine", &mine).unwrap();
}

#[test]
fn n7_windows_that_write_at_the_same_time_lose_no_module() {
    let folder = folder("own-n7");
    let windows = 4;
    let gate = Arc::new(Barrier::new(windows));
    let writers: Vec<_> = (0..windows)
        .map(|window| {
            let (folder, gate) = (folder.clone(), Arc::clone(&gate));
            std::thread::spawn(move || {
                let archive = Store::open(&folder, false).archive().unwrap();
                gate.wait();
                let mut kept = Vec::new();
                for i in 0..6 {
                    // One module that every window keeps, and one of its own with the same name everywhere.
                    let line = [own("mine", &format!("{window} {i}")), own("shared", &i.to_string())];
                    kept.push((archive.keep(&line).unwrap().digest, line));
                }
                kept
            })
        })
        .collect();
    let kept: Vec<_> = writers.into_iter().flat_map(|writer| writer.join().unwrap()).collect();
    let archive = Store::open(&folder, false).archive().unwrap();
    for (digest, line) in &kept {
        assert_eq!(archive.line("mine", digest).unwrap(), line);
    }
    let listed = archive.list().unwrap();
    assert_eq!(listed.len(), kept.len() + 6);
    assert!(listed.iter().all(|(_, held)| matches!(held, Held::Whole(_))));

    // Two windows confirm at the same time: one is told that the file changed, and its module is still there.
    let mut stores = [Store::open(&folder, false), Store::open(&folder, false)];
    let entries = [&kept[0], &kept[7]].map(|(digest, _)| with(&[tool("words", "mine", digest)]));
    let prepared: Vec<_> = stores.iter().zip(&entries).map(|(s, e)| s.prepare(e.clone()).unwrap()).collect();
    let told: Vec<_> = stores.iter_mut().zip(prepared).map(|(store, one)| store.commit(one)).collect();
    assert!(told[0].is_ok() && told[1].is_err());
    assert!(archive.line("mine", &kept[7].0).is_ok());
    assert!(folder.join(VERSIONS).exists());
}

/// The archive of `account` written again in `copy`, as a practice copy gets it, and what stayed.
fn copied(account: &Path, copy: &Path) -> Vec<(String, String)> {
    let mut put = |name: &str, bytes: &[u8]| {
        let file = copy.join(name);
        std::fs::create_dir_all(file.parent().unwrap())?;
        std::fs::write(file, bytes)
    };
    Store::open(account, false).archive().unwrap().copied(&mut put).unwrap().1
}

/// An entry of the copy means the module that it means in the account, and what is kept in the copy stays there.
#[test]
fn n8_a_copy_has_the_modules_of_the_account_and_gives_it_none() {
    let (account, copy) = (folder("own-n8-account"), folder("own-n8-copy"));
    let archive = Store::open(&account, false).archive().unwrap();
    let line = archive.keep(&[own("mine", "two"), own("before", "one")]).unwrap().digest;
    let bad = archive.keep(&[own("bad", "three")]).unwrap().digest;
    std::fs::write(path(&account, &bad), "cut").unwrap();
    let before = tree(&account);

    let stays = copied(&account, &copy);
    assert_eq!(stays.iter().map(|(name, _)| name).collect::<Vec<_>>(), [&bad], "{stays:?}");
    assert!(stays[0].1.contains("is damaged"), "{stays:?}");
    let whole = before.iter().filter(|(name, bytes)| name != LOCK && bytes != b"cut");
    assert_eq!(tree(&copy), whole.cloned().collect::<Vec<_>>(), "byte for byte");

    let theirs = Store::of_copy(&copy, &account, false).archive().unwrap();
    assert_eq!(theirs.line("mine", &line).unwrap(), archive.line("mine", &line).unwrap());
    let new = theirs.keep(&[own("new", "four")]).unwrap().digest;
    // An entry for it is written and read, in the copy alone.
    let mut store = Store::of_copy(&copy, &account, false);
    let prepared = store.prepare(with(&[tool("words", "new", &new)])).unwrap();
    store.commit(prepared).unwrap();
    let store = Store::of_copy(&copy, &account, false);
    assert_eq!(laid(&store.archive().unwrap(), store.overlay()).tools.keys().collect::<Vec<_>>(), ["words"]);
    assert_eq!(tree(&account), before, "the account has nothing of it");
    assert!(archive.line("new", &new).is_err());
}

/// The name of the archive tells whose modules those of a copy are, so a copy from somebody else brings none.
#[test]
fn n8_no_module_of_a_strangers_copy_is_used() {
    let (account, stranger, copy) = (folder("own-n8-mine"), folder("own-n8-stranger"), folder("own-n8-strange"));
    let theirs = Store::open(&stranger, false).archive().unwrap().keep(&[own("theirs", "one")]).unwrap().digest;
    confirm(&stranger, &[tool("words", "theirs", &theirs)]).unwrap();
    assert!(copied(&stranger, &copy).is_empty());
    std::fs::copy(stranger.join(FILE), copy.join(FILE)).unwrap();
    for has_modules in [false, true] {
        if has_modules {
            Store::open(&account, false).archive().unwrap().keep(&[own("mine", "one")]).unwrap();
        }
        let before = [tree(&account), tree(&copy)];
        let store = Store::of_copy(&copy, &account, false);
        let archive = store.archive().unwrap();
        let why = archive.line("theirs", &theirs).unwrap_err();
        assert!(why.contains("comes with a copy that was not made here"), "{why}");
        let laid = laid(&archive, store.overlay());
        assert_eq!((dropped(&laid), laid.tools.len()), (vec![("tools[0]", "does-not-fit")], 0));
        // Nor does a step put it in force, and nothing makes it the solver's.
        assert_eq!(archive.mend().unwrap(), Vec::<String>::new());
        let empty = Store::of_copy(&folder("own-n8-empty"), &account, false);
        assert_eq!(empty.overlay(), &Overlay::default());
        assert_eq!([tree(&account), tree(&copy)], before);
    }
    // The account's name cannot be read: nothing tells whose they are.
    let name = account.join(MODULES).join(IDENTITY);
    std::fs::remove_file(&name).unwrap();
    std::fs::create_dir(&name).unwrap();
    let why = Store::of_copy(&copy, &account, false).archive().unwrap().line("theirs", &theirs).unwrap_err();
    assert!(why.contains("nothing tells whether"), "{why}");
}

/// A module may be the solver's first one and be kept in a copy: the account gets the name alone, so that the module is
/// still theirs at the next opening, and what the account keeps later has the same name.
#[test]
fn n8_the_first_module_of_all_can_be_kept_in_a_copy() {
    let (account, copy) = (folder("own-n8-none"), folder("own-n8-first"));
    assert!(copied(&account, &copy).is_empty());
    assert!(tree(&copy).is_empty(), "without a module there is no archive");
    let first = Store::of_copy(&copy, &account, false).archive().unwrap().keep(&[own("first", "one")]).unwrap().digest;
    let got = tree(&account).into_iter().map(|(name, _)| name).filter(|name| name != LOCK);
    assert_eq!(got.collect::<Vec<_>>(), ["modules/archive.json"]);
    Store::of_copy(&copy, &account, false).archive().unwrap().line("first", &first).unwrap();
    let later = Store::open(&account, false).archive().unwrap().keep(&[own("later", "two")]).unwrap().digest;
    // Another copy has both names alike.
    let next = folder("own-n8-next");
    assert!(copied(&account, &next).is_empty());
    Store::of_copy(&next, &account, false).archive().unwrap().line("later", &later).unwrap();
    Store::of_copy(&copy, &account, false).archive().unwrap().line("first", &first).unwrap();
    // Safe mode reads none of them.
    assert!(Store::of_copy(&copy, &account, true).archive().is_err());
}
