//! The file's one format, and the product that an overlay is laid over.
//!
//! The four parts of [`Overlay`] use the shapes of the shipped design files: a layout is an entry of
//! `magic600-design-workspaces`, a binding an entry of `magic600-design-keymap`, and a theme value one of the stored
//! appearance's. [`Product`] is what the running program tells of itself, in JSON of its own ([`PRODUCT`]).

use std::collections::{BTreeMap, BTreeSet};

use c600_command::keys::BindingSpec;
use c600_kernel::json::{self, Value};

use crate::own::Copies;
use crate::read::{number, At, Document, Fault, Reason, MAX_TEXT};

/// The format of the overlay file.
pub const FORMAT: &str = "magic600-overlay";
/// The newest version of the overlay file that this program reads, and the one that it writes.
pub const VERSION: i64 = 1;
/// The format of the product's description.
pub const PRODUCT: &str = "magic600-overlay-product";

/// The parts of the file, beside its format, version and optional `previous` link. Each may be left out.
pub const PARTS: [&str; 4] = ["keymap", "layouts", "theme", "tools"];
/// Optional root fields accepted in an overlay file, including `previous` (which belongs to the file, not settings).
pub const FILE_OPTIONAL_FIELDS: [&str; 5] = ["keymap", "layouts", "previous", "theme", "tools"];
pub const LAYOUT_FIELDS: [&str; 3] = ["arrangement", "id", "name"];
/// The first three are needed.
pub const BINDING_FIELDS: [&str; 5] = ["command", "context", "key", "argument", "label"];
pub const THEME_FIELDS: [&str; 7] = ["character", "colours", "density", "family", "knobs", "scale", "scene"];
pub const TOOL_FIELDS: [&str; 3] = ["digest", "module", "replaces"];
/// The places a key is bound in, as the design key map has them.
pub use c600_command::customisation::CONTEXTS;

/// The pane that holds the Global and Local views.
const PAIR: &str = "pair";

/// The shipped design key map, read directly so held-seat and retained twist keys are never repeated in code.
const SHIPPED_KEYMAP: &str = include_str!("../../../tools/looklab/data/design/keymap.json");

/// The keys of the shipped held-seat and retained twist gestures, read from `tools/looklab/data/design/keymap.json`.
pub fn shipped_seat_keys() -> Vec<String> {
    let document = json::parse(SHIPPED_KEYMAP.as_bytes()).expect("shipped design keymap is valid JSON");
    let seats = document.get("seats").expect("shipped design keymap has seats");
    let mut keys = Vec::new();
    for section in ["held", "retained"] {
        let entries = seats
            .get(section)
            .and_then(Value::as_array)
            .unwrap_or_else(|| panic!("shipped design keymap seats.{section} is a list"));
        for entry in entries {
            let key = entry
                .get("key")
                .and_then(Value::as_str)
                .unwrap_or_else(|| panic!("shipped design keymap seats.{section} entry has a key"));
            keys.push(key.to_owned());
        }
    }
    keys
}

/// The solver's customisations. The default is the empty overlay, which changes nothing.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Overlay {
    pub layouts: Vec<Layout>,
    pub keymap: Vec<Binding>,
    pub theme: Theme,
    pub tools: Vec<Tool>,
}

/// A layout: it takes the place of the shipped one with its id, or comes after them.
#[derive(Clone, Debug, PartialEq)]
pub struct Layout {
    pub id: String,
    pub name: String,
    /// The checked arrangement, as the frame reads it.
    pub arrangement: Value,
}

/// A key and the row it runs in one context; an empty `command` takes the key's shipped binding away.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Binding {
    pub key: String,
    pub context: String,
    pub command: String,
    pub argument: Option<String>,
    pub label: Option<String>,
}

/// The theme values that the solver set. High contrast, reduced motion and rewards are not among them: they stay the
/// program's own settings, so that no overlay switches one off (ADR-D01.4 item 5).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Theme {
    pub family: Option<String>,
    pub density: Option<String>,
    pub scale: Option<f64>,
    pub scene: Option<String>,
    pub character: Option<String>,
    /// The tuning knobs, by theme family and knob.
    pub knobs: BTreeMap<String, BTreeMap<String, f64>>,
    /// The colours (OkLCH: L, C, h), by theme family and role.
    pub colours: BTreeMap<String, BTreeMap<String, [f64; 3]>>,
}

/// A module of the solver's in the place of a shipped one (package C3): the shipped module's name, the own module's name
/// and the digest of its file in the archive, which stands for its text and its whole line ([`crate::own`]).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Tool {
    pub replaces: String,
    pub module: String,
    pub digest: String,
}

/// Whether `text` is a 64-character lower-case hexadecimal SHA-256 digest.
pub(crate) fn is_sha256_hex(text: &str) -> bool {
    text.len() == 64 && text.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f'))
}

impl Overlay {
    /// Reads the file's `bytes`, whole or not at all, returning the solver's settings and the file's `previous` link
    /// (a SHA-256 digest or none). `previous` belongs to the file and not to the solver's settings.
    pub fn parse_file(bytes: &[u8]) -> Result<(Overlay, Option<String>), Fault> {
        let document = Document::parse(bytes)?;
        let root = document.root();
        headed(&root, FORMAT, VERSION, "not a customisation overlay")?;
        let file = root.object(&["format", "version"], &FILE_OPTIONAL_FIELDS)?;
        let previous = match file.get("previous") {
            None => None,
            Some(part) => match part.leaf() {
                Some(Value::Null) => None,
                Some(Value::String(_)) => {
                    let digest = part.line()?;
                    if !is_sha256_hex(&digest) {
                        return Err(part.fault("expected a SHA-256 digest in lower-case hexadecimal or null"));
                    }
                    Some(digest)
                }
                _ => return Err(part.fault("expected a SHA-256 digest in lower-case hexadecimal or null")),
            },
        };
        let mut overlay = Overlay::default();
        if let Some(part) = file.get("layouts") {
            overlay.layouts = layouts(part)?;
        }
        if let Some(part) = file.get("keymap") {
            overlay.keymap = part.list()?.iter().map(binding).collect::<Result<_, _>>()?;
        }
        if let Some(part) = file.get("theme") {
            overlay.theme = theme(part)?;
        }
        if let Some(part) = file.get("tools") {
            overlay.tools = tools(part)?;
        }
        Ok((overlay, previous))
    }

    /// Reads the file's `bytes`, whole or not at all. Ignores the file's `previous` link after checking its format.
    pub fn parse(bytes: &[u8]) -> Result<Overlay, Fault> {
        Overlay::parse_file(bytes).map(|(overlay, _)| overlay)
    }

    /// The overlay as JSON, with all four parts (no file-level `previous` field).
    pub fn json(&self) -> Value {
        json::object([
            ("format", Value::String(FORMAT.into())),
            ("version", Value::Int(VERSION)),
            ("layouts", Value::Array(self.layouts.iter().map(Layout::json).collect())),
            ("keymap", Value::Array(self.keymap.iter().map(Binding::json).collect())),
            ("theme", self.theme.json()),
            ("tools", Value::Array(self.tools.iter().map(Tool::json).collect())),
        ])
    }

    /// The overlay file as JSON, carrying the file-level `previous` digest (or null).
    pub fn json_with_previous(&self, previous: Option<&str>) -> Value {
        json::object([
            ("format", Value::String(FORMAT.into())),
            ("version", Value::Int(VERSION)),
            ("previous", previous.map_or(Value::Null, text)),
            ("layouts", Value::Array(self.layouts.iter().map(Layout::json).collect())),
            ("keymap", Value::Array(self.keymap.iter().map(Binding::json).collect())),
            ("theme", self.theme.json()),
            ("tools", Value::Array(self.tools.iter().map(Tool::json).collect())),
        ])
    }

    /// The file's text: one value on a line, and the same text for the same overlay.
    pub fn text(&self) -> String {
        let mut text = String::new();
        pretty(&self.json(), 0, &mut text);
        text.push('\n');
        text
    }

    /// The stored file's text, carrying the file-level `previous` digest (or null).
    pub fn text_with_previous(&self, previous: Option<&str>) -> String {
        let mut text = String::new();
        pretty(&self.json_with_previous(previous), 0, &mut text);
        text.push('\n');
        text
    }
}

/// `value` with one entry on a line. A list or an object without a list or an object in it stays on its line.
pub(crate) fn pretty(value: &Value, depth: usize, out: &mut String) {
    let nested = |value: &Value| matches!(value, Value::Array(_) | Value::Object(_));
    let entries: Vec<(String, &Value)> = match value {
        Value::Array(items) if items.iter().any(nested) => items.iter().map(|item| (String::new(), item)).collect(),
        Value::Object(fields) if fields.values().any(nested) => {
            fields.iter().map(|(name, item)| (Value::String(name.clone()).canonical() + ": ", item)).collect()
        }
        _ => return out.push_str(&value.canonical()),
    };
    let (open, close) = if matches!(value, Value::Array(_)) { ('[', ']') } else { ('{', '}') };
    out.push(open);
    for (i, (name, item)) in entries.iter().enumerate() {
        out.push_str(if i == 0 { "\n" } else { ",\n" });
        out.push_str(&"  ".repeat(depth + 1));
        out.push_str(name);
        pretty(item, depth + 1, out);
    }
    out.push('\n');
    out.push_str(&"  ".repeat(depth));
    out.push(close);
}

/// Checks that a file is of `format` and no later than `version`, before its other fields: a file of another kind or a
/// later version is that first, whatever else it holds.
fn headed(root: &At<'_>, format: &str, version: i64, foreign: &str) -> Result<(), Fault> {
    let named = root
        .field("format")
        .map_err(|fault| fault.because(Reason::Foreign))?
        .ok_or_else(|| root.fault("the field `format` is missing").because(Reason::Foreign))?;
    if named.leaf().and_then(Value::as_str) != Some(format) {
        return Err(named.fault(foreign).because(Reason::Foreign));
    }
    let given = root
        .field("version")?
        .ok_or_else(|| root.fault("the field `version` is missing"))?;
    match given.leaf().and_then(Value::as_i64) {
        Some(later) if later > version => {
            let message = format!("version {later}; this program reads up to version {version}");
            Err(given.fault(message).because(Reason::Newer))
        }
        Some(1..) => Ok(()),
        _ => Err(given.fault("expected a version number from 1")),
    }
}

fn layouts(part: &At<'_>) -> Result<Vec<Layout>, Fault> {
    let mut seen = BTreeSet::new();
    let layout = |at: &At<'_>| {
        let fields = at.object(&LAYOUT_FIELDS, &[])?;
        let id = fields["id"].words()?;
        if !id.bytes().all(|byte| byte.is_ascii_lowercase() || byte.is_ascii_digit() || b"-_".contains(&byte)) {
            return Err(fields["id"].fault("expected lower-case letters, digits, `-` and `_`"));
        }
        if !seen.insert(id.clone()) {
            return Err(fields["id"].fault("given twice"));
        }
        Ok(Layout { id, name: fields["name"].words()?, arrangement: arrangement(&fields["arrangement"])? })
    };
    part.list()?.iter().map(layout).collect()
}

/// An arrangement by the frame's own rules: the pair of main views is in the centre once, in a tab group of its own,
/// and keeps a fifth of the pair for each view (ADR-D01.4 item 3 needs both in sight).
fn arrangement(at: &At<'_>) -> Result<Value, Fault> {
    let fields = at.object(&["centre", "docks", "focus", "pair"], &[])?;
    let docks = fields["docks"].object(&["bottom", "left", "right"], &[])?;
    let dock = |name: &'static str| match docks[name].leaf() {
        Some(Value::Null) => Ok((name, Value::Null)),
        _ => Ok((name, Value::String(docks[name].words()?))),
    };
    let docks = json::object([dock("left")?, dock("right")?, dock("bottom")?]);
    let given = fields["pair"].object(&["arrangement", "ratio"], &["place"])?;
    let mut pair = json::object([
        ("arrangement", Value::String(given["arrangement"].one_of(&["side", "stacked"])?)),
        ("ratio", number(given["ratio"].number(0.2, 0.8)?)),
    ]);
    // Said only where the pair is the live picture in the corner: the frame writes it so too, and older arrangements have no such key.
    if let Some(place) = given.get("place") {
        let place = place.one_of(&["main", "corner"])?;
        if let (Value::Object(fields), "corner") = (&mut pair, place.as_str()) {
            fields.insert("place".to_owned(), Value::String(place));
        }
    }
    let mut panes = BTreeSet::new();
    let centre = pane(&fields["centre"], &mut panes)?;
    if !panes.contains(PAIR) {
        return Err(fields["centre"].fault("the pair of main views belongs in the centre once"));
    }
    Ok(json::object([
        ("docks", docks),
        ("pair", pair),
        ("focus", Value::Bool(fields["focus"].flag()?)),
        ("centre", centre),
    ]))
}

fn pane(at: &At<'_>, panes: &mut BTreeSet<String>) -> Result<Value, Fault> {
    if at.map()?.contains_key("split") {
        let fields = at.object(&["a", "b", "ratio", "split"], &[])?;
        return Ok(json::object([
            ("split", Value::String(fields["split"].one_of(&["horizontal", "vertical"])?)),
            ("ratio", number(fields["ratio"].number(0.1, 0.9)?)),
            ("a", pane(&fields["a"], panes)?),
            ("b", pane(&fields["b"], panes)?),
        ]));
    }
    let fields = at.object(&["active", "tabs"], &[])?;
    let tabs = fields["tabs"].list()?;
    let mut names = Vec::new();
    for tab in &tabs {
        let name = tab.words()?;
        if !panes.insert(name.clone()) {
            return Err(tab.fault("given twice"));
        }
        names.push(name);
    }
    if names.len() > 1 && names.iter().any(|name| name == PAIR) {
        return Err(at.fault("the pair of main views has a tab group of its own"));
    }
    match fields["active"].leaf() {
        Some(Value::Int(active)) if (0..names.len() as i64).contains(active) => Ok(json::object([
            ("tabs", Value::Array(names.into_iter().map(Value::String).collect())),
            ("active", Value::Int(*active)),
        ])),
        _ => Err(fields["active"].fault("not a tab of its group")),
    }
}

pub(crate) fn binding(at: &At<'_>) -> Result<Binding, Fault> {
    let fields = at.object(&BINDING_FIELDS[..3], &BINDING_FIELDS[3..])?;
    let words = |name: &str| fields.get(name).map(At::words).transpose();
    let binding = Binding {
        key: fields["key"].words()?,
        context: fields["context"].one_of(&CONTEXTS)?,
        command: fields["command"].line()?,
        argument: words("argument")?,
        label: words("label")?,
    };
    if binding.command.is_empty() && (binding.argument.is_some() || binding.label.is_some()) {
        return Err(at.fault("a binding without a row has no argument and no label"));
    }
    if binding.argument.is_some() && binding.label.is_none() {
        return Err(at.fault("a binding with an argument needs a label"));
    }
    if binding.argument.as_ref().is_some_and(|argument| argument.contains('|')) {
        return Err(fields["argument"].fault("an argument has no `|`"));
    }
    Ok(binding)
}

fn theme(at: &At<'_>) -> Result<Theme, Fault> {
    let fields = at.object(&[], &THEME_FIELDS)?;
    let words = |name: &str| fields.get(name).map(At::words).transpose();
    let any = |at: &At<'_>| at.number(f64::MIN, f64::MAX);
    Ok(Theme {
        family: words("family")?,
        density: words("density")?,
        scale: fields.get("scale").map(any).transpose()?,
        scene: words("scene")?,
        character: fields.get("character").map(|at| at.one_of(&["other"])).transpose()?,
        knobs: by_family(fields.get("knobs"), any)?,
        colours: by_family(fields.get("colours"), colour)?,
    })
}

/// Checks a map key (family, knob or colour role name): one non-empty line, at most [`MAX_TEXT`] characters.
fn check_key(key: &str, at: &At<'_>) -> Result<(), Fault> {
    if key.chars().any(char::is_control) {
        return Err(at.fault("expected one line"));
    }
    if key.chars().count() > MAX_TEXT {
        return Err(at.fault(format!("longer than {MAX_TEXT} characters")));
    }
    if key.trim().is_empty() {
        return Err(at.fault("expected a text that is not empty"));
    }
    Ok(())
}

/// The values of `part` by theme family and name.
fn by_family<T>(
    part: Option<&At<'_>>,
    value: impl Fn(&At<'_>) -> Result<T, Fault>,
) -> Result<BTreeMap<String, BTreeMap<String, T>>, Fault> {
    let mut families = BTreeMap::new();
    for (family, named) in part.map(At::map).transpose()?.unwrap_or_default() {
        check_key(&family, &named)?;
        let mut values = BTreeMap::new();
        for (name, at) in named.map()? {
            check_key(&name, &at)?;
            values.insert(name, value(&at)?);
        }
        families.insert(family, values);
    }
    Ok(families)
}

fn colour(at: &At<'_>) -> Result<[f64; 3], Fault> {
    match at.list()?.as_slice() {
        [l, c, h] => Ok([l.number(0.0, 1.0)?, c.number(0.0, 0.4)?, h.number(0.0, 360.0)?]),
        _ => Err(at.fault("expected the three numbers L, C and h")),
    }
}

fn tools(part: &At<'_>) -> Result<Vec<Tool>, Fault> {
    let mut seen = BTreeSet::new();
    let one = |at: &At<'_>| {
        let fields = at.object(&TOOL_FIELDS, &[])?;
        let replaces = fields["replaces"].words()?;
        if !seen.insert(replaces.clone()) {
            return Err(fields["replaces"].fault("given twice"));
        }
        let digest = fields["digest"].line()?;
        if digest.len() != 64 || !digest.bytes().all(|byte| matches!(byte, b'0'..=b'9' | b'a'..=b'f')) {
            return Err(fields["digest"].fault("expected a SHA-256 digest in lower-case hexadecimal"));
        }
        Ok(Tool { replaces, module: fields["module"].words()?, digest })
    };
    part.list()?.iter().map(one).collect()
}

fn text(text: &str) -> Value {
    Value::String(text.to_owned())
}

/// An object of the fields that are there.
fn object(fields: Vec<(&str, Value)>) -> Value {
    Value::Object(fields.into_iter().map(|(name, value)| (name.to_owned(), value)).collect())
}

impl Layout {
    pub fn json(&self) -> Value {
        json::object([("id", text(&self.id)), ("name", text(&self.name)), ("arrangement", self.arrangement.clone())])
    }
}

impl Binding {
    pub fn json(&self) -> Value {
        let mut fields =
            vec![("key", text(&self.key)), ("context", text(&self.context)), ("command", text(&self.command))];
        fields.extend(self.argument.iter().map(|argument| ("argument", text(argument))));
        fields.extend(self.label.iter().map(|label| ("label", text(label))));
        object(fields)
    }
}

impl Theme {
    pub fn json(&self) -> Value {
        fn families<T>(part: &BTreeMap<String, BTreeMap<String, T>>, value: impl Fn(&T) -> Value) -> Value {
            let named = |values: &BTreeMap<String, T>| {
                Value::Object(values.iter().map(|(name, one)| (name.clone(), value(one))).collect())
            };
            Value::Object(part.iter().map(|(family, values)| (family.clone(), named(values))).collect())
        }
        let mut fields = Vec::new();
        let words = [
            ("family", &self.family),
            ("density", &self.density),
            ("scene", &self.scene),
            ("character", &self.character),
        ];
        fields.extend(words.into_iter().filter_map(|(name, value)| Some((name, text(value.as_ref()?)))));
        fields.extend(self.scale.map(|scale| ("scale", number(scale))));
        if !self.knobs.is_empty() {
            fields.push(("knobs", families(&self.knobs, |value| number(*value))));
        }
        if !self.colours.is_empty() {
            fields
                .push(("colours", families(&self.colours, |c| Value::Array(c.iter().copied().map(number).collect()))));
        }
        object(fields)
    }
}

impl Tool {
    pub fn json(&self) -> Value {
        json::object([
            ("replaces", text(&self.replaces)),
            ("module", text(&self.module)),
            ("digest", text(&self.digest)),
        ])
    }
}

/// What the running program tells of itself: the shipped layouts and keys, its rows, and what its themes offer.
#[derive(Clone, Debug, PartialEq)]
pub struct Product {
    pub layouts: Vec<Layout>,
    pub keymap: Vec<Binding>,
    /// Every row's kind (`commit`, `view` and the others of the command table), by its id.
    pub commands: BTreeMap<String, String>,
    /// The range of each tuning knob, by theme family.
    pub families: BTreeMap<String, BTreeMap<String, [f64; 2]>>,
    pub densities: Vec<String>,
    pub scenes: Vec<String>,
    pub roles: Vec<String>,
    pub scale: [f64; 2],
    /// The built-in key bindings of the session's router, one list for each puzzle: the host sets them, since the
    /// product's JSON has no field for them.
    pub router: Vec<Vec<BindingSpec>>,
    /// The live registered tool bindings, one list per puzzle (parallel to `router`), included in per-binding conflict
    /// checks by the host.
    pub tool_bindings: Vec<Vec<BindingSpec>>,
    /// The protected held-seat and retained twist keys, read from the shipped design keymap.
    pub seats: Vec<String>,
    /// What the program found of the own modules that an overlay names ([`crate::Archive::found`]), which the host sets
    /// before each [`crate::lay()`]; none in a program that puts no own module in a shipped one's place.
    pub copies: Option<Copies>,
}

impl Product {
    /// Reads the product's description. A fault here is the program's own, never the solver's.
    pub fn parse(bytes: &[u8]) -> Result<Product, Fault> {
        let document = Document::parse(bytes)?;
        let root = document.root();
        headed(&root, PRODUCT, 1, "not the product's description")?;
        let fields = root.object(&["commands", "format", "keymap", "layouts", "theme", "version"], &["seats"])?;
        let theme = fields["theme"].object(&["densities", "families", "roles", "scale", "scenes"], &[])?;
        let names = |name: &str| theme[name].list()?.iter().map(At::words).collect::<Result<Vec<_>, _>>();
        let range = |at: &At<'_>| match at.list()?.as_slice() {
            [low, high] => {
                let (low, high) = (low.number(f64::MIN, f64::MAX)?, high.number(f64::MIN, f64::MAX)?);
                if low > high {
                    return Err(at.fault("expected the lowest value before the highest"));
                }
                Ok([low, high])
            }
            _ => Err(at.fault("expected the lowest and the highest value")),
        };
        let kind = |(id, at): (String, At<'_>)| Ok((id, at.words()?));
        let mut seats = shipped_seat_keys();
        if let Some(extra) = fields.get("seats") {
            for key in extra.list()?.iter().map(At::words) {
                let key = key?;
                if !seats.contains(&key) {
                    seats.push(key);
                }
            }
        }
        Ok(Product {
            layouts: layouts(&fields["layouts"])?,
            keymap: fields["keymap"].list()?.iter().map(binding).collect::<Result<_, _>>()?,
            commands: fields["commands"].map()?.into_iter().map(kind).collect::<Result<_, _>>()?,
            families: by_family(Some(&theme["families"]), range)?,
            densities: names("densities")?,
            scenes: names("scenes")?,
            roles: names("roles")?,
            scale: range(&theme["scale"])?,
            router: Vec::new(),
            tool_bindings: Vec::new(),
            seats,
            copies: None,
        })
    }
}
