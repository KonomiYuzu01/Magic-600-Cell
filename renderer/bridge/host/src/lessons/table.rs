//! The levels of the main line as the host checks them: `tools/looklab/data/learn/lessons.json`, which is built into the
//! host, so that a changed file beside the program neither passes a level nor opens another start. The file holds no turn
//! and no answer: what a level asks for is worked out from the open copy.

use std::collections::BTreeMap;
use std::sync::OnceLock;

use c600_kernel::json::{self, Value};
use c600_kernel::{ORBITS, PIECES};

const LESSONS: &str = include_str!("../../../../../tools/looklab/data/learn/lessons.json");
const FORMAT: &str = "magic600-lessons/1";

/// What the solver has to have done in the practice copy. Each name is the deed's `kind` in the file.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Deed {
    /// `none`: the level asks for nothing, so it is never passed by a check.
    None,
    /// `locate`: says where the piece stands.
    Locate { piece: usize },
    /// `there_and_back`: the turn and its undo, and the turn and its opposite.
    ThereAndBack { turn: i64 },
    /// `residual`: works on the orbit, and says what is solved and what is left.
    Residual { orbit: usize },
    /// `refused_by_lock`: a turn was refused for the lock on the orbit.
    RefusedByLock { orbit: usize },
    /// `roles`: the Target and Buffer B are named, and says what they are about.
    Roles { target: usize, buffer: usize },
    /// `empty_core`: a commit of Prepare and its inverse.
    EmptyCore,
    /// `own_macro`: a saved macro, and says what it does.
    OwnMacro,
    /// `placement`: the Target's Wanted piece home by a commit with an own macro in Core.
    Placement { target: usize },
    /// `reuse`: a work sheet loaded for a second Target, refused for something protected, and committed with another
    /// Prepare.
    Reuse,
    /// `home_block`: a Home block that grew, stands right and is protected.
    HomeBlock,
    /// `two_sets`: a set of pieces and a set of their places, a turn, and says which one holds others now.
    TwoSets,
    /// `own_key`: a key of one's own.
    OwnKey,
    /// `orientation`: says the groups of the pieces, and sets one of them right with an own macro.
    Orientation { pieces: Vec<usize> },
    /// `exact_orbit`: an orbit is exact that was not at the start.
    ExactOrbit,
    /// `whole`: the copy is solved.
    Whole,
}

#[derive(Clone, Debug)]
pub struct Ask {
    pub name: String,
    pub form: String,
    pub words: String,
}

#[derive(Clone, Debug)]
pub struct Lesson {
    pub level: String,
    /// The folder of its start in `learn/practice`.
    pub start: String,
    /// The digest of its start state.
    pub digest: String,
    /// The task, with names in braces: `{piece N}`, `{place N}`, `{orbit N}` and `{turn N}`.
    pub task: String,
    pub asks: Vec<Ask>,
    pub deed: Deed,
}

/// The levels of a part, after the last of which its review page comes.
#[derive(Clone, Debug)]
pub struct Part {
    pub part: String,
    pub name: String,
    pub levels: Vec<String>,
}

pub struct Lessons {
    /// The model that the starts belong to.
    pub model_id: String,
    pub parts: Vec<Part>,
    pub lessons: Vec<Lesson>,
    /// What each name in braces of the tasks reads as.
    pub names: BTreeMap<String, String>,
}

impl Lessons {
    pub fn level(&self, level: &str) -> Option<&Lesson> {
        self.lessons.iter().find(|lesson| lesson.level == level)
    }

    fn read(text: &str) -> Option<Lessons> {
        let file = json::parse(text.as_bytes()).ok()?;
        (file.get("format")?.as_str()? == FORMAT).then_some(())?;
        let list = |key: &str| file.get(key)?.as_array();
        let lessons = list("lessons")?.iter().map(lesson).collect::<Option<Vec<_>>>()?;
        let parts = list("parts")?.iter().map(part).collect::<Option<Vec<_>>>()?;
        // The parts hold every level once, in the order of the lessons.
        let held = parts.iter().flat_map(|part| &part.levels);
        held.eq(lessons.iter().map(|lesson| &lesson.level)).then_some(())?;
        let names = file.get("names")?.as_object()?.iter();
        let names =
            names.map(|(token, name)| Some((token.clone(), name.as_str()?.to_owned()))).collect::<Option<_>>()?;
        Some(Lessons { model_id: words(&file, "model_id")?, parts, lessons, names })
    }
}

/// The lessons of this program.
pub fn lessons() -> &'static Lessons {
    static READ: OnceLock<Lessons> = OnceLock::new();
    READ.get_or_init(|| Lessons::read(LESSONS).expect("the lessons that are built in are in their form"))
}

fn words(value: &Value, key: &str) -> Option<String> {
    value.get(key)?.as_str().map(str::to_owned)
}

fn part(value: &Value) -> Option<Part> {
    let levels = value.get("levels")?.as_array()?.iter().map(|level| level.as_str().map(str::to_owned));
    Some(Part { part: words(value, "part")?, name: words(value, "name")?, levels: levels.collect::<Option<_>>()? })
}

fn lesson(value: &Value) -> Option<Lesson> {
    let ask = |value: &Value| {
        Some(Ask { name: words(value, "name")?, form: words(value, "form")?, words: words(value, "words")? })
    };
    Some(Lesson {
        level: words(value, "level")?,
        start: words(value, "start")?,
        digest: words(value, "digest")?,
        task: words(value, "task")?,
        asks: value.get("asks")?.as_array()?.iter().map(ask).collect::<Option<_>>()?,
        deed: deed(value.get("deed")?)?,
    })
}

fn deed(value: &Value) -> Option<Deed> {
    let below = |value: &Value, end: usize| value.as_i64().and_then(|n| usize::try_from(n).ok()).filter(|&n| n < end);
    let object = |key: &str| below(value.get(key)?, PIECES);
    let orbit = || below(value.get("orbit")?, ORBITS);
    Some(match value.get("kind")?.as_str()? {
        "none" => Deed::None,
        "locate" => Deed::Locate { piece: object("piece")? },
        "there_and_back" => Deed::ThereAndBack { turn: value.get("turn")?.as_i64()? },
        "residual" => Deed::Residual { orbit: orbit()? },
        "refused_by_lock" => Deed::RefusedByLock { orbit: orbit()? },
        "roles" => Deed::Roles { target: object("target")?, buffer: object("buffer")? },
        "empty_core" => Deed::EmptyCore,
        "own_macro" => Deed::OwnMacro,
        "placement" => Deed::Placement { target: object("target")? },
        "reuse" => Deed::Reuse,
        "home_block" => Deed::HomeBlock,
        "two_sets" => Deed::TwoSets,
        "own_key" => Deed::OwnKey,
        "orientation" => {
            let pieces = value.get("pieces")?.as_array()?.iter().map(|piece| below(piece, PIECES));
            Deed::Orientation { pieces: pieces.collect::<Option<_>>()? }
        }
        "exact_orbit" => Deed::ExactOrbit,
        "whole" => Deed::Whole,
        _ => return None,
    })
}
