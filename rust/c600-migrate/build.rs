//! The converter pin's inputs (FP.29, LP6-13): this build script, the crate manifest, every Rust file under this
//! crate's `src`, every file those sources embed with `include_bytes!` or `include_str!`, and the sources of the path dependencies that compute the conversion
//! (`c600-kernel`, `c600-session`, `c600-digest`). The list is derived, never maintained by hand, so a module added to
//! the converter cannot be left out of `c600-import`'s producer identity. Sets `C600_PRODUCER_SHA256` to the identity
//! (`c600-import`'s `source_identity` over the files in name order) and `C600_PRODUCER_SOURCES` to the names, joined
//! with `;`, so the binary's test can recompute it from the files.

use std::collections::BTreeSet;
use std::fs;
use std::path::{Path, PathBuf};

use c600_digest::{hex, Sha256};

const DEPENDENCIES: &[&str] = &["c600-kernel", "c600-session", "c600-digest"];

fn main() {
    let crate_dir = PathBuf::from(std::env::var("CARGO_MANIFEST_DIR").unwrap());
    let workspace = crate_dir.parent().unwrap().canonicalize().unwrap();
    let mut files = BTreeSet::new();
    let own = files_under(&crate_dir.join("src"));
    // The pin's own rule and the crate manifest are inputs too.
    files.insert(crate_dir.join("build.rs").canonicalize().unwrap());
    files.insert(crate_dir.join("Cargo.toml").canonicalize().unwrap());
    for file in &own {
        files.extend(embedded(file));
    }
    files.extend(own);
    for dependency in DEPENDENCIES {
        files.extend(files_under(&workspace.join(dependency).join("src")));
    }

    // Names are relative to the repository root, with forward slashes, so the identity is the same on every host.
    let root = workspace.parent().unwrap();
    let mut named: Vec<(String, PathBuf)> = files
        .into_iter()
        .map(|file| {
            let name = file.strip_prefix(root).expect("a converter input outside the repository");
            let name = name.components().map(|c| c.as_os_str().to_str().unwrap()).collect::<Vec<_>>().join("/");
            (name, file)
        })
        .collect();
    named.sort();
    let mut hash = Sha256::new();
    for (name, file) in &named {
        let bytes = fs::read(file).unwrap();
        hash.update(&(name.len() as u64).to_be_bytes());
        hash.update(name.as_bytes());
        hash.update(&(bytes.len() as u64).to_be_bytes());
        hash.update(&bytes);
        println!("cargo:rerun-if-changed={}", file.display());
    }
    println!("cargo:rerun-if-changed=src");
    for dependency in DEPENDENCIES {
        println!("cargo:rerun-if-changed={}", workspace.join(dependency).join("src").display());
    }
    println!("cargo:rustc-env=C600_PRODUCER_SHA256={}", hex(&hash.finish()));
    let names: Vec<_> = named.iter().map(|(name, _)| name.as_str()).collect();
    println!("cargo:rustc-env=C600_PRODUCER_SOURCES={}", names.join(";"));
}

fn files_under(dir: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let mut pending = vec![dir.to_path_buf()];
    while let Some(dir) = pending.pop() {
        for entry in fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.is_dir() {
                pending.push(path);
            } else if path.extension().is_some_and(|extension| extension == "rs") {
                // Only Rust sources: an editor's temporary file never changes the identity.
                found.insert(path.canonicalize().unwrap());
            }
        }
    }
    found
}

/// The files a Rust source embeds, resolved against its own directory as the macros resolve them.
fn embedded(file: &Path) -> BTreeSet<PathBuf> {
    let mut found = BTreeSet::new();
    let Some(text) = file.extension().filter(|e| *e == "rs").and_then(|_| fs::read_to_string(file).ok()) else {
        return found;
    };
    for marker in ["include_bytes!(\"", "include_str!(\""] {
        for (start, _) in text.match_indices(marker) {
            let rest = &text[start + marker.len()..];
            let relative = &rest[..rest.find('"').unwrap()];
            let path = file.parent().unwrap().join(relative);
            found.insert(path.canonicalize().unwrap_or_else(|_| panic!("{} embeds {relative}", file.display())));
        }
    }
    found
}
