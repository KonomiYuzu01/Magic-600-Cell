//! K2 J3: an inherited pipe is this process's alone. The test program starts itself as the child that inherits one, and
//! the child starts a program that outlives it.
#![cfg(windows)]

use std::io::{pipe, stdin, Read, Write};
use std::os::windows::io::AsRawHandle;
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

const PART: &str = "C600_INHERITED";
const OUTLIVES: Duration = Duration::from_secs(6);

fn again(part: &str) -> Command {
    let mut program = Command::new(std::env::current_exe().unwrap());
    program.args(["--exact", "part", "--test-threads=1"]).env(PART, part);
    program.stdin(Stdio::null()).stdout(Stdio::null()).stderr(Stdio::null());
    program
}

/// The child and the program that it starts.
#[test]
fn part() {
    match std::env::var(PART).as_deref() {
        Ok("child") => {
            let mut pipe = c600_platform::inherited_pipe(stdin().as_raw_handle() as usize).unwrap();
            again("grandchild").spawn().unwrap();
            pipe.write_all(b"told").unwrap();
        }
        Ok(_) => std::thread::sleep(OUTLIVES),
        Err(_) => {}
    }
}

#[test]
fn no_child_holds_the_pipe_that_a_process_inherited() {
    let (mut reader, writer) = pipe().unwrap();
    let begun = Instant::now();
    let mut child = again("child").stdin(writer).spawn().unwrap();
    let mut told = String::new();
    reader.read_to_string(&mut told).unwrap();
    assert!(child.wait().unwrap().success());
    assert_eq!(told, "told");
    assert!(begun.elapsed() < OUTLIVES, "the program that the child started holds the pipe");
}

#[test]
fn a_number_that_names_no_handle_is_refused() {
    for number in [0, 0x7fff_fff0] {
        assert!(c600_platform::inherited_pipe(number).is_err(), "{number}");
    }
}
