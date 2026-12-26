#![forbid(unsafe_code)]
use c600_k2_judge::{evidence, replay, Failure};
use std::path::PathBuf;
use std::process::ExitCode;

fn end(result: Result<(), Failure>) -> ExitCode {
    match result {
        Ok(()) => ExitCode::SUCCESS,
        Err(f) => {
            eprintln!("{}", f.detail);
            ExitCode::from(f.exit)
        }
    }
}

fn main() -> ExitCode {
    let args: Vec<_> = std::env::args_os().skip(1).collect();
    match args.as_slice() {
        [verb, folder, e, expect, o, out] if verb == "replay" && e == "--expect" && o == "--out" => {
            end(replay(folder.as_ref(), expect.as_ref(), out.as_ref()))
        }
        [verb, stream, e, ends, folders @ ..] if verb == "evidence" && e == "--ends" => {
            let folders: Vec<PathBuf> = folders.iter().map(PathBuf::from).collect();
            let read = evidence(stream.as_ref(), ends.as_ref(), &folders);
            end(read.map(|facts| println!("{}", facts.canonical())))
        }
        _ => {
            eprintln!("Usage: c600-k2-judge replay FOLDER --expect EXPECT.json --out OUT.json\nAn external last digest and length are required.");
            eprintln!("       c600-k2-judge evidence STREAM --ends ENDS.json FOLDER...");
            ExitCode::from(if args.iter().any(|s| s == "--expect" || s == "--ends") { 2 } else { 4 })
        }
    }
}
