//! What the overlay's tests share.
#![allow(dead_code)]

use std::path::PathBuf;

macro_rules! overlay {
    ($tool:literal) => {
        concat!(
            r#"{
  "format": "magic600-overlay",
  "version": 1,
  "layouts": [
    {
      "id": "mine",
      "name": "Mine",
      "arrangement": {
        "docks": {"left": "library", "right": null, "bottom": "console"},
        "pair": {"arrangement": "stacked", "ratio": 0.6},
        "focus": false,
        "centre": {
          "split": "horizontal",
          "ratio": 0.7,
          "a": {"tabs": ["pair"], "active": 0},
          "b": {"tabs": ["editor", "notes"], "active": 1}
        }
      }
    }
  ],
  "keymap": [
    {"key": "Ctrl+Shift+F", "context": "global", "command": "display.frame.toggle"},
    {"key": "F8", "context": "global", "command": "theme.select", "argument": "next", "label": "Next theme"},
    {"key": "F9", "context": "global", "command": ""}
  ],
  "tools": [
"#,
            $tool,
            r#"  ],
  "theme": {
    "family": "atlas",
    "density": "compact",
    "scale": 1.25,
    "scene": "inspecting",
    "character": "other",
    "knobs": {"atlas": {"contrast": 0.5}},
    "colours": {"atlas": {"state.stale": [0.7, 0.12, 80]}}
  }
}
"#
        )
    };
}

/// An overlay with an entry in each part but the tools, every one of which [`PRODUCT`] takes.
pub const FULL: &str = overlay!("");

/// The same with a tool, whose module is in no archive: it is read, laid and previewed, and no program writes it.
pub const WITH_TOOL: &str = overlay!(
    r#"    {"replaces": "residuals", "module": "mine", "digest": "0000000000000000000000000000000000000000000000000000000000000000"}
"#
);

/// The product as the program tells it, cut down to what the tests use.
pub const PRODUCT: &str = r#"{
  "format": "magic600-overlay-product",
  "version": 1,
  "layouts": [
    {"id": "solve", "name": "Solve", "arrangement": {"docks": {"left": "library", "right": "history", "bottom": null},
      "pair": {"arrangement": "side", "ratio": 0.5}, "focus": false, "centre": {"tabs": ["pair"], "active": 0}}},
    {"id": "learn", "name": "Learn", "arrangement": {"docks": {"left": null, "right": null, "bottom": null},
      "pair": {"arrangement": "side", "ratio": 0.5}, "focus": true, "centre": {"tabs": ["pair"], "active": 0}}}
  ],
  "keymap": [
    {"key": "Space", "context": "global", "command": "command.find"},
    {"key": "F1", "context": "global", "command": "help.open"},
    {"key": "T", "context": "global", "command": "theme.select", "argument": "next", "label": "Next theme family"},
    {"key": "Ctrl+Z", "context": "global", "command": "session.undo"},
    {"key": "Ctrl+Y", "context": "global", "command": "session.redo"},
    {"key": "Ctrl+Enter", "context": "global", "command": "operation.execute"},
    {"key": "R", "context": "global-view", "command": "view.reset"},
    {"key": "J", "context": "global", "command": "operation.phase.append_twist"}
  ],
  "commands": {
    "command.find": "view", "help.open": "view", "theme.select": "workspace", "session.undo": "commit",
    "session.redo": "commit", "layout.undo": "commit", "layout.redo": "commit", "operation.execute": "commit",
    "desk.undo": "commit", "desk.redo": "commit",
    "twist.apply": "commit", "jumble.twist.menu": "commit", "view.reset": "view", "settings.show": "workspace",
    "operation.phase.append_twist": "workspace", "display.frame.toggle": "view", "camera.rotate": "view",
    "session.new": "commit", "filter.preset": "workspace", "filter.load": "workspace"
  },
  "theme": {
    "families": {"instrument": {"contrast": [0, 1]}, "atlas": {"contrast": [0, 1], "tone": [-1, 1]}},
    "densities": ["compact", "default", "comfortable"],
    "scenes": ["solving", "inspecting", "celebrating"],
    "roles": ["state.stale", "script.frame"],
    "scale": [0.5, 4]
  }
}
"#;

/// A fresh folder of the test `name`.
pub fn folder(name: &str) -> PathBuf {
    let folder = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
    let _ = std::fs::remove_dir_all(&folder);
    std::fs::create_dir_all(&folder).unwrap();
    folder
}
