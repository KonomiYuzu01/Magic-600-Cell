//! The research rows. They run in a session of their own beside the solve, with files that the solver grants, so each entry
//! opens a copy of one research session that holds an import and a run, and grants it the files again.
use std::path::Path;
use std::time::Instant;

use c600_kernel::json::{self, Value};
use c600_shell_host::research::*;
use c600_shell_host::results::{m6h_job_cancel, M6H_JOB_RESEARCH};

use crate::judge::Sent;
use crate::play::copy;
use crate::stand::{at, checkout, find, text, word, Broken, Stand};
use crate::worker::{Open, Worker, END};

/// The context whose solve is a research session; the samples say what lies in it.
pub const RESEARCH: &str = "research_session";

pub fn is_research(row: &str) -> bool {
    row.starts_with("research.") || row == "evidence.word"
}

impl Stand {
    fn research(&self) -> Result<Value, Broken> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_research_status(self.host) })?;
        Ok(self.answer())
    }

    /// The digest of the research data, or null when no research session is open.
    pub fn research_data(&self) -> Value {
        let status = self.research().unwrap_or(Value::Null);
        json::object(["state", "research", "revision"].map(|part| (part, at(&status, part))))
    }

    /// Why the research session's own palette has `row` as unavailable, or null.
    pub fn research_unavailable(&self, row: &str) -> Value {
        // SAFETY: a live handle.
        let listed = self.ok(unsafe { m6h_research_palette(self.host) }).map_or(Value::Null, |()| self.answer());
        let entries = find(&listed, "entries").and_then(Value::as_array).unwrap_or_default();
        entries.iter().find(|entry| word(entry, "row") == row).map_or(Value::Null, |entry| at(entry, "code"))
    }

    /// Waits until `look` no longer says that it is loading.
    fn loaded(&self, look: impl Fn(&Value) -> Value) -> Result<Value, String> {
        let since = Instant::now();
        loop {
            self.pump();
            let status = self.research().map_err(|broken| format!("the research session: {broken:?}"))?;
            let part = look(&status);
            if word(&part, "state") != "loading" {
                return Ok(part);
            }
            if since.elapsed() > END {
                return Err(format!("the research session still loads after {} s", END.as_secs()));
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }

    fn open_research(&self, folder: &Path, again: bool) -> Result<(), String> {
        let name = folder.to_str().expect("a path in UTF-8");
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_research_open(self.host, name.as_ptr(), name.len(), u32::from(again)) })
            .map_err(|broken| format!("the research session: {broken:?}"))?;
        let status = self.loaded(Value::clone)?;
        if word(&status, "state") == "open" {
            Ok(())
        } else {
            Err(format!("the research session: {}", status.canonical()))
        }
    }

    fn grant(&self, name: &str, file: &Path, write: bool) -> Result<(), String> {
        let (grant, path) = (if write { m6h_research_grant_write } else { m6h_research_grant_read }, file.to_str());
        let path = path.expect("a path in UTF-8");
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { grant(self.host, name.as_ptr(), name.len(), path.as_ptr(), path.len()) })
            .map_err(|broken| format!("the grant of {name}: {broken:?}"))?;
        let granted = self.loaded(|status| at(status, "grants").get(name).cloned().unwrap_or(Value::Null))?;
        let ready = word(&granted, "state") == "ready";
        if ready {
            Ok(())
        } else {
            Err(format!("the grant of {name}: {}", granted.canonical()))
        }
    }

    pub fn research_send(&self, row: &str, args: &Value) -> Result<(Value, u64), Broken> {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.ok(unsafe {
            m6h_research_invoke(self.host, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job)
        })?;
        Ok((self.answer(), job))
    }

    pub fn research_cancel(&self, job: u64) -> Result<Value, Broken> {
        // SAFETY: a live handle and an absent number.
        self.ok(unsafe { m6h_job_cancel(self.host, M6H_JOB_RESEARCH, job, std::ptr::null_mut()) })?;
        Ok(self.answer())
    }

    /// The end of the row that got `answer`, in the form of a receipt of the solve's: its answer as `value`.
    pub fn research_ended(&self, row: &str, answer: &Value) -> Option<Value> {
        let (command, request) = (word(answer, "command"), word(answer, "request"));
        let since = Instant::now();
        loop {
            self.pump();
            // SAFETY: a live handle and readable bytes.
            let read = self.ok(unsafe {
                m6h_research_read(self.host, command.as_ptr(), command.len(), request.as_ptr(), request.len())
            });
            let read = read.map(|()| self.answer()).ok()?;
            if word(&read, "state") != "loading" {
                return Some(json::object([
                    ("row", text(row)),
                    ("command", text(&command)),
                    ("status", at(&read, "status")),
                    ("outcome", at(&read, "status")),
                    ("code", at(&read, "code")),
                    ("message", at(&read, "detail")),
                    ("history", json::object([("changed", text("none"))])),
                    ("value", at(&read, "answer/answer")),
                ]));
            }
            if since.elapsed() > END {
                return None;
            }
            std::thread::sleep(std::time::Duration::from_millis(2));
        }
    }
}

impl Worker {
    /// Grants the files that the samples name: files of the checkout, or a part of one.
    fn granted(&self, stand: &Stand, folder: &Path) -> Result<(), String> {
        let of = self.samples.context(RESEARCH);
        for (name, from) in at(&of, "read").as_object().unwrap_or(&Default::default()) {
            let file = match from.as_str() {
                Some(file) => checkout().join(file),
                None => {
                    let whole = std::fs::read(checkout().join(word(from, "file"))).map_err(|why| why.to_string())?;
                    let whole = json::parse(&whole).map_err(|why| format!("{name}: {why:?}"))?;
                    let part = find(&whole, &word(from, "part")).ok_or_else(|| format!("{name}: no such part"))?;
                    let file = folder.join(name.replace('/', "-"));
                    std::fs::write(&file, part.canonical() + &word(from, "end")).map_err(|why| why.to_string())?;
                    file
                }
            };
            stand.grant(name, &file, false)?;
        }
        for name in at(&of, "write").as_array().unwrap_or_default().iter().filter_map(Value::as_str) {
            stand.grant(name, &folder.join(name.replace('/', "-")), true)?;
        }
        Ok(())
    }

    /// Makes the research session that every entry of a research row starts from.
    pub fn make_research(&mut self) -> Result<(), String> {
        let folder = self.templates.join(RESEARCH);
        std::fs::create_dir_all(&folder).map_err(|why| why.to_string())?;
        let stand = Stand::new();
        stand.open_research(&folder.join("own"), false)?;
        self.granted(&stand, &folder)?;
        let mut answers = Vec::new();
        for step in self.samples.steps(&at(&self.samples.context(RESEARCH), "steps")) {
            let row = word(&step, "row");
            answers.push((row.clone(), stand.done(&row, at(&step, "args"))?));
        }
        let made = Value::Object(answers.into_iter().collect()).canonical();
        std::fs::write(folder.join("made.json"), made).map_err(|why| why.to_string())?;
        stand.close_research()
    }

    /// Opens the entry's own copy of the research session beside its solve, and does the row's own steps in it.
    pub fn enter_research(&self, open: &mut Open, steps: &[Value]) -> Result<(), String> {
        let folder = open.place.folder.join(RESEARCH);
        let _ = std::fs::remove_dir_all(&folder);
        copy(&self.templates.join(RESEARCH), &folder)
            .map_err(|why| format!("the copy of the research session: {why}"))?;
        open.stand.open_research(&folder.join("own"), true)?;
        self.granted(&open.stand, &folder)?;
        let made = std::fs::read(folder.join("made.json")).map_err(|why| why.to_string())?;
        let made = json::parse(&made).map_err(|why| format!("{why:?}"))?;
        open.place.answers.insert(RESEARCH.to_owned(), made);
        open.place.steps(&open.stand, steps).map_err(|why| format!("its start could not be made: {why}"))
    }
}

impl Stand {
    pub fn close_research(&self) -> Result<(), String> {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_research_close(self.host) }).map_err(|broken| format!("the research session: {broken:?}"))
    }
}

/// Whether a research row left the solve beside it as it was, so that the next entry may have it.
pub fn beside(sent: &Sent) -> bool {
    sent.before.status == sent.after.status && sent.before.changed(&sent.after).is_none()
}
