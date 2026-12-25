//! The filter (`notation.md`, 3.10, 4.2 and 4.3): its reader, its written form and what it chooses. Every part chooses a
//! set of places, 0 to 177,119, in a state on the lattice.

use std::collections::BTreeMap;
use std::fmt;

use c600_jumble::model::{CELL_SLOTS, NP, POLES};
use c600_kernel::{Snapshot, ORBITS};

use crate::old::cell_from_zero;
use crate::read::{self, numbered};
use crate::{cell_name, orbit_name, Names, Object, Refusal};

/// The longest filter, in characters: as it is typed, and as the program writes it.
pub const MAX_FILTER_CHARS: usize = 2_048;

/// The deepest nesting. A part alone has one level, and each `!` and each pair of brackets adds one, as in 0.4.
pub const MAX_FILTER_LEVELS: usize = 40;

/// The last layer around a cell.
pub(crate) const LAST_LAYER: usize = 15;
/// 0.4's last depth of `shell`; depths 16 to 30 select nothing (`notation.md`, 4.4).
pub(crate) const LAST_SHELL: usize = 30;

/// A filter that a reader accepted. Its names are bound: a name typed without its orbit keeps the orbit that was the
/// working orbit then.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Filter {
    root: Node,
    text: String,
}

/// The typed tree. `Brackets` keeps the brackets that were written, so the written form keeps them too.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) enum Node {
    Either(Vec<Node>),
    Both(Vec<Node>),
    Not(Box<Node>),
    Brackets(Box<Node>),
    Orbit(usize),
    Piece(usize),
    Position(usize),
    Cell(CellWord, usize),
    Layer { home: bool, cell: usize, layer: usize },
    Set(String),
    /// The number as it is written, since the grammar sets no limit for it.
    Count(Counted, Comparison, String),
    State(State),
}

/// A closed list of words with their spelling.
macro_rules! words {
    ($(#[$doc:meta])* $name:ident { $($word:ident $text:literal),+ $(,)? }) => {
        $(#[$doc])*
        #[derive(Clone, Copy, Debug, PartialEq, Eq)]
        pub(crate) enum $name { $($word),+ }

        impl $name {
            pub(crate) fn read(text: &str) -> Option<$name> {
                match text { $($text => Some($name::$word),)+ _ => None }
            }

            fn text(self) -> &'static str {
                match self { $($name::$word => $text),+ }
            }
        }
    };
}

words! {
    /// The words that take a cell.
    CellWord { Cell "cell", HomeCell "home_cell", CapOf "cap_of", Adjacent "adjacent" }
}
words! { Counted { Rank "rank", Stickers "stickers" } }
words! { Comparison { Equal "=", NotEqual "!=", Less "<", Greater ">", AtMost "<=", AtLeast ">=" } }
words! {
    State {
        All "all", Nothing "none", Active "active", Solved "solved", Unsolved "unsolved",
        PositionCorrect "position_correct", PositionWrong "position_wrong", OrientationWrong "orientation_wrong",
        CellWrong "cell_wrong", Selected "selected", Buffer "buffer", Protected "protected", Preview "preview",
    }
}

/// Why a text is not read as a filter. The texts are those of `notation.md`, 4.5.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FilterRefusal {
    Empty,
    /// The typed text, or the filter as the program writes it, is over [`MAX_FILTER_CHARS`].
    TooLong,
    TooDeep,
    NotPlain,
    /// No token starts here; the first characters of the rest.
    CannotRead(String),
    StopsEarly,
    Unexpected(String),
    Expected { wanted: char, found: String },
    UnknownWord(String),
    /// A word of 0.4 that counts from 0, as it was typed, with its new word. `cell` holds the argument as it was typed
    /// and the cell that it meant, when it named one.
    CountsFromZero { old: String, new: &'static str, cell: Option<(String, usize)> },
    /// Another word of 0.4, with what to write now.
    OldWord(&'static str),
    CellAlone,
    NotALayer,
    LayerRange,
    LayerZero,
    SetName,
    NotAComparison,
    CountZero,
    Slot,
    /// A name, a cell or an orbit inside the filter is refused.
    Name(Refusal),
}

impl From<Refusal> for FilterRefusal {
    fn from(refusal: Refusal) -> FilterRefusal {
        FilterRefusal::Name(refusal)
    }
}

impl fmt::Display for FilterRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let text = match self {
            FilterRefusal::Empty => "nothing is typed",
            FilterRefusal::TooLong => "the filter is longer than 2,048 characters",
            FilterRefusal::TooDeep => "the filter is nested too deeply",
            FilterRefusal::NotPlain => "only plain keyboard characters",
            FilterRefusal::CannotRead(rest) => return write!(f, "the filter cannot read {rest}"),
            FilterRefusal::StopsEarly => "the filter stops too early",
            FilterRefusal::Unexpected(token) => return write!(f, "unexpected {token}"),
            FilterRefusal::Expected { wanted, found } => return write!(f, "expected {wanted} and found {found}"),
            FilterRefusal::UnknownWord(word) => return write!(f, "unknown word {word}"),
            FilterRefusal::CountsFromZero { old, new, cell: Some((typed, cell)) } => {
                let (depth, layer) = if *new == "layer" { (", d", ", Ld") } else { ("", "") };
                let cell = cell_name(*cell);
                return write!(f, "old word that counts from 0: old {old}({typed}{depth}) is {new}({cell}{layer})");
            }
            FilterRefusal::CountsFromZero { old, new, cell: None } => {
                return write!(f, "{old}(…) is an old word that counts from 0; write {new}(…)");
            }
            FilterRefusal::OldWord(hint) => hint,
            FilterRefusal::CellAlone => "a cell alone chooses nothing; write cell(…) or home_cell(…)",
            FilterRefusal::NotALayer => "write a layer as L0 to L15",
            FilterRefusal::LayerRange => "a layer number is 0 to 15",
            FilterRefusal::LayerZero => "a layer number has no leading zero",
            FilterRefusal::SetName => "write the name of a set in quotes",
            FilterRefusal::NotAComparison => "write a comparison, as in stickers = 2",
            FilterRefusal::CountZero => "the number has no leading zero",
            FilterRefusal::Slot => "a filter chooses whole places, not slots",
            FilterRefusal::Name(refusal) => return refusal.fmt(f),
        };
        f.write_str(text)
    }
}

impl std::error::Error for FilterRefusal {}

/// A filter's tree is over one of the two limits.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Limit {
    Chars,
    Levels,
}

impl Filter {
    /// The filter as the program writes it: full names, `&`, `|` and `!`, and the brackets that were typed. The reader
    /// takes it back to the same filter.
    pub fn text(&self) -> &str {
        &self.text
    }

    /// Walks every leaf atom in the parsed filter tree without reparsing printed text.
    fn walk<'n>(&'n self, visit: &mut impl FnMut(&'n Node)) {
        fn visit_node<'n>(node: &'n Node, visit: &mut impl FnMut(&'n Node)) {
            match node {
                Node::Either(parts) | Node::Both(parts) => parts.iter().for_each(|part| visit_node(part, visit)),
                Node::Not(part) | Node::Brackets(part) => visit_node(part, visit),
                atom => visit(atom),
            }
        }
        visit_node(&self.root, visit);
    }

    /// The names of the sets that the filter asks for, each once, in alphabetical order.
    pub fn set_names(&self) -> Vec<&str> {
        let mut names = Vec::new();
        self.walk(&mut |atom| {
            if let Node::Set(name) = atom {
                names.push(name.as_str());
            }
        });
        names.sort_unstable();
        names.dedup();
        names
    }

    /// Whether the filter depends on the current working orbit (`active` or `buffer`).
    pub fn uses_working_orbit(&self) -> bool {
        let mut found = false;
        self.walk(&mut |atom| {
            if matches!(atom, Node::State(State::Active | State::Buffer)) {
                found = true;
            }
        });
        found
    }

    /// Whether the filter depends on the currently selected piece (`selected`).
    pub fn uses_selected(&self) -> bool {
        let mut found = false;
        self.walk(&mut |atom| {
            if matches!(atom, Node::State(State::Selected)) {
                found = true;
            }
        });
        found
    }

    /// Whether the filter depends on the protected orbits (`protected`).
    pub fn uses_protected(&self) -> bool {
        let mut found = false;
        self.walk(&mut |atom| {
            if matches!(atom, Node::State(State::Protected)) {
                found = true;
            }
        });
        found
    }

    /// Whether the filter depends on the open operation preview (`preview`).
    pub fn uses_preview(&self) -> bool {
        let mut found = false;
        self.walk(&mut |atom| {
            if matches!(atom, Node::State(State::Preview)) {
                found = true;
            }
        });
        found
    }

    /// Whether the filter depends on the mutable puzzle state (piece locations or state predicates).
    pub fn uses_state(&self) -> bool {
        let mut found = false;
        self.walk(&mut |atom| {
            if matches!(
                atom,
                Node::Piece(_)
                    | Node::Cell(CellWord::HomeCell, _)
                    | Node::Layer { home: true, .. }
                    | Node::Set(_)
                    | Node::State(
                        State::Solved
                            | State::Unsolved
                            | State::PositionCorrect
                            | State::PositionWrong
                            | State::OrientationWrong
                            | State::CellWrong
                            | State::Selected
                    )
            ) {
                found = true;
            }
        });
        found
    }

    /// The bound canonical model objects named in the filter (cells, orbits, pieces and positions), deduplicated in
    /// deterministic order.
    pub fn bound_objects(&self) -> Vec<Object> {
        let mut objects = Vec::new();
        self.walk(&mut |atom| match *atom {
            Node::Orbit(orbit) => objects.push(Object::Orbit(orbit)),
            Node::Piece(piece) => objects.push(Object::Piece(piece)),
            Node::Position(position) => objects.push(Object::Position(position)),
            Node::Cell(_, cell) | Node::Layer { cell, .. } => objects.push(Object::Cell(cell)),
            _ => {}
        });
        let key = |obj: &Object| match *obj {
            Object::Cell(id) => (0u8, id),
            Object::Orbit(id) => (1, id),
            Object::Piece(id) => (2, id),
            Object::Position(id) => (3, id),
            Object::Slot(id) => (4, id),
            Object::Sticker(id) => (5, id),
        };
        objects.sort_unstable_by_key(key);
        objects.dedup();
        objects
    }

    /// If the filter is a single current-layer predicate `layer(C<cell+1>, L<layer>)`, returns `(cell, layer)` with
    /// zero-based `cell`.
    pub fn as_layer_predicate(&self) -> Option<(usize, usize)> {
        let mut node = &self.root;
        while let Node::Brackets(inner) = node {
            node = inner;
        }
        match *node {
            Node::Layer { home: false, cell, layer } => Some((cell, layer)),
            _ => None,
        }
    }

    /// Checks a filter expression's character length, plain-character lexing, balanced boolean syntax and nesting
    /// depth (`<= MAX_FILTER_LEVELS`) without constructing [`Names`] tables.
    pub fn check_limits(text: &str) -> Result<(), FilterRefusal> {
        if text.chars().nth(MAX_FILTER_CHARS).is_some() {
            return Err(FilterRefusal::TooLong);
        }
        let tokens = tokens(text)?;
        if tokens.is_empty() {
            return Err(FilterRefusal::Empty);
        }
        let mut at = 0usize;
        let mut level = 0usize;
        fn take(tokens: &[Token<'_>], at: &mut usize, sign: &str, word: &str) -> bool {
            let taken = match tokens.get(*at).copied() {
                Some(Token::Sign(t)) => t == sign,
                Some(Token::Word(t)) => !word.is_empty() && t.eq_ignore_ascii_case(word),
                _ => false,
            };
            *at += usize::from(taken);
            taken
        }
        fn parse_or(tokens: &[Token<'_>], at: &mut usize, level: &mut usize) -> Result<(), FilterRefusal> {
            parse_and(tokens, at, level)?;
            while take(tokens, at, "|", "or") {
                parse_and(tokens, at, level)?;
            }
            Ok(())
        }
        fn parse_and(tokens: &[Token<'_>], at: &mut usize, level: &mut usize) -> Result<(), FilterRefusal> {
            parse_test(tokens, at, level)?;
            while take(tokens, at, "&", "and") {
                parse_test(tokens, at, level)?;
            }
            Ok(())
        }
        fn parse_test(tokens: &[Token<'_>], at: &mut usize, level: &mut usize) -> Result<(), FilterRefusal> {
            *level += 1;
            if *level > MAX_FILTER_LEVELS {
                return Err(FilterRefusal::TooDeep);
            }
            let res = if take(tokens, at, "!", "not") {
                parse_test(tokens, at, level)
            } else if take(tokens, at, "(", "") {
                parse_or(tokens, at, level)?;
                match tokens.get(*at).copied() {
                    Some(Token::Sign(")")) => {
                        *at += 1;
                        Ok(())
                    }
                    Some(other) => Err(FilterRefusal::Expected { wanted: ')', found: other.text().to_owned() }),
                    None => Err(FilterRefusal::StopsEarly),
                }
            } else {
                match tokens.get(*at).copied() {
                    Some(Token::Word(word)) => {
                        *at += 1;
                        let small = word.to_ascii_lowercase();
                        if CellWord::read(&small).is_some()
                            || matches!(small.as_str(), "layer" | "home_layer" | "set")
                        {
                            match tokens.get(*at).copied() {
                                Some(Token::Sign("(")) => *at += 1,
                                Some(other) => {
                                    return Err(FilterRefusal::Expected { wanted: '(', found: other.text().to_owned() });
                                }
                                None => return Err(FilterRefusal::StopsEarly),
                            }
                            let mut args_seen = 0usize;
                            loop {
                                match tokens.get(*at).copied() {
                                    Some(Token::Sign(")")) if args_seen > 0 => {
                                        *at += 1;
                                        break;
                                    }
                                    Some(Token::Sign("(")) => {
                                        return Err(FilterRefusal::Unexpected("(".to_owned()));
                                    }
                                    Some(_) => {
                                        *at += 1;
                                        args_seen += 1;
                                    }
                                    None => return Err(FilterRefusal::StopsEarly),
                                }
                            }
                        } else if Counted::read(&small).is_some() {
                            match tokens.get(*at).copied() {
                                Some(tok) if Comparison::read(tok.text()).is_some() => *at += 1,
                                Some(_) => return Err(FilterRefusal::NotAComparison),
                                None => return Err(FilterRefusal::StopsEarly),
                            }
                            match tokens.get(*at).copied() {
                                Some(Token::Count(_)) => *at += 1,
                                Some(_) => return Err(FilterRefusal::NotAComparison),
                                None => return Err(FilterRefusal::StopsEarly),
                            }
                        }
                        Ok(())
                    }
                    Some(other) => Err(FilterRefusal::Unexpected(other.text().to_owned())),
                    None => Err(FilterRefusal::StopsEarly),
                }
            };
            *level -= 1;
            res
        }
        parse_or(&tokens, &mut at, &mut level)?;
        if let Some(tok) = tokens.get(at) {
            return Err(FilterRefusal::Unexpected(tok.text().to_owned()));
        }
        Ok(())
    }
}

fn levels(node: &Node) -> usize {
    match node {
        Node::Either(parts) | Node::Both(parts) => parts.iter().map(levels).max().unwrap_or(0),
        Node::Not(part) | Node::Brackets(part) => 1 + levels(part),
        _ => 1,
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Token<'t> {
    /// A name, a filter word or a level.
    Word(&'t str),
    Count(&'t str),
    /// A quoted text with its quotes.
    Quoted(&'t str),
    Sign(&'t str),
}

impl<'t> Token<'t> {
    fn text(self) -> &'t str {
        match self {
            Token::Word(text) | Token::Count(text) | Token::Quoted(text) | Token::Sign(text) => text,
        }
    }
}

const SPACES: [char; 4] = [' ', '\t', '\r', '\n'];

/// The length of the quoted text that `text` starts with, quotes included: one character or more, with a backslash only
/// before a quote or a backslash, and no line end.
fn quoted(text: &str) -> Option<usize> {
    let mut chars = text.char_indices().skip(1);
    loop {
        match chars.next()? {
            (1, '"') => return None,
            (at, '"') => return Some(at + 1),
            (_, '\\') => {
                chars.next().filter(|(_, c)| matches!(c, '"' | '\\'))?;
            }
            (_, '\r' | '\n') => return None,
            _ => {}
        }
    }
}

/// The token that `text` starts with, by its length. Two names, words, levels or counts must have a space between them.
fn token(text: &str) -> Option<Token<'_>> {
    let first = text.chars().next()?;
    let in_word = |c: char| c.is_ascii_alphanumeric() || matches!(c, '_' | '.' | ':');
    let end = |from: usize, inside: &dyn Fn(char) -> bool| {
        text[from..].find(|c: char| !inside(c)).map_or(text.len(), |length| from + length)
    };
    let alone = |length: usize| !text[length..].starts_with(|c: char| in_word(c) || c == '@');
    if first == '"' {
        return quoted(text).map(|length| Token::Quoted(&text[..length]));
    }
    if first.is_ascii_digit() {
        let length = end(0, &|c| c.is_ascii_digit());
        return alone(length).then(|| Token::Count(&text[..length]));
    }
    let at = usize::from(first == '@');
    if text[at..].starts_with(|c: char| c.is_ascii_alphabetic()) {
        let length = end(at, &in_word);
        return alone(length).then(|| Token::Word(&text[..length]));
    }
    let signs = [">=", "<=", "!=", "(", ")", "&", "|", "!", "<", ">", "=", ","];
    signs.into_iter().find(|sign| text.starts_with(sign)).map(|sign| Token::Sign(&text[..sign.len()]))
}

fn tokens(text: &str) -> Result<Vec<Token<'_>>, FilterRefusal> {
    let (mut tokens, mut rest) = (Vec::new(), text);
    loop {
        let start = rest.trim_start_matches(SPACES);
        let Some(first) = start.chars().next() else { return Ok(tokens) };
        let Some(token) = token(start) else {
            if !first.is_ascii_graphic() {
                return Err(FilterRefusal::NotPlain);
            }
            let shown: String = start.chars().take(8).collect();
            return Err(FilterRefusal::CannotRead(shown.trim_matches(SPACES).to_owned()));
        };
        tokens.push(token);
        rest = &start[token.text().len()..];
    }
}

/// What 0.4 called a thing that has another spelling now.
fn old_word(word: &str, argument: Option<&str>, depth: Option<&str>) -> Option<FilterRefusal> {
    let small = word.to_ascii_lowercase();
    let cell = argument.and_then(|typed| Some((typed.to_owned(), cell_from_zero(&small, typed)?)));
    let new = match small.as_str() {
        "cap" => "cap_of",
        "shell" => {
            if cell.is_some()
                && depth
                    .filter(|d| !d.is_empty() && d.bytes().all(|b| b.is_ascii_digit()))
                    .and_then(|d| d.parse::<usize>().ok())
                    .is_some_and(|d| (LAST_LAYER + 1..=LAST_SHELL).contains(&d))
            {
                return Some(FilterRefusal::OldWord("old word shell with depth 16 to 30 selects nothing; write none"));
            }
            "layer"
        }
        "home" | "home_has" => "home_cell",
        "current" | "current_has" => "cell",
        "color" => return Some(FilterRefusal::OldWord("write home_cell(…); colour is only a class")),
        "color_wrong" => return Some(FilterRefusal::OldWord("write cell_wrong; colour is only a class")),
        "orbit" => return Some(FilterRefusal::OldWord("write the orbits themselves, as in O00 | O01")),
        "everything" => return Some(FilterRefusal::OldWord("write all")),
        "nothing" => return Some(FilterRefusal::OldWord("write none")),
        "preview_support" => return Some(FilterRefusal::OldWord("write preview")),
        "piece" => return Some(FilterRefusal::OldWord("write the name of the piece")),
        "position" => return Some(FilterRefusal::OldWord("write the name of the place")),
        _ => return None,
    };
    Some(FilterRefusal::CountsFromZero { old: word.to_owned(), new, cell })
}

struct Reader<'r> {
    names: &'r Names,
    working: Option<usize>,
    tokens: Vec<Token<'r>>,
    at: usize,
    level: usize,
}

impl<'r> Reader<'r> {
    fn peek(&self) -> Option<Token<'r>> {
        self.tokens.get(self.at).copied()
    }

    fn next(&mut self) -> Result<Token<'r>, FilterRefusal> {
        let token = self.peek().ok_or(FilterRefusal::StopsEarly)?;
        self.at += 1;
        Ok(token)
    }

    fn expect(&mut self, wanted: &str) -> Result<(), FilterRefusal> {
        let token = self.next()?;
        if token == Token::Sign(wanted) {
            return Ok(());
        }
        let wanted = wanted.chars().next().unwrap_or(' ');
        Err(FilterRefusal::Expected { wanted, found: token.text().to_owned() })
    }

    /// Takes the next token when it is this sign or this word.
    fn take(&mut self, sign: &str, word: &str) -> bool {
        let taken = match self.peek() {
            Some(Token::Sign(text)) => text == sign,
            Some(Token::Word(text)) => !word.is_empty() && text.eq_ignore_ascii_case(word),
            _ => false,
        };
        self.at += usize::from(taken);
        taken
    }

    fn filter(&mut self) -> Result<Node, FilterRefusal> {
        let mut parts = vec![self.both()?];
        while self.take("|", "or") {
            parts.push(self.both()?);
        }
        Ok(joined(parts, Node::Either))
    }

    fn both(&mut self) -> Result<Node, FilterRefusal> {
        let mut parts = vec![self.test()?];
        while self.take("&", "and") {
            parts.push(self.test()?);
        }
        Ok(joined(parts, Node::Both))
    }

    fn test(&mut self) -> Result<Node, FilterRefusal> {
        self.level += 1;
        if self.level > MAX_FILTER_LEVELS {
            return Err(FilterRefusal::TooDeep);
        }
        let node = if self.take("!", "not") {
            Node::Not(Box::new(self.test()?))
        } else if self.take("(", "") {
            let inside = self.filter()?;
            self.expect(")")?;
            Node::Brackets(Box::new(inside))
        } else {
            self.atom()?
        };
        self.level -= 1;
        Ok(node)
    }

    fn atom(&mut self) -> Result<Node, FilterRefusal> {
        let word = match self.next()? {
            Token::Word(word) => word,
            other => return Err(FilterRefusal::Unexpected(other.text().to_owned())),
        };
        let (argument, depth) = match self.tokens.get(self.at..) {
            Some([Token::Sign("("), argument, Token::Sign(","), depth, Token::Sign(")"), ..]) => {
                (Some(argument.text()), Some(depth.text()))
            }
            Some([Token::Sign("("), argument, ..]) => (Some(argument.text()), None),
            _ => (None, None),
        };
        if let Some(refusal) = old_word(word, argument, depth) {
            return Err(refusal);
        }
        let small = word.to_ascii_lowercase();
        if let Some(which) = CellWord::read(&small) {
            self.expect("(")?;
            let cell = read::cell(self.next()?.text())?;
            self.expect(")")?;
            return Ok(Node::Cell(which, cell));
        }
        if small == "layer" || small == "home_layer" {
            self.expect("(")?;
            let cell = read::cell(self.next()?.text())?;
            self.expect(",")?;
            let layer = layer(self.next()?.text())?;
            self.expect(")")?;
            return Ok(Node::Layer { home: small == "home_layer", cell, layer });
        }
        if small == "set" {
            self.expect("(")?;
            let Token::Quoted(quoted) = self.next()? else { return Err(FilterRefusal::SetName) };
            self.expect(")")?;
            return Ok(Node::Set(unquoted(quoted)));
        }
        if let Some(counted) = Counted::read(&small) {
            let Some(comparison) = Comparison::read(self.next()?.text()) else {
                return Err(FilterRefusal::NotAComparison);
            };
            let Token::Count(number) = self.next()? else {
                return Err(FilterRefusal::NotAComparison);
            };
            if number.len() > 1 && number.starts_with('0') {
                return Err(FilterRefusal::CountZero);
            }
            return Ok(Node::Count(counted, comparison, number.to_owned()));
        }
        if let Some(state) = State::read(&small) {
            return Ok(Node::State(state));
        }
        if numbered(word, 'o').is_some() {
            return Ok(Node::Orbit(read::orbit(word)?));
        }
        if numbered(word, 'c').is_some() {
            return Err(FilterRefusal::CellAlone);
        }
        if !word.contains(['.', '@']) {
            return Err(FilterRefusal::UnknownWord(word.to_owned()));
        }
        match self.names.read_name(word, self.working)? {
            Object::Piece(piece) => Ok(Node::Piece(piece)),
            Object::Position(position) => Ok(Node::Position(position)),
            _ => Err(FilterRefusal::Slot),
        }
    }
}

/// One part alone, or several under `join`.
pub(crate) fn joined(mut parts: Vec<Node>, join: fn(Vec<Node>) -> Node) -> Node {
    if parts.len() == 1 {
        parts.remove(0)
    } else {
        join(parts)
    }
}

fn layer(text: &str) -> Result<usize, FilterRefusal> {
    let number = numbered(text, 'l').ok_or(FilterRefusal::NotALayer)?;
    if number.len() > 1 && number.starts_with('0') {
        return Err(FilterRefusal::LayerZero);
    }
    number.parse().ok().filter(|&layer| layer <= LAST_LAYER).ok_or(FilterRefusal::LayerRange)
}

/// The text that a quoted token stands for.
fn unquoted(token: &str) -> String {
    let mut text = String::new();
    let mut chars = token[1..token.len() - 1].chars();
    while let Some(c) = chars.next() {
        text.extend(if c == '\\' { chars.next() } else { Some(c) });
    }
    text
}

/// What a filter reads besides the model. Everything is of one revision; a filter chooses again after each change.
pub struct Situation<'s> {
    /// The state, on the lattice.
    pub state: &'s Snapshot,
    /// The working orbit, for `active` and `buffer`; its two buffer positions are the model's.
    pub working: Option<usize>,
    /// The selected piece, for `selected`, which chooses nothing without one.
    pub selected: Option<usize>,
    /// The orbits protected whole, for `protected`.
    pub protected_orbits: &'s [usize],
    /// The positions that the open preview touches, for `preview`; empty without one.
    pub preview: &'s [usize],
    /// The sets that [`Filter::set_names`] lists, by name.
    pub sets: &'s BTreeMap<String, Members>,
}

/// The members of a set by its name.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Members {
    /// A Piece set: it chooses the places where these pieces are now.
    Pieces(Vec<usize>),
    /// A Position set, or what a Query set chooses in this state.
    Positions(Vec<usize>),
}

/// Why a filter chooses nothing at all, rather than an empty set.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ChoiceRefusal {
    /// The state belongs to another model.
    OtherModel,
    /// The state splits a piece over several positions.
    SplitPiece,
    NoWorkingOrbit,
    /// No set with this name was given.
    NoSuchSet(String),
    /// The situation names an orbit, a piece or a position that the model does not have.
    OutOfRange,
}

impl fmt::Display for ChoiceRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            ChoiceRefusal::OtherModel => "another model",
            ChoiceRefusal::SplitPiece => "the state splits a piece",
            ChoiceRefusal::NoWorkingOrbit => "no working orbit is set",
            ChoiceRefusal::NoSuchSet(name) => return write!(f, "there is no set with the name {name}"),
            ChoiceRefusal::OutOfRange => "an orbit, a piece or a position is out of range",
        })
    }
}

impl std::error::Error for ChoiceRefusal {}

/// What a state holds at each position.
struct Held {
    /// The piece there.
    piece: Vec<usize>,
    /// Every sticker is in its own slot.
    solved: Vec<bool>,
    /// Every sticker is on its home cell.
    cells_right: Vec<bool>,
}

impl Names {
    /// Reads a filter. A name without its orbit is bound to `working`, the working orbit now.
    pub fn read_filter(&self, text: &str, working: Option<usize>) -> Result<Filter, FilterRefusal> {
        if text.chars().nth(MAX_FILTER_CHARS).is_some() {
            return Err(FilterRefusal::TooLong);
        }
        let tokens = tokens(text)?;
        if tokens.is_empty() {
            return Err(FilterRefusal::Empty);
        }
        let mut reader = Reader { names: self, working, tokens, at: 0, level: 0 };
        let root = reader.filter()?;
        if let Some(token) = reader.peek() {
            return Err(FilterRefusal::Unexpected(token.text().to_owned()));
        }
        self.written(root).map_err(|limit| match limit {
            Limit::Chars => FilterRefusal::TooLong,
            Limit::Levels => FilterRefusal::TooDeep,
        })
    }

    /// The filter of a tree, when its written form is inside the reader's limits.
    pub(crate) fn written(&self, root: Node) -> Result<Filter, Limit> {
        if levels(&root) > MAX_FILTER_LEVELS {
            return Err(Limit::Levels);
        }
        let text = self.node_text(&root);
        if text.chars().count() > MAX_FILTER_CHARS {
            return Err(Limit::Chars);
        }
        Ok(Filter { root, text })
    }

    fn node_text(&self, node: &Node) -> String {
        let join = |parts: &[Node], sign: &str| {
            parts.iter().map(|part| self.node_text(part)).collect::<Vec<_>>().join(sign)
        };
        // The readers bind names to objects of the model, so each has its name.
        let name = |object: Object| self.typed(object).expect("a filter names objects of the model");
        match node {
            Node::Either(parts) => join(parts, " | "),
            Node::Both(parts) => join(parts, " & "),
            Node::Not(part) => format!("!{}", self.node_text(part)),
            Node::Brackets(part) => format!("({})", self.node_text(part)),
            Node::Orbit(orbit) => orbit_name(*orbit),
            Node::Piece(piece) => name(Object::Piece(*piece)),
            Node::Position(position) => name(Object::Position(*position)),
            Node::Cell(word, cell) => format!("{}({})", word.text(), cell_name(*cell)),
            Node::Layer { home, cell, layer } => {
                format!("{}({}, L{layer})", if *home { "home_layer" } else { "layer" }, cell_name(*cell))
            }
            Node::Set(name) => format!("set(\"{}\")", name.replace('\\', "\\\\").replace('"', "\\\"")),
            Node::Count(counted, comparison, number) => format!("{} {} {number}", counted.text(), comparison.text()),
            Node::State(state) => state.text().to_owned(),
        }
    }

    /// What a filter chooses: for each position, 0 to 177,119, whether it is chosen. It reads nothing but its arguments
    /// and the model, and changes nothing.
    pub fn choose(&self, filter: &Filter, now: &Situation<'_>) -> Result<Vec<bool>, ChoiceRefusal> {
        if now.state.model_id() != self.model_id() {
            return Err(ChoiceRefusal::OtherModel);
        }
        let held = self.held(now.state.labels())?;
        self.chosen(&filter.root, now, &held)
    }

    fn held(&self, labels: &[i32]) -> Result<Held, ChoiceRefusal> {
        let model = &self.exact.model;
        let mut held = Held { piece: vec![NP; NP], solved: vec![true; NP], cells_right: vec![true; NP] };
        for (slot, &label) in labels.iter().enumerate() {
            // A snapshot's labels are a permutation of the slots.
            let (position, label) = (model.slot_piece[slot] as usize, label as usize);
            let piece = model.slot_piece[label] as usize;
            if held.piece[position] == NP && model.orbit_id[piece] == model.orbit_id[position] {
                held.piece[position] = piece;
            } else if held.piece[position] != piece {
                return Err(ChoiceRefusal::SplitPiece);
            }
            held.solved[position] &= label == slot;
            held.cells_right[position] &= label / CELL_SLOTS == slot / CELL_SLOTS;
        }
        Ok(held)
    }

    fn chosen(&self, node: &Node, now: &Situation<'_>, held: &Held) -> Result<Vec<bool>, ChoiceRefusal> {
        let model = &self.exact.model;
        let each = |test: &dyn Fn(usize) -> bool| Ok((0..NP).map(test).collect());
        let steps = |cell: usize, other: usize| {
            let compared = self.kernel.compare_cells(cell as i64, other as i64);
            compared.expect("a filter names cells of the model").steps
        };
        // The places whose Home, not themselves, are chosen: what is chosen at the home of the piece now there.
        let of_homes = |homes: Vec<bool>| held.piece.iter().map(|&piece| homes[piece]).collect::<Vec<bool>>();
        let join = |parts: &[Node], keep: fn(bool, bool) -> bool| {
            let mut parts = parts.iter().map(|part| self.chosen(part, now, held));
            let first = parts.next().unwrap_or_else(|| Ok(vec![false; NP]))?;
            parts.try_fold(first, |all, part| Ok(all.into_iter().zip(part?).map(|(a, b)| keep(a, b)).collect()))
        };
        match node {
            Node::Either(parts) => join(parts, |a, b| a | b),
            Node::Both(parts) => join(parts, |a, b| a & b),
            Node::Not(part) => Ok(self.chosen(part, now, held)?.into_iter().map(|chosen| !chosen).collect()),
            Node::Brackets(part) => self.chosen(part, now, held),
            Node::Orbit(orbit) => each(&|at| model.orbit_id[at] as usize == *orbit),
            Node::Piece(piece) => each(&|at| held.piece[at] == *piece),
            Node::Position(position) => each(&|at| at == *position),
            Node::Cell(CellWord::Cell, cell) => Ok(self.on_cells(|other| other == *cell)),
            Node::Cell(CellWord::HomeCell, cell) => Ok(of_homes(self.on_cells(|other| other == *cell))),
            Node::Cell(CellWord::Adjacent, cell) => Ok(self.on_cells(|other| steps(*cell, other) == 1)),
            Node::Cell(CellWord::CapOf, cell) => each(&|at| model.in_sig(at, *cell)),
            Node::Layer { home, cell, layer } => {
                let layer = self.on_cells(|other| steps(*cell, other) == *layer);
                Ok(if *home { of_homes(layer) } else { layer })
            }
            Node::Set(name) => match now.sets.get(name) {
                None => Err(ChoiceRefusal::NoSuchSet(name.clone())),
                Some(Members::Pieces(pieces)) => Ok(of_homes(listed(pieces, NP)?)),
                Some(Members::Positions(positions)) => listed(positions, NP),
            },
            Node::Count(counted, comparison, number) => {
                // Every count is far below the largest number, so a number that does not fit compares the same.
                let number = number.parse::<usize>().unwrap_or(usize::MAX);
                each(&|at| {
                    let count = match counted {
                        Counted::Stickers => model.hosts(at).len(),
                        Counted::Rank => model.signature(at).len() - 1,
                    };
                    match comparison {
                        Comparison::Equal => count == number,
                        Comparison::NotEqual => count != number,
                        Comparison::Less => count < number,
                        Comparison::Greater => count > number,
                        Comparison::AtMost => count <= number,
                        Comparison::AtLeast => count >= number,
                    }
                })
            }
            Node::State(state) => match state {
                State::All => each(&|_| true),
                State::Nothing => each(&|_| false),
                State::Solved => each(&|at| held.solved[at]),
                State::Unsolved => each(&|at| !held.solved[at]),
                State::PositionCorrect => each(&|at| held.piece[at] == at),
                State::PositionWrong => each(&|at| held.piece[at] != at),
                State::OrientationWrong => each(&|at| held.piece[at] == at && !held.solved[at]),
                State::CellWrong => each(&|at| !held.cells_right[at]),
                State::Active => {
                    let orbits = listed(&[now.working.ok_or(ChoiceRefusal::NoWorkingOrbit)?], ORBITS)?;
                    each(&|at| orbits.get(model.orbit_id[at] as usize) == Some(&true))
                }
                State::Protected => {
                    let orbits = listed(now.protected_orbits, ORBITS)?;
                    each(&|at| orbits.get(model.orbit_id[at] as usize) == Some(&true))
                }
                State::Selected => Ok(of_homes(listed(now.selected.as_slice(), NP)?)),
                State::Buffer => {
                    let orbit = now.working.ok_or(ChoiceRefusal::NoWorkingOrbit)?;
                    listed(&self.kernel.orbit_buffers(orbit).ok_or(ChoiceRefusal::OutOfRange)?, NP)
                }
                State::Preview => listed(now.preview, NP),
            },
        }
    }

    /// The places with a slot on one of these cells.
    fn on_cells(&self, cells: impl Fn(usize) -> bool) -> Vec<bool> {
        let mut chosen = vec![false; NP];
        for cell in (0..POLES).filter(|&cell| cells(cell)) {
            for &place in &self.exact.model.slot_piece[cell * CELL_SLOTS..(cell + 1) * CELL_SLOTS] {
                chosen[place as usize] = true;
            }
        }
        chosen
    }
}

/// The list as a choice among `count` things.
fn listed(ids: &[usize], count: usize) -> Result<Vec<bool>, ChoiceRefusal> {
    let mut chosen = vec![false; count];
    for &id in ids {
        *chosen.get_mut(id).ok_or(ChoiceRefusal::OutOfRange)? = true;
    }
    Ok(chosen)
}
