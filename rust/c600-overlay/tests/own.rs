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
//! 9. A store from before the versions no longer opens, or lists otherwise.
//! 10. A number of the library stands for two texts, whatever was removed, damaged, lost or stopped between.
//! 11. A version goes that another one uses, or a version of a copy's name comes.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Barrier, Once};
use std::time::{Duration, Instant};

use c600_command::customisation::{Operation, OverlayStep, Run};
use c600_overlay::own::{MAX_ARCHIVE_BYTES, MAX_FILES, MAX_LINE};
use c600_overlay::{
    changes, content, lay, plan, replace, step, take_back, versioned, Archive, Copies, Held, KeepStep, Laid, Overlay,
    Own, Product, Store, Tool, WriteStep, FILE, IDENTITY, LIBRARY, LOCK, MODULES, VERSIONS,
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
        let (next, laid) = step(&over(store.overlay()), store.overlay(), &one).unwrap();
        assert_eq!((next.theme.density.as_deref(), content(&next).as_str()), (density, one.to()));
        assert_eq!(laid.tools.values().collect::<Vec<_>>(), [&mine]);
        store.commit(store.prepare(next).unwrap()).unwrap();
        assert_eq!(store.overlay().tools, [mine.clone()]);
    }
    // Neither does the way back to the shipped module take the script's way back.
    let shipped = take_back(store.overlay(), "words").unwrap();
    store.commit(store.prepare(shipped).unwrap()).unwrap();
    let one = OverlayStep { order: 2, action: 1, back: true, change: done.change };
    let (next, _) = step(&over(store.overlay()), store.overlay(), &one).unwrap();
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

/// The digests of `tests/data/store-before-versions`, which the program wrote before own modules had versions: a copy of
/// `words` in its place, a copy of that one, whose damaged file was set aside, and a damaged copy of `trees`.
const BEFORE: [(&str, &str); 3] = [
    ("words_2", "84bf7afe608738d89879bb36a2187df2e00fc3fd23f13b07d5a3ed58d7badac1"),
    ("words_3", "3a78156217c38a536215a8070c91dc6b0a60a215c27d7564c24a1fa1f9c8a3c2"),
    ("trees_2", "0814c4b8d98e37cb72c633b7dc061a4ce788113e8fe1354ee26eb5ce6065a523"),
];

/// The store of [`BEFORE`] in a folder of its own.
fn before_versions(name: &str) -> PathBuf {
    let (from, to) = (Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/data/store-before-versions"), folder(name));
    for (file, bytes) in tree(&from) {
        let at = to.join(file);
        std::fs::create_dir_all(at.parent().unwrap()).unwrap();
        std::fs::write(at, bytes).unwrap();
    }
    to
}

#[test]
fn n9_a_store_from_before_the_versions_opens_and_lists_the_same() {
    let folder = before_versions("own-n9-before");
    let before = tree(&folder);
    let [(words, first), (again, second), (_, damaged)] = BEFORE;
    let store = Store::open(&folder, false);
    let archive = store.archive().unwrap();
    assert_eq!(store.overlay().tools, [tool("words", words, first)]);
    assert_eq!(archive.mend().unwrap(), Vec::<String>::new());
    let (one, two) = (archive.line(words, first).unwrap(), archive.line(again, second).unwrap());
    assert_eq!((one.len(), two.len(), &two[1]), (1, 2, &one[0]));
    let aside = format!("{second}.set-aside-1.json");
    let listed = archive.list().unwrap();
    assert_eq!(listed.iter().map(|(name, _)| &**name).collect::<Vec<_>>(), [damaged, &*aside, second, first]);
    assert!(matches!(&listed[0].1, Held::Damaged(why) if why.ends_with("is damaged: it does not match its digest")));
    assert_eq!(listed[1].1, Held::SetAside);
    assert_eq!((&listed[2].1, &listed[3].1), (&Held::Whole(two[0].clone()), &Held::Whole(one[0].clone())));
    // Its copies are kept again under the same digests, and no byte of the store changes by it.
    assert_eq!(archive.keep(&two).unwrap().digest, second);
    let after: Vec<_> = tree(&folder).into_iter().filter(|(name, _)| name != LOCK).collect();
    assert_eq!(after, before);
}

/// Saves the text `text` of the module `module`, which imports the versions `uses`, and gives its name with its number.
fn save(archive: &Archive, module: &str, text: &str, uses: &[&str]) -> Result<String, String> {
    save_with(archive, module, text, uses, &mut |_| Ok(())).map(|(name, _)| name)
}

fn save_with(
    archive: &Archive,
    module: &str,
    text: &str,
    uses: &[&str],
    hook: &mut dyn FnMut(KeepStep) -> io::Result<()>,
) -> Result<(String, Vec<String>), String> {
    let uses = uses.iter().map(|name| ((*name).to_owned(), digest(archive, name))).collect();
    let (number, saved) = archive.save_with_hook(&own(module, text), &uses, hook)?;
    Ok((versioned(module, number), saved.told))
}

/// The digest of the file of the version `name`.
fn digest(archive: &Archive, name: &str) -> String {
    let (module, number) = name.split_once('@').unwrap();
    archive.library().unwrap()[module][&number.parse().unwrap()].digest.clone()
}

/// Every version of the library with the last line of its text, or with why it cannot be used.
fn shelf(archive: &Archive) -> Vec<(String, Result<String, String>)> {
    let mut all = Vec::new();
    for (module, versions) in archive.library().unwrap() {
        for (number, version) in versions {
            let text = version.held.map(|made| made.own.text.lines().last().unwrap().to_owned());
            all.push((versioned(&module, number), text));
        }
    }
    all
}

fn whole(rows: &[(&str, &str)]) -> Vec<(String, Result<String, String>)> {
    rows.iter().map(|(name, text)| ((*name).to_owned(), Ok((*text).to_owned()))).collect()
}

fn archive_in(name: &str) -> (PathBuf, Archive) {
    let folder = folder(name);
    let archive = Store::open(&folder, false).archive().unwrap();
    (folder, archive)
}

#[test]
fn n10_each_save_is_the_next_version_and_the_earlier_ones_stay() {
    let (folder, archive) = archive_in("own-n10-count");
    assert_eq!(archive.library().unwrap(), BTreeMap::new());
    assert_eq!(save(&archive, "b", "one", &[]).unwrap(), "b@1");
    assert_eq!(save(&archive, "a", "over one", &["b@1"]).unwrap(), "a@1");
    let kept = tree(&folder);
    // The same text once more is a version too: the solver saved it.
    assert_eq!(save(&archive, "b", "one", &[]).unwrap(), "b@2");
    assert_eq!(save(&archive, "b", "three", &[]).unwrap(), "b@3");
    let all = whole(&[("a@1", "over one"), ("b@1", "one"), ("b@2", "one"), ("b@3", "three")]);
    assert_eq!(shelf(&archive), all);
    for (name, bytes) in kept.iter().filter(|(name, _)| !name.ends_with(LIBRARY)) {
        assert_eq!(std::fs::read(folder.join(name)).unwrap(), *bytes, "{name}");
    }
    let library = archive.library().unwrap();
    let made = library["a"][&1].held.as_ref().unwrap();
    assert_eq!(made.own, own("a", "over one"));
    assert_eq!(made.uses, BTreeMap::from([("b@1".to_owned(), library["b"][&1].digest.clone())]));
    assert!(made.saved > 1_700_000_000, "{}", made.saved);
    assert_ne!(library["b"][&1].digest, library["b"][&2].digest);
    // They are no copies: they are not listed among them and take no module's place.
    assert_eq!(archive.list().unwrap(), Vec::new());
    let why = archive.line("b", &library["b"][&2].digest).unwrap_err();
    assert!(why.starts_with("your module b cannot be used: ") && why.ends_with(" holds b@2 of your library"), "{why}");
    let why = confirm(&folder, &[tool("words", "b", &library["b"][&2].digest)]).unwrap_err();
    assert!(why.contains("holds b@2 of your library"), "{why}");
    // Another start reads the same.
    assert_eq!(shelf(&Store::open(&folder, false).archive().unwrap()), all);
}

#[test]
fn n10_a_save_that_does_not_fit_the_library_writes_no_version() {
    let (_, archive) = archive_in("own-n10-refused");
    save(&archive, "b", "one", &[]).unwrap();
    let copy = archive.keep(&[own("words_2", "a copy")]).unwrap().digest;
    let first = digest(&archive, "b@1");
    let refused = |module: &str, uses: &[(&str, &str)]| {
        let uses = uses.iter().map(|(name, digest)| ((*name).to_owned(), (*digest).to_owned())).collect();
        archive.save(&own(module, "text"), &uses).unwrap_err()
    };
    let stays = "; what you had stays as it is";
    assert_eq!(refused("a", &[("b@2", &first)]), format!("a was not saved: b@2 is not there any more{stays}"));
    let other = format!("a was not saved: b@1 is another one now than when it was looked at; save it again{stays}");
    assert_eq!(refused("a", &[("b@1", &copy)]), other);
    let taken = "your copy of a module of the program has this name; give yours another";
    assert_eq!(refused("words_2", &[]), format!("words_2 was not saved: {taken}{stays}"));
    for (module, uses) in [("a@1", "b@1"), ("", "b@1"), ("a", "b"), ("a", "b@0"), ("a", "b@01"), ("a", "b@4294967295")]
    {
        let why = refused(module, &[(uses, &first)]);
        assert!(why.contains("have not the form of the archive"), "{module} {uses}: {why}");
    }
    // A copy cannot take the name of a module of the library either.
    let why = archive.keep(&[own("b", "a copy")]).unwrap_err();
    let taken = "your library has a module b of its own; give the copy another name";
    assert_eq!(why, format!("your module b was not kept: {taken}{stays}"));
    assert_eq!(shelf(&archive), whole(&[("b@1", "one")]));
    assert_eq!(archive.list().unwrap().len(), 1);
}

/// The steps of a save when two versions are there.
const SAVE: [KeepStep; 9] = [
    KeepStep::MakeFolder,
    KeepStep::Lock,
    KeepStep::SyncFolder,
    KeepStep::WriteTemp,
    KeepStep::Publish,
    KeepStep::SyncModules,
    KeepStep::WriteTemp,
    KeepStep::Publish,
    KeepStep::SyncModules,
];

/// A stop of the whole program at a step: nothing after it runs, not even what tidies up.
fn killed(act: impl FnOnce(&mut dyn FnMut(KeepStep) -> io::Result<()>), at: usize) -> bool {
    static QUIET: Once = Once::new();
    QUIET.call_once(|| {
        let tell = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| match panic.payload().downcast_ref::<&str>() {
            Some(&"killed") => {}
            _ => tell(panic),
        }));
    });
    let mut left = at;
    let mut hook = |_| {
        if left == 0 {
            std::panic::panic_any("killed");
        }
        left -= 1;
        Ok(())
    };
    std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| act(&mut hook))).is_err()
}

#[test]
fn n10_a_stop_at_any_step_of_a_save_loses_no_earlier_version() {
    let two = |folder: &Path| {
        let archive = Store::open(folder, false).archive().unwrap();
        save(&archive, "b", "one", &[]).unwrap();
        save(&archive, "b", "two", &[]).unwrap();
        archive
    };
    let archive = two(&folder("own-n10-steps"));
    let mut steps = Vec::new();
    let mut seen = |step| {
        steps.push(step);
        Ok(())
    };
    save_with(&archive, "b", "three", &[], &mut seen).unwrap();
    assert_eq!(steps, SAVE);

    for at in 0..=SAVE.len() {
        for kill in [true, false] {
            let folder = folder("own-n10-stop");
            let archive = two(&folder);
            let mut told = Err(String::new());
            if kill {
                let ended = killed(|hook| told = save_with(&archive, "b", "three", &[], hook), at);
                assert_eq!(ended, at < SAVE.len());
                // A process that ends leaves its temporary file, which an unwinding one does not.
                std::fs::write(folder.join(MODULES).join("overlay.own-1.tmp"), "half").unwrap();
            } else {
                let mut left = at;
                let mut hook = |_| match left {
                    0 => Err(io::Error::from(io::ErrorKind::StorageFull)),
                    _ => {
                        left -= 1;
                        Ok(())
                    }
                };
                told = save_with(&archive, "b", "three", &[], &mut hook);
                // It is not saved until its file has its name, and from there on it is, with what went wrong beside it.
                assert_eq!(told.is_ok(), at >= 5, "{at}: {told:?}");
                assert_eq!(told.as_ref().is_ok_and(|(_, told)| told.is_empty()), at == SAVE.len(), "{at}: {told:?}");
            }
            // The next start has both, and the third one if its file was there.
            let archive = Store::open(&folder, false).archive().unwrap();
            let mut all = vec![("b@1", "one"), ("b@2", "two")];
            all.extend((at >= 5).then_some(("b@3", "three")));
            assert_eq!(shelf(&archive), whole(&all), "{at} {kill}: {told:?}");
            // The next save goes on from there, and the list is whole again.
            let next = save(&archive, "b", "next", &["b@2"]).unwrap();
            assert_eq!(next, format!("b@{}", all.len() + 1), "{at} {kill}");
            all.push((&next, "next"));
            assert_eq!(shelf(&archive), whole(&all), "{at} {kill}");
            assert!(tree(&folder).iter().all(|(name, _)| !name.ends_with(".tmp")), "{at} {kill}");
        }
    }

    // The first save of all: the list is there before a version is.
    for at in 0..=14 {
        let folder = folder("own-n10-first");
        let archive = Store::open(&folder, false).archive().unwrap();
        let ended = killed(|hook| drop(save_with(&archive, "b", "one", &[], hook)), at);
        let archive = Store::open(&folder, false).archive().unwrap();
        let there = shelf(&archive);
        assert!(there.is_empty() || there == whole(&[("b@1", "one")]), "{at}: {there:?}");
        assert!(there.is_empty() || folder.join(MODULES).join(LIBRARY).exists(), "{at}");
        let next = save(&archive, "b", "next", &[]).unwrap();
        assert_eq!(next, format!("b@{}", there.len() + 1), "{at}");
        assert_eq!(ended, at < 14, "{at}");
    }
}

#[test]
fn n10_a_number_is_never_given_twice() {
    let (folder, archive) = archive_in("own-n10-numbers");
    for text in ["one", "two", "three"] {
        save(&archive, "b", text, &[]).unwrap();
    }
    // Neither after the newest one was removed, nor when its file is gone or damaged.
    archive.remove(&digest(&archive, "b@3"), None).unwrap();
    assert_eq!(shelf(&archive), whole(&[("b@1", "one"), ("b@2", "two")]));
    assert_eq!(save(&archive, "b", "four", &[]).unwrap(), "b@4");
    std::fs::remove_file(path(&folder, &digest(&archive, "b@4"))).unwrap();
    assert_eq!(save(&archive, "b", "five", &[]).unwrap(), "b@5");
    std::fs::write(path(&folder, &digest(&archive, "b@5")), "gone").unwrap();
    assert_eq!(save(&archive, "b", "six", &[]).unwrap(), "b@6");
    // Nor after all are removed.
    for (name, _) in shelf(&archive) {
        archive.remove(&digest(&archive, &name), None).unwrap();
    }
    assert_eq!(archive.library().unwrap(), BTreeMap::new());
    assert_eq!(save(&archive, "b", "seven", &[]).unwrap(), "b@7");
    // A file that the solver puts back is the version that it was.
    let two = own("b", "eight");
    let (number, saved) = archive.save(&two, &BTreeMap::new()).unwrap();
    let bytes = std::fs::read(path(&folder, &saved.digest)).unwrap();
    archive.remove(&saved.digest, None).unwrap();
    assert_eq!(save(&archive, "b", "nine", &[]).unwrap(), versioned("b", number + 1));
    std::fs::write(path(&folder, &saved.digest), bytes).unwrap();
    assert_eq!(shelf(&archive), whole(&[("b@7", "seven"), ("b@8", "eight"), ("b@9", "nine")]));
}

#[test]
fn n10_a_lost_list_is_made_again_from_the_files_or_not_at_all() {
    let make = |name: &str| {
        let (folder, archive) = archive_in(name);
        save(&archive, "b", "one", &[]).unwrap();
        save(&archive, "b", "two", &[]).unwrap();
        save(&archive, "a", "over two", &["b@2"]).unwrap();
        (folder, archive)
    };
    let all = [("a@1", "over two"), ("b@1", "one"), ("b@2", "two")];
    type Harm = fn(String) -> Option<String>;
    let harms: [(&str, Harm); 10] = [
        ("missing", |_| None),
        ("damaged", |_| Some(String::new())),
        ("damaged", |_| Some("{}".to_owned())),
        ("damaged", |_| Some("[1]\n".to_owned())),
        ("damaged", |list| Some(list[..list.len() / 2].to_owned())),
        ("damaged", |list| Some(list + " ")),
        ("damaged", |list| Some(list.replace("\"next\":3", "\"next\":2"))),
        ("damaged", |list| Some(list.replace("\"next\":3", "\"next\":-3"))),
        ("damaged", |list| Some(list.replace("{\"1\":", "{\"01\":"))),
        ("damaged", |list| Some(list.replace("{\"1\":\"", "{\"1\":\"x"))),
    ];
    for (what, harm) in harms {
        let (folder, archive) = make("own-n10-list");
        let list = folder.join(MODULES).join(LIBRARY);
        let had = std::fs::read_to_string(&list).unwrap();
        match harm(had.clone()) {
            None => std::fs::remove_file(&list).unwrap(),
            Some(text) => {
                assert_ne!(text, had);
                std::fs::write(&list, text).unwrap();
            }
        }
        let before = tree(&folder);
        assert_eq!(shelf(&archive), whole(&all), "{what}");
        assert_eq!(tree(&folder), before, "{what}: reading repairs nothing");
        let (name, told) = save_with(&archive, "b", "three", &[], &mut |_| Ok(())).unwrap();
        assert_eq!(name, "b@3");
        let again = format!("modules/library.json was {what} and was made again from your saved modules");
        assert_eq!(told.last(), Some(&again));
        assert_eq!(told.len(), if what == "damaged" { 2 } else { 1 }, "{told:?}");
        assert_eq!(archive.list().unwrap().len(), told.len() - 1, "the damaged one is there beside it");
        assert_eq!(shelf(&archive).len(), 4);
    }
    // With a damaged file beside it nobody knows which numbers there were, unless a version still names it.
    let harm = |archive: &Archive, folder: &Path, name: &str| {
        let file = path(folder, &digest(archive, name));
        let list = folder.join(MODULES).join(LIBRARY);
        std::fs::write(&file, "damaged").unwrap();
        std::fs::remove_file(list).unwrap();
        file
    };
    let (folder, archive) = make("own-n10-both");
    let file = harm(&archive, &folder, "b@1");
    let why = save(&archive, "b", "three", &[]).unwrap_err();
    assert!(why.starts_with("b was not saved: modules/library.json is missing, and modules/"), "{why}");
    assert!(why.contains("so nothing tells which versions you had"), "{why}");
    assert_eq!(shelf(&archive), whole(&[all[0], all[2]]), "the others still work");
    std::fs::remove_file(file).unwrap();
    assert_eq!(save(&archive, "b", "three", &[]).unwrap(), "b@3");
    let (folder, archive) = make("own-n10-named");
    let file = harm(&archive, &folder, "b@2");
    let why = shelf(&archive)[2].1.clone().unwrap_err();
    assert!(why.ends_with("is damaged: it does not match its digest"), "{why}");
    std::fs::remove_file(file).unwrap();
    assert!(shelf(&archive)[2].1.clone().unwrap_err().ends_with(" is missing"));
    assert_eq!(save(&archive, "b", "three", &[]).unwrap(), "b@3", "a@1 says that there was b@2");
    // A list of a later version of the program is not touched, and what it lists is read from the files.
    let (folder, archive) = make("own-n10-later");
    let later = "{\"format\": \"magic600-own-library\", \"version\": 2}";
    std::fs::write(folder.join(MODULES).join(LIBRARY), later).unwrap();
    assert_eq!(shelf(&archive), whole(&all));
    let why = save(&archive, "b", "three", &[]).unwrap_err();
    assert!(why.contains("modules/library.json was written by a later version of the program"), "{why}");
    let why = archive.remove(&digest(&archive, "b@1"), None).unwrap_err();
    assert!(why.contains("later version") && why.starts_with("your module b@1 stays: "), "{why}");
}

#[test]
fn n10_a_version_from_another_folder_is_not_used() {
    let ((folder, archive), (away, other)) = (archive_in("own-n10-here"), archive_in("own-n10-away"));
    save(&archive, "b", "one", &[]).unwrap();
    save(&other, "b", "theirs", &[]).unwrap();
    save(&other, "b", "theirs too", &[]).unwrap();
    let foreign = digest(&other, "b@2");
    std::fs::copy(path(&away, &foreign), path(&folder, &foreign)).unwrap();
    assert_eq!(shelf(&archive), whole(&[("b@1", "one")]));
    let listed = archive.list().unwrap();
    let why = format!("modules/{foreign}.txt comes from another folder");
    assert_eq!(listed, [(foreign.clone(), Held::Damaged(why))]);
    assert_eq!(save(&archive, "b", "two", &[]).unwrap(), "b@2");
    // Two whole files for one number: the list says which one it is, and without a list nobody does.
    let ours = own("b", "ours");
    let twin = |archive: &Archive, folder: &Path| {
        let (number, saved) = archive.save(&ours, &BTreeMap::new()).unwrap();
        let bytes = String::from_utf8(std::fs::read(path(folder, &saved.digest)).unwrap()).unwrap();
        let bytes = bytes.replace("ours", "twin");
        let twin = c600_digest::sha256_hex(bytes.as_bytes());
        std::fs::write(path(folder, &twin), bytes).unwrap();
        (versioned("b", number), twin)
    };
    std::fs::remove_file(path(&folder, &foreign)).unwrap();
    let (name, twin) = twin(&archive, &folder);
    assert_eq!(shelf(&archive).last().unwrap(), &(name.clone(), Ok("ours".to_owned())));
    let [(stray, Held::Damaged(why))] = &archive.list().unwrap()[..] else { panic!() };
    assert!(*stray == twin && why.ends_with(&format!("both say to be {name}")), "{why}");
    std::fs::remove_file(folder.join(MODULES).join(LIBRARY)).unwrap();
    let why = shelf(&archive).pop().unwrap().1.unwrap_err();
    assert!(why.contains("both say to be b@3; move the wrong one out of modules"), "{why}");
    assert!(save(&archive, "b", "four", &[]).unwrap_err().contains("nothing tells which versions you had"));
}

#[test]
fn n11_a_version_that_another_one_uses_stays() {
    let (folder, archive) = archive_in("own-n11");
    for (module, text, uses) in [
        ("low", "one", vec![]),
        ("low", "two", vec![]),
        ("middle", "over one", vec!["low@1"]),
        ("top", "over both", vec!["middle@1", "low@1"]),
    ] {
        save(&archive, module, text, &uses).unwrap();
    }
    let remove = |name: &str| archive.remove(&digest(&archive, name), None);
    let before = tree(&folder);
    let stays = "your module low@1 stays: middle@1 and top@1 use it";
    assert_eq!(remove("low@1").unwrap_err(), stays);
    assert_eq!(remove("middle@1").unwrap_err(), "your module middle@1 stays: top@1 uses it");
    // Also when its own file is gone or damaged: the solver may put it back.
    let file = path(&folder, &digest(&archive, "low@1"));
    let bytes = std::fs::read(&file).unwrap();
    for harm in [Some("damaged"), None] {
        match harm {
            Some(text) => std::fs::write(&file, text).unwrap(),
            None => std::fs::remove_file(&file).unwrap(),
        }
        assert_eq!(remove("low@1").unwrap_err(), stays);
        std::fs::write(&file, &bytes).unwrap();
    }
    assert_eq!(tree(&folder), before);
    // A saved recording that names it keeps it, and one that nobody can tell of does not.
    let two = digest(&archive, "low@2");
    let why = archive.remove(&two, Some(&BTreeSet::from([two.clone()]))).unwrap_err();
    assert_eq!(why, "your module low@2 stays: a saved recording needs it");
    // What nobody uses goes, and then what only that one used.
    remove("low@2").unwrap();
    assert_eq!(archive.remove(&two, None).unwrap_err(), format!("there is no module {two}"));
    remove("top@1").unwrap();
    remove("middle@1").unwrap();
    remove("low@1").unwrap();
    assert_eq!(archive.library().unwrap(), BTreeMap::new());
    let left: Vec<_> = tree(&folder).into_iter().map(|(name, _)| name).filter(|name| name != LOCK).collect();
    assert_eq!(left, [format!("{MODULES}/{IDENTITY}"), format!("{MODULES}/{LIBRARY}")]);
}

#[test]
fn n11_a_removal_that_stops_leaves_the_version_or_removes_it() {
    let steps = [
        KeepStep::Lock,
        KeepStep::WriteTemp,
        KeepStep::Publish,
        KeepStep::SyncModules,
        KeepStep::Remove,
        KeepStep::SyncModules,
    ];
    for at in 0..=steps.len() {
        for kill in [true, false] {
            let folder = folder("own-n11-stop");
            let archive = Store::open(&folder, false).archive().unwrap();
            save(&archive, "b", "one", &[]).unwrap();
            save(&archive, "b", "two", &[]).unwrap();
            let two = digest(&archive, "b@2");
            if kill {
                killed(|hook| drop(archive.remove_with_hook(&two, None, hook)), at);
            } else {
                let mut seen = Vec::new();
                let done = archive.remove_with_hook(&two, None, &mut |step| {
                    seen.push(step);
                    if seen.len() > at {
                        Err(io::Error::from(io::ErrorKind::StorageFull))
                    } else {
                        Ok(())
                    }
                });
                assert_eq!(done.is_ok(), at == steps.len(), "{at}: {done:?}");
                assert_eq!(seen, steps[..steps.len().min(at + 1)]);
            }
            let archive = Store::open(&folder, false).archive().unwrap();
            let gone = at >= 3;
            let left = if gone { vec![("b@1", "one")] } else { vec![("b@1", "one"), ("b@2", "two")] };
            assert_eq!(shelf(&archive), whole(&left), "{at} {kill}");
            assert_eq!(archive.list().unwrap(), Vec::new(), "{at} {kill}");
            // The next save deletes what the stop left, and gives another number.
            assert_eq!(save(&archive, "b", "three", &[]).unwrap(), "b@3", "{at} {kill}");
            assert_eq!(path(&folder, &two).exists(), !gone, "{at} {kill}");
        }
    }
}

#[test]
fn n7_windows_that_save_at_the_same_time_give_each_version_its_number() {
    let folder = folder("own-n7-library");
    let start = Arc::new(Barrier::new(4));
    let windows: Vec<_> = (0..4)
        .map(|window| {
            let (start, folder) = (Arc::clone(&start), folder.clone());
            std::thread::spawn(move || {
                let archive = Store::open(&folder, false).archive().unwrap();
                start.wait();
                (0..5).map(|n| save(&archive, "b", &format!("{window} {n}"), &[]).unwrap()).collect::<Vec<_>>()
            })
        })
        .collect();
    let mut names: Vec<_> = windows.into_iter().flat_map(|window| window.join().unwrap()).collect();
    names.sort_by_key(|name| name[2..].parse::<u32>().unwrap());
    assert_eq!(names, (1..=20).map(|n| format!("b@{n}")).collect::<Vec<_>>());
    let archive = Store::open(&folder, false).archive().unwrap();
    let texts: BTreeSet<_> = shelf(&archive).into_iter().map(|(_, text)| text.unwrap()).collect();
    assert_eq!(texts.len(), 20);
}

#[test]
fn n1_a_version_that_is_damaged_cut_exchanged_or_gone_is_told_and_no_other_one_suffers() {
    type Harm = fn(&Path, &Path);
    let harms: [(&str, &str, Harm); 5] = [
        ("damaged", "is damaged: it does not match its digest", |file, _| {
            let mut bytes = std::fs::read(file).unwrap();
            let at = bytes.len() - 2;
            bytes[at] ^= 1;
            std::fs::write(file, bytes).unwrap();
        }),
        ("cut", "is damaged: it does not match its digest", |file, _| {
            let bytes = std::fs::read(file).unwrap();
            std::fs::write(file, &bytes[..60]).unwrap();
        }),
        ("exchanged", "is damaged: it does not match its digest", |file, other| {
            std::fs::write(file, std::fs::read(other).unwrap()).unwrap();
        }),
        ("a folder", "is not a file of the archive", |file, _| {
            std::fs::remove_file(file).unwrap();
            std::fs::create_dir(file).unwrap();
        }),
        ("gone", "is missing", |file, _| std::fs::remove_file(file).unwrap()),
    ];
    for (what, words, harm) in harms {
        let (folder, archive) = archive_in("own-n1-version");
        for (module, text) in [("b", "one"), ("b", "two"), ("c", "three")] {
            save(&archive, module, text, &[]).unwrap();
        }
        save(&archive, "a", "over one", &["b@1"]).unwrap();
        let copy = archive.keep(&[own("words_2", "a copy")]).unwrap().digest;
        let one = digest(&archive, "b@1");
        harm(&path(&folder, &one), &path(&folder, &digest(&archive, "b@2")));
        let before = tree(&folder);
        let archive = Store::open(&folder, false).archive().unwrap();
        let mut left = whole(&[("a@1", "over one"), ("b@1", ""), ("b@2", "two"), ("c@1", "three")]);
        left[1].1 = Err(format!("modules/{one}.txt {words}"));
        assert_eq!(shelf(&archive), left, "{what}");
        assert_eq!(archive.list().unwrap().len(), 1, "{what}: the version is told once");
        archive.line("words_2", &copy).unwrap();
        assert_eq!(tree(&folder), before, "{what}: reading repairs nothing");
        // Nothing new is saved on it, and everything else goes on.
        let why = save(&archive, "d", "text", &["b@1"]).unwrap_err();
        assert!(why.starts_with(&format!("d was not saved: b@1 cannot be used: modules/{one}.txt {words}")), "{why}");
        assert_eq!(save(&archive, "b", "four", &["b@2"]).unwrap(), "b@3", "{what}");
        assert_eq!(shelf(&archive)[1], left[1], "{what}: the next save repairs nothing either");
    }
}
