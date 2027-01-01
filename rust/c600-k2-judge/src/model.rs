//! The judge's own files: those of the Full model in `assets/`, and the menu of the jumbling puzzle. They lie beside the program on the
//! machine of a run, and in development in the checkout that it was built in. No variable and no working folder names another place.
use super::*;
use std::{fmt::Display, path::PathBuf, sync::OnceLock};

/// Nothing was judged, because a file of the judge's own is missing or is another one. 0, 2 and 4 are verdicts, and `USAGE` is a wrong call.
pub const OWN_FILES: u8 = 65;

const MANIFEST: &str = "assets/manifest.json";
pub(crate) const MENU: &str = "research/jumbling/fixtures/wj-I_a.json";
/// Both as the judge was built with them. The manifest has the digest of every other file of the model, and its own is the model's name.
const BUILT: [(&str, &[u8]); 2] = [
    (MANIFEST, include_bytes!("../../../assets/manifest.json")),
    (MENU, include_bytes!("../../../research/jumbling/fixtures/wj-I_a.json")),
];

/// A fault of the judge's own files. It is never one of the solver's. `why` names no folder outside the root.
pub(crate) fn unread(why: impl Display) -> Failure {
    let detail = format!("Nothing was judged: a file of the judge's own is missing or is not the one that it was built with ({why})");
    Failure { exit: OWN_FILES, detail }
}

fn checkout() -> PathBuf {
    Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")
}

/// The folder `beside` the program if a manifest lies there, and the checkout otherwise, with every file in it checked.
fn whole(beside: Option<&Path>, checkout: &Path) -> std::result::Result<PathBuf, String> {
    let root = beside.filter(|folder| folder.join(MANIFEST).exists()).unwrap_or(checkout);
    for (name, built) in BUILT {
        let found = fs::read(root.join(name)).map_err(|_| format!("Cannot read {name}"))?;
        if found != built { return Err(format!("{name} is another one")) }
    }
    c600_kernel::verify_assets(&root.join("assets"), &[]).map_err(|e| e.0)?;
    Ok(root.to_owned())
}

/// The folder over `assets/` and `research/`. Who judges asks for it before anything is written, so that no verdict rests on a file that
/// is missing. It is looked for and checked once.
pub(crate) fn root() -> Result<&'static Path> {
    static ROOT: OnceLock<std::result::Result<PathBuf, String>> = OnceLock::new();
    let found = ROOT.get_or_init(|| {
        let program = std::env::current_exe().ok();
        whole(program.as_deref().and_then(Path::parent), &checkout())
    });
    found.as_deref().map_err(unread)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The checkout of the build is gone on the machine of a run.
    #[test]
    fn the_folder_of_the_program_goes_before_a_checkout_that_is_gone() {
        let (here, gone) = (checkout(), checkout().join("no such folder"));
        assert_eq!(whole(Some(&here), &gone), Ok(here.clone()));
        assert_eq!(whole(Some(&gone), &here), Ok(here));
        for beside in [None, Some(gone.as_path())] {
            assert_eq!(whole(beside, &gone), Err("Cannot read assets/manifest.json".into()));
        }
    }
}
