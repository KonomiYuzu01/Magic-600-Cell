//! The levels as the host checks them: `tools/looklab/data/learn/lessons.json`, which is built into the host, so that a
//! changed file beside the program neither passes a level nor opens another start. The file holds no turn and no answer:
//! what a level asks for is worked out from the open copy, or from the recorded files of a reading ([`super::readings`]).

use std::collections::BTreeMap;
use std::sync::OnceLock;

use c600_kernel::json::{self, Value};
use c600_kernel::{ORBITS, PIECES};

use crate::turns::Puzzle;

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
    /// `seams`: says N_c and the floor of the cap.
    Seams { cap: u32 },
    /// `blocked_cap`: says which pieces block the cap, and three answers about covers, each of whether one cap covers
    /// another.
    BlockedCap { cap: u32, covers: [Cover; 3] },
    /// `let_go`: lets a turn of a seat go and the next one before the first is checked, and says what the list shows of it.
    LetGo,
    /// `repair`: commits a row of a repair list whole, and says N and what a list without a row tried.
    Repair,
    /// `nu_after_set`: has a set of corrections checked, and says what ν is before and after it.
    NuAfterSet,
}

/// The question whether the cap `by` covers the cap `of`, and the ask that it is the answer to.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Cover {
    pub ask: String,
    pub by: u32,
    pub of: u32,
}

#[derive(Clone, Debug)]
pub struct Ask {
    pub name: String,
    pub form: String,
    pub words: String,
    /// What a `choice` or `choices` takes, and empty for the other forms.
    pub options: Vec<String>,
}

#[derive(Clone, Debug)]
pub struct Lesson {
    pub level: String,
    /// The puzzle of its practice copy.
    pub puzzle: Puzzle,
    /// The folder of its start in `learn/practice`. Levels that begin at one state have one start together.
    pub start: String,
    /// The digest of its start state.
    pub digest: String,
    /// The task, with names in braces: `{piece N}`, `{place N}`, `{orbit N}` and `{turn N}`.
    pub task: String,
    pub asks: Vec<Ask>,
    pub deed: Deed,
}

/// A level that is reached by a run of the solver's own research, in any order and with no practice copy.
#[derive(Clone, Debug)]
pub struct Research {
    pub level: String,
    pub task: String,
}

/// A level that is a reading: its start is recorded files at their digests, and it has no practice copy.
#[derive(Clone, Debug)]
pub struct Reading {
    pub level: String,
    pub task: String,
    pub asks: Vec<Ask>,
    pub pages: Vec<Page>,
}

/// One recorded file of a reading, and the parts of it that the program shows. No other part is given out.
#[derive(Clone, Debug)]
pub struct Page {
    /// Its path in the repository.
    pub file: String,
    /// The digest that it is recorded at, or `None` for the program's own command table, which is read as it is.
    pub sha256: Option<String>,
    pub shows: Vec<Shows>,
}

#[derive(Clone, Debug)]
pub enum Shows {
    /// The value at a JSON pointer.
    Pointer(String),
    /// The formula at a JSON pointer without its turns: its brackets alone.
    Form(String),
    /// So many lines from the one that holds these words.
    Lines { from: String, count: usize },
    /// A field of a command of the command table.
    Field { command: String, field: String },
    /// The digest of the file as it is now.
    Digest,
}

/// The levels of a part or of a branch, after the last of which its review page comes.
#[derive(Clone, Debug)]
pub struct Part {
    pub part: String,
    pub name: String,
    pub levels: Vec<String>,
    /// What the next part adds, as the review page says it; none for the last part and for a branch.
    pub next: Option<String>,
}

pub struct Lessons {
    /// The model that the starts belong to.
    pub model_id: String,
    /// The main line.
    pub parts: Vec<Part>,
    /// The side branches.
    pub branches: Vec<Part>,
    pub lessons: Vec<Lesson>,
    pub research: Vec<Research>,
    pub readings: Vec<Reading>,
    /// What each name in braces of the tasks reads as.
    pub names: BTreeMap<String, String>,
}

impl Lessons {
    pub fn level(&self, level: &str) -> Option<&Lesson> {
        self.lessons.iter().find(|lesson| lesson.level == level)
    }

    /// The levels whose starts the product has, one for each start: the first level that begins there.
    pub fn starts(&self) -> impl Iterator<Item = &Lesson> {
        let first = |lesson: &&Lesson| self.lessons.iter().find(|other| other.start == lesson.start);
        self.lessons.iter().filter(move |lesson| first(lesson).is_some_and(|first| first.level == lesson.level))
    }

    pub fn research(&self, level: &str) -> Option<&Research> {
        self.research.iter().find(|research| research.level == level)
    }

    pub fn reading(&self, level: &str) -> Option<&Reading> {
        self.readings.iter().find(|reading| reading.level == level)
    }

    fn read(text: &str) -> Option<Lessons> {
        let file = json::parse(text.as_bytes()).ok()?;
        (file.get("format")?.as_str()? == FORMAT).then_some(())?;
        let list = |key: &str| file.get(key)?.as_array();
        let lessons = list("lessons")?.iter().map(lesson).collect::<Option<Vec<_>>>()?;
        let research = |value: &Value| Some(Research { level: words(value, "level")?, task: words(value, "task")? });
        let research = list("research")?.iter().map(research).collect::<Option<Vec<_>>>()?;
        let readings = list("readings")?.iter().map(reading).collect::<Option<Vec<_>>>()?;
        let parts = list("parts")?.iter().map(part).collect::<Option<Vec<_>>>()?;
        let branches = list("branches")?.iter().map(part).collect::<Option<Vec<_>>>()?;
        // The parts and then the branches hold every level once, in the order in which the levels stand in the file.
        let held = parts.iter().chain(&branches).flat_map(|part| &part.levels);
        let levels = lessons.iter().map(|lesson: &Lesson| &lesson.level);
        let levels = levels.chain(research.iter().map(|research| &research.level));
        held.eq(levels.chain(readings.iter().map(|reading| &reading.level))).then_some(())?;
        // One start has one puzzle and one state.
        let fits = |one: &Lesson, other: &Lesson| {
            (one.start == other.start) == ((one.puzzle, &one.digest) == (other.puzzle, &other.digest))
        };
        lessons.iter().all(|one| lessons.iter().all(|other| fits(one, other))).then_some(())?;
        let names = file.get("names")?.as_object()?.iter();
        let names =
            names.map(|(token, name)| Some((token.clone(), name.as_str()?.to_owned()))).collect::<Option<_>>()?;
        let model_id = words(&file, "model_id")?;
        Some(Lessons { model_id, parts, branches, lessons, research, readings, names })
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
    Some(Part {
        part: words(value, "part")?,
        name: words(value, "name")?,
        levels: levels.collect::<Option<_>>()?,
        next: value.get("next").map_or(Some(None), |next| next.as_str().map(|next| Some(next.to_owned())))?,
    })
}

fn ask(value: &Value) -> Option<Ask> {
    let options = value.get("options").map_or(Some(&[][..]), Value::as_array)?;
    let options: Vec<String> =
        options.iter().map(|option| option.as_str().map(str::to_owned)).collect::<Option<_>>()?;
    let ask = Ask { name: words(value, "name")?, form: words(value, "form")?, words: words(value, "words")?, options };
    (matches!(ask.form.as_str(), "choice" | "choices") != ask.options.is_empty()).then_some(ask)
}

fn reading(value: &Value) -> Option<Reading> {
    Some(Reading {
        level: words(value, "level")?,
        task: words(value, "task")?,
        asks: value.get("asks")?.as_array()?.iter().map(ask).collect::<Option<_>>()?,
        pages: value.get("reads")?.as_array()?.iter().map(page).collect::<Option<_>>()?,
    })
}

fn page(value: &Value) -> Option<Page> {
    let shows = |value: &Value| {
        let fields = value.as_object()?;
        let keys: Vec<&str> = fields.keys().map(String::as_str).collect();
        Some(match keys[..] {
            ["pointer"] => Shows::Pointer(words(value, "pointer")?),
            ["form"] => Shows::Form(words(value, "form")?),
            ["line", "lines"] => {
                let count = usize::try_from(value.get("lines")?.as_i64()?).ok()?;
                Shows::Lines { from: words(value, "line")?, count }
            }
            ["command", "field"] => Shows::Field { command: words(value, "command")?, field: words(value, "field")? },
            ["digest"] => Shows::Digest,
            _ => return None,
        })
    };
    Some(Page {
        file: words(value, "file")?,
        sha256: match value.get("sha256")? {
            Value::Null => None,
            digest => Some(digest.as_str()?.to_owned()),
        },
        shows: value.get("shows")?.as_array()?.iter().map(shows).collect::<Option<_>>()?,
    })
}

fn lesson(value: &Value) -> Option<Lesson> {
    Some(Lesson {
        level: words(value, "level")?,
        puzzle: value.get("puzzle").map_or(Some(Puzzle::JumbleOff), |name| Puzzle::from_name(name.as_str()?))?,
        start: words(value, "start")?,
        digest: words(value, "digest")?,
        task: words(value, "task")?,
        asks: value.get("asks")?.as_array()?.iter().map(ask).collect::<Option<_>>()?,
        deed: deed(value.get("deed")?)?,
    })
}

fn deed(value: &Value) -> Option<Deed> {
    let cap =
        |value: &Value, key: &str| value.get(key)?.as_i64().and_then(|n| u32::try_from(n).ok()).filter(|&n| n < 600);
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
        "let_go" => Deed::LetGo,
        "repair" => Deed::Repair,
        "nu_after_set" => Deed::NuAfterSet,
        "seams" => Deed::Seams { cap: cap(value, "cap")? },
        "blocked_cap" => {
            let cover =
                |value: &Value| Some(Cover { ask: words(value, "ask")?, by: cap(value, "by")?, of: cap(value, "of")? });
            let covers = value.get("covers")?.as_array()?.iter().map(cover).collect::<Option<Vec<_>>>()?;
            Deed::BlockedCap { cap: cap(value, "cap")?, covers: covers.try_into().ok()? }
        }
        _ => return None,
    })
}
