//! What the solver agreed to of the texts of other authors (P7-H2, second part). What must never happen:
//!
//! 1. A file that is cut, damaged, exchanged or from another folder is a consent, or one for more than was agreed to.
//! 2. A stop at any step leaves something else than the consent before or the one after.
//! 3. A consent that ended holds, or is taken for one that never was, or for one that ended otherwise.
//! 4. A refusal has changed something.
//! 5. A file of a later version of the program is overwritten.

mod common;

use std::collections::{BTreeMap, BTreeSet};
use std::io;
use std::panic::{catch_unwind, AssertUnwindSafe};
use std::path::{Path, PathBuf};
use std::sync::Once;

use c600_digest::sha256_hex;
use c600_overlay::own::MAX_CONSENTS;
use c600_overlay::{Archive, Consent, KeepStep, Own, Store, CONSENTS, IDENTITY, MODULES};
use common::folder;

fn consent(text: &str, words: &[&str]) -> Consent {
    Consent {
        digest: sha256_hex(text.as_bytes()),
        script: false,
        id: "ring-tools".into(),
        title: "Ring tools \u{e9}".into(),
        author: "another author".into(),
        words: words.iter().map(|word| (*word).to_owned()).collect(),
        agreed: 7,
        withdrawn: Some(7),
        changed: false,
    }
}

fn archive(folder: &Path) -> Archive {
    Store::open(folder, false).archive().unwrap()
}

fn path(folder: &Path, consent: &Consent) -> PathBuf {
    folder.join(MODULES).join(CONSENTS).join(format!("{}.json", consent.digest))
}

/// What the archive has for `consent`: its words and whether it was taken back.
fn has(folder: &Path, consent: &Consent) -> Result<Option<(BTreeSet<String>, bool)>, String> {
    let archive = archive(folder);
    let one = archive.consent(&consent.digest);
    // The list says the same.
    assert_eq!(archive.consents().unwrap().remove(&consent.digest).transpose(), one);
    one.map(|one| one.map(|one| (one.words, one.withdrawn.is_some())))
}

fn is(consent: &Consent, withdrawn: bool) -> Result<Option<(BTreeSet<String>, bool)>, String> {
    Ok(Some((consent.words.clone(), withdrawn)))
}

/// Every file under `folder`, by its path.
fn tree(folder: &Path) -> BTreeMap<PathBuf, Vec<u8>> {
    let mut all = BTreeMap::new();
    for entry in std::fs::read_dir(folder).unwrap().map(Result::unwrap) {
        match entry.path().is_dir() {
            true => all.append(&mut tree(&entry.path())),
            false => drop(all.insert(entry.path(), std::fs::read(entry.path()).unwrap_or_default())),
        }
    }
    all
}

/// Runs `act` with a program that ends before its step `at`, or with a disk that is full from there on. Whether it came there.
fn stopped_at(at: usize, kill: bool, act: impl FnOnce(&mut dyn FnMut(KeepStep) -> io::Result<()>)) -> bool {
    static QUIET: Once = Once::new();
    QUIET.call_once(|| {
        let tell = std::panic::take_hook();
        std::panic::set_hook(Box::new(move |panic| match panic.payload().downcast_ref::<&str>() {
            Some(&"killed") => {}
            _ => tell(panic),
        }));
    });
    let (mut left, mut came) = (at, false);
    let mut hook = |_| {
        if left > 0 {
            left -= 1;
            return Ok(());
        }
        came = true;
        if kill {
            std::panic::panic_any("killed");
        }
        Err(io::Error::from(io::ErrorKind::StorageFull))
    };
    let _ = catch_unwind(AssertUnwindSafe(|| act(&mut hook)));
    came
}

#[test]
fn a_consent_is_there_after_a_restart_and_after_it_was_taken_back() {
    let folder = folder("consent-plain");
    let (one, other) = (consent("one", &["read", "preview"]), consent("other", &[]));
    assert_eq!(has(&folder, &one), Ok(None));
    assert_eq!(archive(&folder).withdraw(&one.digest).unwrap_err(), "you never agreed to this text");
    assert!(archive(&folder).agree(&one).unwrap().is_empty() && archive(&folder).agree(&other).unwrap().is_empty());
    assert_eq!((has(&folder, &one), has(&folder, &other)), (is(&one, false), is(&other, false)));
    // The times are the archive's own.
    let agreed = archive(&folder).consent(&one.digest).unwrap().unwrap();
    assert!(agreed.agreed > 1_700_000_000 && agreed.withdrawn.is_none());
    assert_eq!(Consent { agreed: 7, withdrawn: Some(7), ..agreed.clone() }, one);

    assert!(archive(&folder).withdraw(&one.digest).unwrap().is_empty());
    assert_eq!((has(&folder, &one), has(&folder, &other)), (is(&one, true), is(&other, false)));
    // Once more changes nothing, and agreeing brings it back.
    let before = tree(&folder);
    assert!(archive(&folder).withdraw(&one.digest).unwrap().is_empty());
    assert_eq!(tree(&folder), before);
    assert!(archive(&folder).agree(&one).unwrap().is_empty());
    assert_eq!(has(&folder, &one), is(&one, false));
}

/// Which of the two a consent is for and how it ended stay with it, and a new consent begins anew.
#[test]
fn a_consent_for_a_script_ends_with_its_file_and_says_so() {
    let folder = folder("consent-script");
    let one = Consent { script: true, ..consent("one", &["read"]) };
    assert_eq!(archive(&folder).outdate(&one.digest).unwrap_err(), "you never agreed to this text");
    let ended = || {
        let is = archive(&folder).consent(&one.digest).unwrap().unwrap();
        assert!(is.script && is.words == one.words);
        (is.withdrawn.is_some(), is.changed)
    };
    // What the caller has of an end is not looked at.
    archive(&folder).agree(&Consent { changed: true, ..one.clone() }).unwrap();
    assert_eq!(ended(), (false, false));
    assert!(archive(&folder).outdate(&one.digest).unwrap().is_empty());
    assert_eq!(ended(), (true, true));
    // The first end stays.
    let before = tree(&folder);
    assert!(archive(&folder).withdraw(&one.digest).unwrap().is_empty());
    assert_eq!(tree(&folder), before);
    archive(&folder).agree(&one).unwrap();
    assert_eq!(ended(), (false, false));
    archive(&folder).withdraw(&one.digest).unwrap();
    assert!(archive(&folder).outdate(&one.digest).unwrap().is_empty());
    assert_eq!(ended(), (true, false));
    // A package's is none for a script, whoever writes the word over it.
    archive(&folder).agree(&Consent { script: false, ..one.clone() }).unwrap();
    let file = std::fs::read_to_string(path(&folder, &one)).unwrap();
    std::fs::write(path(&folder, &one), file.replace("\"script\":false", "\"script\":true")).unwrap();
    assert!(archive(&folder).consent(&one.digest).unwrap_err().contains("is damaged"));
    // Nor does one hold that ended by its file and has no time.
    let line = file.lines().next().unwrap().replace("\"changed\":false", "\"changed\":true") + "\n";
    std::fs::write(path(&folder, &one), format!("{line}{}\n", sha256_hex(line.as_bytes()))).unwrap();
    assert!(archive(&folder).consent(&one.digest).unwrap_err().contains("is damaged"));
}

/// Cut at each length, and with each byte another one.
#[test]
fn a_consent_that_is_torn_or_damaged_is_none_and_can_be_given_anew() {
    let folder = folder("consent-torn");
    let one = consent("one", &["read"]);
    archive(&folder).agree(&one).unwrap();
    let whole = std::fs::read(path(&folder, &one)).unwrap();
    let mut harmed: Vec<Vec<u8>> = (0..whole.len()).map(|length| whole[..length].to_vec()).collect();
    harmed.extend((0..whole.len()).map(|at| {
        let mut bytes = whole.clone();
        bytes[at] ^= 1;
        bytes
    }));
    harmed.push([&whole[..], b"\n"].concat());
    for bytes in harmed {
        std::fs::write(path(&folder, &one), &bytes).unwrap();
        let why = has(&folder, &one).unwrap_err();
        assert!(why.ends_with(".json is damaged"), "{why}: {bytes:?}");
        let before = tree(&folder);
        assert!(archive(&folder).withdraw(&one.digest).unwrap_err().contains("holds for nothing already"));
        assert_eq!(tree(&folder), before);
    }
    let told = archive(&folder).agree(&one).unwrap();
    assert!(told.len() == 1 && told[0].ends_with("is damaged; the new consent takes its place"), "{told:?}");
    assert_eq!(has(&folder, &one), is(&one, false));
}

#[test]
fn a_consent_of_another_text_or_folder_and_a_link_are_none() {
    let (folder, away) = (folder("consent-foreign"), folder("consent-foreign-away"));
    let (one, other) = (consent("one", &["read"]), consent("other", &["read", "preview"]));
    archive(&folder).agree(&one).unwrap();
    archive(&away).agree(&other).unwrap();
    // The consent for one text under the name of another one.
    std::fs::copy(path(&folder, &one), path(&folder, &other)).unwrap();
    assert!(has(&folder, &other).unwrap_err().ends_with("is damaged"));
    std::fs::copy(path(&away, &other), path(&folder, &other)).unwrap();
    assert!(has(&folder, &other).unwrap_err().ends_with("comes from another folder"));
    assert_eq!(has(&folder, &one), is(&one, false));

    // Without the archive's name nobody knows whose they are, and a new name makes no old one good.
    let identity = folder.join(MODULES).join(IDENTITY);
    let kept = std::fs::read(&identity).unwrap();
    std::fs::remove_file(&identity).unwrap();
    assert!(has(&folder, &one).unwrap_err().contains("does not count while modules/archive.json is missing"));
    assert!(archive(&folder).withdraw(&one.digest).is_err());
    std::fs::write(&identity, &kept).unwrap();
    assert_eq!(has(&folder, &one), is(&one, false));

    // Something else in the place of the file or of the folder is no consent either, and stays.
    std::fs::remove_file(path(&folder, &one)).unwrap();
    std::fs::create_dir(path(&folder, &one)).unwrap();
    assert!(has(&folder, &one).unwrap_err().ends_with("is not a file of the archive"));
    assert!(archive(&folder).agree(&one).unwrap_err().contains("is not a file of the archive"));
    for digest in ["../archive", "", &one.digest.to_uppercase()] {
        assert!(archive(&folder).consent(digest).is_err() && archive(&folder).withdraw(digest).is_err());
        assert!(archive(&folder).agree(&Consent { digest: digest.to_owned(), ..one.clone() }).is_err());
    }
}

#[cfg(unix)]
#[test]
fn a_link_is_no_consent() {
    let folder = folder("consent-link");
    let one = consent("one", &["read"]);
    archive(&folder).agree(&one).unwrap();
    let (papers, aside) = (folder.join(MODULES).join(CONSENTS), folder.join("aside"));
    std::fs::rename(&papers, &aside).unwrap();
    std::os::unix::fs::symlink(&aside, &papers).unwrap();
    assert!(has(&folder, &one).unwrap_err().ends_with("is not a file of the archive"));
}

#[test]
fn a_consent_of_a_later_program_stays_as_it_is() {
    let folder = folder("consent-later");
    let one = consent("one", &["read"]);
    archive(&folder).agree(&one).unwrap();
    let later = r#"{"format":"magic600-consent","version":2,"until":9}"#;
    std::fs::write(path(&folder, &one), later).unwrap();
    let before = tree(&folder);
    for why in [
        has(&folder, &one).unwrap_err(),
        archive(&folder).agree(&one).unwrap_err(),
        archive(&folder).withdraw(&one.digest).unwrap_err(),
    ] {
        assert!(why.contains("was written by a later version of the program"), "{why}");
    }
    assert_eq!(tree(&folder), before);
}

#[test]
fn a_stop_at_any_step_leaves_the_consent_before_or_the_one_after() {
    let (had, next) = (consent("one", &["read"]), consent("one", &["read", "preview"]));
    // The first consent of a folder, one in the place of another, and one that is taken back.
    type Act = fn(&Archive, &Consent, &mut dyn FnMut(KeepStep) -> io::Result<()>) -> Result<Vec<String>, String>;
    let agree: Act = |archive, next, hook| archive.agree_with_hook(next, hook);
    let withdraw: Act = |archive, next, hook| archive.end_with_hook(&next.digest, false, hook);
    let outdate: Act = |archive, next, hook| archive.end_with_hook(&next.digest, true, hook);
    let cases = [
        (None, agree, is(&next, false)),
        (Some(&had), agree, is(&next, false)),
        (Some(&had), withdraw, is(&had, true)),
        (Some(&had), outdate, is(&had, true)),
    ];
    for (at, (had, act, after)) in cases.into_iter().enumerate() {
        for kill in [true, false] {
            for step in 0.. {
                let folder = folder(&format!("consent-stop-{at}-{kill}"));
                if let Some(had) = had {
                    archive(&folder).agree(had).unwrap();
                }
                let before = has(&folder, &next);
                let mut told = None;
                let came = stopped_at(step, kill, |hook| told = Some(act(&archive(&folder), &next, hook)));
                let now = has(&folder, &next);
                match &told {
                    // A refusal has changed nothing, and what is not refused is there, with what went wrong beside it.
                    Some(Err(_)) => assert_eq!(now, before, "{at} {step}"),
                    Some(Ok(told)) => {
                        assert_eq!((&now, told.is_empty()), (&after, !came), "{at} {step}: {told:?}");
                    }
                    None => assert!(now == before || now == after, "{at} {step}: {now:?}"),
                }
                // Another try goes on from there, and nothing of the first one is left.
                if kill && had.is_some() {
                    std::fs::write(folder.join(MODULES).join(CONSENTS).join("overlay.own-1.tmp"), "half").unwrap();
                }
                act(&archive(&folder), &next, &mut |_| Ok(())).unwrap();
                assert_eq!(has(&folder, &next), after, "{at} {step} {kill}");
                let left = tree(&folder).into_keys().filter(|path| path.extension().is_some_and(|end| end == "tmp"));
                assert!(now == after || left.count() == 0, "{at} {step} {kill}");
                if !came {
                    assert!(step > 4, "{at}: {step} steps");
                    break;
                }
            }
        }
    }
}

#[test]
fn a_refusal_of_what_has_not_the_form_changes_nothing_and_the_modules_have_their_own_room() {
    let folder = folder("consent-form");
    let one = consent("one", &["read"]);
    let long = Consent { title: "a".repeat(2 << 20), ..one.clone() };
    assert!(archive(&folder).agree(&long).unwrap_err().contains("has not the form of the archive"));
    assert_eq!(has(&folder, &one), Ok(None));
    for text in 0..4 {
        archive(&folder).agree(&consent(&text.to_string(), &[])).unwrap();
    }
    // The consents are no modules: the archive lists none, and they are not counted with them.
    let all = archive(&folder).all().unwrap();
    assert!(all.0.is_empty() && all.1.is_empty(), "{all:?}");
    let own = Own { module: "mine".into(), record: "{}\n".into(), text: "module mine requires [];\n".into() };
    archive(&folder).save(&own, &BTreeMap::new()).unwrap();
    assert_eq!(archive(&folder).consents().unwrap().len(), 4);
}

#[test]
fn the_consents_have_a_bound_and_the_ones_there_can_still_be_changed() {
    let folder = folder("consent-bound");
    let (one, new) = (consent("one", &["read"]), consent("new", &["read"]));
    archive(&folder).agree(&one).unwrap();
    for at in 1..MAX_CONSENTS {
        std::fs::write(path(&folder, &consent(&format!("other {at}"), &[])), "").unwrap();
    }
    assert!(archive(&folder).agree(&new).unwrap_err().contains("holds up to 4096 consents"));
    assert_eq!(archive(&folder).consent(&new.digest), Ok(None));
    archive(&folder).withdraw(&one.digest).unwrap();
    archive(&folder).agree(&one).unwrap();
}
