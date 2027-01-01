//! The window lends the layer permission for one direct view command. Neither a
//! runtime command id nor a recorded command can confer that permission.
use crate::films::{Film, Job, Journal};
use crate::services::text;
use crate::turns::Turns;
use c600_command::{
    code, CommandLayer, Error, MemoryStore, Secret, Shell, Status, ViewSourceRef, Views, VIEW_CLOSE_ROW, VIEW_OPEN_ROW,
};
use c600_kernel::json::{self, Value};
use c600_kernel::ProtectedSet;
use c600_session::JournalStore;
use c600_tools::views::SessionViews as Modules;
use std::sync::{Arc, Mutex};

type Layer = CommandLayer<JournalStore>;
#[derive(Clone)]
pub(crate) struct SessionViews(pub Arc<Mutex<Open>>);

pub(crate) struct Open {
    modules: Modules,
    dispatch: Box<CommandLayer>,
    shell: Shell,
    current: u64,
    hand: Option<Result<Option<Job>, Error>>,
    rows: Vec<(String, String)>,
    pub film: Option<Film>,
}

impl Open {
    fn module(&mut self, row: &str, args: Value) -> Result<(), Error> {
        match self.shell.invoke(&mut self.dispatch, row, args)?.status {
            Status::Accepted => Ok(()),
            Status::Refused(e) | Status::Failed(e) => Err(e),
            _ => unreachable!(),
        }
    }
    pub fn take_film(&mut self) -> Option<Film> {
        self.rows.retain(|(_, name)| !name.starts_with("record/"));
        self.film.take()
    }
    fn take(&mut self) -> Result<Option<Job>, Error> {
        self.hand.take().ok_or_else(|| Error::new(code::NOT_GRANTED, "Only the solver can open or close this view."))?
    }
}

impl SessionViews {
    pub fn install(layer: &mut Layer) -> Result<Self, String> {
        // SessionViews installs its handler on a layer. Isolate that dispatch from the live journal.
        let (k, table, key) = (layer.kernel().clone(), layer.table().clone(), Secret::fixed([0; 32]));
        let (store, start, guard) = (MemoryStore::default(), layer.snapshot().clone(), ProtectedSet::none());
        let mut dispatch = Box::new(CommandLayer::new(k, table, key.clone(), store, "views", start, guard));
        let mut modules = Modules::install(&mut dispatch)?;
        modules.follow(layer)?;
        let shell = Shell::new(key, "views");
        let current = layer.completion().solve;
        let state = Open { modules, dispatch, shell, current, hand: None, rows: vec![], film: None };
        let views = Self(Arc::new(Mutex::new(state)));
        layer.set_views(Box::new(views.clone()));
        Ok(views)
    }
    pub fn follow(&mut self, layer: &Layer) -> Result<(), String> {
        let mut open = self.0.lock().unwrap();
        let dropped = if !open.rows.is_empty() && layer.completion().solve != open.current {
            open.rows.retain(|(_, name)| name.is_empty());
            open.film.take()
        } else {
            None
        };
        let res = open.modules.follow(layer);
        drop(open);
        drop(dropped);
        res
    }
    pub fn json(&self, global: bool, local: bool) -> Value {
        let open = self.0.lock().unwrap();
        let row = |id: &str, source, drawn, status: &str| {
            let (v, d, s) = (text(id), Value::Bool(drawn), text(status));
            json::object([("view", v), ("source", source), ("drawn", d), ("status", s)])
        };
        let Value::Array(mut rows) = open.modules.json(global, local) else { unreachable!() };
        let mut modules = rows.split_off(2).into_iter();
        rows.extend(open.rows.iter().map(|(id, name)| {
            if name.is_empty() {
                return modules.next().unwrap();
            }
            let film = open.film.as_ref().filter(|f| f.view == *id);
            row(id, text(name), film.is_some_and(|f| f.drawn.is_some()), film.map_or("current", |f| f.status().0))
        }));
        Value::Array(rows)
    }
}

pub(crate) struct Hand(Arc<Mutex<Open>>);
impl Drop for Hand {
    fn drop(&mut self) {
        self.0.lock().unwrap().hand = None;
    }
}

pub(crate) fn for_hand(turns: &mut Turns, row: &str, args: &Value) -> Option<Hand> {
    if !matches!(row, VIEW_OPEN_ROW | VIEW_CLOSE_ROW) {
        return None;
    }
    let hand = Hand(turns.services().views.as_ref()?.0.clone());
    let folder = turns.folder().to_owned();
    let layer = turns.layer().ok()?;
    let mut open = hand.0.lock().unwrap();
    open.current = layer.completion().solve;
    open.hand = Some(if row == VIEW_CLOSE_ROW {
        Ok(None)
    } else {
        let name = args.get("source").and_then(|v| v.get("built_in")).and_then(Value::as_str);
        prepare(name.unwrap_or_default(), layer, folder)
    });
    drop(open);
    Some(hand)
}

fn prepare(name: &str, layer: &Layer, folder: std::path::PathBuf) -> Result<Option<Job>, Error> {
    let bad = || Error::new(code::ARGUMENT_FORM, "Choose a solve's record, a range of its steps or its map of orbits.");
    let number =
        |n: &str| n.bytes().all(|b| b.is_ascii_digit()).then(|| n.parse::<u64>().ok()).flatten().ok_or_else(bad);
    let parts: Vec<_> = name.splitn(3, '/').collect();
    let (solve, from, to) = match parts.as_slice() {
        ["record" | "orbits", s] => (number(s)?, 0, None),
        ["record", s, range] => {
            let (a, b) = range.split_once('-').ok_or_else(bad)?;
            let (a, b) = (number(a)?, number(b)?);
            if a > b || b >= c600_command::replay::MAX_POSITIONS as u64 {
                return Err(bad());
            }
            (number(s)?, a, Some(b))
        }
        _ => return Err(bad()),
    };
    let record =
        layer.solve_record(solve).map_err(|_| Error::new(code::REVISION_GONE, "There is no record of that solve."))?;
    if parts[0] == "orbits" {
        return Ok(None);
    }
    let unread = || Error::new(code::READ_ONLY_RECOVERY, "The solve's record could not be read.");
    // The steps as they stand now. What is as long as the solve, its journal on the disk too, the film's thread reads.
    let history = layer.store().history_reader().shared().map_err(|_| unread())?;
    if history.genesis.session != layer.revision().session || history.actions.len() as u64 != layer.position().order {
        return Err(unread());
    }
    let journal = Journal { folder, session: history.genesis.session.clone(), actions: history.actions.len() as u64 };
    let steps = record.get("finished").and_then(Value::as_array).into_iter().flatten();
    let finishes = steps.filter_map(|s| s.get("entry")?.as_i64().map(|n| n as u64)).collect();
    let inputs = c600_command::view::film_inputs(layer, history);
    Ok(Some(Job { inputs, journal, finishes, solve, from, to }))
}

impl Views for SessionViews {
    fn open(&mut self, _: &str, view: &str, source: &ViewSourceRef) -> Result<(), Error> {
        let mut open = self.0.lock().unwrap();
        let name = match source {
            ViewSourceRef::BuiltIn { name: n } if n.starts_with("record/") || n.starts_with("orbits/") => n.as_str(),
            _ => "",
        };
        let job = if name.is_empty() { None } else { open.take()? };
        if matches!(view.to_ascii_lowercase().as_str(), "global" | "local")
            || open.rows.iter().any(|(id, _)| id == view)
        {
            return Err(Error::new("EV3:input.view_id_in_use", "That view is already open."));
        }
        if open.rows.len() >= 2 {
            return Err(Error::new("EV3:resource_limit.display_plan_ceiling", "view_vertex_evals"));
        }
        if name.is_empty() {
            let src = match source {
                ViewSourceRef::BuiltIn { name } => json::object([("built_in", text(name))]),
                ViewSourceRef::Overlay { row, module, arguments } => {
                    let fields =
                        [("row", text(row)), ("module", text(module)), ("arguments", Value::Object(arguments.clone()))];
                    json::object([("overlay", json::object(fields))])
                }
            };
            open.module(VIEW_OPEN_ROW, json::object([("view", text(view)), ("source", src)]))?;
        } else if open.rows.iter().any(|(_, n)| !n.is_empty() && n.starts_with("record/") == job.is_some()) {
            let why = "Only one record and one map can be open at a time.";
            return Err(Error::new("EV3:resource_limit.display_plan_ceiling", why));
        }
        if let Some(job) = job {
            open.film = Some(Film::new(view, job));
        }
        open.rows.push((view.into(), name.into()));
        Ok(())
    }
    fn close(&mut self, _: &str, view: &str) -> Result<(), Error> {
        let mut open = self.0.lock().unwrap();
        let Some(i) = open.rows.iter().position(|(id, _)| id == view) else {
            return Err(Error::new("EV3:input.view_not_closable", "Only an open record or map can be closed."));
        };
        if open.rows[i].1.is_empty() {
            open.module(VIEW_CLOSE_ROW, json::object([("view", text(view))]))?;
        } else {
            open.take()?;
        }
        let dropped = if open.rows.remove(i).1.starts_with("record/") { open.film.take() } else { None };
        drop(open);
        drop(dropped);
        Ok(())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Never: a program ends a record that the solver opened. What nobody can end says so, whoever asks.
    #[test]
    fn a_view_that_cannot_be_closed_says_so_and_one_that_can_needs_the_solver() {
        let folder = std::env::temp_dir().join(format!("c600-close-{}", std::process::id()));
        let store = JournalStore::create(Box::new(c600_session::disk::FsDisk::new(&folder).unwrap())).unwrap();
        let assets = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../../../assets");
        let k = Arc::new(c600_kernel::Kernel::load(&assets).unwrap());
        let (table, key, start) = (c600_command::Table::h08(), Secret::fixed([7; 32]), k.solved());
        let guard = c600_kernel::ProtectedSet::none();
        let mut layer = CommandLayer::new(k, table, key, store, "close", start, guard);
        let mut views = SessionViews::install(&mut layer).unwrap();
        views.0.lock().unwrap().rows.push(("r".into(), "orbits/0".into()));
        let code = |ended: Result<(), Error>| ended.unwrap_err().code;
        for never in ["global", "local", "nowhere"] {
            assert_eq!(code(views.close("run/1", never)), "EV3:input.view_not_closable", "{never}");
        }
        assert_eq!(code(views.close("run/1", "r")), code::NOT_GRANTED);
        views.0.lock().unwrap().hand = Some(Ok(None));
        assert_eq!(views.close("shell/1", "r"), Ok(()));
        assert_eq!(code(views.close("shell/2", "r")), "EV3:input.view_not_closable");
        drop((views, layer));
        std::fs::remove_dir_all(folder).unwrap();
    }
}
