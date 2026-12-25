#![forbid(unsafe_code)]
use std::process::ExitCode;

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [verb, folder, e, expect, o, out] if verb == "replay" && e == "--expect" && o == "--out" => {
            match c600_k2_judge::replay(folder.as_ref(), expect.as_ref(), out.as_ref()) {
                Ok(()) => ExitCode::SUCCESS,
                Err(f) => {
                    eprintln!("{}", f.detail);
                    ExitCode::from(f.exit)
                }
            }
        }
        _ => {
            eprintln!("Usage: c600-k2-judge replay FOLDER --expect EXPECT.json --out OUT.json\nAn external last digest and length are required.");
            ExitCode::from(if args.iter().any(|s| s == "--expect") { 2 } else { 4 })
        }
    }
}
