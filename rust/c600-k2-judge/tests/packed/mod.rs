//! The judge away from its checkout: the files of the model beside its own program, and what it does without them.
use super::*;

const MENU: &str = "research/jumbling/fixtures/wj-I_a.json";
/// What the judge ends with where its own files are not those of its build. No verdict has this number.
const OWN_FILES: i32 = 65;

/// A folder with a copy of the judge alone.
struct Packed(PathBuf);

impl Drop for Packed {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

impl Packed {
    fn new(name: &str) -> Self {
        let folder = std::env::temp_dir().join(format!("k2-packed-{name}-{}", std::process::id()));
        let _ = fs::remove_dir_all(&folder);
        fs::create_dir_all(&folder).unwrap();
        let packed = Self(folder);
        fs::copy(env!("CARGO_BIN_EXE_c600-k2-judge"), packed.judge()).unwrap();
        packed
    }

    fn judge(&self) -> PathBuf {
        self.0.join(format!("judge{}", std::env::consts::EXE_SUFFIX))
    }

    /// Lays the files of the checkout beside the judge.
    fn fill(&self) {
        fs::create_dir_all(self.0.join("assets")).unwrap();
        for file in fs::read_dir(repository().join("assets")).unwrap().map(|file| file.unwrap().path()) {
            fs::copy(&file, self.0.join("assets").join(file.file_name().unwrap())).unwrap();
        }
        fs::create_dir_all(self.0.join(MENU).parent().unwrap()).unwrap();
        fs::copy(repository().join(MENU), self.0.join(MENU)).unwrap();
    }

    /// How the judge ends, and its answer. It starts in a folder that has false files of the model, and with variables that name it.
    fn judges(&self, p: &Played, name: &str) -> (Option<i32>, Option<Value>, String) {
        let (elsewhere, out) = (p.root.join("elsewhere"), p.root.join(name));
        fs::create_dir_all(elsewhere.join("assets")).unwrap();
        fs::write(elsewhere.join("assets/manifest.json"), "{}").unwrap();
        let done = p.command(&self.judge(), &out, Some(&p.handoff_file)).current_dir(&elsewhere)
            .env("CARGO_MANIFEST_DIR", elsewhere.join("a/b")).env("C600_ASSETS", elsewhere.join("assets")).output().unwrap();
        let said = fs::read(&out).ok().map(|bytes| json::parse(&bytes).unwrap());
        (done.status.code(), said, String::from_utf8_lossy(&done.stderr).into_owned())
    }
}

/// The run is judged on a machine without the checkout. What lies beside the judge is then all that it has.
#[test]
fn the_judge_takes_the_model_beside_it_and_judges_nothing_without_it() {
    let p = Played::new("packed", "run1/M1/1", "M1", "m1");
    let packed = Packed::new("m1");
    let (code, here) = p.verdict("here.json");
    assert_eq!(code, 0, "{here}");
    // Alone in its folder it takes the files of its checkout.
    let (code, said, err) = packed.judges(&p, "alone.json");
    assert_eq!((code, said.map(|said| said.canonical())), (Some(0), Some(here.clone())), "{err}");
    packed.fill();
    let (code, said, err) = packed.judges(&p, "whole.json");
    assert_eq!((code, said.map(|said| said.canonical())), (Some(0), Some(here)), "{err}");

    // The mesh is for the window alone, and is a file of the model all the same.
    let other_id = |bytes: &[u8]| String::from_utf8(bytes.to_vec()).unwrap().replacen("C600-STUDIO-ASSETS-v1", "C600-STUDIO-ASSETS-v2", 1).into_bytes();
    let cut = |bytes: &[u8]| bytes[..bytes.len() - 1].to_vec();
    let changes: [(&str, Option<&dyn Fn(&[u8]) -> Vec<u8>>); 8] = [
        ("assets/model.npz", None), ("assets/mesh.json", None), ("assets/execution_trees.json.gz", None), (MENU, None),
        ("assets/primitives.npz", Some(&cut)), (MENU, Some(&cut)), ("assets/manifest.json", Some(&cut)), ("assets/manifest.json", Some(&other_id)),
    ];
    for (at, (name, change)) in changes.iter().enumerate() {
        let (file, kept) = (packed.0.join(name), fs::read(packed.0.join(name)).unwrap());
        match change {
            Some(change) => fs::write(&file, change(&kept)).unwrap(),
            None => fs::remove_file(&file).unwrap(),
        }
        let out = format!("{at}.json");
        let (code, said, err) = packed.judges(&p, &out);
        assert!(code == Some(OWN_FILES) && said.is_none(), "{name} {at}: {code:?} {err} {said:?}");
        assert!(err.starts_with("Nothing was judged: ") && err.contains(name), "{name} {at}: {err}");
        assert!(!err.contains(packed.0.to_str().unwrap()) && !err.contains(repository().to_str().unwrap()), "{err}");
        // `replay` alone, too. It leaves no report that could be taken for one.
        let (solve, report) = (p.world_dir.join("session"), p.root.join(format!("replay-{out}")));
        let done = Command::new(packed.judge()).arg("replay").arg(&solve).arg("--expect").arg(&p.start_file).arg("--out").arg(&report).output().unwrap();
        assert!(done.status.code() == Some(OWN_FILES) && !report.exists(), "{name} {at}: {done:?}");
        fs::write(&file, kept).unwrap();
    }
    assert_eq!(packed.judges(&p, "again.json").0, Some(0));
}

/// One place names the checkout, and every reader of the model's files asks it. Nothing else may lead the judge to a folder.
#[test]
fn one_place_says_where_the_files_of_the_model_are() {
    fn sources(folder: &Path, into: &mut Vec<PathBuf>) {
        for path in fs::read_dir(folder).unwrap().map(|entry| entry.unwrap().path()) {
            if path.is_dir() { sources(&path, into) } else if path.extension().is_some_and(|end| end == "rs") { into.push(path) }
        }
    }
    let (folder, mut files) = (repository().join("rust/c600-k2-judge/src"), Vec::new());
    sources(&folder, &mut files);
    assert!(files.len() > 20);
    let mut found = Vec::new();
    for file in &files {
        let source = fs::read_to_string(file).unwrap();
        for word in ["CARGO_MANIFEST_DIR", "join(\"..", "current_dir", "env::var", "option_env!"] {
            let name = file.strip_prefix(&folder).unwrap().to_str().unwrap().replace('\\', "/");
            found.extend(source.matches(word).map(|word| format!("{name}: {word}")));
        }
    }
    assert_eq!(found, ["model.rs: CARGO_MANIFEST_DIR", "model.rs: join(\".."]);
}
