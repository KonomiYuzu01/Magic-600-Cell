//! GLSL in a stage module (owner, 31 December 2026; RPI.68, RPI.70): `stage vertex name ops n overdraw n glsl;` and then
//! GLSL to the end of the file.
//!
//! The text is a way to write a stage and no shader text for a device: it is parsed here and lowered to the same IR as a
//! stage in 600 Cell Script, so the stage checker, the declared costs, the ceilings, the CPU reference and the one HLSL
//! generator hold for it unchanged. No byte of the text reaches a compiler of the graphics card.
//!
//! What it reads, in the meaning of GLSL ES 3.00 where nothing else is said:
//!
//! - `float`, `bool`, `vec2` to `vec4` and `mat2` to `mat4` (columns first), with constructors, swizzles and an index that
//!   is a fixed number; `int` for constants and loop counters. An `int` becomes a `float` where one is needed;
//! - functions with a value, `const` at the top, declarations (without a value: 0), assignments, `if`, `return`, and
//!   `for (int i = a; i < b; ++i)` with fixed bounds;
//! - the operators on them and the functions of [`functions`];
//! - `main` as the entry. A vertex stage's takes the point as a `vec4` and the time as `float t`; a fragment stage's takes
//!   the place as a `vec3`, `float class`, `float shade` and `float t`. Each may be left out, and both return a `vec3`;
//! - `exclude(v, r)` in a vertex stage: no point where `abs(v) <= r`, as in 600 Cell Script.
//!
//! A number is the binary32 value nearest to it. What is fixed is computed here, in binary32; a sum with 0 and a product
//! with 0 or 1 are not computed; what nothing reads is left out. `floor`, `atan`, `pow` and the others that the operation
//! table lacks are written with it ([`Low::builtin`]).

use std::collections::{BTreeMap, BTreeSet};

use c600_ir::{Callee, Expr, FnKind, Function, Lit, Param, Prim, QTy, StageKind, StageOp, Ty};

use crate::ast::{Loc, Trivia, TriviaKind};
use crate::lex::{Kind, Token};
use crate::Span;

/// The GLSL text of a stage module and what was read of it.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Glsl {
    /// Everything after the header's `glsl;`.
    pub text: String,
    unit: Unit,
}

impl Glsl {
    /// The text of a stage that could not be read: its header stands, and nothing more is known of it.
    pub(crate) fn unread(text: &str, end: Span) -> Glsl {
        Glsl { text: text.to_owned(), unit: Unit { consts: Vec::new(), functions: Vec::new(), end: Loc(end) } }
    }

    /// The functions of the text in its order. The stage gives out `main` and nothing else (RPI.68).
    pub fn functions(&self) -> impl Iterator<Item = FunctionAt<'_>> {
        self.unit.functions.iter().map(|f| FunctionAt {
            name: &f.name.text,
            name_span: f.name.loc.0,
            span: f.loc.0,
            exported: f.name.text == "main",
        })
    }
}

/// A function of a text in GLSL and its places in the file.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct FunctionAt<'a> {
    pub name: &'a str,
    pub name_span: Span,
    pub span: Span,
    pub exported: bool,
}

/// A refusal of the text, at a place in the file.
#[derive(Clone, Debug)]
pub(crate) struct Refusal {
    pub span: Span,
    pub message: String,
}

type R<T> = Result<T, Refusal>;

fn refuse<T>(span: Span, message: impl Into<String>) -> R<T> {
    Err(Refusal { span, message: message.into() })
}

/// The deepest nesting of blocks and expressions that is read.
const DEPTH: usize = 48;
/// The most operators, parts such as `.xy` and indices in the expressions of one statement, over all its brackets. Each
/// can nest the tree by one, and the walks over the tree run on the stack of a host's worker.
const TERMS: usize = 256;
/// The most blocks and early returns that may be open at one place of a function.
const WAYS: usize = 32;
/// The most operations that a function may write before what nothing reads is left out, and the most that may be left.
/// Both are far above the checker's ceiling and only bound the work and the stack.
const WRITTEN: usize = 2048;
const LEFT: usize = 320;
/// How deep operations that are read once are written into each other; past it they get names, so that no later walk
/// nests deeper.
const INLINE: usize = 12;
/// Whole numbers up to here are exact in binary32.
const WHOLE: i64 = 1 << 24;

// ----- tokens -----

const PUNCT2: [&str; 13] = ["==", "!=", "<=", ">=", "&&", "||", "^^", "+=", "-=", "*=", "/=", "++", "--"];
const PUNCT1: &[u8] = b"+-*/%<>=!?:(){}[],;.";

/// The tokens of the GLSL text that starts at `at`, up to the end of the file, and its comments and whitespace.
pub(crate) fn lex(source: &str, at: Span, tokens: &mut Vec<Token>, trivia: &mut Vec<Trivia>) {
    let b = source.as_bytes();
    let (mut i, mut line, mut column) = (at.start, at.line, at.column);
    while i < b.len() {
        let rest = &source[i..];
        let blank = rest.len() - rest.trim_start_matches([' ', '\t', '\n']).len();
        let comment = match () {
            _ if rest.starts_with("//") => rest.find('\n').unwrap_or(rest.len()),
            _ if rest.starts_with("/*") => rest[2..].find("*/").map_or(0, |n| n + 4),
            _ => 0,
        };
        let (kind, length) = match () {
            _ if blank > 0 => (None, blank),
            _ if comment > 0 => (None, comment),
            _ => scan(rest),
        };
        let span = Span { start: i, end: i + length, line, column };
        match kind {
            Some(kind) => tokens.push(Token { kind, text: rest[..length].to_owned(), span }),
            None => {
                let kind = if blank > 0 { TriviaKind::Whitespace } else { TriviaKind::Comment };
                trivia.push(Trivia { kind, span });
            }
        }
        let text = &rest[..length];
        line += text.matches('\n').count();
        column = match text.rfind('\n') {
            Some(n) => text[n + 1..].chars().count() + 1,
            None => column + text.chars().count(),
        };
        i += length;
    }
    tokens.push(Token { kind: Kind::Eof, text: String::new(), span: Span { start: i, end: i, line, column } });
}

fn scan(s: &str) -> (Option<Kind>, usize) {
    let b = s.as_bytes();
    let digits = |from: usize| from + b[from.min(b.len())..].iter().take_while(|c| c.is_ascii_digit()).count();
    let word = |from: usize| {
        from + b[from..].iter().take_while(|c| c.is_ascii_alphanumeric() || **c == b'_').count()
    };
    if b[0].is_ascii_digit() || (b[0] == b'.' && b.get(1).is_some_and(u8::is_ascii_digit)) {
        let whole = digits(0);
        let mut end = whole;
        if b.get(end) == Some(&b'.') {
            end = digits(end + 1);
        }
        if matches!(b.get(end), Some(b'e' | b'E')) {
            let sign = usize::from(matches!(b.get(end + 1), Some(b'+' | b'-')));
            let exponent = digits(end + 1 + sign);
            end = if exponent > end + 1 + sign { exponent } else { end };
        }
        // A suffix belongs to the number, so that a wrong one is named with it.
        let all = word(end);
        return (Some(if all == whole { Kind::Int } else { Kind::BadNumber }), all);
    }
    if b[0].is_ascii_alphabetic() || b[0] == b'_' {
        return (Some(Kind::Id), word(0));
    }
    if PUNCT2.iter().any(|p| s.starts_with(p)) {
        return (Some(Kind::Punct), 2);
    }
    if PUNCT1.contains(&b[0]) {
        return (Some(Kind::Punct), 1);
    }
    (Some(Kind::Bad), s.chars().next().map_or(1, char::len_utf8))
}

// ----- the parsed text -----

#[derive(Clone, Debug, PartialEq, Eq)]
struct Id {
    text: String,
    loc: Loc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Unit {
    consts: Vec<Stm>,
    functions: Vec<Func>,
    /// The end of the text, where a missing `main` is told.
    end: Loc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Func {
    result: G,
    name: Id,
    params: Vec<(G, Id)>,
    body: Vec<Stm>,
    /// The function's closing brace.
    end: Loc,
    loc: Loc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum Stm {
    Decl { ty: G, constant: bool, vars: Vec<(Id, Option<Ex>)> },
    /// `target = value`, or with an operator before the `=`.
    Set { target: Ex, op: Option<Op>, value: Ex, loc: Loc },
    Call(Ex),
    If { cond: Ex, then: Vec<Stm>, els: Vec<Stm>, loc: Loc },
    For { counter: Id, from: Ex, test: (Op, Ex), step: (Op, Ex), body: Vec<Stm>, loc: Loc },
    Block(Vec<Stm>),
    Return(Option<Ex>, Loc),
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Op {
    Add,
    Sub,
    Mul,
    Div,
    Mod,
    Less,
    More,
    LessEq,
    MoreEq,
    Equal,
    Differ,
    And,
    Or,
    Xor,
}

impl Op {
    fn text(self) -> &'static str {
        match self {
            Op::Add => "+",
            Op::Sub => "-",
            Op::Mul => "*",
            Op::Div => "/",
            Op::Mod => "%",
            Op::Less => "<",
            Op::More => ">",
            Op::LessEq => "<=",
            Op::MoreEq => ">=",
            Op::Equal => "==",
            Op::Differ => "!=",
            Op::And => "&&",
            Op::Or => "||",
            Op::Xor => "^^",
        }
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
struct Ex {
    kind: ExKind,
    loc: Loc,
}

#[derive(Clone, Debug, PartialEq, Eq)]
enum ExKind {
    Float(String),
    Int(String),
    Bool(bool),
    Name(String),
    Call(Id, Vec<Ex>),
    Minus(Box<Ex>),
    Not(Box<Ex>),
    Bin(Op, Box<Ex>, Box<Ex>),
    Pick(Box<Ex>, Box<Ex>, Box<Ex>),
    Member(Box<Ex>, Id),
    Index(Box<Ex>, Box<Ex>),
}

/// A type of the text.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum G {
    Float,
    Int,
    Bool,
    Vec(usize),
    /// Columns first, `n` columns of `n`.
    Mat(usize),
}

impl G {
    fn named(name: &str) -> Option<G> {
        Some(match name {
            "float" => G::Float,
            "int" => G::Int,
            "bool" => G::Bool,
            "vec2" => G::Vec(2),
            "vec3" => G::Vec(3),
            "vec4" => G::Vec(4),
            "mat2" | "mat2x2" => G::Mat(2),
            "mat3" | "mat3x3" => G::Mat(3),
            "mat4" | "mat4x4" => G::Mat(4),
            _ => return None,
        })
    }

    fn size(self) -> usize {
        match self {
            G::Float | G::Int | G::Bool => 1,
            G::Vec(n) => n,
            G::Mat(n) => n * n,
        }
    }

    fn text(self) -> String {
        match self {
            G::Float => "float".into(),
            G::Int => "int".into(),
            G::Bool => "bool".into(),
            G::Vec(n) => format!("vec{n}"),
            G::Mat(n) => format!("mat{n}"),
        }
    }

    /// Whether every part of it is a binary32 number.
    fn numbers(self) -> bool {
        matches!(self, G::Float | G::Vec(_) | G::Mat(_))
    }
}

/// Why a word of GLSL has no place in a stage, for the ones that people try.
fn not_here(word: &str) -> Option<&'static str> {
    Some(match word {
        "uniform" | "varying" | "attribute" | "in" | "out" | "inout" | "layout" | "flat" => {
            "a stage takes its inputs as parameters of `main` and returns its value: nothing is declared `in`, `out` or \
             `uniform`"
        }
        "while" | "do" => "a loop has a fixed number of rounds: write `for (int i = 0; i < 8; ++i)`",
        "break" | "continue" => "a loop runs all its rounds: use an `if` around what a round shall not do",
        "switch" | "case" | "default" => "there is no `switch`: use `if` and `else`",
        "discard" => "a colour stage draws every pixel of the piece, so there is no `discard`",
        "struct" => "there are no structs: use `float`, `vec2`, `vec3`, `vec4` and matrices",
        "precision" | "highp" | "mediump" | "lowp" => "every number has 32 bits: leave the precision out",
        "void" => "a function returns a value: only `exclude` stands alone",
        "sampler2D" | "samplerCube" | "sampler3D" | "texture" | "texture2D" | "texelFetch" | "textureLod" => {
            "a stage reads no picture"
        }
        "uint" | "ivec2" | "ivec3" | "ivec4" | "uvec2" | "uvec3" | "uvec4" | "bvec2" | "bvec3" | "bvec4" | "double" => {
            "the types are `float`, `int`, `bool`, `vec2` to `vec4` and `mat2` to `mat4`"
        }
        "dFdx" | "dFdy" | "fwidth" => "a stage does not see the pixels beside its own",
        "gl_Position" => "a map returns the place as a `vec3` from `main`",
        "gl_FragColor" => "a colour stage returns the colour as a `vec3` from `main`",
        "gl_FragCoord" => "a colour stage gets the place in the picture as the `vec3` of `main`",
        "iTime" => "the time is the parameter `float t` of `main`",
        _ => return None,
    })
}

// ----- the parser -----

struct Parser<'t> {
    tokens: &'t [Token],
    pos: usize,
    depth: usize,
    /// The operators of the statement that is read, so far.
    terms: usize,
}

/// Reads the GLSL text, whose tokens end with the end of the file.
pub(crate) fn parse(text: &str, tokens: &[Token]) -> R<Glsl> {
    let mut p = Parser { tokens, pos: 0, depth: 0, terms: 0 };
    let mut unit = Unit { consts: Vec::new(), functions: Vec::new(), end: Loc(tokens[tokens.len() - 1].span) };
    while p.tok().kind != Kind::Eof {
        if p.accept(";") {
            continue;
        }
        if p.at("const") {
            p.terms = 0;
            let stm = p.simple()?;
            p.expect(";")?;
            unit.consts.push(stm);
            continue;
        }
        let start = p.tok().span;
        let result = p.ty()?;
        let name = p.name()?;
        if !p.at("(") {
            return refuse(
                p.tok().span,
                format!("`{}` stands outside every function: only a `const` or a function does", name.text),
            );
        }
        let (params, body) = (p.params()?, p.block()?);
        let end = p.tokens[p.pos - 1].span;
        let loc = Loc(Span { end: end.end, ..start });
        unit.functions.push(Func { result, name, params, body, end: Loc(end), loc });
    }
    Ok(Glsl { text: text.to_owned(), unit })
}

impl Parser<'_> {
    fn tok(&self) -> &Token {
        &self.tokens[self.pos]
    }

    fn at(&self, text: &str) -> bool {
        let t = self.tok();
        matches!(t.kind, Kind::Id | Kind::Punct) && t.text == text
    }

    fn take(&mut self) -> Token {
        let t = self.tok().clone();
        if t.kind != Kind::Eof {
            self.pos += 1;
        }
        t
    }

    fn accept(&mut self, text: &str) -> bool {
        let here = self.at(text);
        if here {
            self.pos += 1;
        }
        here
    }

    fn since(&self, start: Span) -> Loc {
        let end = self.tokens[self.pos.saturating_sub(1)].span.end;
        Loc(Span { end: end.max(start.start), ..start })
    }

    fn wrong<T>(&self, expected: &str) -> R<T> {
        let t = self.tok();
        let why = match t.kind {
            Kind::Eof => format!("the text ends here; {expected}"),
            _ if t.text == "#" => {
                "there is no preprocessor: write `const float NAME = 1.0;` in place of a `#define`".into()
            }
            _ if t.text == "/" && self.tokens.get(self.pos + 1).is_some_and(|n| n.text == "*") => {
                "this comment does not end: a `*/` is missing".into()
            }
            _ => match not_here(&t.text) {
                Some(why) => why.into(),
                None => format!("unexpected `{}`; {expected}", t.text),
            },
        };
        refuse(t.span, why)
    }

    fn expect(&mut self, text: &str) -> R<()> {
        if self.accept(text) {
            return Ok(());
        }
        self.wrong(&format!("expected `{text}`"))
    }

    fn name(&mut self) -> R<Id> {
        if self.tok().kind != Kind::Id || not_here(&self.tok().text).is_some() {
            return self.wrong("expected a name");
        }
        let t = self.take();
        let used = matches!(t.text.as_str(), "if" | "else" | "for" | "return" | "const" | "true" | "false");
        if used || G::named(&t.text).is_some() || t.text.starts_with("gl_") {
            return refuse(t.span, format!("`{}` is a word of the language and names nothing else", t.text));
        }
        Ok(Id { text: t.text, loc: Loc(t.span) })
    }

    fn ty(&mut self) -> R<G> {
        match G::named(&self.tok().text) {
            Some(ty) if self.tok().kind == Kind::Id => {
                self.pos += 1;
                Ok(ty)
            }
            _ => self.wrong("expected a type such as `float` or `vec3`"),
        }
    }

    fn params(&mut self) -> R<Vec<(G, Id)>> {
        self.expect("(")?;
        let mut out: Vec<(G, Id)> = Vec::new();
        if self.at("void") && self.tokens.get(self.pos + 1).is_some_and(|t| t.text == ")") {
            self.pos += 1;
        }
        while !self.accept(")") {
            if !out.is_empty() {
                self.expect(",")?;
            }
            while self.accept("in") || self.accept("const") {}
            if self.at("out") || self.at("inout") {
                return refuse(self.tok().span, "a function gives back one value: return a vector in place of an `out`");
            }
            let (ty, name) = (self.ty()?, self.name()?);
            if out.iter().any(|(_, other)| other.text == name.text) {
                return refuse(name.loc.0, format!("two parameters have the name `{}`", name.text));
            }
            out.push((ty, name));
        }
        Ok(out)
    }

    /// Runs `read` one level deeper.
    fn deeper<T>(&mut self, read: impl FnOnce(&mut Self) -> R<T>) -> R<T> {
        if self.depth == DEPTH {
            return refuse(self.tok().span, format!("this is nested more than {DEPTH} deep"));
        }
        self.depth += 1;
        let out = read(self);
        self.depth -= 1;
        out
    }

    fn block(&mut self) -> R<Vec<Stm>> {
        self.expect("{")?;
        let mut out = Vec::new();
        while !self.accept("}") {
            if !self.accept(";") {
                out.push(self.deeper(Self::stm)?);
            }
        }
        Ok(out)
    }

    /// The body of an `if` or a `for`: a block, or one statement.
    fn body(&mut self) -> R<Vec<Stm>> {
        if self.at("{") {
            return self.block();
        }
        if self.accept(";") {
            return Ok(Vec::new());
        }
        Ok(vec![self.deeper(Self::stm)?])
    }

    fn stm(&mut self) -> R<Stm> {
        let start = self.tok().span;
        self.terms = 0;
        if self.at("{") {
            return Ok(Stm::Block(self.block()?));
        }
        if self.accept("if") {
            self.expect("(")?;
            let cond = self.ex()?;
            self.expect(")")?;
            let loc = self.since(start);
            let then = self.body()?;
            let els = if self.accept("else") { self.body()? } else { Vec::new() };
            return Ok(Stm::If { cond, then, els, loc });
        }
        if self.accept("for") {
            return self.round(start);
        }
        let stm = if self.accept("return") {
            let value = if self.at(";") { None } else { Some(self.ex()?) };
            Stm::Return(value, self.since(start))
        } else {
            self.simple()?
        };
        self.expect(";")?;
        Ok(stm)
    }

    /// `for (int i = a; i < b; ++i) body`.
    fn round(&mut self, start: Span) -> R<Stm> {
        const FORM: &str = "a loop is written `for (int i = 0; i < 8; ++i)`";
        self.expect("(")?;
        if !self.accept("int") {
            return refuse(self.tok().span, FORM);
        }
        let counter = self.name()?;
        self.expect("=")?;
        let from = self.ex()?;
        self.expect(";")?;
        let test = self.ex()?;
        let is_counter = |e: &Ex| matches!(&e.kind, ExKind::Name(n) if *n == counter.text);
        let test = match test.kind {
            ExKind::Bin(op @ (Op::Less | Op::LessEq | Op::More | Op::MoreEq | Op::Differ), a, b) if is_counter(&a) => {
                (op, *b)
            }
            _ => return refuse(test.loc.0, format!("{FORM}: here the counter is compared with a number")),
        };
        self.expect(";")?;
        let place = self.tok().span;
        let step = match self.simple()? {
            Stm::Set { target, op: Some(op @ (Op::Add | Op::Sub)), value, .. } if is_counter(&target) => (op, value),
            _ => return refuse(place, format!("{FORM}: here the counter goes up or down by a number")),
        };
        self.expect(")")?;
        let loc = self.since(start);
        Ok(Stm::For { counter, from, test, step, body: self.body()?, loc })
    }

    /// A declaration, an assignment or a call.
    fn simple(&mut self) -> R<Stm> {
        let start = self.tok().span;
        let constant = self.accept("const");
        // `vec3(1.0).x` is an expression and `vec3 a` a declaration.
        let declares = G::named(&self.tok().text).is_some()
            && self.tokens.get(self.pos + 1).is_some_and(|t| t.kind == Kind::Id || t.text == "[");
        if constant || declares {
            let ty = self.ty()?;
            let mut vars = Vec::new();
            loop {
                let name = self.name()?;
                if self.at("[") {
                    return refuse(self.tok().span, "there are no arrays: use vectors and matrices");
                }
                let value = if self.accept("=") { Some(self.ex()?) } else { None };
                if constant && value.is_none() {
                    return refuse(name.loc.0, format!("the constant `{}` has no value", name.text));
                }
                vars.push((name, value));
                if !self.accept(",") {
                    return Ok(Stm::Decl { ty, constant, vars });
                }
            }
        }
        let one = |loc: Loc| Ex { kind: ExKind::Int("1".into()), loc };
        for (sign, op) in [("++", Op::Add), ("--", Op::Sub)] {
            if self.accept(sign) {
                let target = self.postfix()?;
                let loc = self.since(start);
                return Ok(Stm::Set { target, op: Some(op), value: one(loc), loc });
            }
        }
        let target = self.ex()?;
        for (sign, op) in [("++", Op::Add), ("--", Op::Sub)] {
            if self.accept(sign) {
                let loc = self.since(start);
                return Ok(Stm::Set { target, op: Some(op), value: one(loc), loc });
            }
        }
        for (sign, op) in
            [("=", None), ("+=", Some(Op::Add)), ("-=", Some(Op::Sub)), ("*=", Some(Op::Mul)), ("/=", Some(Op::Div))]
        {
            if self.accept(sign) {
                let value = self.ex()?;
                return Ok(Stm::Set { target, op, value, loc: self.since(start) });
            }
        }
        match target.kind {
            ExKind::Call(..) => Ok(Stm::Call(target)),
            _ => self.wrong("expected `=` after what is set"),
        }
    }

    fn ex(&mut self) -> R<Ex> {
        self.deeper(|p| {
            let start = p.tok().span;
            let cond = p.binary(0)?;
            if !p.accept("?") {
                return Ok(cond);
            }
            let then = p.ex()?;
            p.expect(":")?;
            let els = p.ex()?;
            let kind = ExKind::Pick(Box::new(cond), Box::new(then), Box::new(els));
            Ok(Ex { kind, loc: p.since(start) })
        })
    }

    /// The operators of `level` and of the levels after it, which bind tighter.
    fn binary(&mut self, level: usize) -> R<Ex> {
        const LEVELS: [&[(&str, Op)]; 7] = [
            &[("||", Op::Or)],
            &[("^^", Op::Xor)],
            &[("&&", Op::And)],
            &[("==", Op::Equal), ("!=", Op::Differ)],
            &[("<", Op::Less), (">", Op::More), ("<=", Op::LessEq), (">=", Op::MoreEq)],
            &[("+", Op::Add), ("-", Op::Sub)],
            &[("*", Op::Mul), ("/", Op::Div), ("%", Op::Mod)],
        ];
        let Some(here) = LEVELS.get(level) else { return self.unary() };
        let start = self.tok().span;
        let mut left = self.binary(level + 1)?;
        while let Some((_, op)) = here.iter().find(|(text, _)| self.at(text)) {
            self.pos += 1;
            let right = self.binary(level + 1)?;
            left = self.over(ExKind::Bin(*op, Box::new(left), Box::new(right)), start)?;
        }
        Ok(left)
    }

    fn unary(&mut self) -> R<Ex> {
        let start = self.tok().span;
        if self.accept("+") {
            return self.deeper(Self::unary);
        }
        let make: Option<fn(Box<Ex>) -> ExKind> = match () {
            _ if self.accept("-") => Some(ExKind::Minus),
            _ if self.accept("!") => Some(ExKind::Not),
            _ => None,
        };
        let Some(make) = make else { return self.postfix() };
        let value = self.deeper(Self::unary)?;
        self.over(make(Box::new(value)), start)
    }

    /// An expression that stands on another one. Each makes the tree deeper by one, whatever brackets lie between, so
    /// they are counted here and nowhere else ([`TERMS`]).
    fn over(&mut self, kind: ExKind, start: Span) -> R<Ex> {
        self.terms += 1;
        if self.terms > TERMS {
            let why = format!("this statement has more than {TERMS} operators and parts: give parts of it names");
            return refuse(self.tok().span, why);
        }
        Ok(Ex { kind, loc: self.since(start) })
    }

    fn postfix(&mut self) -> R<Ex> {
        let start = self.tok().span;
        let mut value = self.atom()?;
        loop {
            let kind = if self.accept(".") {
                if self.tok().kind != Kind::Id {
                    return self.wrong("expected parts such as `.xy`");
                }
                let t = self.take();
                ExKind::Member(Box::new(value), Id { text: t.text, loc: Loc(t.span) })
            } else if self.accept("[") {
                let index = self.ex()?;
                self.expect("]")?;
                ExKind::Index(Box::new(value), Box::new(index))
            } else {
                return Ok(value);
            };
            value = self.over(kind, start)?;
        }
    }

    fn atom(&mut self) -> R<Ex> {
        let t = self.tok().clone();
        let loc = Loc(t.span);
        if self.accept("(") {
            let mut inner = self.ex()?;
            self.expect(")")?;
            inner.loc = self.since(t.span);
            return Ok(inner);
        }
        let kind = match t.kind {
            Kind::Int => ExKind::Int(t.text),
            Kind::BadNumber => ExKind::Float(t.text),
            Kind::Id if t.text == "true" || t.text == "false" => ExKind::Bool(t.text == "true"),
            Kind::Id => {
                let called = self.tokens.get(self.pos + 1).is_some_and(|n| n.text == "(");
                if !called {
                    ExKind::Name(self.name()?.text)
                } else if let Some(why) = not_here(&t.text) {
                    return refuse(t.span, why);
                } else {
                    self.pos += 2;
                    let mut args = Vec::new();
                    while !self.accept(")") {
                        if !args.is_empty() {
                            self.expect(",")?;
                        }
                        args.push(self.ex()?);
                    }
                    return Ok(Ex { kind: ExKind::Call(Id { text: t.text, loc }, args), loc: self.since(t.span) });
                }
            }
            _ => return self.wrong("expected a value"),
        };
        if t.kind != Kind::Id {
            self.pos += 1;
        } else if matches!(kind, ExKind::Bool(_)) {
            self.pos += 1;
        }
        Ok(Ex { kind, loc })
    }
}

// ----- values while the text is lowered -----

/// One number or truth value: fixed, or a name of the function being written, or a part of a named record.
#[derive(Clone, Debug)]
enum At {
    F(f32),
    B(bool),
    Var(String),
    Part(String, String),
}

impl PartialEq for At {
    fn eq(&self, other: &At) -> bool {
        match (self, other) {
            (At::F(a), At::F(b)) => a.to_bits() == b.to_bits(),
            (At::B(a), At::B(b)) => a == b,
            (At::Var(a), At::Var(b)) => a == b,
            (At::Part(a, i), At::Part(b, j)) => (a, i) == (b, j),
            _ => false,
        }
    }
}

/// A value: its type and its parts, a matrix column by column. An `int` has the range it lies in.
#[derive(Clone, Debug, PartialEq)]
struct Val {
    ty: G,
    at: Vec<At>,
    range: (i64, i64),
}

impl Val {
    fn new(ty: G, at: Vec<At>) -> Val {
        Val { ty, at, range: (0, 0) }
    }

    fn whole(n: i64) -> Val {
        Val { ty: G::Int, at: vec![At::F(n as f32)], range: (n, n) }
    }

    /// Part `i`, or the only one of a scalar.
    fn part(&self, i: usize) -> At {
        self.at[if self.at.len() == 1 { 0 } else { i }].clone()
    }
}

/// The IR being written, with the place in the text that each node comes from.
#[derive(Clone, Debug)]
struct Node {
    kind: Kd,
    span: Span,
}

#[derive(Clone, Debug)]
enum Kd {
    Unit,
    Lit(f32),
    Var(String),
    Let(String, Box<Node>, Box<Node>),
    If(Box<Node>, Box<Node>, Box<Node>),
    Prim(Prim, Vec<Node>),
    Record(Vec<(String, Node)>),
    Field(Box<Node>, String),
    Call(String, Vec<Node>),
    Repeat { count: u64, init: Box<Node>, acc: String, ty: QTy, body: Box<Node> },
}

impl Node {
    fn children(&self) -> Vec<&Node> {
        match &self.kind {
            Kd::Unit | Kd::Lit(_) | Kd::Var(_) => vec![],
            Kd::Let(_, a, b) => vec![a, b],
            Kd::If(a, b, c) => vec![a, b, c],
            Kd::Prim(_, args) | Kd::Call(_, args) => args.iter().collect(),
            Kd::Record(fields) => fields.iter().map(|(_, f)| f).collect(),
            Kd::Field(value, _) => vec![value],
            Kd::Repeat { init, body, .. } => vec![init, body],
        }
    }

    /// How often it reads `name`. Like the walks after it, it goes along a chain of `let`s without nesting.
    fn reads(&self, name: &str) -> usize {
        let (mut node, mut count) = (self, 0);
        while let Kd::Let(_, value, body) = &node.kind {
            count += value.reads(name);
            node = body;
        }
        let here = usize::from(matches!(&node.kind, Kd::Var(n) if n == name));
        node.children().into_iter().fold(count + here, |n, c| n + c.reads(name))
    }

    /// Whether it may take a point out of the picture, which stays although nothing reads its value.
    fn excludes(&self) -> bool {
        let mut node = self;
        while let Kd::Let(_, value, body) = &node.kind {
            if value.excludes() {
                return true;
            }
            node = body;
        }
        matches!(&node.kind, Kd::Prim(Prim::Stage(StageOp::Exclude), _) | Kd::Call(..))
            || node.children().into_iter().any(Node::excludes)
    }

    /// Puts `value` in the place of the one reading of `name`, unless that stands in a branch or in a loop's round, where
    /// it would be computed under another condition or more often, or deeper than `room` allows.
    fn place(&mut self, name: &str, value: &mut Option<Node>, room: usize) {
        if room == 0 {
            return;
        }
        let mut node = self;
        while matches!(node.kind, Kd::Let(..)) {
            let Kd::Let(_, bound, body) = &mut node.kind else { return };
            bound.place(name, value, room - 1);
            node = body;
        }
        match &mut node.kind {
            Kd::Var(n) if n == name => {
                if let Some(value) = value.take() {
                    *node = value;
                }
            }
            Kd::Unit | Kd::Lit(_) | Kd::Var(_) | Kd::Let(..) => {}
            Kd::If(cond, ..) => cond.place(name, value, room - 1),
            Kd::Prim(_, args) | Kd::Call(_, args) => args.iter_mut().for_each(|a| a.place(name, value, room - 1)),
            Kd::Record(fields) => fields.iter_mut().for_each(|(_, f)| f.place(name, value, room - 1)),
            Kd::Field(of, _) => of.place(name, value, room - 1),
            Kd::Repeat { init, .. } => init.place(name, value, room - 1),
        }
    }

    fn expr(self, path: &mut Vec<u32>, paths: &mut BTreeMap<String, Span>) -> Expr {
        let (mut node, depth) = (self, path.len());
        let mut lets = Vec::new();
        while let Kd::Let(name, value, body) = node.kind {
            paths.insert(crate::lower::path_text(path), node.span);
            path.push(0);
            lets.push((name, value.expr(path, paths)));
            path.pop();
            path.push(1);
            node = *body;
        }
        let last = node.plain(path, paths);
        path.truncate(depth);
        lets.into_iter().rev().fold(last, |body, (name, value)| Expr::Let {
            name,
            value: Box::new(value),
            body: Box::new(body),
        })
    }

    /// The expression of a node that is no `let`.
    fn plain(self, path: &mut Vec<u32>, paths: &mut BTreeMap<String, Span>) -> Expr {
        paths.insert(crate::lower::path_text(path), self.span);
        let mut at = |i: u32, node: Node, paths: &mut BTreeMap<String, Span>| {
            path.push(i);
            let out = node.expr(path, paths);
            path.pop();
            out
        };
        let mut all = |nodes: Vec<Node>, paths: &mut BTreeMap<String, Span>| -> Vec<Expr> {
            nodes.into_iter().enumerate().map(|(i, node)| at(i as u32, node, paths)).collect()
        };
        match self.kind {
            Kd::Unit => Expr::Lit(Lit::Unit),
            Kd::Lit(v) => Expr::Lit(Lit::Approx { decimal: decimal(v), precision: 24 }),
            Kd::Var(name) => Expr::Var(name),
            Kd::Let(..) => Expr::Lit(Lit::Unit),
            Kd::If(cond, then, els) => {
                let mut parts = all(vec![*cond, *then, *els], paths);
                let els = Box::new(parts.pop().expect("three parts"));
                let (cond, then) = two(parts);
                Expr::DisplayIf { cond, then, els }
            }
            Kd::Prim(op, args) => Expr::Prim { op, args: all(args, paths) },
            Kd::Record(fields) => {
                let (names, values): (Vec<String>, Vec<Node>) = fields.into_iter().unzip();
                Expr::Record(names.into_iter().zip(all(values, paths)).collect())
            }
            Kd::Field(value, field) => {
                let value = Box::new(all(vec![*value], paths).pop().expect("one part"));
                Expr::Field { value, field }
            }
            Kd::Call(name, args) => {
                Expr::Call { callee: Callee::Fn { module: None, name }, args: all(args, paths) }
            }
            Kd::Repeat { count, init, acc, ty, body } => {
                // The count has the loop's place: a finding about too many rounds names it.
                at(0, Node { kind: Kd::Unit, span: self.span }, paths);
                let count = Expr::Lit(Lit::Nat(count.to_string()));
                let init = Box::new(at(1, *init, paths));
                let body = Box::new(at(2, *body, paths));
                Expr::Repeat { count: Box::new(count), init, acc, result: ty, body }
            }
        }
    }
}

fn two(parts: Vec<Expr>) -> (Box<Expr>, Box<Expr>) {
    let mut parts = parts.into_iter();
    let mut next = || Box::new(parts.next().expect("two parts"));
    (next(), next())
}

/// The exact decimal of a finite binary32 value.
fn decimal(v: f32) -> String {
    // A binary32 value has at most 149 fraction digits.
    let text = format!("{:.149}", f64::from(v));
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

// ----- lowering -----

/// A variable in scope.
#[derive(Clone, Debug)]
struct Slot {
    name: String,
    val: Val,
    constant: bool,
}

/// The functions of a stage and, for each, its place and the places of its IR nodes.
pub(crate) struct Written {
    pub functions: Vec<Function>,
    pub declarations: BTreeMap<String, Span>,
    pub paths: BTreeMap<String, BTreeMap<String, Span>>,
}

struct Low<'u> {
    unit: &'u Unit,
    kind: StageKind,
    env: Vec<Slot>,
    /// The operations of each block that is open, in order, each with the name of its value.
    blocks: Vec<Vec<(String, Node)>>,
    names: usize,
    written: usize,
    left: usize,
    /// What follows each open block of the function, outermost first: its statements after the block, and how many
    /// variables are in scope there.
    after: Vec<(&'u [Stm], usize)>,
    /// How deep the lowering stands in blocks, and in what follows an `if` with a `return` in one branch only.
    deep: usize,
    /// Where the statement being lowered stands: the place of the operations that it writes.
    span: Span,
}

/// Lowers the text to the functions of a stage module of `kind`.
pub(crate) fn lower(glsl: &Glsl, kind: StageKind) -> R<Written> {
    let unit = &glsl.unit;
    let mut seen = BTreeSet::new();
    for f in &unit.functions {
        let name = f.name.text.as_str();
        if known(name) {
            return refuse(f.name.loc.0, format!("`{name}` is a function of the language already"));
        }
        if !seen.insert(name) {
            return refuse(f.name.loc.0, format!("two functions have the name `{name}`"));
        }
    }
    if !seen.contains("main") {
        let form = match kind {
            StageKind::Vertex => "`vec3 main(vec4 p, float t)`",
            StageKind::Fragment => "`vec3 main(vec3 p, float shade, float t)`",
        };
        return refuse(unit.end.0, format!("the stage has no {form}"));
    }
    let mut low = Low {
        unit,
        kind,
        env: Vec::new(),
        blocks: vec![Vec::new()],
        names: 0,
        written: 0,
        left: 0,
        after: Vec::new(),
        deep: 0,
        span: unit.end.0,
    };
    for c in &unit.consts {
        low.stm(c)?;
        if !low.blocks[0].is_empty() {
            return refuse(low.span, "a constant outside the functions has a fixed value");
        }
    }
    let consts = std::mem::take(&mut low.env);
    let mut out = Written { functions: Vec::new(), declarations: BTreeMap::new(), paths: BTreeMap::new() };
    for f in &unit.functions {
        low.env = consts.clone();
        let (function, paths) = low.function(f)?;
        out.declarations.insert(function.name.clone(), f.loc.0);
        out.paths.insert(function.name.clone(), paths);
        out.functions.push(function);
    }
    Ok(out)
}

fn number() -> QTy {
    QTy { ty: Ty::Approx(24), display: false }
}

fn truth() -> QTy {
    QTy { ty: Ty::ApproxBool, display: false }
}

fn scalar_type(ty: G) -> QTy {
    if ty == G::Bool {
        truth()
    } else {
        number()
    }
}

/// The names of a value's parts in a record: `x` to `w`, and `a` to `p` for a matrix, column by column.
fn fields(ty: G) -> Vec<String> {
    match ty {
        G::Mat(n) => (0..n * n).map(|i| char::from(b'a' + i as u8).to_string()).collect(),
        _ => ["x", "y", "z", "w"][..ty.size()].iter().map(|s| s.to_string()).collect(),
    }
}

impl<'u> Low<'u> {
    fn function(&mut self, f: &'u Func) -> R<(Function, BTreeMap<String, Span>)> {
        (self.written, self.left, self.names, self.deep) = (0, 0, 0, 0);
        self.blocks = vec![Vec::new()];
        let main = f.name.text == "main";
        let mut params = Vec::new();
        let mut taken = BTreeSet::new();
        for (ty, name) in &f.params {
            let parts: Vec<String> = match (main, *ty) {
                (true, _) => {
                    let parts = self.input(*ty, name)?;
                    for part in &parts {
                        if !taken.insert(part.clone()) {
                            return refuse(name.loc.0, format!("`main` takes the input `{part}` twice"));
                        }
                    }
                    parts
                }
                (false, G::Int) => {
                    return refuse(name.loc.0, "a parameter is a `float`, a `bool`, a vector or a matrix")
                }
                (false, _) => (0..ty.size()).map(|_| self.fresh("a")).collect(),
            };
            params.extend(parts.iter().map(|part| Param { name: part.clone(), ty: scalar_type(*ty) }));
            let val = Val::new(*ty, parts.into_iter().map(At::Var).collect());
            self.env.push(Slot { name: name.text.clone(), val, constant: false });
        }
        if main && f.result != G::Vec(3) {
            let what = match self.kind {
                StageKind::Vertex => "`main` of a map returns the place as a `vec3`",
                StageKind::Fragment => "`main` of a colour returns red, green and blue as a `vec3`: nothing is transparent",
            };
            return refuse(f.loc.0, what);
        }
        if f.result == G::Int {
            return refuse(f.loc.0, "a function returns a `float`, a `bool`, a vector or a matrix");
        }
        let names = match (main, self.kind) {
            (true, StageKind::Fragment) => ["r", "g", "b"].map(String::from).to_vec(),
            _ => fields(f.result),
        };
        let Some(value) = self.stms(&f.body, f.result)? else {
            return refuse(f.end.0, format!("`{}` ends here without a `return`", f.name.text));
        };
        let ops = self.blocks.pop().expect("the function's block");
        let last = match value.at.as_slice() {
            [one] => node(one, self.span),
            parts => {
                let parts = names.iter().cloned().zip(parts.iter().map(|at| node(at, self.span)));
                Node { kind: Kd::Record(parts.collect()), span: self.span }
            }
        };
        let body = self.close(ops, last)?;
        let result = match f.result.size() {
            1 => scalar_type(f.result),
            _ => record(names.into_iter().map(|n| (n, number())).collect()),
        };
        let mut paths = BTreeMap::new();
        let body = body.expr(&mut Vec::new(), &mut paths);
        let name = f.name.text.clone();
        let function = Function { name, kind: FnKind::Helper, exported: main, params, result, effects: None, body };
        Ok((function, paths))
    }

    /// The host's inputs that a parameter of `main` stands for.
    fn input(&self, ty: G, name: &Id) -> R<Vec<String>> {
        let (vector, single, form): (usize, &[&str], &str) = match self.kind {
            StageKind::Vertex => (4, &["x", "y", "z", "w", "t"], "a `vec4` for the point and `float t` for the time"),
            StageKind::Fragment => (
                3,
                &["class", "shade", "x", "y", "z", "t"],
                "a `vec3` for the place, `float class`, `float shade` and `float t` for the time",
            ),
        };
        match ty {
            G::Vec(n) if n == vector => Ok(fields(ty)),
            G::Float if single.contains(&name.text.as_str()) => Ok(vec![name.text.clone()]),
            _ => refuse(name.loc.0, format!("`main` does not get `{} {}`: it takes {form}", ty.text(), name.text)),
        }
    }

    fn fresh(&mut self, letter: &str) -> String {
        self.names += 1;
        format!("{letter}{}", self.names)
    }

    /// Writes an operation into the open block and names its value.
    fn write(&mut self, kind: Kd) -> R<String> {
        self.written += 1;
        if self.written > WRITTEN {
            return refuse(self.span, "this function is far longer than a stage may be");
        }
        let name = self.fresh("v");
        let node = Node { kind, span: self.span };
        self.blocks.last_mut().expect("an open block").push((name.clone(), node));
        Ok(name)
    }

    /// The operations of a block before its value `last`. What nothing reads is left out, and what is read once stands
    /// where it is read.
    fn close(&mut self, ops: Vec<(String, Node)>, last: Node) -> R<Node> {
        let mut tail = last;
        for (name, value) in ops.into_iter().rev() {
            let reads = tail.reads(&name);
            if reads == 0 && !value.excludes() {
                continue;
            }
            self.left += 1;
            if self.left > LEFT {
                return refuse(value.span, "this function has far more operations than a stage may have");
            }
            let mut value = Some(value);
            if reads == 1 {
                tail.place(&name, &mut value, INLINE);
            }
            if let Some(value) = value {
                let span = value.span;
                tail = Node { kind: Kd::Let(name, Box::new(value), Box::new(tail)), span };
            }
        }
        Ok(tail)
    }

    // ----- statements -----

    /// Lowers a block in a scope of its own, which `rest` follows.
    fn scope(&mut self, list: &'u [Stm], rest: &'u [Stm], result: G) -> R<Option<Val>> {
        let here = self.env.len();
        self.after.push((rest, here));
        let out = self.stms(list, result);
        self.after.pop();
        self.env.truncate(here);
        out
    }

    /// Lowers `rest` and then what follows the blocks around it, up to a `return`.
    fn go_on(&mut self, rest: &'u [Stm], result: G) -> R<Option<Val>> {
        let after = self.after.clone();
        let mut out = self.stms(rest, result)?;
        while let (None, Some((rest, scope))) = (&out, self.after.pop()) {
            self.env.truncate(scope);
            out = self.stms(rest, result)?;
        }
        self.after = after;
        Ok(out)
    }

    /// Lowers statements in order. The value that the function returns, if every way through them ends in a `return`;
    /// where only some do, the others take what follows with them.
    fn stms(&mut self, list: &'u [Stm], result: G) -> R<Option<Val>> {
        self.deep += 1;
        if self.deep > WAYS {
            return refuse(self.span, format!("more than {WAYS} blocks and early returns are open here at once"));
        }
        let out = self.each_stm(list, result);
        self.deep -= 1;
        out
    }

    fn each_stm(&mut self, list: &'u [Stm], result: G) -> R<Option<Val>> {
        for (i, stm) in list.iter().enumerate() {
            let rest = &list[i + 1..];
            match stm {
                Stm::Return(value, loc) => {
                    self.span = loc.0;
                    let Some(value) = value else {
                        return refuse(loc.0, format!("this returns nothing, and the function a `{}`", result.text()));
                    };
                    let val = self.ex(value)?;
                    return Ok(Some(self.to(val, result, value.loc.0, "the function returns")?));
                }
                Stm::Block(inner) => {
                    if let Some(value) = self.scope(inner, rest, result)? {
                        return Ok(Some(value));
                    }
                }
                Stm::If { cond, then, els, loc } => {
                    if let Some(value) = self.branch(cond, then, els, loc.0, rest, result)? {
                        return Ok(value);
                    }
                }
                Stm::For { .. } => self.round(stm)?,
                _ => self.stm(stm)?,
            }
        }
        Ok(None)
    }

    /// An `if`, and with a `return` in one branch also what follows, which then belongs to the other. `None` when the
    /// statements after it go on.
    #[allow(clippy::type_complexity)]
    fn branch(
        &mut self,
        cond: &'u Ex,
        then: &'u [Stm],
        els: &'u [Stm],
        span: Span,
        rest: &'u [Stm],
        result: G,
    ) -> R<Option<Option<Val>>> {
        self.span = span;
        let c = self.condition(cond)?;
        if let At::B(taken) = c {
            let value = self.scope(if taken { then } else { els }, rest, result)?;
            return Ok(value.map(Some));
        }
        let before = self.env.clone();
        let run = |low: &mut Self, list: &'u [Stm]| -> R<(Option<Val>, Vec<Slot>, Vec<(String, Node)>)> {
            low.blocks.push(Vec::new());
            let value = low.scope(list, rest, result)?;
            let env = std::mem::replace(&mut low.env, before.clone());
            Ok((value, env, low.blocks.pop().expect("the branch's block")))
        };
        let (mut a, env_a, mut ops_a) = run(self, then)?;
        let (mut b, env_b, mut ops_b) = run(self, els)?;
        if a.is_none() && b.is_none() {
            return self.join(c, (env_a, ops_a), (env_b, ops_b), before, span).map(|()| None);
        }
        // The branch that goes on takes the statements after the `if` with it.
        for (value, env, ops) in [(&mut a, env_a, &mut ops_a), (&mut b, env_b, &mut ops_b)] {
            if value.is_none() {
                self.env = env;
                self.blocks.push(std::mem::take(ops));
                *value = self.go_on(rest, result)?;
                *ops = self.blocks.pop().expect("the branch's block");
            }
        }
        self.env = before;
        let (Some(a), Some(b)) = (a, b) else {
            return refuse(span, "one way through this `if` returns, and the other comes to the function's end without a `return`");
        };
        self.span = span;
        let names = fields(result);
        let at = self.pick_all(c, (a.at, ops_a), (b.at, ops_b), &names)?;
        Ok(Some(Some(Val::new(result, at))))
    }

    /// Goes on after an `if` whose branches both do: each variable that they left different takes the value of the one
    /// that ran.
    #[allow(clippy::type_complexity)]
    fn join(
        &mut self,
        c: At,
        a: (Vec<Slot>, Vec<(String, Node)>),
        b: (Vec<Slot>, Vec<(String, Node)>),
        before: Vec<Slot>,
        span: Span,
    ) -> R<()> {
        self.span = span;
        self.env = before;
        let mut places = Vec::new();
        let (mut left, mut right) = (Vec::new(), Vec::new());
        for (k, (x, y)) in a.0.iter().zip(&b.0).enumerate() {
            for (i, (p, q)) in x.val.at.iter().zip(&y.val.at).enumerate() {
                self.env[k].val.at[i] = p.clone();
                if p != q {
                    places.push((k, i));
                    left.push(p.clone());
                    right.push(q.clone());
                }
            }
        }
        let names: Vec<String> = (0..places.len()).map(|i| format!("f{i:03}")).collect();
        let at = self.pick_all(c, (left, a.1), (right, b.1), &names)?;
        for ((k, i), at) in places.into_iter().zip(at) {
            self.env[k].val.at[i] = at;
        }
        Ok(())
    }

    /// Writes `c ? left : right` over several parts at once, each side with its own operations.
    #[allow(clippy::type_complexity)]
    fn pick_all(
        &mut self,
        c: At,
        left: (Vec<At>, Vec<(String, Node)>),
        right: (Vec<At>, Vec<(String, Node)>),
        names: &[String],
    ) -> R<Vec<At>> {
        let span = self.span;
        let side = |low: &mut Self, (at, ops): (Vec<At>, Vec<(String, Node)>)| {
            let last = parts(&at, names, span);
            low.close(ops, last)
        };
        let count = left.0.len();
        let (left, right) = (side(self, left)?, side(self, right)?);
        if count == 0 && !left.excludes() && !right.excludes() {
            return Ok(Vec::new());
        }
        let name = self.write(Kd::If(Box::new(node(&c, span)), Box::new(left), Box::new(right)))?;
        Ok(spread(&name, names, count))
    }

    fn round(&mut self, stm: &'u Stm) -> R<()> {
        let Stm::For { counter, from, test, step, body, loc } = stm else { return Ok(()) };
        self.span = loc.0;
        if let Some(place) = returning(body) {
            return refuse(place, "a loop runs all its rounds: return after it");
        }
        let first = self.fixed(from, "a loop starts at a fixed whole number")?;
        let end = self.fixed(&test.1, "a loop ends at a fixed whole number")?;
        let by = self.fixed(&step.1, "a loop's counter goes by a fixed whole number")?;
        let by = if step.0 == Op::Sub { -by } else { by };
        let (mut rounds, mut i) = (0u64, first);
        let runs = |i: i64| match test.0 {
            Op::Less => i < end,
            Op::LessEq => i <= end,
            Op::More => i > end,
            Op::MoreEq => i >= end,
            _ => i != end,
        };
        while runs(i) {
            rounds += 1;
            i += by;
            if rounds > 1024 || i.abs() > WHOLE {
                return refuse(loc.0, "this loop has more than 1,024 rounds or does not end");
            }
        }
        if rounds == 0 {
            return Ok(());
        }
        let last = i - by;
        // What the rounds hand on: the variables from outside that a round sets, and the counter if a round reads it.
        let mut set = BTreeSet::new();
        assigned(body, &mut set);
        let slots: Vec<usize> = (0..self.env.len())
            .filter(|&k| {
                let slot = &self.env[k];
                let hidden = self.env[k + 1..].iter().any(|later| later.name == slot.name);
                set.contains(slot.name.as_str()) && !hidden && !slot.constant
            })
            .collect();
        let mut places: Vec<(usize, usize)> = Vec::new();
        let mut types = Vec::new();
        for &k in &slots {
            for i in 0..self.env[k].val.at.len() {
                places.push((k, i));
                types.push(scalar_type(self.env[k].val.ty));
            }
        }
        let counts = reads(body, &counter.text);
        if counts {
            types.push(number());
        }
        let names: Vec<String> = (0..types.len()).map(|i| format!("f{i:03}")).collect();
        let mut init: Vec<At> = places.iter().map(|&(k, i)| self.env[k].val.at[i].clone()).collect();
        if counts {
            init.push(At::F(first as f32));
        }
        let ty = match types.as_slice() {
            [] => QTy { ty: Ty::Unit, display: false },
            [one] => one.clone(),
            _ => record(names.iter().cloned().zip(types).collect()),
        };
        let acc = self.fresh("r");
        let given = spread(&acc, &names, names.len());
        for (&(k, i), at) in places.iter().zip(&given) {
            self.env[k].val.at[i] = at.clone();
        }
        let here = self.env.len();
        let range = (first.min(last), first.max(last));
        let at = if counts { given[given.len() - 1].clone() } else { At::F(first as f32) };
        let val = Val { ty: G::Int, at: vec![at.clone()], range: if counts { range } else { (first, first) } };
        self.env.push(Slot { name: counter.text.clone(), val, constant: true });
        self.blocks.push(Vec::new());
        self.scope(body, &[], G::Float)?;
        self.env.truncate(here);
        self.span = loc.0;
        let mut next: Vec<At> = places.iter().map(|&(k, i)| self.env[k].val.at[i].clone()).collect();
        if counts {
            next.push(self.add(&at, &At::F(by as f32))?);
        }
        let ops = self.blocks.pop().expect("the round's block");
        let body = self.close(ops, parts(&next, &names, loc.0))?;
        let init = Box::new(parts(&init, &names, loc.0));
        let name = self.write(Kd::Repeat { count: rounds, init, acc, ty, body: Box::new(body) })?;
        for (&(k, i), at) in places.iter().zip(spread(&name, &names, names.len())) {
            self.env[k].val.at[i] = at;
        }
        Ok(())
    }

    /// A declaration, an assignment or a call that stands alone.
    fn stm(&mut self, stm: &'u Stm) -> R<()> {
        match stm {
            Stm::Decl { ty, constant, vars } => {
                for (name, value) in vars {
                    self.span = name.loc.0;
                    let val = match value {
                        Some(value) => {
                            let val = self.ex(value)?;
                            self.to(val, *ty, value.loc.0, &format!("`{}` is", name.text))?
                        }
                        None if *ty == G::Bool => Val::new(*ty, vec![At::B(false)]),
                        None => Val::new(*ty, vec![At::F(0.0); ty.size()]),
                    };
                    self.env.push(Slot { name: name.text.clone(), val, constant: *constant || *ty == G::Int });
                }
                Ok(())
            }
            Stm::Set { target, op, value, loc } => {
                self.span = loc.0;
                let (slot, at, ty) = self.target(target)?;
                let mut val = self.ex(value)?;
                if let Some(op) = op {
                    let old = Val::new(ty, at.iter().map(|&i| self.env[slot].val.at[i].clone()).collect());
                    val = self.binary(*op, old, val, loc.0)?;
                }
                let name = &self.env[slot].name;
                let what = format!("`{name}` takes here");
                let val = self.to(val, ty, value.loc.0, &what)?;
                for (i, part) in at.into_iter().zip(val.at) {
                    self.env[slot].val.at[i] = part;
                }
                Ok(())
            }
            Stm::Call(e) => {
                self.span = e.loc.0;
                match &e.kind {
                    ExKind::Call(name, args) if name.text == "exclude" => self.exclude(args, e.loc.0),
                    // It may take the point out of the picture, so it stays.
                    _ => self.ex(e).map(|_| ()),
                }
            }
            _ => Ok(()),
        }
    }

    fn exclude(&mut self, args: &'u [Ex], span: Span) -> R<()> {
        if self.kind != StageKind::Vertex {
            return refuse(span, "`exclude` takes a point out of a map; a colour stage draws every pixel");
        }
        let [value, radius] = args else { return refuse(span, "`exclude` takes a value and a radius") };
        let what = "`exclude` takes";
        let (v, r) = (self.ex(value)?, self.ex(radius)?);
        let v = self.to(v, G::Float, value.loc.0, what)?;
        let r = self.to(r, G::Float, radius.loc.0, what)?;
        match r.at[0] {
            At::F(r) if r > 0.0 => {
                let args = vec![node(&v.at[0], span), Node { kind: Kd::Lit(r), span }];
                self.write(Kd::Prim(Prim::Stage(StageOp::Exclude), args)).map(|_| ())
            }
            _ => refuse(radius.loc.0, "the radius of `exclude` is a fixed number above 0"),
        }
    }

    /// The variable and the parts of it that an assignment sets.
    fn target(&mut self, e: &'u Ex) -> R<(usize, Vec<usize>, G)> {
        match &e.kind {
            ExKind::Name(name) => {
                let slot = self.find(name, e.loc.0)?;
                let held = &self.env[slot];
                if held.val.ty == G::Int {
                    return refuse(e.loc.0, format!("`{name}` is an `int` and keeps its value: use a `float` to count"));
                }
                if held.constant {
                    return refuse(e.loc.0, format!("`{name}` is a constant"));
                }
                Ok((slot, (0..held.val.at.len()).collect(), held.val.ty))
            }
            ExKind::Member(of, name) => {
                let (slot, at, ty) = self.target(of)?;
                let (picked, ty) = swizzle(ty, name)?;
                if picked.iter().collect::<BTreeSet<_>>().len() != picked.len() {
                    return refuse(name.loc.0, format!("`.{}` names a part twice", name.text));
                }
                Ok((slot, picked.into_iter().map(|i| at[i]).collect(), ty))
            }
            ExKind::Index(of, index) => {
                let (slot, at, ty) = self.target(of)?;
                let (picked, ty) = self.index(ty, index)?;
                Ok((slot, picked.into_iter().map(|i| at[i]).collect(), ty))
            }
            _ => refuse(e.loc.0, "only a variable or parts of one can be set"),
        }
    }

    fn find(&self, name: &str, span: Span) -> R<usize> {
        match self.env.iter().rposition(|slot| slot.name == name) {
            Some(slot) => Ok(slot),
            None => match not_here(name) {
                Some(why) => refuse(span, why),
                None => refuse(span, format!("there is no `{name}` here")),
            },
        }
    }

    /// A whole number that is fixed in the text.
    fn fixed(&mut self, e: &'u Ex, why: &str) -> R<i64> {
        let val = self.ex(e)?;
        match val.range {
            (a, b) if val.ty == G::Int && a == b => Ok(a),
            _ => refuse(e.loc.0, why),
        }
    }

    fn index(&mut self, ty: G, index: &'u Ex) -> R<(Vec<usize>, G)> {
        let (count, each, part) = match ty {
            G::Vec(n) => (n, 1, G::Float),
            G::Mat(n) => (n, n, G::Vec(n)),
            _ => return refuse(index.loc.0, format!("a `{}` has no parts", ty.text())),
        };
        let i = self.fixed(index, "an index is a fixed whole number")?;
        match usize::try_from(i) {
            Ok(i) if i < count => Ok(((i * each..(i + 1) * each).collect(), part)),
            _ => refuse(index.loc.0, format!("a `{}` has the parts 0 to {}", ty.text(), count - 1)),
        }
    }

    // ----- expressions -----

    fn ex(&mut self, e: &'u Ex) -> R<Val> {
        let span = e.loc.0;
        match &e.kind {
            // GLSL ES 3.00, 4.1.4: one `f` or `F` at the end, or none. `lf` is a double of desktop GLSL.
            ExKind::Float(text) => match text.strip_suffix(['f', 'F']).unwrap_or(text).parse::<f32>() {
                Ok(v) if v.is_finite() => Ok(Val::new(G::Float, vec![At::F(v)])),
                Ok(_) => refuse(span, format!("{text} is larger than a 32-bit number")),
                Err(_) => refuse(span, format!("`{text}` is no number")),
            },
            ExKind::Int(text) if text.len() > 1 && text.starts_with('0') => {
                refuse(span, "a number that starts with 0 is an octal one in GLSL: write it without the 0")
            }
            ExKind::Int(text) => match text.parse::<i64>() {
                Ok(n) if n <= WHOLE => Ok(Val::whole(n)),
                _ => refuse(span, format!("a whole number goes up to {WHOLE}: write {text}.0")),
            },
            ExKind::Bool(v) => Ok(Val::new(G::Bool, vec![At::B(*v)])),
            ExKind::Name(name) => Ok(self.env[self.find(name, span)?].val.clone()),
            ExKind::Call(name, args) => self.call(name, args, span),
            ExKind::Minus(of) => {
                let val = self.ex(of)?;
                match val.ty {
                    G::Bool => refuse(span, "a `bool` has no negative: use `!`"),
                    _ => {
                        let range = (-val.range.1, -val.range.0);
                        let at = val.at.iter().map(|at| self.neg(at)).collect::<R<_>>()?;
                        Ok(Val { ty: val.ty, at, range })
                    }
                }
            }
            ExKind::Not(of) => {
                let c = self.condition(of)?;
                Ok(Val::new(G::Bool, vec![self.not(&c)?]))
            }
            ExKind::Bin(..) => self.chain(e),
            ExKind::Pick(cond, then, els) => {
                let c = self.condition(cond)?;
                let side = |low: &mut Self, e: &'u Ex| -> R<(Val, Vec<(String, Node)>)> {
                    low.blocks.push(Vec::new());
                    let val = low.ex(e)?;
                    Ok((val, low.blocks.pop().expect("the side's block")))
                };
                let ((a, mut ops_a), (b, mut ops_b)) = (side(self, then)?, side(self, els)?);
                let ty = if a.ty == G::Int { b.ty } else { a.ty };
                let what = "the two sides of `? :` are";
                self.blocks.push(std::mem::take(&mut ops_a));
                let a = self.to(a, ty, then.loc.0, what)?;
                ops_a = self.blocks.pop().expect("the side's block");
                self.blocks.push(std::mem::take(&mut ops_b));
                let b = self.to(b, ty, els.loc.0, what)?;
                ops_b = self.blocks.pop().expect("the side's block");
                let range = (a.range.0.min(b.range.0), a.range.1.max(b.range.1));
                if let At::B(taken) = c {
                    let (val, ops) = if taken { (a, ops_a) } else { (b, ops_b) };
                    self.blocks.last_mut().expect("an open block").extend(ops);
                    return Ok(val);
                }
                let at = self.pick_all(c, (a.at, ops_a), (b.at, ops_b), &fields(ty))?;
                Ok(Val { ty, at, range })
            }
            ExKind::Member(of, name) => {
                let val = self.ex(of)?;
                let (picked, ty) = swizzle(val.ty, name)?;
                Ok(Val::new(ty, picked.into_iter().map(|i| val.at[i].clone()).collect()))
            }
            ExKind::Index(of, index) => {
                let val = self.ex(of)?;
                let (picked, ty) = self.index(val.ty, index)?;
                Ok(Val::new(ty, picked.into_iter().map(|i| val.at[i].clone()).collect()))
            }
        }
    }

    /// Operators from left to right. A long sum nests on its left side only, so that side is walked and not recursed into.
    fn chain(&mut self, e: &'u Ex) -> R<Val> {
        let (mut first, mut rest) = (e, Vec::new());
        while let ExKind::Bin(op, a, b) = &first.kind {
            rest.push((*op, &**b, first.loc.0));
            first = a;
        }
        let mut val = self.ex(first)?;
        for (op, b, span) in rest.into_iter().rev() {
            val = if matches!(op, Op::And | Op::Or) {
                self.blocks.push(Vec::new());
                let right = self.ex(b)?;
                let ops = self.blocks.pop().expect("the right side's block");
                self.span = span;
                self.either(op, val, right, ops, span)?
            } else {
                let right = self.ex(b)?;
                self.binary(op, val, right, span)?
            };
        }
        Ok(val)
    }

    /// `a && b` or `a || b`, where `ops` are what `b` needs: they run only where `a` leaves the answer open.
    fn either(&mut self, op: Op, a: Val, b: Val, ops: Vec<(String, Node)>, span: Span) -> R<Val> {
        if (a.ty, b.ty) != (G::Bool, G::Bool) {
            return refuse(span, format!("there is no `{} {} {}`", a.ty.text(), op.text(), b.ty.text()));
        }
        let (a, b, decided) = (&a.at[0], &b.at[0], At::B(op == Op::Or));
        if let At::B(v) = a {
            if At::B(*v) == decided {
                return Ok(Val::new(G::Bool, vec![decided]));
            }
        }
        if ops.is_empty() || matches!(a, At::B(_)) {
            self.blocks.last_mut().expect("an open block").extend(ops);
            let at = if op == Op::And { self.and(a, b)? } else { self.pick(a, &decided, b)? };
            return Ok(Val::new(G::Bool, vec![at]));
        }
        let (open, done) = ((vec![b.clone()], ops), (vec![decided], Vec::new()));
        let (yes, no) = if op == Op::And { (open, done) } else { (done, open) };
        let at = self.pick_all(a.clone(), yes, no, &fields(G::Bool))?;
        Ok(Val::new(G::Bool, at))
    }

    fn condition(&mut self, e: &'u Ex) -> R<At> {
        let val = self.ex(e)?;
        match val.ty {
            G::Bool => Ok(val.at[0].clone()),
            other => refuse(e.loc.0, format!("a condition is a `bool`, and this is a `{}`", other.text())),
        }
    }

    /// `val` as a value of type `ty`: an `int` becomes a `float`, and nothing else changes its type by itself.
    fn to(&mut self, val: Val, ty: G, span: Span, what: &str) -> R<Val> {
        match (val.ty, ty) {
            (a, b) if a == b => Ok(val),
            (G::Int, G::Float) => Ok(Val::new(G::Float, val.at)),
            (a, b) => refuse(span, format!("{what} a `{}`, and this is a `{}`", b.text(), a.text())),
        }
    }

    fn binary(&mut self, op: Op, a: Val, b: Val, span: Span) -> R<Val> {
        let no = |a: &Val, b: &Val| {
            refuse(span, format!("there is no `{} {} {}`", a.ty.text(), op.text(), b.ty.text()))
        };
        if (a.ty, b.ty) == (G::Bool, G::Bool) && matches!(op, Op::Equal | Op::Differ | Op::Xor) {
            let other = self.not(&b.at[0])?;
            let (same, differ) = (&b.at[0], &other);
            let (yes, not) = if op == Op::Equal { (same, differ) } else { (differ, same) };
            return Ok(Val::new(G::Bool, vec![self.pick(&a.at[0], yes, not)?]));
        }
        if a.ty == G::Bool || b.ty == G::Bool || matches!(op, Op::And | Op::Or | Op::Xor) {
            return no(&a, &b);
        }
        if matches!(op, Op::Less | Op::More | Op::LessEq | Op::MoreEq | Op::Equal | Op::Differ) {
            let equal = matches!(op, Op::Equal | Op::Differ);
            let alike = a.ty == b.ty || (a.at.len(), b.at.len()) == (1, 1);
            if !alike || (a.at.len() > 1 && !equal) {
                return no(&a, &b);
            }
            let mut all: Option<At> = None;
            for (x, y) in a.at.iter().zip(&b.at) {
                let one = self.compare(op, x, y)?;
                all = Some(match (all, op) {
                    (None, _) => one,
                    (Some(all), Op::Differ) => self.pick(&all, &At::B(true), &one)?,
                    (Some(all), _) => self.and(&all, &one)?,
                });
            }
            return Ok(Val::new(G::Bool, vec![all.expect("a value has a part")]));
        }
        if (a.ty, b.ty) == (G::Int, G::Int) {
            return self.whole(op, a, b, span);
        }
        if op == Op::Mod {
            return refuse(span, "`%` is for whole numbers: use `mod(a, b)`");
        }
        let float = |v: Val| if v.ty == G::Int { Val::new(G::Float, v.at) } else { v };
        let (a, b) = (float(a), float(b));
        match (op, a.ty, b.ty) {
            (Op::Mul, G::Mat(n), G::Mat(m)) if n == m => {
                let mut at = Vec::new();
                for column in b.at.chunks(n) {
                    at.extend(self.apply(&a, column)?);
                }
                Ok(Val::new(G::Mat(n), at))
            }
            (Op::Mul, G::Mat(n), G::Vec(m)) if n == m => Ok(Val::new(G::Vec(n), self.apply(&a, &b.at)?)),
            (Op::Mul, G::Vec(n), G::Mat(m)) if n == m => {
                let columns: Vec<Vec<At>> = b.at.chunks(n).map(<[At]>::to_vec).collect();
                let at = columns.iter().map(|column| self.dot(&a.at, column)).collect::<R<_>>()?;
                Ok(Val::new(G::Vec(n), at))
            }
            (_, x, y) if x == y || x == G::Float || y == G::Float => {
                let ty = if x == G::Float { y } else { x };
                let f = match op {
                    Op::Add => Self::add,
                    Op::Sub => Self::sub,
                    Op::Mul => Self::mul,
                    Op::Div => Self::div,
                    _ => return no(&a, &b),
                };
                let at = (0..ty.size()).map(|i| f(self, &a.part(i), &b.part(i))).collect::<R<_>>()?;
                Ok(Val::new(ty, at))
            }
            _ => no(&a, &b),
        }
    }

    /// Whole numbers: exact in binary32 while they stay below 2^24, which their ranges show.
    fn whole(&mut self, op: Op, a: Val, b: Val, span: Span) -> R<Val> {
        let ((a0, a1), (b0, b1)) = (a.range, b.range);
        let ends = |f: fn(i64, i64) -> i64| {
            let all = [f(a0, b0), f(a0, b1), f(a1, b0), f(a1, b1)];
            (all.into_iter().min().unwrap_or(0), all.into_iter().max().unwrap_or(0))
        };
        let (range, at) = match op {
            Op::Add => (ends(|a, b| a + b), self.add(&a.at[0], &b.at[0])?),
            Op::Sub => (ends(|a, b| a - b), self.sub(&a.at[0], &b.at[0])?),
            Op::Mul => (ends(|a, b| a * b), self.mul(&a.at[0], &b.at[0])?),
            Op::Div | Op::Mod if a0 == a1 && b0 == b1 && b0 != 0 => {
                let n = if op == Op::Div { a0 / b0 } else { a0 % b0 };
                return Ok(Val::whole(n));
            }
            _ => return refuse(span, "whole numbers divide only where both are fixed: use `float(a)` and `floor`"),
        };
        if range.0 < -WHOLE || range.1 > WHOLE {
            return refuse(span, format!("this whole number can go past {WHOLE}: use a `float`"));
        }
        if range.0 == range.1 {
            return Ok(Val::whole(range.0));
        }
        Ok(Val { ty: G::Int, at: vec![at], range })
    }

    /// A matrix times a column.
    fn apply(&mut self, m: &Val, column: &[At]) -> R<Vec<At>> {
        let n = column.len();
        (0..n)
            .map(|row| {
                let line: Vec<At> = (0..n).map(|c| m.at[c * n + row].clone()).collect();
                self.dot(&line, column)
            })
            .collect()
    }

    fn call(&mut self, name: &'u Id, args: &'u [Ex], span: Span) -> R<Val> {
        let mut vals = Vec::new();
        for a in args {
            vals.push(self.ex(a)?);
        }
        self.span = span;
        let of = name.text.as_str();
        if let Some(ty) = G::named(of) {
            return self.construct(ty, vals, span);
        }
        if of == "exclude" {
            return refuse(span, "`exclude` has no value: it stands alone");
        }
        if known(of) {
            return self.builtin(of, vals, span);
        }
        let Some(f) = self.unit.functions.iter().find(|f| f.name.text == of) else {
            return refuse(name.loc.0, format!("there is no function `{of}`"));
        };
        if of == "main" {
            return refuse(span, "`main` is called by the program only");
        }
        if vals.len() != f.params.len() {
            return refuse(span, format!("`{of}` takes {} values, not {}", f.params.len(), vals.len()));
        }
        let mut parts = Vec::new();
        for ((val, (ty, param)), arg) in vals.into_iter().zip(&f.params).zip(args) {
            let val = self.to(val, *ty, arg.loc.0, &format!("`{}` of `{of}` is", param.text))?;
            parts.extend(val.at.iter().map(|at| node(at, span)));
        }
        let value = self.write(Kd::Call(of.to_owned(), parts))?;
        Ok(Val::new(f.result, spread(&value, &fields(f.result), f.result.size())))
    }

    fn construct(&mut self, ty: G, vals: Vec<Val>, span: Span) -> R<Val> {
        let name = ty.text();
        if vals.is_empty() {
            return refuse(span, format!("`{name}()` has no value"));
        }
        if ty.size() == 1 {
            let [val] = vals.as_slice() else { return refuse(span, format!("`{name}` takes one value")) };
            let first = val.at[0].clone();
            return match (ty, val.ty) {
                (G::Int, G::Int) => Ok(val.clone()),
                (G::Int, _) => match first {
                    At::F(v) if v.abs() <= WHOLE as f32 => Ok(Val::whole(v.trunc() as i64)),
                    _ => refuse(span, "an `int` is a fixed number or a loop's counter: use `floor`"),
                },
                (G::Bool, G::Bool) => Ok(val.clone()),
                (G::Bool, _) => {
                    let at = self.compare(Op::Differ, &first, &At::F(0.0))?;
                    Ok(Val::new(ty, vec![at]))
                }
                (_, G::Bool) => Ok(Val::new(ty, vec![self.pick(&first, &At::F(1.0), &At::F(0.0))?])),
                _ => Ok(Val::new(ty, vec![first])),
            };
        }
        if vals.iter().any(|v| v.ty == G::Bool) {
            return refuse(span, format!("`{name}` takes numbers"));
        }
        match (ty, vals.as_slice()) {
            (G::Vec(n), [one]) if one.at.len() == 1 => Ok(Val::new(ty, vec![one.at[0].clone(); n])),
            (G::Mat(n), [one]) if one.at.len() == 1 => {
                let at = |i: usize| if i / n == i % n { one.at[0].clone() } else { At::F(0.0) };
                Ok(Val::new(ty, (0..n * n).map(at).collect()))
            }
            (G::Mat(n), [one]) if matches!(one.ty, G::Mat(_)) => {
                let G::Mat(m) = one.ty else { return refuse(span, "no matrix") };
                let at = |i: usize| match (i / n, i % n) {
                    (c, r) if c < m && r < m => one.at[c * m + r].clone(),
                    (c, r) => At::F(if c == r { 1.0 } else { 0.0 }),
                };
                Ok(Val::new(ty, (0..n * n).map(at).collect()))
            }
            _ => {
                let need = ty.size();
                let have: usize = vals.iter().map(|v| v.at.len()).sum();
                let last = vals.last().map_or(0, |v| v.at.len());
                // As in GLSL a vector may be cut from its last value; a matrix takes its numbers exactly.
                let cut = matches!(ty, G::Vec(_)) && have > need && have - last < need;
                if have != need && !cut {
                    return refuse(span, format!("`{name}` takes {need} numbers, not {have}"));
                }
                Ok(Val::new(ty, vals.into_iter().flat_map(|v| v.at).take(need).collect()))
            }
        }
    }

    // ----- one operation -----

    fn prim(&mut self, op: Prim, args: &[&At]) -> R<At> {
        let args = args.iter().map(|at| node(at, self.span)).collect();
        Ok(At::Var(self.write(Kd::Prim(op, args))?))
    }

    /// The operation, or its value where both sides are fixed and the value is a finite number.
    fn arith(&mut self, op: Prim, a: &At, b: &At, f: fn(f32, f32) -> f32) -> R<At> {
        if let (At::F(x), At::F(y)) = (a, b) {
            let v = f(*x, *y);
            if v.is_finite() {
                return Ok(At::F(v));
            }
        }
        self.prim(op, &[a, b])
    }

    fn one(&mut self, op: StageOp, a: &At, f: fn(f32) -> f32) -> R<At> {
        if let At::F(x) = a {
            let v = f(*x);
            if v.is_finite() {
                return Ok(At::F(v));
            }
        }
        self.prim(Prim::Stage(op), &[a])
    }

    fn add(&mut self, a: &At, b: &At) -> R<At> {
        match (a, b) {
            (At::F(z), at) | (at, At::F(z)) if *z == 0.0 => Ok(at.clone()),
            _ => self.arith(Prim::ApproxAdd, a, b, |a, b| a + b),
        }
    }

    fn sub(&mut self, a: &At, b: &At) -> R<At> {
        match (a, b) {
            (_, At::F(z)) if *z == 0.0 => Ok(a.clone()),
            (At::F(z), _) if *z == 0.0 => self.neg(b),
            _ => self.arith(Prim::Stage(StageOp::Sub), a, b, |a, b| a - b),
        }
    }

    fn mul(&mut self, a: &At, b: &At) -> R<At> {
        match (a, b) {
            (At::F(k), at) | (at, At::F(k)) if *k == 1.0 => Ok(at.clone()),
            (At::F(k), _) | (_, At::F(k)) if *k == 0.0 => Ok(At::F(0.0)),
            _ => self.arith(Prim::Stage(StageOp::Mul), a, b, |a, b| a * b),
        }
    }

    fn div(&mut self, a: &At, b: &At) -> R<At> {
        match b {
            At::F(k) if *k == 1.0 => Ok(a.clone()),
            _ => self.arith(Prim::Stage(StageOp::Div), a, b, |a, b| a / b),
        }
    }

    fn neg(&mut self, a: &At) -> R<At> {
        self.one(StageOp::Neg, a, |a| -a)
    }

    fn abs(&mut self, a: &At) -> R<At> {
        self.one(StageOp::Abs, a, f32::abs)
    }

    fn sqrt(&mut self, a: &At) -> R<At> {
        self.one(StageOp::Sqrt, a, f32::sqrt)
    }

    fn less(&mut self, a: &At, b: &At) -> R<At> {
        match (a, b) {
            (At::F(x), At::F(y)) => Ok(At::B(x < y)),
            _ => self.prim(Prim::ApproxLess, &[a, b]),
        }
    }

    fn not(&mut self, a: &At) -> R<At> {
        match a {
            At::B(v) => Ok(At::B(!v)),
            _ => self.prim(Prim::ApproxNot, &[a]),
        }
    }

    fn and(&mut self, a: &At, b: &At) -> R<At> {
        match (a, b) {
            (At::B(v), at) | (at, At::B(v)) => Ok(if *v { at.clone() } else { At::B(false) }),
            _ => self.prim(Prim::ApproxAnd, &[a, b]),
        }
    }

    /// `c ? a : b` for values that are computed already.
    fn pick(&mut self, c: &At, a: &At, b: &At) -> R<At> {
        match c {
            At::B(v) => Ok(if *v { a.clone() } else { b.clone() }),
            _ if a == b => Ok(a.clone()),
            _ => {
                let (c, a, b) = (node(c, self.span), node(a, self.span), node(b, self.span));
                Ok(At::Var(self.write(Kd::If(Box::new(c), Box::new(a), Box::new(b)))?))
            }
        }
    }

    fn compare(&mut self, op: Op, a: &At, b: &At) -> R<At> {
        match op {
            Op::Less => self.less(a, b),
            Op::More => self.less(b, a),
            Op::LessEq | Op::MoreEq => {
                let past = if op == Op::LessEq { self.less(b, a)? } else { self.less(a, b)? };
                self.not(&past)
            }
            _ => {
                let (below, above) = (self.less(a, b)?, self.less(b, a)?);
                let differ = self.pick(&below, &At::B(true), &above)?;
                if op == Op::Differ {
                    return Ok(differ);
                }
                self.not(&differ)
            }
        }
    }

    fn min(&mut self, a: &At, b: &At) -> R<At> {
        let c = self.less(b, a)?;
        self.pick(&c, b, a)
    }

    fn max(&mut self, a: &At, b: &At) -> R<At> {
        let c = self.less(a, b)?;
        self.pick(&c, b, a)
    }

    fn clamp(&mut self, x: &At, low: &At, high: &At) -> R<At> {
        let x = self.max(x, low)?;
        self.min(&x, high)
    }

    fn dot(&mut self, a: &[At], b: &[At]) -> R<At> {
        let mut sum = At::F(0.0);
        for (a, b) in a.iter().zip(b) {
            let one = self.mul(a, b)?;
            sum = self.add(&sum, &one)?;
        }
        Ok(sum)
    }

    /// The largest whole number that is not above `x`, for `abs(x)` below 2^22; from there on `x` itself. Adding and
    /// taking away 1.5 * 2^23 rounds to a whole number, since each of the two rounds to nearest.
    fn floor(&mut self, x: &At) -> R<At> {
        const SHIFT: At = At::F(12_582_912.0);
        if let At::F(v) = x {
            return Ok(At::F(v.floor()));
        }
        let up = self.add(x, &SHIFT)?;
        let near = self.sub(&up, &SHIFT)?;
        let above = self.less(x, &near)?;
        let one = self.pick(&above, &At::F(1.0), &At::F(0.0))?;
        let floor = self.sub(&near, &one)?;
        let size = self.abs(x)?;
        let small = self.less(&size, &At::F(4_194_304.0))?;
        self.pick(&small, &floor, x)
    }

    /// The angle of the direction `(x, y)` in (-pi, pi], and 0 for no direction. A polynomial on the first octant with an
    /// error of at most 2e-5 (Abramowitz and Stegun, 4.4.47), and the octants by reflection.
    fn atan(&mut self, y: &At, x: &At) -> R<At> {
        use std::f32::consts::{FRAC_PI_2, PI};
        let (ax, ay) = (self.abs(x)?, self.abs(y)?);
        let steep = self.less(&ax, &ay)?;
        let (low, high) = (self.pick(&steep, &ax, &ay)?, self.pick(&steep, &ay, &ax)?);
        let some = self.less(&At::F(0.0), &high)?;
        let safe = self.pick(&some, &high, &At::F(1.0))?;
        let u = self.div(&low, &safe)?;
        let square = self.mul(&u, &u)?;
        let mut sum = At::F(0.020_835_1);
        for k in [-0.085_133, 0.180_141, -0.330_299_5, 0.999_866] {
            let next = self.mul(&sum, &square)?;
            sum = self.add(&next, &At::F(k))?;
        }
        let octant = self.mul(&u, &sum)?;
        let turned = self.sub(&At::F(FRAC_PI_2), &octant)?;
        let quadrant = self.pick(&steep, &turned, &octant)?;
        let behind = self.less(x, &At::F(0.0))?;
        let back = self.sub(&At::F(PI), &quadrant)?;
        let half = self.pick(&behind, &back, &quadrant)?;
        let below = self.less(y, &At::F(0.0))?;
        let negative = self.neg(&half)?;
        self.pick(&below, &negative, &half)
    }

    /// The side beside `x` of the right angle with hypotenuse 1, and 0 past the ends.
    fn beside(&mut self, x: &At) -> R<At> {
        let square = self.mul(x, x)?;
        let left = self.sub(&At::F(1.0), &square)?;
        let left = self.max(&left, &At::F(0.0))?;
        self.sqrt(&left)
    }

    /// A function of the language, part by part unless it is one of vectors. What the operation table has is one
    /// operation; the rest is written with it.
    fn builtin(&mut self, name: &str, vals: Vec<Val>, span: Span) -> R<Val> {
        let form = FUNCTIONS.iter().find(|f| f.0 == name).map_or("", |f| f.1);
        let wrong = || refuse(span, format!("`{name}` is used as `{form}`"));
        let whole = !vals.is_empty() && vals.iter().all(|v| v.ty == G::Int);
        if whole && matches!(name, "abs" | "sign" | "min" | "max" | "clamp") {
            if vals.len() != form.matches(',').count() + 1 {
                return wrong();
            }
            return self.whole_function(name, &vals);
        }
        let vals: Vec<Val> =
            vals.into_iter().map(|v| if v.ty == G::Int { Val::new(G::Float, v.at) } else { v }).collect();
        if vals.is_empty() || vals.iter().any(|v| !v.ty.numbers()) {
            return wrong();
        }
        let same = |n: usize| vals.len() == n && vals.iter().all(|v| v.ty == vals[0].ty && !matches!(v.ty, G::Mat(_)));
        let float = |at: At| Ok(Val::new(G::Float, vec![at]));
        match name {
            "length" if same(1) => {
                let square = self.dot(&vals[0].at, &vals[0].at)?;
                let at = if vals[0].at.len() == 1 { self.abs(&vals[0].at[0])? } else { self.sqrt(&square)? };
                return float(at);
            }
            "distance" if same(2) => {
                let way = self.binary(Op::Sub, vals[0].clone(), vals[1].clone(), span)?;
                return self.builtin("length", vec![way], span);
            }
            "dot" if same(2) => {
                let at = self.dot(&vals[0].at, &vals[1].at)?;
                return float(at);
            }
            "normalize" if same(1) => {
                let square = self.dot(&vals[0].at, &vals[0].at)?;
                let length = self.sqrt(&square)?;
                let at = vals[0].at.iter().map(|at| self.div(at, &length)).collect::<R<_>>()?;
                return Ok(Val::new(vals[0].ty, at));
            }
            "cross" if same(2) && vals[0].ty == G::Vec(3) => {
                let (a, b) = (&vals[0].at, &vals[1].at);
                let mut at = Vec::new();
                for (i, j) in [(1, 2), (2, 0), (0, 1)] {
                    let (p, q) = (self.mul(&a[i], &b[j])?, self.mul(&a[j], &b[i])?);
                    at.push(self.sub(&p, &q)?);
                }
                return Ok(Val::new(G::Vec(3), at));
            }
            "reflect" if same(2) => {
                let along = self.dot(&vals[1].at, &vals[0].at)?;
                let twice = self.mul(&At::F(2.0), &along)?;
                let mut at = Vec::new();
                for (i, n) in vals[0].at.iter().zip(&vals[1].at) {
                    let part = self.mul(&twice, n)?;
                    at.push(self.sub(i, &part)?);
                }
                return Ok(Val::new(vals[0].ty, at));
            }
            "transpose" => {
                let [Val { ty: G::Mat(n), at, .. }] = vals.as_slice() else { return wrong() };
                let at = (0..n * n).map(|i| at[(i % n) * n + i / n].clone()).collect();
                return Ok(Val::new(G::Mat(*n), at));
            }
            "length" | "distance" | "dot" | "normalize" | "cross" | "reflect" => return wrong(),
            _ => {}
        }
        let widest = vals.iter().map(|v| v.ty).max_by_key(|ty| ty.size()).unwrap_or(G::Float);
        let count = form.matches(',').count() + 1;
        let fits = vals.iter().all(|v| v.ty == widest || v.ty == G::Float) && !matches!(widest, G::Mat(_));
        // `atan` is the one with two forms.
        if !fits || (vals.len() != count && !(name == "atan" && vals.len() == 1)) {
            return wrong();
        }
        let at = (0..widest.size())
            .map(|i| {
                let parts: Vec<At> = vals.iter().map(|v| v.part(i)).collect();
                self.each(name, &parts)
            })
            .collect::<R<_>>()?;
        Ok(Val::new(widest, at))
    }

    /// `abs`, `sign`, `min`, `max` or `clamp` of whole numbers, which stay whole.
    fn whole_function(&mut self, name: &str, vals: &[Val]) -> R<Val> {
        let of = |f: fn(i64, i64, i64) -> i64| {
            let ends = |k: usize| vals.get(k).map_or([0, 0], |v| [v.range.0, v.range.1]);
            let mut all = Vec::new();
            for a in ends(0) {
                for b in ends(1) {
                    all.extend(ends(2).map(|c| f(a, b, c)));
                }
            }
            (all.iter().copied().min().unwrap_or(0), all.iter().copied().max().unwrap_or(0))
        };
        let crosses = vals[0].range.0 < 0 && vals[0].range.1 > 0;
        let range = match name {
            "abs" => (if crosses { 0 } else { of(|a, _, _| a.abs()).0 }, of(|a, _, _| a.abs()).1),
            "sign" => of(|a, _, _| a.signum()),
            "min" => of(|a, b, _| a.min(b)),
            "max" => of(|a, b, _| a.max(b)),
            _ => of(|a, b, c| a.max(b).min(c)),
        };
        if range.0 == range.1 {
            return Ok(Val::whole(range.0));
        }
        let parts: Vec<At> = vals.iter().map(|v| v.at[0].clone()).collect();
        Ok(Val { ty: G::Int, at: vec![self.each(name, &parts)?], range })
    }

    /// A function of numbers.
    fn each(&mut self, name: &str, a: &[At]) -> R<At> {
        let (zero, one) = (At::F(0.0), At::F(1.0));
        let x = &a[0];
        match name {
            "abs" => self.abs(x),
            "sqrt" => self.sqrt(x),
            "sin" => self.one(StageOp::Sin, x, |v| f64::from(v).sin() as f32),
            "cos" => self.one(StageOp::Cos, x, |v| f64::from(v).cos() as f32),
            "exp2" => self.one(StageOp::Exp2, x, |v| f64::from(v).exp2() as f32),
            "log2" => self.one(StageOp::Log2, x, |v| f64::from(v).log2() as f32),
            "tan" => {
                let (s, c) = (self.each("sin", a)?, self.each("cos", a)?);
                self.div(&s, &c)
            }
            "exp" => {
                let power = self.mul(x, &At::F(std::f32::consts::LOG2_E))?;
                self.each("exp2", &[power])
            }
            "log" => {
                let power = self.each("log2", a)?;
                self.mul(&power, &At::F(std::f32::consts::LN_2))
            }
            "inversesqrt" => {
                let root = self.sqrt(x)?;
                self.div(&one, &root)
            }
            // GLSL leaves a base of 0 or below open; here its power is 0.
            "pow" => {
                let some = self.less(&zero, x)?;
                let base = self.pick(&some, x, &one)?;
                let log = self.each("log2", &[base])?;
                let power = self.mul(&a[1], &log)?;
                let value = self.each("exp2", &[power])?;
                self.pick(&some, &value, &zero)
            }
            "radians" => self.mul(x, &At::F(std::f32::consts::PI / 180.0)),
            "degrees" => self.mul(x, &At::F(180.0 / std::f32::consts::PI)),
            "sign" => {
                let (below, above) = (self.less(x, &zero)?, self.less(&zero, x)?);
                let up = self.pick(&above, &one, &zero)?;
                self.pick(&below, &At::F(-1.0), &up)
            }
            "floor" => self.floor(x),
            "ceil" => {
                let down = self.neg(x)?;
                let down = self.floor(&down)?;
                self.neg(&down)
            }
            "fract" => {
                let whole = self.floor(x)?;
                self.sub(x, &whole)
            }
            "mod" => {
                let times = self.div(x, &a[1])?;
                let times = self.floor(&times)?;
                let whole = self.mul(&a[1], &times)?;
                self.sub(x, &whole)
            }
            "min" => self.min(x, &a[1]),
            "max" => self.max(x, &a[1]),
            "clamp" => self.clamp(x, &a[1], &a[2]),
            "mix" => {
                let rest = self.sub(&one, &a[2])?;
                let (p, q) = (self.mul(x, &rest)?, self.mul(&a[1], &a[2])?);
                self.add(&p, &q)
            }
            "step" => {
                let below = self.less(&a[1], x)?;
                self.pick(&below, &zero, &one)
            }
            "smoothstep" => {
                let (way, all) = (self.sub(&a[2], x)?, self.sub(&a[1], x)?);
                let t = self.div(&way, &all)?;
                let t = self.clamp(&t, &zero, &one)?;
                let square = self.mul(&t, &t)?;
                let twice = self.mul(&At::F(2.0), &t)?;
                let slope = self.sub(&At::F(3.0), &twice)?;
                self.mul(&square, &slope)
            }
            "atan" => self.atan(x, a.get(1).unwrap_or(&one)),
            "asin" => {
                let side = self.beside(x)?;
                self.atan(x, &side)
            }
            "acos" => {
                let side = self.beside(x)?;
                self.atan(&side, x)
            }
            _ => refuse(self.span, format!("there is no function `{name}`")),
        }
    }
}

fn record(fields: Vec<(String, QTy)>) -> QTy {
    QTy { ty: Ty::Record(fields), display: false }
}

fn node(at: &At, span: Span) -> Node {
    let lit = |v: f32| Node { kind: Kd::Lit(v), span };
    let kind = match at {
        At::F(v) => Kd::Lit(*v),
        // The operation table has no fixed truth value.
        At::B(true) => Kd::Prim(Prim::ApproxLess, vec![lit(0.0), lit(1.0)]),
        At::B(false) => Kd::Prim(Prim::ApproxLess, vec![lit(1.0), lit(0.0)]),
        At::Var(name) => Kd::Var(name.clone()),
        At::Part(name, field) => {
            Kd::Field(Box::new(Node { kind: Kd::Var(name.clone()), span }), field.clone())
        }
    };
    Node { kind, span }
}

/// Several parts as one value: nothing, the one part, or a record of them.
fn parts(at: &[At], names: &[String], span: Span) -> Node {
    match at {
        [] => Node { kind: Kd::Unit, span },
        [one] => node(one, span),
        _ => {
            let fields = names.iter().cloned().zip(at.iter().map(|at| node(at, span))).collect();
            Node { kind: Kd::Record(fields), span }
        }
    }
}

/// The parts of the value `name` that [`parts`] made.
fn spread(name: &str, names: &[String], count: usize) -> Vec<At> {
    match count {
        0 => Vec::new(),
        1 => vec![At::Var(name.to_owned())],
        _ => names[..count].iter().map(|field| At::Part(name.to_owned(), field.clone())).collect(),
    }
}

/// The parts that `.xyzw`, `.rgba` or `.stpq` names, in order.
fn swizzle(ty: G, name: &Id) -> R<(Vec<usize>, G)> {
    let G::Vec(n) = ty else {
        return refuse(name.loc.0, format!("a `{}` has no `.{}`", ty.text(), name.text));
    };
    for set in ["xyzw", "rgba", "stpq"] {
        let picked: Option<Vec<usize>> = name.text.chars().map(|c| set.find(c).filter(|&i| i < n)).collect();
        if let Some(picked) = picked.filter(|p| p.len() <= 4) {
            let ty = if picked.len() == 1 { G::Float } else { G::Vec(picked.len()) };
            return Ok((picked, ty));
        }
    }
    refuse(name.loc.0, format!("a `{}` has no `.{}`", ty.text(), name.text))
}

/// The names that the statements set, whatever they stand for.
fn assigned<'u>(list: &'u [Stm], out: &mut BTreeSet<&'u str>) {
    fn base(e: &Ex) -> Option<&str> {
        match &e.kind {
            ExKind::Name(name) => Some(name),
            ExKind::Member(of, _) | ExKind::Index(of, _) => base(of),
            _ => None,
        }
    }
    for stm in list {
        match stm {
            Stm::Set { target, .. } => out.extend(base(target)),
            Stm::If { then, els, .. } => {
                assigned(then, out);
                assigned(els, out);
            }
            Stm::For { body, .. } | Stm::Block(body) => assigned(body, out),
            _ => {}
        }
    }
}

/// Where the statements first return.
fn returning(list: &[Stm]) -> Option<Span> {
    list.iter().find_map(|stm| match stm {
        Stm::Return(_, loc) => Some(loc.0),
        Stm::If { then, els, .. } => returning(then).or_else(|| returning(els)),
        Stm::For { body, .. } | Stm::Block(body) => returning(body),
        _ => None,
    })
}

/// Whether the statements read `name`.
fn reads(list: &[Stm], name: &str) -> bool {
    fn ex(e: &Ex, name: &str) -> bool {
        match &e.kind {
            ExKind::Name(n) => n == name,
            ExKind::Float(_) | ExKind::Int(_) | ExKind::Bool(_) => false,
            ExKind::Call(_, args) => args.iter().any(|a| ex(a, name)),
            ExKind::Minus(a) | ExKind::Not(a) | ExKind::Member(a, _) => ex(a, name),
            ExKind::Bin(_, a, b) | ExKind::Index(a, b) => ex(a, name) || ex(b, name),
            ExKind::Pick(a, b, c) => ex(a, name) || ex(b, name) || ex(c, name),
        }
    }
    list.iter().any(|stm| match stm {
        Stm::Decl { vars, .. } => vars.iter().any(|(_, v)| v.as_ref().is_some_and(|v| ex(v, name))),
        Stm::Set { target, value, .. } => ex(target, name) || ex(value, name),
        Stm::Call(e) => ex(e, name),
        Stm::If { cond, then, els, .. } => ex(cond, name) || reads(then, name) || reads(els, name),
        Stm::For { from, test, step, body, .. } => {
            ex(from, name) || ex(&test.1, name) || ex(&step.1, name) || reads(body, name)
        }
        Stm::Block(body) => reads(body, name),
        Stm::Return(value, _) => value.as_ref().is_some_and(|v| ex(v, name)),
    })
}

/// The functions of the language, each with how it is written.
const FUNCTIONS: [(&str, &str); 36] = [
    ("abs", "abs(x)"),
    ("acos", "acos(x)"),
    ("asin", "asin(x)"),
    ("atan", "atan(y, x)"),
    ("ceil", "ceil(x)"),
    ("clamp", "clamp(x, low, high)"),
    ("cos", "cos(x)"),
    ("cross", "cross(a, b)"),
    ("degrees", "degrees(x)"),
    ("distance", "distance(a, b)"),
    ("dot", "dot(a, b)"),
    ("exp", "exp(x)"),
    ("exp2", "exp2(x)"),
    ("floor", "floor(x)"),
    ("fract", "fract(x)"),
    ("inversesqrt", "inversesqrt(x)"),
    ("length", "length(a)"),
    ("log", "log(x)"),
    ("log2", "log2(x)"),
    ("max", "max(a, b)"),
    ("min", "min(a, b)"),
    ("mix", "mix(a, b, t)"),
    ("mod", "mod(x, y)"),
    ("normalize", "normalize(a)"),
    ("pow", "pow(x, y)"),
    ("radians", "radians(x)"),
    ("reflect", "reflect(a, n)"),
    ("sign", "sign(x)"),
    ("sin", "sin(x)"),
    ("smoothstep", "smoothstep(low, high, x)"),
    ("sqrt", "sqrt(x)"),
    ("step", "step(edge, x)"),
    ("tan", "tan(x)"),
    ("transpose", "transpose(m)"),
    ("exclude", "exclude(x, radius)"),
    ("main", "main"),
];

/// The functions of the language that a stage's GLSL can call, each with how it is written, for a host's completion.
pub fn functions() -> &'static [(&'static str, &'static str)] {
    &FUNCTIONS[..FUNCTIONS.len() - 1]
}

/// The types that a stage's GLSL can name, and the words that its statements begin with or hold.
pub const TYPES: [&str; 9] = ["bool", "float", "int", "mat2", "mat3", "mat4", "vec2", "vec3", "vec4"];
pub const WORDS: [&str; 7] = ["const", "else", "false", "for", "if", "return", "true"];

/// Whether the text cannot give this name to anything of its own.
pub fn reserved(name: &str) -> bool {
    known(name) || WORDS.contains(&name)
}

fn known(name: &str) -> bool {
    functions().iter().any(|(f, _)| *f == name) || G::named(name).is_some()
}
