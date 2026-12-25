//! Strict JSON with places. The containers are read here, so that every value knows where it starts; a text, a number or
//! a literal is read by the kernel's strict reader ([`c600_kernel::json`]). A field given twice, text after the end and
//! nesting deeper than [`MAX_DEPTH`] are refused.

use std::collections::BTreeMap;
use std::fmt;

use c600_kernel::json::{self, Value};

/// The deepest nesting of a file. A layout's centre is the only part that nests freely.
pub const MAX_DEPTH: usize = 32;

/// The longest text of a file, in characters.
pub const MAX_TEXT: usize = 200;

/// Why a file is not used.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Reason {
    /// The system did not give its bytes.
    Unreadable,
    /// It breaks the format.
    Damaged,
    /// It is JSON of another kind.
    Foreign,
    /// It is of a later version of the format.
    Newer,
}

impl Reason {
    pub fn name(self) -> &'static str {
        match self {
            Reason::Unreadable => "unreadable",
            Reason::Damaged => "damaged",
            Reason::Foreign => "foreign",
            Reason::Newer => "newer",
        }
    }
}

/// Why a file is refused and where: the value's path (`keymap[3].key`, empty for the whole file) and its line and
/// column, from 1; both are 0 when no byte was read.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Fault {
    pub reason: Reason,
    pub path: String,
    pub line: usize,
    pub column: usize,
    pub message: String,
}

impl Fault {
    /// The fault of a file the system does not give.
    pub(crate) fn unreadable(kind: std::io::ErrorKind) -> Fault {
        Fault { reason: Reason::Unreadable, path: String::new(), line: 0, column: 0, message: kind.to_string() }
    }

    pub(crate) fn because(mut self, reason: Reason) -> Fault {
        self.reason = reason;
        self
    }
}

impl fmt::Display for Fault {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        if self.line > 0 {
            write!(f, "line {}, column {}, ", self.line, self.column)?;
        }
        if !self.path.is_empty() {
            write!(f, "{}: ", self.path)?;
        }
        f.write_str(&self.message)
    }
}

/// The damage at byte `at` of `text`.
pub(crate) fn fault(text: &str, at: usize, path: &str, message: impl Into<String>) -> Fault {
    let before = &text[..at];
    let start = before.rfind('\n').map_or(0, |end| end + 1);
    Fault {
        reason: Reason::Damaged,
        path: path.to_owned(),
        line: before.matches('\n').count() + 1,
        column: before[start..].chars().count() + 1,
        message: message.into(),
    }
}

/// A value and the byte it starts at.
struct Node {
    at: usize,
    kind: Kind,
}

enum Kind {
    Leaf(Value),
    List(Vec<Node>),
    Object(BTreeMap<String, Node>),
}

/// A parsed text, for [`Document::root`].
pub(crate) struct Document<'a> {
    text: &'a str,
    root: Node,
}

impl<'a> Document<'a> {
    pub(crate) fn parse(bytes: &'a [u8]) -> Result<Document<'a>, Fault> {
        let text = std::str::from_utf8(bytes).map_err(|error| {
            let good = std::str::from_utf8(&bytes[..error.valid_up_to()]).unwrap_or_default();
            fault(good, good.len(), "", "the text is not UTF-8")
        })?;
        let mut parser = Parser { text, at: 0 };
        let root = parser.value("", 0)?;
        match parser.next() {
            None => Ok(Document { text, root }),
            Some(_) => Err(parser.fault("", "text after the end")),
        }
    }

    pub(crate) fn root(&self) -> At<'_> {
        At { text: self.text, node: &self.root, path: String::new() }
    }
}

/// The path of the field `name` under `path`: a name as a report shows it, on one line and at most 40 characters.
fn field(path: &str, name: &str) -> String {
    let name: String = name.chars().take(40).map(|c| if c.is_control() { '?' } else { c }).collect();
    if path.is_empty() {
        name
    } else {
        format!("{path}.{name}")
    }
}

struct Parser<'a> {
    text: &'a str,
    at: usize,
}

impl Parser<'_> {
    fn fault(&self, path: &str, message: &str) -> Fault {
        fault(self.text, self.at, path, message)
    }

    /// The first byte after any white space, not taken.
    fn next(&mut self) -> Option<u8> {
        let rest = &self.text.as_bytes()[self.at..];
        self.at += rest.iter().take_while(|byte| matches!(byte, b' ' | b'\t' | b'\r' | b'\n')).count();
        self.text.as_bytes().get(self.at).copied()
    }

    /// Takes `close` and answers true, or takes a comma and answers false.
    fn ends(&mut self, path: &str, close: u8) -> Result<bool, Fault> {
        match self.next() {
            Some(byte) if byte == close || byte == b',' => {
                self.at += 1;
                Ok(byte == close)
            }
            _ => Err(self.fault(path, &format!("expected `,` or `{}`", char::from(close)))),
        }
    }

    fn value(&mut self, path: &str, depth: usize) -> Result<Node, Fault> {
        let first = self.next();
        let at = self.at;
        let kind = match first {
            None => return Err(self.fault(path, "the text ends where a value belongs")),
            Some(b'[' | b'{') if depth == MAX_DEPTH => return Err(self.fault(path, "nested too deeply")),
            Some(b'[') => Kind::List(self.list(path, depth)?),
            Some(b'{') => Kind::Object(self.object(path, depth)?),
            Some(_) => Kind::Leaf(self.leaf(path)?),
        };
        Ok(Node { at, kind })
    }

    fn list(&mut self, path: &str, depth: usize) -> Result<Vec<Node>, Fault> {
        self.at += 1;
        let mut items = Vec::new();
        if self.next() == Some(b']') {
            self.at += 1;
            return Ok(items);
        }
        loop {
            items.push(self.value(&format!("{path}[{}]", items.len()), depth + 1)?);
            if self.ends(path, b']')? {
                return Ok(items);
            }
        }
    }

    fn object(&mut self, path: &str, depth: usize) -> Result<BTreeMap<String, Node>, Fault> {
        self.at += 1;
        let mut fields = BTreeMap::new();
        if self.next() == Some(b'}') {
            self.at += 1;
            return Ok(fields);
        }
        loop {
            let named = self.next() == Some(b'"');
            let at = self.at;
            let name = match self.leaf(path) {
                Ok(Value::String(name)) if named => name,
                _ => return Err(fault(self.text, at, path, "expected a field name")),
            };
            let inner = field(path, &name);
            if fields.contains_key(&name) {
                return Err(fault(self.text, at, &inner, "given twice"));
            }
            if self.next() != Some(b':') {
                return Err(self.fault(&inner, "expected `:`"));
            }
            self.at += 1;
            fields.insert(name, self.value(&inner, depth + 1)?);
            if self.ends(path, b'}')? {
                return Ok(fields);
            }
        }
    }

    /// A text, a number or a literal, read whole by the kernel's reader.
    fn leaf(&mut self, path: &str) -> Result<Value, Fault> {
        let rest = &self.text[self.at..];
        let end = if rest.starts_with('"') {
            let mut escaped = false;
            let closes = |&(_, c): &(usize, char)| {
                let closes = c == '"' && !escaped;
                escaped = c == '\\' && !escaped;
                closes
            };
            rest.char_indices().skip(1).find(closes).map(|(at, _)| at + 1)
        } else {
            rest.find([',', ':', '[', ']', '{', '}', '"', ' ', '\t', '\r', '\n'])
        };
        let end = end.unwrap_or(rest.len());
        let value = json::parse(&rest.as_bytes()[..end]).map_err(|error| self.fault(path, &error.to_string()))?;
        self.at += end;
        Ok(value)
    }
}

/// A value at its place, for the typed forms.
pub(crate) struct At<'a> {
    text: &'a str,
    node: &'a Node,
    path: String,
}

impl<'a> At<'a> {
    fn inner(&self, node: &'a Node, path: String) -> At<'a> {
        At { text: self.text, node, path }
    }

    pub(crate) fn fault(&self, message: impl Into<String>) -> Fault {
        fault(self.text, self.node.at, &self.path, message)
    }

    /// The fields of an object with names of its own.
    pub(crate) fn map(&self) -> Result<BTreeMap<String, At<'a>>, Fault> {
        match &self.node.kind {
            Kind::Object(fields) => Ok(fields
                .iter()
                .map(|(name, node)| (name.clone(), self.inner(node, field(&self.path, name))))
                .collect()),
            _ => Err(self.fault("expected an object")),
        }
    }

    /// The fields of an object of the format: every one of `required`, any of `optional` and no other.
    pub(crate) fn object(&self, required: &[&str], optional: &[&str]) -> Result<BTreeMap<String, At<'a>>, Fault> {
        let fields = self.map()?;
        let known = |name: &String| required.contains(&name.as_str()) || optional.contains(&name.as_str());
        if let Some((_, unknown)) = fields.iter().find(|(name, _)| !known(name)) {
            return Err(unknown.fault("unknown field"));
        }
        match required.iter().find(|name| !fields.contains_key(**name)) {
            Some(missing) => Err(self.fault(format!("the field `{missing}` is missing"))),
            None => Ok(fields),
        }
    }

    pub(crate) fn list(&self) -> Result<Vec<At<'a>>, Fault> {
        match &self.node.kind {
            Kind::List(items) => {
                let place = |(i, node)| self.inner(node, format!("{}[{i}]", self.path));
                Ok(items.iter().enumerate().map(place).collect())
            }
            _ => Err(self.fault("expected a list")),
        }
    }

    pub(crate) fn leaf(&self) -> Option<&'a Value> {
        match &self.node.kind {
            Kind::Leaf(value) => Some(value),
            _ => None,
        }
    }

    /// A text of one line that may be empty.
    pub(crate) fn line(&self) -> Result<String, Fault> {
        match self.leaf() {
            Some(Value::String(text)) if text.chars().any(char::is_control) => Err(self.fault("expected one line")),
            Some(Value::String(text)) if text.chars().count() > MAX_TEXT => {
                Err(self.fault(format!("longer than {MAX_TEXT} characters")))
            }
            Some(Value::String(text)) => Ok(text.clone()),
            _ => Err(self.fault("expected a text")),
        }
    }

    /// A text of one line that is not empty.
    pub(crate) fn words(&self) -> Result<String, Fault> {
        let text = self.line()?;
        if text.trim().is_empty() {
            return Err(self.fault("expected a text that is not empty"));
        }
        Ok(text)
    }

    pub(crate) fn one_of(&self, known: &[&str]) -> Result<String, Fault> {
        let text = self.line()?;
        match known.contains(&text.as_str()) {
            true => Ok(text),
            false => Err(self.fault(format!("expected one of {}", known.join(", ")))),
        }
    }

    pub(crate) fn flag(&self) -> Result<bool, Fault> {
        match self.leaf() {
            Some(Value::Bool(flag)) => Ok(*flag),
            _ => Err(self.fault("expected true or false")),
        }
    }

    /// A finite number from `low` to `high`.
    pub(crate) fn number(&self, low: f64, high: f64) -> Result<f64, Fault> {
        let number = match self.leaf() {
            Some(Value::Int(number)) => *number as f64,
            Some(Value::Number(lexeme)) => lexeme.parse().unwrap_or(f64::NAN),
            _ => return Err(self.fault("expected a number")),
        };
        match number.is_finite() && (low..=high).contains(&number) {
            true => Ok(number),
            false if low == f64::MIN => Err(self.fault("not a finite number")),
            false => Err(self.fault(format!("expected a number from {low} to {high}"))),
        }
    }
}

/// `number` as JSON, one spelling for each value: a whole number has no point.
pub(crate) fn number(number: f64) -> Value {
    if number.fract() == 0.0 && number.abs() < 9e15 {
        Value::Int(number as i64)
    } else {
        Value::Number(number.to_string())
    }
}
