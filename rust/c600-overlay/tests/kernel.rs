//! The check of the kernel zone's files: every part, one changed byte in each, product mode vs checkout mode,
//! verified input reads, and the Python-produced list checked by Rust.

mod common;

use std::path::{Path, PathBuf};
use std::process::Command;

use c600_digest::sha256_hex;
use c600_overlay::kernel::{check, LIST, LIST_PART, PARTS, RECORD};
use common::folder;

const FILES: [(&str, &str); 8] = [
    ("engine", "native/sa2_interop.dll"),
    ("engine", "native/draw_vs.dxil"),
    ("host libraries", "host/c600_shell_host.dll"),
    ("host libraries", "lx4/c600_shell_lx4.dll"),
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
    assert_eq!(check(&build, true).unwrap().unwrap().count(), FILES.len());
    for (part, path) in FILES {
        let good = std::fs::read(build.join(path)).unwrap();
        let mut bad = good.clone();
        bad[0] ^= 1;
        std::fs::write(build.join(path), &bad).unwrap();
        let changed = check(&build, true).unwrap_err();
        assert_eq!((changed.part.as_str(), changed.message), (part, format!("{path} is not the file that was built")));
        std::fs::remove_file(build.join(path)).unwrap();
        assert_eq!(check(&build, true).unwrap_err().part, part);
        std::fs::write(build.join(path), good).unwrap();
    }
    assert_eq!(check(&build, true).unwrap().unwrap().count(), FILES.len());
    assert!(PARTS.iter().all(|part| FILES.iter().any(|file| file.0 == *part)), "a part has no file here");
}

#[test]
fn a_list_that_was_changed_cut_down_or_lost_is_refused() {
    let build = built("kernel-list");
    let part = |build: &Path| check(build, false).unwrap_err().part;
    let whole = std::fs::read_to_string(build.join(LIST)).unwrap();
    std::fs::write(build.join(LIST), whole.replace("version\": 1", "version\":  1")).unwrap();
    assert_eq!(part(&build), "list of kernel files");
    // A list that is recorded but leaves a part out is not whole.
    for (left_out, _) in FILES {
        let rest: Vec<_> = FILES.into_iter().filter(|(part, _)| *part != left_out).collect();
        list(&build, &rest);
        assert_eq!(check(&build, false).unwrap_err().message, "it is not whole", "{left_out}");
    }
    list(&build, &FILES);
    std::fs::remove_file(build.join(LIST)).unwrap();
    assert_eq!(part(&build), "list of kernel files");
    list(&build, &FILES);
    std::fs::remove_file(build.join(RECORD)).unwrap();
    assert_eq!(part(&build), "list of kernel files");
}

#[test]
fn a_development_checkout_has_no_list_and_product_mode_refuses_missing_records() {
    let empty = folder("kernel-checkout");
    assert_eq!(check(&empty, false), Ok(None));
    let refused = check(&empty, true).unwrap_err();
    assert_eq!(refused.part, "list of kernel files");
    assert_eq!(refused.message, "it cannot be read");
}

#[test]
fn verified_list_rejects_unlisted_or_post_check_modified_files() {
    let build = built("kernel-verified");
    let verified = check(&build, true).unwrap().unwrap();
    let menu = build.join("menu/wj-I_a.json");
    let runtime = build.join("runtime/c600-runtime.exe");
    assert_eq!(verified.read_verified("twist menu", &menu).unwrap(), b"file 7");
    assert!(verified.verify_file("language runtime", &runtime).is_ok());

    // A separate unlisted file is refused even if its bytes are valid.
    let other_menu = build.join("menu/other.json");
    std::fs::write(&other_menu, b"file 7").unwrap();
    assert_eq!(verified.read_verified("twist menu", &other_menu).unwrap_err().part, "twist menu");
    // Wrong part is also refused.
    assert_eq!(verified.read_verified("twist menu", &runtime).unwrap_err().part, "twist menu");

    // Modifying a listed file after the startup check is caught when read or verified again.
    std::fs::write(&menu, b"file 7 ").unwrap();
    assert_eq!(
        verified.read_verified("twist menu", &menu).unwrap_err().message,
        "menu/wj-I_a.json is not the file that was built"
    );
    std::fs::write(&runtime, b"file 5 ").unwrap();
    assert_eq!(
        verified.verify_file("language runtime", &runtime).unwrap_err().message,
        "runtime/c600-runtime.exe is not the file that was built"
    );
}

#[test]
fn a_tampered_build_identity_or_escaping_path_is_refused() {
    let build = built("kernel-identity");
    let manifest_before = std::fs::read(build.join("assets/manifest.json")).unwrap();
    assert_eq!(check(&build, true).unwrap().unwrap().count(), FILES.len());
    assert_eq!(std::fs::read(build.join("assets/manifest.json")).unwrap(), manifest_before, "manifest is read only");

    // Changing product.json's build identity refuses the list even when parts[LIST_PART].sha256 matches kernel.json.
    let record = std::fs::read_to_string(build.join(RECORD)).unwrap();
    let bad_record = record.replace("c9-product-", "c9-product-0000000000000000-");
    std::fs::write(build.join(RECORD), bad_record).unwrap();
    assert_eq!(check(&build, true).unwrap_err().part, "list of kernel files");

    // Updating kernel.json and parts[LIST_PART].sha256 without updating identity is also refused.
    list(&build, &FILES);
    let old_record = std::fs::read_to_string(build.join(RECORD)).unwrap();
    let old_digest = sha256_hex(&std::fs::read(build.join(LIST)).unwrap());
    let new_list = std::fs::read_to_string(build.join(LIST)).unwrap().replace("version\": 1", "version\":  1");
    let new_digest = sha256_hex(new_list.as_bytes());
    std::fs::write(build.join(LIST), &new_list).unwrap();
    std::fs::write(build.join(RECORD), old_record.replace(&old_digest, &new_digest)).unwrap();
    assert_eq!(check(&build, true).unwrap_err().part, "list of kernel files");

    // A path that escapes the build folder is refused even if the target file exists and its digest matches.
    let outside = build.parent().unwrap().join("kernel-outside.txt");
    std::fs::write(&outside, "outside").unwrap();
    let mut escaping = FILES.to_vec();
    escaping.push(("model files", "../kernel-outside.txt"));
    list(&build, &escaping);
    assert_eq!(check(&build, true).unwrap_err().part, "list of kernel files");
    let _ = std::fs::remove_file(&outside);

    // A model files part that omits assets/manifest.json is not whole.
    std::fs::write(build.join("assets/other.bin"), "other").unwrap();
    let no_manifest = [
        ("engine", "native/sa2_interop.dll"),
        ("engine", "native/draw_vs.dxil"),
        ("host libraries", "host/c600_shell_host.dll"),
        ("host libraries", "lx4/c600_shell_lx4.dll"),
        ("host libraries", "editor/c600_shell_editor.dll"),
        ("language runtime", "runtime/c600-runtime.exe"),
        ("model files", "assets/other.bin"),
        ("twist menu", "menu/wj-I_a.json"),
    ];
    list(&build, &no_manifest);
    assert_eq!(check(&build, true).unwrap_err().part, "list of kernel files");
}

#[test]
fn omitting_a_required_host_library_or_shader_is_refused_as_incomplete() {
    let build = built("c1-15-incomplete");
    for omitted in [
        "native/sa2_interop.dll",
        "native/draw_vs.dxil",
        "host/c600_shell_host.dll",
        "lx4/c600_shell_lx4.dll",
        "editor/c600_shell_editor.dll",
        "runtime/c600-runtime.exe",
        "assets/manifest.json",
        "menu/wj-I_a.json",
    ] {
        let partial: Vec<_> = FILES.into_iter().filter(|(_, p)| *p != omitted).collect();
        list(&build, &partial);
        assert_eq!(check(&build, true).unwrap_err().message, "it is not whole", "omitting {omitted} should be refused");
    }
}

fn find_python() -> Option<PathBuf> {
    let mut candidates: Vec<PathBuf> = vec![PathBuf::from("python3"), PathBuf::from("python")];
    if let Ok(local) = std::env::var("LOCALAPPDATA") {
        let dir = PathBuf::from(local).join("Programs").join("Python");
        if let Ok(entries) = std::fs::read_dir(dir) {
            for entry in entries.flatten() {
                let exe = entry.path().join("python.exe");
                if exe.is_file() {
                    candidates.push(exe);
                }
            }
        }
    }
    candidates.into_iter().find(|exe| {
        Command::new(exe)
            .args(["-c", "import sys; assert sys.version_info >= (3, 10)"])
            .output()
            .is_ok_and(|out| out.status.success())
    })
}

#[test]
fn the_python_build_list_passes_the_rust_kernel_check() {
    let Some(python) = find_python() else {
        panic!("a Python 3.10+ interpreter is required to run the Python-to-Rust kernel list cross-check");
    };
    let root = Path::new(env!("CARGO_MANIFEST_DIR")).join("../..").canonicalize().unwrap();
    let build = folder("c1-15-py-to-rust");
    let script = r#"
import json, sys, types
from pathlib import Path

root, build_dir = Path(sys.argv[1]), Path(sys.argv[2])
cc = types.ModuleType("check_core")
cc.DXC_LIBRARIES = ()
sys.modules["check_core"] = cc
sys.path.insert(0, str(root / "renderer" / "shell"))
sys.path.insert(0, str(root / "renderer" / "acceptance"))
import build_product

files = {
    "native/sa2_interop.dll": b"core",
    "native/draw_vs.dxil": b"vs",
    "host/c600_shell_host.dll": b"host",
    "lx4/c600_shell_lx4.dll": b"lx4",
    "editor/c600_shell_editor.dll": b"editor",
    f"shell/project/{build_product.build_shell.ASSEMBLY}": b"asm",
    "shell/project/Main.tscn": b"scene",
    "assets/manifest.json": b"{}",
    "menu/wj-I_a.json": b"{}",
    "runtime/c600-runtime.exe": b"runtime",
    "session-fixture/fixture.json": b"{}",
    "session-fixture/session/lock": b"",
    "session-fixture/session/journal": b"journal",
    "session-fixture-jumble-on/fixture.json": b"{}",
    "session-fixture-jumble-on/session/lock": b"",
    "session-fixture-jumble-on/session/journal": b"jumbled",
}
for rel, data in files.items():
    p = build_dir / rel
    p.parent.mkdir(parents=True, exist_ok=True)
    p.write_bytes(data)
godot_path = build_dir / "godot" / build_product.prepare_host.GODOT_EXE
godot_path.parent.mkdir(parents=True, exist_ok=True)
godot_path.write_bytes(b"godot")
(build_dir / build_product.KERNEL_LIST).write_text(
    json.dumps(build_product.kernel_list(build_dir)), encoding="utf-8"
)
rec = build_product.record(build_dir, godot_path, "0" * 40, False)
(build_dir / build_product.RECORD).write_text(json.dumps(rec), encoding="utf-8")
build_product.verify(build_dir)
"#;
    let out = Command::new(&python)
        .args(["-B", "-c", script])
        .arg(&root)
        .arg(&build)
        .output()
        .expect("run python build_product");
    assert!(
        out.status.success(),
        "python failed:\nstdout: {}\nstderr: {}",
        String::from_utf8_lossy(&out.stdout),
        String::from_utf8_lossy(&out.stderr)
    );
    let verified = check(&build, true).expect("Rust kernel::check must accept build_product.py output").unwrap();
    assert_eq!(verified.count(), 8);
    assert_eq!(verified.read_verified("twist menu", &build.join("menu/wj-I_a.json")).unwrap(), b"{}");
    assert!(verified.verify_file("language runtime", &build.join("runtime/c600-runtime.exe")).is_ok());
}
