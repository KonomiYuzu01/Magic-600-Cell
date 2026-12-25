//! Old filter texts (`notation.md`, 4.4). A 0.4 filter is read by 0.4's rules (`core.py`, `Filters`) and each part becomes
//! its equal part in the new words, so that it chooses the same places. Brackets and order stay.

use std::fmt;

use c600_jumble::model::{NP, POLES};
use c600_kernel::ORBITS;

use crate::filter::{
    joined, CellWord, Comparison, Counted, Filter, Limit, Node, State, LAST_LAYER, MAX_FILTER_CHARS, MAX_FILTER_LEVELS,
};
use crate::Names;

/// 0.4's limit of tokens.
const MAX_TOKENS: usize = 512;
/// 0.4's last depth of `shell`.
const LAST_SHELL: usize = 30;

/// Why an old filter is not translated. The program keeps the old text as it is and does not use it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum OldFilterRefusal {
    /// 0.4 does not accept the text either.
    NotOld,
    TooLong,
    TooDeep,
}

impl fmt::Display for OldFilterRefusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            OldFilterRefusal::NotOld => "0.4 does not read this filter",
            OldFilterRefusal::TooLong => "in the new words the filter is longer than 2,048 characters",
            OldFilterRefusal::TooDeep => "in the new words the filter is nested too deeply",
        })
    }
}

impl std::error::Error for OldFilterRefusal {}

impl Names {
    /// Translates a 0.4 filter text. [`Filter::text`] is its new spelling.
    pub fn translate_filter(&self, text: &str) -> Result<Filter, OldFilterRefusal> {
        let root = old_tokens(text).and_then(|tokens| {
            let mut reader = OldReader { tokens, at: 0, level: 0 };
            reader.filter().filter(|_| reader.at == reader.tokens.len())
        });
        self.written(root.ok_or(OldFilterRefusal::NotOld)?).map_err(|limit| match limit {
            Limit::Chars => OldFilterRefusal::TooLong,
            Limit::Levels => OldFilterRefusal::TooDeep,
        })
    }

    /// Translates the filters of an old list of rules. The first rule that fits decides there, so the list is
    /// translated whole or not at all; a refusal comes with the index of its rule.
    pub fn translate_rules(&self, texts: &[&str]) -> Result<Vec<Filter>, (usize, OldFilterRefusal)> {
        let translated = |(at, text): (usize, &&str)| self.translate_filter(text).map_err(|refusal| (at, refusal));
        texts.iter().enumerate().map(translated).collect()
    }
}

/// What Python's `\s` and `rstrip` take as a space.
fn is_space(c: char) -> bool {
    c.is_whitespace() || ('\x1c'..='\x1f').contains(&c)
}

/// 0.4's tokens in small letters, except that the original stands beside each: a set's name keeps its capitals.
fn old_tokens(text: &str) -> Option<Vec<(&str, String)>> {
    if text.chars().nth(MAX_FILTER_CHARS).is_some() {
        return None;
    }
    let (mut tokens, mut rest) = (Vec::new(), text.trim_end_matches(is_space));
    while !rest.is_empty() {
        rest = rest.trim_start_matches(is_space);
        let run = |inside: fn(char) -> bool| rest.find(|c: char| !inside(c)).unwrap_or(rest.len());
        let length = match rest.chars().next()? {
            '>' | '<' | '!' if rest[1..].starts_with('=') => 2,
            '(' | ')' | '&' | '|' | '!' | '<' | '>' | '=' | ',' => 1,
            '0'..='9' => run(|c| c.is_ascii_digit()),
            'a'..='z' | 'A'..='Z' | '_' => run(|c| c.is_ascii_alphanumeric() || c == '_'),
            _ => return None,
        };
        tokens.push((&rest[..length], rest[..length].to_ascii_lowercase()));
        rest = &rest[length..];
    }
    (tokens.len() <= MAX_TOKENS).then_some(tokens)
}

/// Python's `int` of a token, in decimal without leading zeros: digits, with single underscores between them.
fn integer(text: &str) -> Option<String> {
    let groups: Vec<&str> = text.split('_').collect();
    if groups.iter().any(|group| group.is_empty() || !group.bytes().all(|b| b.is_ascii_digit())) {
        return None;
    }
    let digits = groups.concat();
    let number = digits.trim_start_matches('0');
    Some(if number.is_empty() { "0".to_owned() } else { number.to_owned() })
}

/// An integer that is compared with small ones only; a larger one than fits stays larger than all of them.
fn small(number: &str) -> usize {
    number.parse().unwrap_or(usize::MAX)
}

/// The number after an optional first letter.
fn after(token: &str, letters: &[char]) -> Option<usize> {
    integer(token.strip_prefix(letters).unwrap_or(token)).map(|number| small(&number))
}

/// The cell that `token` names in the brackets of the old word `word`, for the old words that count cells from 0. The
/// translation and the hint for an old word both ask here, so that no hint is given for a cell that 0.4 refuses.
pub(crate) fn cell_from_zero(word: &str, token: &str) -> Option<usize> {
    let letters: &[char] = match word {
        "cap" | "shell" => &['c'],
        "home" | "home_has" | "current" | "current_has" => &['c', 'p'],
        _ => return None,
    };
    after(&token.to_ascii_lowercase(), letters).filter(|&cell| cell < POLES)
}

/// The number of `c13` or `l2`, where 0.4 asks for the letter and plain digits.
fn strictly(token: &str, letter: char) -> Option<usize> {
    let digits = token.strip_prefix(letter)?;
    (!digits.contains('_')).then(|| integer(digits)).flatten().map(|number| small(&number))
}

/// The cell that `token` names where 0.4 counts from 1.
fn cell_from_one(token: &str) -> Option<usize> {
    strictly(token, 'c')?.checked_sub(1).filter(|&cell| cell < POLES)
}

struct OldReader<'t> {
    tokens: Vec<(&'t str, String)>,
    at: usize,
    level: usize,
}

/// `None` stands for every way in which 0.4 refuses a text.
impl OldReader<'_> {
    fn next(&mut self) -> Option<String> {
        let (_, small) = self.tokens.get(self.at)?;
        self.at += 1;
        Some(small.clone())
    }

    fn expect(&mut self, wanted: &str) -> Option<()> {
        (self.next()? == wanted).then_some(())
    }

    fn take(&mut self, sign: &str, word: &str) -> bool {
        let taken = self.tokens.get(self.at).is_some_and(|(_, small)| small == sign || small == word);
        self.at += usize::from(taken);
        taken
    }

    fn filter(&mut self) -> Option<Node> {
        let mut parts = vec![self.both()?];
        while self.take("|", "or") {
            parts.push(self.both()?);
        }
        Some(joined(parts, Node::Either))
    }

    fn both(&mut self) -> Option<Node> {
        let mut parts = vec![self.test()?];
        while self.take("&", "and") {
            parts.push(self.test()?);
        }
        Some(joined(parts, Node::Both))
    }

    fn test(&mut self) -> Option<Node> {
        self.level += 1;
        if self.level > MAX_FILTER_LEVELS {
            return None;
        }
        let node = if self.take("!", "not") {
            Node::Not(Box::new(self.test()?))
        } else if self.take("(", "(") {
            let inside = self.filter()?;
            self.expect(")")?;
            Node::Brackets(Box::new(inside))
        } else {
            self.atom()?
        };
        self.level -= 1;
        Some(node)
    }

    /// The one argument of a word, in its brackets.
    fn argument(&mut self) -> Option<String> {
        self.expect("(")?;
        let argument = self.next()?;
        self.expect(")")?;
        Some(argument)
    }

    fn atom(&mut self) -> Option<Node> {
        let word = self.next()?;
        if let Some(orbit) = strictly(&word, 'o') {
            return Some(if orbit < ORBITS { Node::Orbit(orbit) } else { Node::State(State::Nothing) });
        }
        Some(match word.as_str() {
            "rank" | "stickers" | "orbit" => {
                let (sign, value) = (self.next()?, self.next()?);
                let (comparison, value) = (Comparison::read(&sign)?, integer(value.strip_prefix('o').unwrap_or(&value))?);
                match Counted::read(&word) {
                    Some(counted) => Node::Count(counted, comparison, value),
                    None => orbits(comparison, small(&value)),
                }
            }
            "set" => {
                self.expect("(")?;
                let name = self.tokens.get(self.at)?.0.to_owned();
                self.at += 1;
                self.expect(")")?;
                Node::Set(name)
            }
            "cap" => Node::Cell(CellWord::CapOf, cell_from_zero(&word, &self.argument()?)?),
            "shell" => {
                self.expect("(")?;
                let cell = cell_from_zero(&word, &self.next()?)?;
                self.expect(",")?;
                let depth = after(&self.next()?, &[])?;
                self.expect(")")?;
                match depth {
                    0..=LAST_LAYER => Node::Layer { home: false, cell, layer: depth },
                    0..=LAST_SHELL => Node::State(State::Nothing),
                    _ => return None,
                }
            }
            "home" | "home_has" => Node::Cell(CellWord::HomeCell, cell_from_zero(&word, &self.argument()?)?),
            "current" | "current_has" => Node::Cell(CellWord::Cell, cell_from_zero(&word, &self.argument()?)?),
            "piece" | "position" => match after(&self.argument()?, &['c', 'p'])? {
                NP.. => Node::State(State::Nothing),
                id if word == "piece" => Node::Piece(id),
                id => Node::Position(id),
            },
            // 0.4 counts these cells from 1.
            "color" | "cell" | "adjacent" => {
                let cell = cell_from_one(&self.argument()?)?;
                let word = if word == "color" { CellWord::HomeCell } else { CellWord::read(&word)? };
                Node::Cell(word, cell)
            }
            "layer" | "home_layer" => {
                self.expect("(")?;
                let cell = cell_from_one(&self.next()?)?;
                self.expect(",")?;
                let layer = strictly(&self.next()?, 'l').filter(|&layer| layer <= LAST_LAYER)?;
                self.expect(")")?;
                Node::Layer { home: word == "home_layer", cell, layer }
            }
            "everything" => Node::State(State::All),
            "nothing" => Node::State(State::Nothing),
            "preview_support" => Node::State(State::Preview),
            "color_wrong" => Node::State(State::CellWrong),
            // The new word for `color_wrong` is no word of 0.4.
            "cell_wrong" => return None,
            _ => Node::State(State::read(&word)?),
        })
    }
}

/// A comparison of orbits as the orbits themselves. 0.4 gives the 600 centres the orbit −1; they are the places with rank
/// 0. The shorter of the two lists is written, and the list of the chosen ones when both are as long.
fn orbits(comparison: Comparison, value: usize) -> Node {
    // Here the centres count as 0 and each orbit one more than its number.
    let value = value.saturating_add(1);
    let fits = |orbit: &usize| match comparison {
        Comparison::Equal => *orbit == value,
        Comparison::NotEqual => *orbit != value,
        Comparison::Less => *orbit < value,
        Comparison::Greater => *orbit > value,
        Comparison::AtMost => *orbit <= value,
        Comparison::AtLeast => *orbit >= value,
    };
    let (chosen, left): (Vec<usize>, Vec<usize>) = (0..=ORBITS).partition(fits);
    let part = |orbit: usize| match orbit.checked_sub(1) {
        None => Node::Count(Counted::Rank, Comparison::Equal, "0".to_owned()),
        Some(orbit) => Node::Orbit(orbit),
    };
    let list = |orbits: Vec<usize>| match joined(orbits.into_iter().map(part).collect(), Node::Either) {
        several @ Node::Either(_) => Node::Brackets(Box::new(several)),
        one => one,
    };
    if chosen.is_empty() {
        Node::State(State::Nothing)
    } else if left.is_empty() {
        Node::State(State::All)
    } else if left.len() < chosen.len() {
        Node::Not(Box::new(list(left)))
    } else {
        list(chosen)
    }
}
