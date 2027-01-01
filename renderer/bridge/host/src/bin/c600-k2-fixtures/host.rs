//! The product's host without a window, over the bridge's C shim and the fake core, as the host's own tests drive it:
//! enough of the C interface to resume a solve, send a row, read where the solve stands and close it, and to reach its
//! documents, files and preferences.

#[path = "../../../../tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::ptr;
use std::time::Duration;

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::backup::{m6h_backup_restore, m6h_backup_start};
use c600_shell_host::lifecycle::{m6h_lifecycle, m6h_lifecycle_take, m6h_session_inventory};
use c600_shell_host::pictures::{m6h_picture_add, m6h_picture_free, m6h_picture_new, m6h_picture_take};
use c600_shell_host::readings::m6h_solve_read;
use c600_shell_host::research::{
    m6h_research_grant_read, m6h_research_invoke, m6h_research_open, m6h_research_read, m6h_research_status,
};
use c600_shell_host::results::{m6h_job_result, m6h_receipts, m6h_record, m6h_record_lines};
use c600_shell_host::services::{m6h_document, m6h_documents, m6h_edit_document_on, m6h_invoke_on, m6h_open_folder};
use c600_shell_host::{
    m6h_answer, m6h_close_session, m6h_create, m6h_destroy, m6h_invoke, m6h_last_error, m6h_pump, m6h_set_camera,
    m6h_set_viewport, ShellHost, M6H_OK,
};
use common::support::SIZE;
use common::{functions, Shim};

const CAMERA: [f32; 16] = [0.0, 1.0, 0.0, 0.0, -1.0, 0.0, 0.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 0.0, 1.0];

pub struct Host {
    handle: *mut ShellHost,
    shim: *mut Shim,
}

/// The text that `call` writes, with its size asked first.
fn read(call: impl Fn(*mut u8, u32, &mut u32) -> i32) -> String {
    let mut size = 0;
    call(ptr::null_mut(), 0, &mut size);
    let mut bytes = vec![0; size as usize];
    if call(bytes.as_mut_ptr(), size, &mut size) != M6H_OK {
        return String::new();
    }
    bytes.pop();
    String::from_utf8_lossy(&bytes).into_owned()
}

/// `path` as the interface takes it.
pub fn text(path: &Path) -> Result<Value, String> {
    path.to_str().map(|path| Value::String(path.to_owned())).ok_or_else(|| format!("{path:?} is not UTF-8"))
}

impl Host {
    pub fn new(assets: &Path) -> Result<Host, String> {
        let assets = assets.to_str().ok_or("the assets' path is not UTF-8")?;
        let shim = Box::into_raw(Box::new(Shim { fake: FakeCore::on_surface(SIZE), pad: 0 }));
        let mut host = Host { handle: ptr::null_mut(), shim };
        // SAFETY: the table is the shim's, the context a live shim that outlives the handle, the path and the 16 floats
        // are readable, and the handle is used on this thread alone.
        unsafe {
            let created =
                m6h_create(&functions(), shim.cast(), assets.as_ptr(), assets.len(), ptr::addr_of_mut!(host.handle));
            host.done(created)?;
            host.done(m6h_set_viewport(host.handle, SIZE.0, SIZE.1))?;
            host.done(m6h_set_camera(host.handle, CAMERA.as_ptr()))?;
        }
        Ok(host)
    }

    fn done(&self, code: i32) -> Result<(), String> {
        match code {
            M6H_OK => Ok(()),
            // SAFETY: a live or null handle, and a buffer of the size that `read` passes.
            code => Err(format!("{code}: {}", read(|b, n, s| unsafe { m6h_last_error(self.handle, b, n, s) }))),
        }
    }

    fn answer(&self) -> Result<Value, String> {
        // SAFETY: a live handle, and a buffer of the size that `read` passes.
        let text = read(|b, n, s| unsafe { m6h_answer(self.handle, b, n, s) });
        json::parse(text.as_bytes()).map_err(|error| format!("the host's answer is not JSON: {error:?}"))
    }

    fn send(&self, request: &Value) -> Result<Value, String> {
        let bytes = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.done(unsafe { m6h_lifecycle(self.handle, bytes.as_ptr(), bytes.len()) })?;
        self.answer()
    }

    /// A row of the session's lifecycle, and where the solve stands after it.
    pub fn lifecycle(&self, row: &str, args: Value) -> Result<Value, String> {
        self.send(&json::object([("row", Value::String(row.to_owned())), ("args", args)]))
    }

    /// The solve in `folder` through `session.resume`, and where it stands.
    pub fn resume(&self, folder: &Path, menu: &Path) -> Result<Value, String> {
        self.lifecycle("session.resume", json::object([("session", text(folder)?), ("menu", text(menu)?)]))
    }

    /// Where the solve stands.
    #[allow(dead_code)] // for host/tests/k2_fixtures.rs
    pub fn status(&self) -> Result<Value, String> {
        self.send(&json::object([]))
    }

    /// The value of the reading `name`, one that takes no arguments, as the window asks for it.
    #[allow(dead_code)] // for host/tests/plan.rs
    pub fn reading(&self, name: &str) -> Result<Value, String> {
        self.reading_with(&json::object([("read", Value::String(name.to_owned()))]))
    }

    /// The value of a reading given as its full JSON request.
    #[allow(dead_code)] // for host/tests/k2_fixtures.rs
    pub fn reading_with(&self, request: &Value) -> Result<Value, String> {
        let asked = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.done(unsafe { m6h_solve_read(self.handle, asked.as_ptr(), asked.len()) })?;
        self.answer()?.get("value").cloned().ok_or_else(|| "no value of reading".to_owned())
    }

    /// Sends `row` as the shell does; the answer is its receipt, a refusal's too.
    #[allow(dead_code)] // for host/tests/k2_fixtures.rs
    pub fn invoke(&self, row: &str, args: &Value) -> Result<Value, String> {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.done(unsafe { m6h_invoke(self.handle, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job) })?;
        self.answer()
    }

    /// The value of the newest result that the job of `command` gave.
    #[allow(dead_code)] // for host/tests/k2_fixtures.rs
    pub fn result(&self, command: &str) -> Result<Value, String> {
        // SAFETY: a live handle and readable bytes; a null text of length 0 leaves the request and the digest open.
        let code =
            unsafe { m6h_job_result(self.handle, command.as_ptr(), command.len(), ptr::null(), 0, ptr::null(), 0) };
        self.done(code)?;
        self.answer()?.get("value").cloned().ok_or_else(|| format!("no result of {command}"))
    }

    /// Closes the solve; the product's own control, a second replay of the journal, must pass.
    pub fn close(&self) -> Result<(), String> {
        let mut pass = 0;
        // SAFETY: a live handle and a writable flag.
        self.done(unsafe { m6h_close_session(self.handle, 0, &mut pass) })?;
        (pass == 1).then_some(()).ok_or_else(|| "the control at the close did not pass".to_owned())
    }
}

/// The checker's record of the solve.
#[allow(dead_code)] // for host/tests/plan.rs
impl Host {
    pub fn record(&self) -> Result<(), String> {
        // SAFETY: a live handle.
        self.done(unsafe { m6h_record(self.handle, 1) })
    }

    /// The lines that nobody has read yet.
    pub fn record_lines(&self) -> Result<Value, String> {
        let mut count = 0;
        // SAFETY: a live handle and a writable number.
        self.done(unsafe { m6h_record_lines(self.handle, &mut count) })?;
        self.answer()
    }
}

/// The solve's documents, files and preferences: one call of the interface each, with its answer as it is.
#[allow(dead_code)] // start.rs and host/tests/k2_fixtures.rs use some each
impl Host {
    /// Grants the solve `folder`; the answer has its name, with which the names of its files begin.
    pub fn open_folder(&self, folder: &Path) -> Result<Value, String> {
        let folder = folder.to_str().ok_or("the folder's path is not UTF-8")?;
        // SAFETY: a live handle and readable bytes.
        self.done(unsafe { m6h_open_folder(self.handle, folder.as_ptr(), folder.len()) })?;
        self.answer()
    }

    /// The open documents, and what became of the unsaved ones of the last exit.
    pub fn documents(&self) -> Result<Value, String> {
        // SAFETY: a live handle.
        self.done(unsafe { m6h_documents(self.handle) })?;
        self.answer()
    }

    /// The open document `id` with its text.
    pub fn document(&self, id: &str) -> Result<Value, String> {
        // SAFETY: a live handle and readable bytes.
        self.done(unsafe { m6h_document(self.handle, id.as_ptr(), id.len()) })?;
        self.answer()
    }

    /// Puts `contents` into the document that `expect` names, as the window's editor does.
    pub fn edit_document_on(&self, expect: &Value, contents: &str) -> Result<Value, String> {
        let expect = expect.canonical();
        let call = |buffer: *mut u8, capacity: u32, size: &mut u32| {
            // SAFETY: a live handle, readable bytes, and a writable buffer of `capacity` bytes or a null one.
            unsafe {
                m6h_edit_document_on(
                    self.handle,
                    expect.as_ptr(),
                    expect.len(),
                    contents.as_ptr(),
                    contents.len(),
                    buffer,
                    capacity,
                    size,
                )
            }
        };
        let mut size = 0;
        call(ptr::null_mut(), 0, &mut size); // only sizes the answer
        let mut bytes = vec![0; size as usize];
        self.done(call(bytes.as_mut_ptr(), size, &mut size))?;
        bytes.pop();
        json::parse(&bytes).map_err(|error| format!("the host's answer is not JSON: {error:?}"))
    }

    /// [`Host::invoke`] while what `expect` says is so.
    pub fn invoke_on(&self, expect: &Value, row: &str, args: &Value) -> Result<Value, String> {
        let (expect, args, mut job) = (expect.canonical(), args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.done(unsafe {
            m6h_invoke_on(
                self.handle,
                expect.as_ptr(),
                expect.len(),
                row.as_ptr(),
                row.len(),
                args.as_ptr(),
                args.len(),
                &mut job,
            )
        })?;
        self.answer()
    }

    /// Gives the solve the tabs and preferences of `request`, `{"revision", "inventory"}`; the answer says where it stands.
    pub fn session_inventory(&self, request: &Value) -> Result<Value, String> {
        let request = request.canonical();
        // SAFETY: a live handle and readable bytes.
        self.done(unsafe { m6h_session_inventory(self.handle, request.as_ptr(), request.len()) })?;
        self.answer()
    }

    /// Lets the host take over what its jobs ended with.
    pub fn pump(&self) -> Result<(), String> {
        // SAFETY: a live handle.
        self.done(unsafe { m6h_pump(self.handle) })
    }

    /// The receipts that the host still has, the oldest first.
    pub fn receipts(&self) -> Result<Value, String> {
        let mut latest = 0;
        // SAFETY: a live handle and a writable number.
        self.done(unsafe { m6h_receipts(self.handle, 0, &mut latest) })?;
        self.answer()
    }
}

/// The pictures of its notebooks.
#[allow(dead_code)] // for host/tests/seams.rs
impl Host {
    /// Puts the picture `bytes` into the notebook that `request` names
    /// (`{"opening", "document", "number", "name", "caption", "after"}`), and answers once its cell is there.
    pub fn add_picture(&self, request: &Value, bytes: &[u8]) -> Result<Value, String> {
        let (request, mut ticket, mut picture) = (request.canonical(), 0, ptr::null_mut());
        // SAFETY: a live handle, readable bytes and writable outputs; the picture is freed once and used no more.
        self.done(unsafe {
            m6h_picture_new(bytes.as_ptr(), bytes.len(), &mut picture);
            let asked = m6h_picture_add(self.handle, request.as_ptr(), request.len(), picture, &mut ticket);
            m6h_picture_free(picture);
            asked
        })?;
        for _ in 0..30_000 {
            // SAFETY: a live handle and a writable output, which this answer leaves null: it shows no picture.
            self.done(unsafe { m6h_picture_take(self.handle, &mut picture) })?;
            let answer = self.answer()?;
            if answer.get("ticket") == Some(&Value::Int(ticket as i64)) {
                return Ok(answer);
            }
            std::thread::sleep(Duration::from_millis(2));
        }
        Err("the picture does not come in".to_owned())
    }
}

/// The backup of a solve, and the way back from one.
#[allow(dead_code)] // for host/tests/seams.rs
impl Host {
    /// Begins to back the open solve up into `folder`; the answer names the command, whose receipt comes with its end.
    pub fn backup_start(&self, folder: &Path) -> Result<Value, String> {
        let (request, mut job) = (json::object([("folder", text(folder)?)]).canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.done(unsafe { m6h_backup_start(self.handle, request.as_ptr(), request.len(), &mut job) })?;
        self.answer()
    }

    /// Brings the backup in `folder` back into the new folder `place`, and answers where its solve stands, which is the
    /// open one now.
    pub fn bring_back(&self, folder: &Path, place: &Path, menu: &Path) -> Result<Value, String> {
        let request = [("folder", text(folder)?), ("session", text(place)?), ("menu", text(menu)?)];
        let (request, mut job) = (json::object(request).canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.done(unsafe { m6h_backup_restore(self.handle, request.as_ptr(), request.len(), &mut job) })?;
        for _ in 0..30_000 {
            self.pump()?;
            // SAFETY: a live handle.
            match self.done(unsafe { m6h_lifecycle_take(self.handle, job) }) {
                Ok(()) => return self.answer(),
                Err(busy) if busy.contains("KN7:busy.lane_full") => std::thread::sleep(Duration::from_millis(2)),
                Err(error) => return Err(error),
            }
        }
        Err("the backup does not come back".to_owned())
    }
}

/// The research session beside the solve.
#[allow(dead_code)] // for host/tests/k2_fixtures.rs
impl Host {
    /// Makes a new one in `folder`, and answers its status once it is open or came to nothing.
    pub fn research_open(&self, folder: &Path) -> Result<Value, String> {
        self.research(folder, 0)
    }

    /// Opens the one that is in `folder`.
    pub fn research_reopen(&self, folder: &Path) -> Result<Value, String> {
        self.research(folder, 1)
    }

    fn research(&self, folder: &Path, reopen: u32) -> Result<Value, String> {
        let folder = folder.to_str().ok_or("the research folder's path is not UTF-8")?;
        // SAFETY: a live handle and readable bytes.
        self.done(unsafe { m6h_research_open(self.handle, folder.as_ptr(), folder.len(), reopen) })?;
        self.loaded(|| self.research_status())
    }

    /// Grants it `file` for reading under `name`, and answers what became of the grant.
    pub fn research_grant(&self, name: &str, file: &Path) -> Result<Value, String> {
        let file = file.to_str().ok_or("the granted file's path is not UTF-8")?;
        // SAFETY: a live handle and readable bytes.
        self.done(unsafe {
            m6h_research_grant_read(self.handle, name.as_ptr(), name.len(), file.as_ptr(), file.len())
        })?;
        self.loaded(|| {
            let grant = self.research_status()?.get("grants").and_then(|grants| grants.get(name)).cloned();
            grant.ok_or_else(|| format!("no grant of {name}"))
        })
    }

    /// Sends it `row`, and answers what its panel reads once the job has ended.
    pub fn research_row(&self, row: &str, args: &Value) -> Result<Value, String> {
        let (args, mut job) = (args.canonical(), 0);
        // SAFETY: a live handle, readable bytes and a writable job.
        self.done(unsafe {
            m6h_research_invoke(self.handle, row.as_ptr(), row.len(), args.as_ptr(), args.len(), &mut job)
        })?;
        let receipt = self.answer()?;
        let id = |key: &str| receipt.get(key).and_then(Value::as_str).ok_or("a receipt has its command and request");
        let (command, request) = (id("command")?, id("request")?);
        self.loaded(|| {
            // SAFETY: a live handle and readable bytes.
            self.done(unsafe {
                m6h_research_read(self.handle, command.as_ptr(), command.len(), request.as_ptr(), request.len())
            })?;
            self.answer()
        })
    }

    fn research_status(&self) -> Result<Value, String> {
        // SAFETY: a live handle.
        self.done(unsafe { m6h_research_status(self.handle) })?;
        self.answer()
    }

    /// The first answer of `read` whose state is not `loading`. Ten minutes without one count as a hang.
    fn loaded(&self, read: impl Fn() -> Result<Value, String>) -> Result<Value, String> {
        for _ in 0..120_000 {
            let answer = read()?;
            if answer.get("state").and_then(Value::as_str) != Some("loading") {
                return Ok(answer);
            }
            std::thread::sleep(Duration::from_millis(5));
        }
        Err("the research session's job does not end".to_owned())
    }
}

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: neither pointer is used again, and the shim outlives the handle; a null handle is ignored.
        unsafe {
            m6h_destroy(self.handle);
            drop(Box::from_raw(self.shim));
        }
    }
}
