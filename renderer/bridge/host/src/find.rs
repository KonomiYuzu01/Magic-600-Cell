//! What a name names, and where that is now (K2, draft), for the window's `object.locate`. The command layer reads the name
//! (`c600-command/src/layer/names.rs`), a short one against the orbit that the solver works on; nothing is guessed or ranked.
//!
//! `{"read": "object.find", "text"}` answers `{"object", "places"}`, or `{"pending": true}` while a thread makes the names of
//! the open solve, which takes 13 to 17 ms (release build, 26 December 2026). `object` is `{"kind", "id", "name",
//! "canonical"}`. `places` is null but for a piece and a position: `home` are the slots of its home, `slots[i]` is where the
//! sticker of `home[i]` is at the head, and `cell` is the cell of `slots[0]`. A piece off the lattice has null for both. A
//! position has its own slots, and `occupant` is the piece there, or null where none is known, as with Jumble on.

use std::sync::mpsc::TryRecvError;
use std::sync::{Arc, Mutex, PoisonError};

use c600_command::{
    code, CanonicalObjectRef, CommandLayer, Error, ExpectedKind, NamesBuild, NamesTable, Object, Store,
};
use c600_jumble::model::{CELL_SLOTS, NP, SIG_WORDS};
use c600_jumble::Context as Exact;
use c600_kernel::json::{self, Value};

use crate::computing::Worker;

/// The thread that makes the names of one open solve. A clone is the same one.
#[derive(Clone, Default)]
pub(crate) struct Names(Arc<Mutex<Option<Worker<NamesBuild, NamesTable>>>>);

impl Names {
    /// Whether the layer reads names now. Without a thread, or when it is lost, the layer makes them itself.
    pub(crate) fn ready<S: Store>(&self, layer: &CommandLayer<S>) -> bool {
        let Some(build) = layer.names_build() else { return true };
        let mut worker = self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let Some(busy) = worker.as_ref() else {
            *worker = Worker::start("c600-shell-names", |build: NamesBuild| build());
            return !worker.as_ref().is_some_and(|worker| worker.submit(build).is_ok());
        };
        match busy.done.try_recv() {
            Err(TryRecvError::Empty) => return false,
            Err(TryRecvError::Disconnected) => {}
            Ok(table) => layer.take_names(table),
        }
        *worker = None;
        true
    }
}

pub(crate) fn find<S: Store>(names: &Names, layer: &CommandLayer<S>, asked: &Value) -> Result<Value, Error> {
    let text = asked.as_object().filter(|fields| fields.len() == 1).and_then(|fields| fields.get("text")?.as_str());
    let text = text.ok_or_else(|| Error::new(code::ARGUMENT_FORM, "a name is one text"))?;
    if !names.ready(layer) {
        return Ok(json::object([("pending", Value::Bool(true))]));
    }
    let found = layer.read_object(text, ExpectedKind::Any)?;
    let places = match (found.object, layer.exact_context()) {
        (Object::Piece(piece), Some(exact)) => piece_places(&exact, layer, piece)?,
        (Object::Position(at), Some(exact)) => position_places(&exact, layer, at),
        _ => Value::Null,
    };
    let mut object = CanonicalObjectRef::of(found.object).to_json();
    if let Value::Object(fields) = &mut object {
        fields.insert("name".to_owned(), Value::String(found.typed));
        fields.insert("canonical".to_owned(), Value::String(found.canonical));
    }
    Ok(json::object([("object", object), ("places", places)]))
}

/// The slots of `position`, ascending: the home slots of the piece of its number.
fn slots_of(exact: &Exact, position: usize) -> Vec<usize> {
    let of = exact.model.slot_piece.iter().enumerate();
    of.filter(|&(_, &piece)| piece as usize == position).map(|(slot, _)| slot).collect()
}

fn places(home: &[usize], slots: Option<&[usize]>) -> [(&'static str, Value); 3] {
    let list = |slots: &[usize]| Value::Array(slots.iter().map(|&slot| Value::Int(slot as i64)).collect());
    let cell = slots.and_then(<[_]>::first).map(|slot| Value::Int((slot / CELL_SLOTS) as i64));
    [("home", list(home)), ("slots", slots.map_or(Value::Null, list)), ("cell", cell.unwrap_or(Value::Null))]
}

fn piece_places<S: Store>(exact: &Exact, layer: &CommandLayer<S>, piece: usize) -> Result<Value, Error> {
    let home = slots_of(exact, piece);
    let slots = match layer.jumbled() {
        None => {
            let at = layer.kernel().positions(layer.snapshot(), &[piece as i64])?;
            Some(at[0].slots.iter().map(|&slot| slot as usize).collect())
        }
        Some(jumbled) => jumbled.state().pose_of(piece).kidx().and_then(|k| carried(exact, piece, &home, k)),
    };
    Ok(json::object(places(&home, slots.as_deref())))
}

/// Where the lattice pose `k` has the stickers of `home`: it carries their cells, and the signature of `piece`.
fn carried(exact: &Exact, piece: usize, home: &[usize], k: u16) -> Option<Vec<usize>> {
    let to = &exact.kplus.perms[k as usize];
    let mut bits = [0u64; SIG_WORDS];
    for &pole in exact.model.signature(piece) {
        let pole = to[pole as usize] as usize;
        bits[pole / 64] |= 1 << (pole % 64);
    }
    let slots = slots_of(exact, (0..NP).find(|&at| exact.model.sig_bits(at) == &bits)?);
    let on = |cell: usize| slots.iter().copied().find(|slot| slot / CELL_SLOTS == cell);
    home.iter().map(|slot| on(to[slot / CELL_SLOTS] as usize)).collect()
}

fn position_places<S: Store>(exact: &Exact, layer: &CommandLayer<S>, position: usize) -> Value {
    let home = slots_of(exact, position);
    let labels = layer.snapshot().labels();
    let mut held = home.iter().map(|&slot| exact.model.slot_piece[labels[slot] as usize]);
    let piece = held.next().filter(|first| layer.jumbled().is_none() && held.all(|piece| piece == *first));
    let occupant = ("occupant", piece.map_or(Value::Null, |piece| Value::Int(piece.into())));
    let [home, slots, cell] = places(&home, Some(&home));
    json::object([home, slots, cell, occupant])
}
