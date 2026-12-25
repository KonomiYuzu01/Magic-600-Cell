//! The check of the kernel zone's files: every part, one changed byte in each, and the list itself.

mod common;

use std::path::{Path, PathBuf};

use c600_digest::sha256_hex;
use c600_overlay::kernel::{check, LIST, LIST_PART, PARTS, RECORD};
use common::folder;

const FILES: [(&str, &str); 6] = [
    ("engine", "native/sa2_interop.dll"),
    ("host libraries", "host/c600_shell_host.dll"),
    ("host libraries", "editor/c600_shell_editor.dll"),
    ("language runtime", "runtime/c600-runtime.exe"),
    ("model files", "assets/manifest.json"),
    ("twist menu", "menu/wj-I_a.json"),
];

/// The build identity as `build_product.py` computes it over `parts`.
fn identity(parts: &[(&str, &str)]) -> String {
    let mut sorted: Vec<(&str, &str)> = parts.to_vec();
    sorted.sort_by_key(|(name, _)| *name);
    let pairs: Vec<String> = sorted.into_iter().map(|(name, digest)| format!("\"{name}\":\"{digest}\"")).collect();
    let canonical = format!("{{{}}}", pairs.join(","));
    format!("c9-product-{}", &sha256_hex(canonical.as_bytes())[..16])
}

/// The list of `files` as the build writes it, and the record that holds its digest and build identity.
fn list(build: &Path, files: &[(&str, &str)]) {
    let entry = |(part, path): &(&str, &str)| {
        let digest = sha256_hex(&std::fs::read(build.join(path)).unwrap());
        format!("{{\"part\": \"{part}\", \"path\": \"{path}\", \"sha256\": \"{digest}\"}}")
    };
    let entries: Vec<String> = files.iter().map(entry).collect();
    let list =
        format!("{{\"format\": \"magic600-kernel-files\", \"version\": 1, \"files\": [{}]}}", entries.join(", "));
    std::fs::write(build.join(LIST), &list).unwrap();
    let digest = sha256_hex(list.as_bytes());
    let id = identity(&[(LIST_PART, digest.as_str())]);
    let record = format!(
        "{{\"format\": \"magic600-c9-product-build-v1\", \"identity\": \"{id}\", \"parts\": {{\"{LIST_PART}\": \
         {{\"path\": \"{LIST}\", \"sha256\": \"{digest}\"}}}}}}"
    );
    std::fs::write(build.join(RECORD), record).unwrap();
}

fn built(name: &str) -> PathBuf {
    let build = folder(name);
    for (i, (_, path)) in FILES.iter().enumerate() {
        std::fs::create_dir_all(build.join(path).parent().unwrap()).unwrap();
        std::fs::write(build.join(path), format!("file {i}")).unwrap();
    }
    list(&build, &FILES);
    build
}

#[test]
fn a_changed_byte_in_each_part_is_found_and_names_the_part() {
    let build = built("kernel-bytes");
    assert_eq!(check(&build), Ok(Some(FILES.len())));
    for (part, path) in FILES {
        let good = std::fs::read(build.join(path)).unwrap();
        let mut bad = good.clone();
        bad[0] ^= 1;
        std::fs::write(build.join(path), &bad).unwrap();
        let changed = check(&build).unwrap_err();
        assert_eq!((changed.part.as_str(), changed.message), (part, format!("{path} is not the file that was built")));
        std::fs::remove_file(build.join(path)).unwrap();
        assert_eq!(check(&build).unwrap_err().part, part);
        std::fs::write(build.join(path), good).unwrap();
    }
    assert_eq!(check(&build), Ok(Some(FILES.len())));
    assert!(PARTS.iter().all(|part| FILES.iter().any(|file| file.0 == *part)), "a part has no file here");
}

#[test]
fn a_list_that_was_changed_cut_down_or_lost_is_refused() {
    let build = built("kernel-list");
    let part = |build: &Path| check(build).unwrap_err().part;
    let whole = std::fs::read_to_string(build.join(LIST)).unwrap();
    std::fs::write(build.join(LIST), whole.replace("version\": 1", "version\":  1")).unwrap();
    assert_eq!(part(&build), "list of kernel files");
    // A list that is recorded but leaves a part out is not whole.
    for (left_out, _) in FILES {
        let rest: Vec<_> = FILES.into_iter().filter(|(part, _)| *part != left_out).collect();
        list(&build, &rest);
        assert_eq!(check(&build).unwrap_err().message, "it is not whole", "{left_out}");
    }
    list(&build, &FILES);
    std::fs::remove_file(build.join(LIST)).unwrap();
    assert_eq!(part(&build), "list of kernel files");
    list(&build, &FILES);
    std::fs::remove_file(build.join(RECORD)).unwrap();
    assert_eq!(part(&build), "list of kernel files");
}

#[test]
fn a_development_checkout_has_no_list() {
    assert_eq!(check(&folder("kernel-checkout")), Ok(None));
}

#[test]
fn a_tampered_build_identity_or_escaping_path_is_refused() {
    let build = built("kernel-identity");
    let manifest_before = std::fs::read(build.join("assets/manifest.json")).unwrap();
    assert_eq!(check(&build), Ok(Some(FILES.len())));
    assert_eq!(std::fs::read(build.join("assets/manifest.json")).unwrap(), manifest_before, "manifest is read only");

    // Changing product.json's build identity refuses the list even when parts[LIST_PART].sha256 matches kernel.json.
    let record = std::fs::read_to_string(build.join(RECORD)).unwrap();
    let bad_record = record.replace("c9-product-", "c9-product-0000000000000000-");
    std::fs::write(build.join(RECORD), bad_record).unwrap();
    assert_eq!(check(&build).unwrap_err().part, "list of kernel files");

    // Updating kernel.json and parts[LIST_PART].sha256 without updating identity is also refused.
    list(&build, &FILES);
    let old_record = std::fs::read_to_string(build.join(RECORD)).unwrap();
    let old_digest = sha256_hex(&std::fs::read(build.join(LIST)).unwrap());
    let new_list = std::fs::read_to_string(build.join(LIST)).unwrap().replace("version\": 1", "version\":  1");
    let new_digest = sha256_hex(new_list.as_bytes());
    std::fs::write(build.join(LIST), &new_list).unwrap();
    std::fs::write(build.join(RECORD), old_record.replace(&old_digest, &new_digest)).unwrap();
    assert_eq!(check(&build).unwrap_err().part, "list of kernel files");

    // A path that escapes the build folder is refused even if the target file exists and its digest matches.
    let outside = build.parent().unwrap().join("kernel-outside.txt");
    std::fs::write(&outside, "outside").unwrap();
    let mut escaping = FILES.to_vec();
    escaping.push(("model files", "../kernel-outside.txt"));
    list(&build, &escaping);
    assert_eq!(check(&build).unwrap_err().part, "list of kernel files");
    let _ = std::fs::remove_file(&outside);

    // A model files part that omits assets/manifest.json is not whole.
    std::fs::write(build.join("assets/other.bin"), "other").unwrap();
    let no_manifest = [
        ("engine", "native/sa2_interop.dll"),
        ("host libraries", "host/c600_shell_host.dll"),
        ("language runtime", "runtime/c600-runtime.exe"),
        ("model files", "assets/other.bin"),
        ("twist menu", "menu/wj-I_a.json"),
    ];
    list(&build, &no_manifest);
    assert_eq!(check(&build).unwrap_err().part, "list of kernel files");
}
