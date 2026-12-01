use std::fs;
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};

struct Fixture(PathBuf);

impl Fixture {
    fn new() -> Self {
        static NEXT: AtomicUsize = AtomicUsize::new(0);
        let id = NEXT.fetch_add(1, Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("c600-platform-job-{}-{id}", std::process::id()));
        fs::create_dir(&path).unwrap();
        Self(path)
    }
}

impl Drop for Fixture {
    fn drop(&mut self) {
        fs::remove_dir_all(&self.0).unwrap();
    }
}

#[cfg(not(windows))]
#[test]
fn containment_succeeds_on_other_platforms() {
    use std::process::{Command, Stdio};

    let fixture = Fixture::new();
    let mut child = Command::new(std::env::current_exe().unwrap())
        .arg("--list")
        .current_dir(&fixture.0)
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let job = c600_platform::ChildJob::contain(&child);
    assert!(child.wait().unwrap().success());
    assert!(job.is_ok());
}

#[cfg(windows)]
mod windows {
    use std::io::{self, BufRead, BufReader, Write};
    use std::process::{ChildStdout, Command, Stdio};
    use std::sync::mpsc::{self, Receiver, RecvTimeoutError};
    use std::thread::{self, JoinHandle};
    use std::time::{Duration, Instant};

    use super::Fixture;
    use c600_platform::ChildJob;

    const ROLE: &str = "C600_PLATFORM_JOB_TEST_ROLE";
    const SLEEP: Duration = Duration::from_secs(60);

    fn helper(role: &str) -> Command {
        let mut command = Command::new(std::env::current_exe().unwrap());
        command.args(["--exact", "windows::job_helper", "--nocapture"]).env(ROLE, role).stdin(Stdio::null());
        command
    }

    fn watch_output(stdout: ChildStdout) -> (Receiver<String>, JoinHandle<io::Result<()>>) {
        let (send, output) = mpsc::channel();
        let reader = thread::spawn(move || -> io::Result<()> {
            for line in BufReader::new(stdout).lines() {
                let line = line?;
                if line == "ready" || line == "child-ready" {
                    let _ = send.send(line);
                }
            }
            Ok(())
        });
        (output, reader)
    }

    #[test]
    fn job_helper() {
        match std::env::var(ROLE).as_deref() {
            Ok("parent") => {
                let mut child = helper("child").stdout(Stdio::inherit()).spawn().unwrap();
                let job = ChildJob::contain(&child).unwrap();
                io::stdout().lock().write_all(b"\nready\n").unwrap();
                thread::sleep(SLEEP);
                drop(job);
                child.wait().unwrap();
            }
            Ok("child") => {
                io::stdout().lock().write_all(b"\nchild-ready\n").unwrap();
                thread::sleep(SLEEP);
            }
            _ => {}
        }
    }

    #[test]
    fn dropping_the_job_ends_its_child() {
        let fixture = Fixture::new();
        let mut child = helper("child").current_dir(&fixture.0).stdout(Stdio::piped()).spawn().unwrap();
        let (output, reader) = watch_output(child.stdout.take().unwrap());
        let job = ChildJob::contain(&child).unwrap();
        let ready = output.recv_timeout(Duration::from_secs(10));
        let was_alive = child.try_wait().unwrap().is_none();
        drop(job);
        let deadline = Instant::now() + Duration::from_secs(10);
        while Instant::now() < deadline {
            if child.try_wait().unwrap().is_some() {
                assert_eq!(ready.as_deref(), Ok("child-ready"));
                assert!(was_alive, "the child was already gone when the job was dropped");
                reader.join().unwrap().expect("the pipe reached EOF");
                return;
            }
            thread::sleep(Duration::from_millis(10));
        }
        let _ = child.kill();
        child.wait().unwrap();
        panic!("dropping the job did not end its child within 10 seconds");
    }

    #[test]
    fn killing_the_parent_closes_the_job_and_ends_its_child() {
        let fixture = Fixture::new();
        let mut parent = helper("parent").current_dir(&fixture.0).stdout(Stdio::piped()).spawn().unwrap();
        let (output, reader) = watch_output(parent.stdout.take().unwrap());
        let deadline = Instant::now() + Duration::from_secs(10);
        let first = output.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        let second = output.recv_timeout(deadline.saturating_duration_since(Instant::now()));
        let deadline = Instant::now() + Duration::from_secs(20);
        parent.kill().unwrap();
        assert!(!parent.wait().unwrap().success());
        let mut ready = [first.expect("a helper reached its sleep"), second.expect("both helpers reached their sleep")];
        ready.sort_unstable();
        assert_eq!(ready, ["child-ready", "ready"]);
        // The child proved it held the same pipe by writing child-ready. While it runs, the pipe cannot reach EOF.
        assert_eq!(
            output.recv_timeout(deadline.saturating_duration_since(Instant::now())),
            Err(RecvTimeoutError::Disconnected)
        );
        reader.join().unwrap().expect("the pipe reached EOF");
    }
}
