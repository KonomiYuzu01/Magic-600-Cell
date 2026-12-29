//! What is in force of the solver's customisations over three starts: a change that the solver confirms, one of another
//! window, a file that cannot be read, safe mode and a damaged file.

use super::*;
use c600_overlay::{FILE, LOCK};
use c600_shell_host::overlay::{
    m6h_overlay_commit, m6h_overlay_lay, m6h_overlay_open, m6h_overlay_preview, m6h_overlay_state,
};

/// The program, cut down to what the scene changes.
const PRODUCT: &str = r#"{"format": "magic600-overlay-product", "version": 1, "layouts": [], "keymap": [],
  "commands": {"display.frame.toggle": "view", "operation.execute": "commit"},
  "theme": {"families": {}, "densities": [], "scenes": [], "roles": [], "scale": [0.5, 4]}}"#;

/// A customisation file that gives `key` a row of the views, and another key one that commits, which is left out.
fn file(key: &str) -> String {
    format!(
        r#"{{"format": "magic600-overlay", "version": 1, "keymap": [
          {{"key": "{key}", "context": "global", "command": "display.frame.toggle"}},
          {{"key": "F9", "context": "global", "command": "operation.execute"}}]}}"#
    )
}

impl Run {
    /// Says what is in force after `step`: the digest that the host answers and that of the file as it lies there.
    fn say_overlay(&self, step: &str, user: &Path) {
        // SAFETY: a live handle.
        self.ok(unsafe { m6h_overlay_state(self.host) });
        let file = std::fs::read(user.join(FILE)).map_or(Value::Null, |bytes| text(&sha256_hex(&bytes)));
        let digest = at(&self.answer(), "digest").clone();
        say(&json::object([("step", text(step)), ("digest", digest), ("file", file)]));
    }

    fn overlay(&self, user: &Path, safe_mode: u32) {
        let folder = path(user);
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_overlay_open(self.host, folder.as_ptr(), folder.len(), safe_mode) });
    }

    fn lay(&self) {
        // SAFETY: a live handle and readable bytes.
        self.ok(unsafe { m6h_overlay_lay(self.host, PRODUCT.as_ptr(), PRODUCT.len()) });
    }
}

pub fn play(root: &Path) {
    let (user, solve) = (root.join("user"), root.join("a"));
    let write = |text: &str| std::fs::write(user.join(FILE), text).expect("the customisation file");
    let run = Run::new();
    run.overlay(&user, 0);
    run.say_overlay("opened", &user);
    run.lay();
    run.say_overlay("none", &user);
    run.lay();
    run.say_overlay("same", &user);
    run.open(&solve, M6H_PUZZLE_JUMBLE_OFF);
    let (asked, mut id) = (file("F8"), 0);
    // SAFETY: a live handle, readable bytes and a writable number.
    run.ok(unsafe { m6h_overlay_preview(run.host, asked.as_ptr(), asked.len(), &mut id) });
    run.say_overlay("same", &user);
    // SAFETY: a live handle.
    run.ok(unsafe { m6h_overlay_commit(run.host, id) });
    run.say_overlay("used", &user);
    run.key("KeyJ");
    run.settle();
    // A program of the solver's begins under this file, and the next change comes while it runs.
    run.tool();
    run.invoke("tool.m.go", Value::Object(Default::default()));
    // Another window writes the file, then somebody breaks it, and then it is back.
    write(&file("F7"));
    run.say_overlay("used", &user);
    write("{");
    run.say_overlay("same", &user);
    write(&file("F7"));
    run.say_overlay("same", &user);
    run.close();
    let run = Run::after(run);
    run.overlay(&user, 1);
    run.say_overlay("safe", &user);
    run.resume(&solve);
    run.close();
    let run = Run::after(run);
    write("{");
    run.overlay(&user, 0);
    run.say_overlay("aside", &user);
    run.lay();
    run.say_overlay("aside", &user);
    // Another window holds the folder: the damaged file stays where it is, and nothing was set aside.
    let run = Run::after(run);
    write("{");
    let lock = std::fs::File::options().read(true).write(true).create(true).truncate(false).open(user.join(LOCK));
    let lock = lock.expect("the lock");
    lock.lock().expect("held");
    run.overlay(&user, 0);
    drop(lock);
    run.say_overlay("stays", &user);
    run.lay();
    run.say_overlay("stays", &user);
    assert_eq!(std::fs::read(user.join(FILE)).expect("the damaged file"), b"{");
}
