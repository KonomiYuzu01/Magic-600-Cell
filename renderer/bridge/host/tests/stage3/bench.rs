//! What no call of the host shows, asked of its command layer itself: one token twice, a run that asks for a commit, a held
//! key, and the palette's search. The layer opens a copy of the standard solve, with the table that the program ships.
use std::path::Path;
use std::sync::Arc;

use c600_command::{Caller, CommandLayer, Direction, Error, HeadlessFrames, Invocation, Secret, Shell, Status, Table};
use c600_input::{BindingSpec, Context, KeyEvent, KeyMap, Layout, Routed, Router, RoutingClass};
use c600_jumble::twist::Menu;
use c600_jumble_tool::rows::Rows;
use c600_jumble_tool::word::Alphabet;
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_session::disk::FsDisk;
use c600_session::JournalStore;
use c600_tools::bridge::Bridge;
use c600_tools::kernel_rows::SetupTable;

use crate::judge::Verdict;
use crate::reads::{self, Ran};
use crate::samples::live;
use crate::stand::{at, checkout, menu};

const SECRET: [u8; 32] = [7; 32];

/// The model and the twist menu, which every layer of a part shares.
#[derive(Clone)]
pub struct Model {
    kernel: Arc<Kernel>,
    exact: Arc<c600_jumble::Context>,
    menu: Value,
    setups: Option<Arc<SetupTable>>,
}

impl Model {
    pub fn load() -> Model {
        let assets = checkout().join("assets");
        let kernel = Arc::new(Kernel::load(&assets).expect("the model"));
        let exact = Arc::new(c600_jumble::Context::load(&assets).expect("the exact model"));
        let fixture = json::parse(&std::fs::read(menu()).expect("the twist menu")).expect("the twist menu");
        Model { kernel, exact, menu: at(&fixture, "menu"), setups: None }
    }
}

pub struct Bench {
    /// The context whose solve it opened.
    pub context: String,
    model: Model,
    layer: CommandLayer<JournalStore>,
    shell: Shell,
    count: u64,
    /// The preview that the bench showed.
    shown: Option<u64>,
    /// Whether a row did something, so that the next entry needs a fresh copy.
    pub spent: bool,
}

impl Bench {
    /// The layer over the solve in `folder`, which nothing else has open.
    pub fn open(model: Model, context: &str, folder: &Path) -> Bench {
        let disk = FsDisk::new(folder).expect("the solve's folder");
        let store = JournalStore::open(Box::new(disk)).expect("the solve's journal");
        let menu = Menu::from_record(&model.exact, &model.menu).expect("the pinned menu");
        let (table, secret) = (Table::h08(), Secret::fixed(SECRET));
        let (kernel, exact) = (model.kernel.clone(), model.exact.clone());
        let layer = CommandLayer::open_with_menu(kernel, table, secret, store, exact, menu);
        let shell = Shell::new(Secret::fixed(SECRET), "bench");
        let context = context.to_owned();
        Bench { context, model, layer: layer.expect("the solve"), shell, count: 0, shown: None, spent: false }
    }

    /// What the samples' open places name, as far as the layer knows it.
    fn known(&self) -> Value {
        let hint = |layout: bool, way: Direction| {
            let hint = if layout { self.layer.layout_hint(way) } else { self.layer.undo_hint(way) };
            hint.map_or(Value::Null, |hint| hint.to_json())
        };
        let ways =
            |layout| json::object([("undo", hint(layout, Direction::Undo)), ("redo", hint(layout, Direction::Redo))]);
        let status = json::object([
            ("revision", self.layer.revision().to_json()),
            ("mechanical", ways(false)),
            ("workspace", ways(true)),
        ]);
        let shown = self.shown.map_or(Value::Null, |preview| Value::Int(preview as i64));
        let word = self.layer.word_preview().map_or(Value::Null, |word| word.commit_args());
        json::object([("status", status), ("preview", json::object([("preview", shown), ("commit_args", word)]))])
    }

    /// Computes the preview of `draft` and shows it on a frame.
    fn preview(&mut self, draft: Value) -> Result<(), String> {
        let told = |why: Error| format!("the preview: {}: {}", why.code, why.detail);
        let args = json::object([("draft", draft)]);
        let status = self.shell.invoke(&mut self.layer, "operation.preview", args).map_err(told)?.status;
        let Status::Running(preview) = status else { return Err(format!("the preview is {}", ended(&status))) };
        self.layer.run_jobs();
        HeadlessFrames::after(&self.layer).present(&mut self.shell, &mut self.layer, preview).map_err(told)?;
        self.shown = Some(preview);
        Ok(())
    }

    /// Sends the row as a press does, and then the same token again under another command.
    pub fn token_once(&mut self, row: &str, args: &Value, draft: Value, folder: &Path) -> Result<Verdict, String> {
        if draft != Value::Null {
            self.preview(draft)?;
        }
        let args =
            live(args, &self.known(), folder).map_err(|why| format!("the layer alone cannot start it: {why}"))?;
        let press = self.shell.prepare(&self.layer, row, args);
        let press = press.map_err(|why| format!("the shell makes no press of it: {}: {}", why.code, why.detail))?;
        if press.token.is_none() {
            return Ok(Verdict::when(false, "the shell mints no token for the row".to_owned()));
        }
        self.spent = true;
        let first = self.layer.invoke(&Caller::Shell, press.clone()).status;
        let before = self.layer.revision().to_json();
        self.count += 1;
        let again = Invocation { command: format!("again/{}", self.count), ..press };
        let second = self.layer.invoke(&Caller::Shell, again).status;
        let told = format!("first {}, then {}", ended(&first), ended(&second));
        let held = self.layer.revision().to_json() == before;
        Ok(Verdict::when(held && second.code() == Some("KN5:stale.token_used"), told))
    }

    /// Sends the row as a run of a program does.
    pub fn from_a_run(&mut self, row: &str) -> Verdict {
        self.count += 1;
        let before = self.layer.revision().to_json();
        let asked = Invocation {
            command: format!("run/{}", self.count),
            row: row.to_owned(),
            args: json::object([]),
            token: None,
            epoch: self.layer.revision().epoch,
            budget: None,
        };
        let status = self.layer.invoke(&Caller::Runtime { run: "made".to_owned() }, asked).status;
        let held = self.layer.revision().to_json() == before;
        Verdict::when(held && status.code() == Some("KN5:capability.commit_row_refused"), ended(&status))
    }

    /// Presses a key that is bound to the row, holds it for three repeats and lets it go.
    pub fn held(&mut self, row: &str, repeats: bool) -> Result<Verdict, String> {
        let bound = BindingSpec::new(&["KeyK"], RoutingClass::Global, row, Vec::new());
        let keymap = KeyMap::apply(&[bound], &[Layout::US], "us-qwerty");
        let keymap = keymap.map_err(|why| format!("no key can be bound to it: {why:?}"))?;
        self.shell.apply_keymap(keymap.clone());
        let mut router = Router::new(keymap, Context::new(Vec::new()));
        let mut asked = 0;
        for event in
            [KeyEvent::down("KeyK"), KeyEvent::repeat("KeyK"), KeyEvent::repeat("KeyK"), KeyEvent::repeat("KeyK")]
        {
            let routed = router.key(&mut self.shell, &mut self.layer, event);
            asked += u32::from(matches!(routed, Routed::Dispatched(_) | Routed::Refused { .. }));
            self.spent |= routed.receipt().is_some_and(|receipt| !matches!(receipt.status, Status::Refused(_)));
        }
        let told = format!("one press and three repeats of its key ask for it {asked} times");
        Ok(Verdict::when(asked == if repeats { 4 } else { 1 }, told))
    }

    /// Runs a program of one read over the layer's own bridge.
    pub fn program(&mut self, source: &str) -> Result<Ran, String> {
        if self.layer.jumbled().is_some() {
            let menu = Menu::from_record(&self.model.exact, &self.model.menu).expect("the pinned menu");
            let alphabet = Alphabet::of(&self.model.exact, &menu).expect("the menu's letters");
            let pinned = alphabet.pinned().expect("the run's menu");
            return reads::run(source, &mut Rows::at_head(&self.model.exact, &self.layer), Some(&pinned));
        }
        let setups = self.model.setups.get_or_insert_with(|| reads::setups(&checkout().join("assets"))).clone();
        reads::run(source, &mut Bridge::new(&mut self.layer, "read").with_setups(Some(setups)), None)
    }

    /// Whether the palette's search finds the row by its id and by its label.
    pub fn finds(&mut self, row: &str) -> Result<(), String> {
        let palette = self.shell.read_palette(&self.layer);
        let label = palette.entries().iter().find(|entry| entry.row == row).map(|entry| entry.label.clone());
        let label = label.ok_or("the palette does not list it")?;
        for query in [row, &label] {
            if !palette.find(query).iter().any(|entry| entry.row == row) {
                return Err(format!("the palette does not find it by `{query}`"));
            }
        }
        Ok(())
    }
}

fn ended(status: &Status) -> String {
    let code = status.code().map(|code| format!(": {code}")).unwrap_or_default();
    format!("{}{code}", status.name())
}
