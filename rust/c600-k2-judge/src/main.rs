#![forbid(unsafe_code)]
use c600_k2_judge::{evidence, replay, unit, Failure, UnitOptions, USAGE};
use std::ffi::OsString;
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

const UNIT: &str = "c600-k2-judge unit UNIT_FOLDER --start START_FACTS --out OUT.json [--handoff FILE] [--world DIR] [--record DIR]";

/// 0, 2 and 4 are the verdict that stands in OUT.json. A wrong call writes none and has a code of its own, and so has
/// a judge whose own files are not whole (`OWN_FILES`).
fn run_unit(args: &[OsString]) -> ExitCode {
    let wrong = || {
        eprintln!("Usage: {UNIT}");
        ExitCode::from(USAGE)
    };
    let Some(folder) = args.first() else { return wrong() };
    let (mut start, mut out, mut handoff, mut world, mut record) = (None, None, None, None, None);
    let mut i = 1;
    while i + 1 < args.len() {
        let (flag, val) = (args[i].as_os_str(), PathBuf::from(&args[i + 1]));
        match flag.to_str() {
            Some("--start") => start = Some(val),
            Some("--out") => out = Some(val),
            Some("--handoff") => handoff = Some(val),
            Some("--world") => world = Some(val),
            Some("--record") => record = Some(val),
            _ => return wrong(),
        }
        i += 2;
    }
    let (true, Some(start), Some(out)) = (i == args.len(), start, out) else { return wrong() };
    let opts = UnitOptions { handoff: handoff.as_deref(), world: world.as_deref(), record: record.as_deref() };
    end(unit(folder.as_ref(), &start, &out, opts).map(|_| ()))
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
        [verb, rest @ ..] if verb == "unit" => run_unit(rest),
        _ => {
            eprintln!("Usage: c600-k2-judge replay FOLDER --expect EXPECT.json --out OUT.json\nAn external last digest and length are required.");
            eprintln!("       c600-k2-judge evidence STREAM --ends ENDS.json FOLDER...");
            eprintln!("       {UNIT}");
            ExitCode::from(if args.iter().any(|s| s == "--expect" || s == "--ends") { 2 } else { 4 })
        }
    }
}
