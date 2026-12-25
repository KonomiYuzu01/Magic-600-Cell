//! The product's host without a window, over the bridge's C shim and the fake core, as the host's own tests drive it:
//! enough of the C interface to resume a solve, send a row, read where the solve stands and close it.

#[path = "../../../../tests/common/mod.rs"]
mod common;

use std::path::Path;
use std::ptr;

use c600_kernel::json::{self, Value};
use c600_render::FakeCore;
use c600_shell_host::lifecycle::m6h_lifecycle;
use c600_shell_host::results::m6h_job_result;
use c600_shell_host::{
    m6h_answer, m6h_close_session, m6h_create, m6h_destroy, m6h_invoke, m6h_last_error, m6h_set_camera,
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

impl Drop for Host {
    fn drop(&mut self) {
        // SAFETY: neither pointer is used again, and the shim outlives the handle; a null handle is ignored.
        unsafe {
            m6h_destroy(self.handle);
            drop(Box::from_raw(self.shim));
        }
    }
}
