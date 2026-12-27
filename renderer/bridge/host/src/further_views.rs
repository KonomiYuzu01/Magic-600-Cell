//! The window lends the layer permission for one direct view command. Neither a
//! runtime command id nor a recorded command can confer that permission.
use crate::films::{Film, Job};
use crate::services::text;
use crate::turns::Turns;
use c600_command::{code, CommandLayer, Error, ViewSourceRef, Views, VIEW_CLOSE_ROW, VIEW_OPEN_ROW};
use c600_kernel::json::{self, Value};
use c600_kernel::Kernel;
use c600_session::JournalStore;
use std::sync::{Arc, Mutex};

type Layer = CommandLayer<JournalStore>;
#[derive(Clone)]
pub(crate) struct SessionViews(pub Arc<Mutex<Open>>);

pub(crate) struct Open {
    kernel: Arc<Kernel>,
    current: u64,
    hand: Option<Result<Option<Job>, Error>>,
    rows: Vec<(String, String)>,
    pub film: Option<Film>,
}

impl Open {
    pub fn end_film(&mut self) {
        self.rows.retain(|(_, name)| !name.starts_with("record/"));
        self.film = None;
    }
    fn take(&mut self) -> Result<Option<Job>, Error> {
        self.hand.take().ok_or_else(|| Error::new(code::NOT_GRANTED, "Only the solver can open or close this view."))?
    }
}

impl SessionViews {
    pub fn install(layer: &mut Layer, kernel: Arc<Kernel>) -> Self {
        let current = layer.completion().solve;
        let views = Self(Arc::new(Mutex::new(Open { kernel, current, hand: None, rows: vec![], film: None })));
        layer.set_views(Box::new(views.clone()));
        views
    }
    pub fn follow(&mut self, layer: &Layer) {
        let mut open = self.0.lock().unwrap();
        if !open.rows.is_empty() && layer.completion().solve != open.current {
            open.rows.clear();
            open.film = None;
        }
    }
    pub fn json(&self, global: bool, local: bool) -> Value {
        let open = self.0.lock().unwrap();
        let row = |id: &str, source, drawn, status: &str| {
            let (v, d, s) = (text(id), Value::Bool(drawn), text(status));
            json::object([("view", v), ("source", source), ("drawn", d), ("status", s)])
        };
        let mut rows = vec![row("global", Value::Null, global, "current"), row("local", Value::Null, local, "current")];
        rows.extend(open.rows.iter().map(|(id, name)| {
            let status = open.film.as_ref().filter(|f| f.view == *id).map_or("current", |f| f.status().0);
            row(id, text(name), false, status)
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
        prepare(name.unwrap_or_default(), layer, folder, open.kernel.clone())
    });
    drop(open);
    Some(hand)
}

fn prepare(name: &str, layer: &Layer, folder: std::path::PathBuf, kernel: Arc<Kernel>) -> Result<Option<Job>, Error> {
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
    layer.solve_record(solve).map_err(|_| Error::new(code::REVISION_GONE, "There is no record of that solve."))?;
    if parts[0] == "orbits" {
        return Ok(None);
    }
    let unread = || Error::new(code::READ_ONLY_RECOVERY, "The solve's record could not be read.");
    let prefix = c600_command::replay::Prefix::capture(&folder, &mut || false).map_err(|_| unread())?;
    if prefix.session != layer.revision().session || prefix.actions != layer.position().order {
        return Err(unread());
    }
    let history = layer.store().history_reader().history().map_err(|_| unread())?;
    let (menu, target) = c600_command::view::film_inputs(layer, &history, solve);
    Ok(Some(Job { folder, kernel, menu, prefix, solve, from, to, target }))
}

impl Views for SessionViews {
    fn open(&mut self, _: &str, view: &str, source: &ViewSourceRef) -> Result<(), Error> {
        let mut open = self.0.lock().unwrap();
        let job = open.take()?;
        let ViewSourceRef::BuiltIn { name } = source else { unreachable!() };
        if matches!(view.to_ascii_lowercase().as_str(), "global" | "local")
            || open.rows.iter().any(|(id, _)| id == view)
        {
            return Err(Error::new("EV3:input.view_id_in_use", "That view is already open."));
        }
        if open.rows.iter().any(|(_, n)| n.starts_with("record/") == job.is_some()) {
            let why = "Only one record and one map can be open at a time.";
            return Err(Error::new("EV3:resource_limit.display_plan_ceiling", why));
        }
        if let Some(job) = job {
            open.film = Some(Film::new(view, job));
        }
        open.rows.push((view.into(), name.clone()));
        Ok(())
    }
    fn close(&mut self, _: &str, view: &str) -> Result<(), Error> {
        let mut open = self.0.lock().unwrap();
        open.take()?;
        let Some(i) = open.rows.iter().position(|(id, _)| id == view) else {
            return Err(Error::new("EV3:input.view_not_closable", "Only an open record or map can be closed."));
        };
        if open.rows.remove(i).1.starts_with("record/") {
            open.film = None;
        }
        Ok(())
    }
}
