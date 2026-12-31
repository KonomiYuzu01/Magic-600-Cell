//! The JI.6 and JI.7 observations that M5 left to M8 (LP2 plan, section 11): the rim summary of every cap, the
//! release check of one letter, and the cover table and the repair list of a named cap (JI.12). Each call reads a
//! jumbled state exactly and changes nothing; the repair list plays its trial twists on copies of the state.
//!
//! The rim of an admissible cap c follows rim.py's `rim_sets`: in every domain whose frame carries n_c to a pole e,
//! the cut cells at e that the domain holds on at least one side ([`super::cap_cells`]). A cell's upper chamber is
//! held by an inside piece and its lower chamber by an outside piece or the core, so In_c counts the cells whose
//! upper side is held, Out_c those whose lower side is held, A_c those held on both sides, N_c = In_c + Out_c − 2·A_c
//! the mismatched ones, and the floor is F_c = |In_c − Out_c|. A blocked cap has no rim and an uncertain one (the
//! classification budget ran out) claims none: their fields are undefined, never zero.

use crate::eval::{iv_matvec, mat_iv, small_matvec_pole, Iv4, IvMat};

use super::*;

/// The rim counts of one admissible cap.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
struct Rim {
    n_in: i64,
    n_out: i64,
    aligned: i64,
}

/// The rim fields of a cap, in the order every answer lists them.
const RIM_FIELDS: [&str; 6] = ["N_c", "In_c", "Out_c", "A_c", "F_c", "at_floor"];

impl Rim {
    /// Counts one cut cell by its occupancy (0 both sides held, 1 only the lower, 2 only the upper).
    fn add(&mut self, occ: u8) {
        self.n_in += (occ != 1) as i64;
        self.n_out += (occ != 2) as i64;
        self.aligned += (occ == 0) as i64;
    }

    fn n(&self) -> i64 {
        self.n_in + self.n_out - 2 * self.aligned
    }

    fn floor(&self) -> i64 {
        (self.n_in - self.n_out).abs()
    }

    fn fields(&self) -> Vec<(&'static str, Value)> {
        vec![
            ("N_c", int(self.n())),
            ("In_c", int(self.n_in)),
            ("Out_c", int(self.n_out)),
            ("A_c", int(self.aligned)),
            ("F_c", int(self.floor())),
            ("at_floor", Value::Bool(self.n() == self.floor())),
        ]
    }

    fn undefined() -> Vec<(&'static str, Value)> {
        RIM_FIELDS.iter().map(|&name| (name, Value::Null)).collect()
    }
}

/// The rims of every cap in one scan of the occupied cut cells: a cell of domain d at pole e lies on the cut of cap
/// c when d's frame carries n_e to n_c (the lattice domain's frame is the identity). Only an admissible cap's rim is
/// read, and it equals the count of that cap's [`cap_cells`].
fn all_rims(ctx: &Context, t: &Tables, dom: &Domains, cancel: Cancel) -> Result<Vec<Rim>, Halt> {
    let mut rims = vec![Rim::default(); POLES];
    let mut cap_of: HashMap<(u32, u16), Option<usize>> = HashMap::new();
    seam_scan(t, dom, cancel, |d, ti, occ| {
        let e = t.pole[ti as usize];
        let c = *cap_of.entry((d, e)).or_insert_with(|| {
            if d == 0 {
                Some(e as usize)
            } else {
                ctx.model.pole_of(&matvec(&dom.reps[d as usize], &ctx.model.poles[e as usize]))
            }
        });
        if let Some(c) = c {
            rims[c].add(occ);
        }
    })?;
    Ok(rims)
}

/// JI.6 `rim_summary`: every cap, or the named caps ascending and without repeats, each with its status (J1's
/// `observations.observe`: admissible, blocked or uncertain), whether it is blocked, and its rim when admissible.
/// The answer carries grip N, the sum of N_c over the admissible caps, only when all 600 caps are summarised and none
/// is uncertain; otherwise grip N is undefined with its reason, so a partial sum is never labelled grip N. No menu
/// outcome is evaluated. A named cap outside 0..599, or an empty selection, is refused (JI.45) and nothing is read.
pub fn rim_summary(
    ctx: &Context,
    state: &mut State,
    caps: Option<&[i64]>,
    eval_budget: Option<u64>,
) -> Result<Value, String> {
    Ok(rim_summary_until(ctx, state, caps, eval_budget, Cancel::NEVER)?)
}

/// [`rim_summary`], which `cancel` ends between two items, a cap's pose groups included: a deep state's cap that can turn
/// is the longest single item of the summary.
pub fn rim_summary_until(
    ctx: &Context,
    state: &mut State,
    caps: Option<&[i64]>,
    eval_budget: Option<u64>,
    cancel: Cancel,
) -> Result<Value, Halt> {
    let saved = state.cache_snapshot();
    let out = rim_summary_inner(ctx, state, caps, eval_budget, cancel);
    if matches!(out, Err(Halt::Cancelled)) {
        state.restore_cache(saved);
    }
    out
}

fn rim_summary_inner(
    ctx: &Context,
    state: &mut State,
    caps: Option<&[i64]>,
    eval_budget: Option<u64>,
    cancel: Cancel,
) -> Result<Value, Halt> {
    let t = tables_until(ctx, cancel)?;
    let selected: Vec<usize> = match caps {
        None => (0..POLES).collect(),
        Some(named) => {
            if named.is_empty() || named.iter().any(|&c| !(0..POLES as i64).contains(&c)) {
                let condition = "a selection names at least one cap, each a pole ID in 0..599";
                return Ok(invalid_object("caps", named, condition));
            }
            let mut set: Vec<usize> = named.iter().map(|&c| c as usize).collect();
            set.sort_unstable();
            set.dedup();
            set
        }
    };
    let facts = pose_facts_until(ctx, t, state, cancel)?;
    let dom = domains_until(ctx, t, state, &facts, cancel)?;
    let rims = all_rims(ctx, t, &dom, cancel)?;
    let (mut rows, mut grip_n, mut uncertain) = (Vec::with_capacity(selected.len()), 0i64, 0i64);
    for &c in &selected {
        cancel.check()?;
        let status = state.classify_until(ctx, c, false, true, eval_budget, cancel)?.status();
        let mut row = vec![("cap", int(c as i64)), ("status", text(status.as_str()))];
        match status {
            Status::Admissible => {
                row.push(("blocked", Value::Bool(false)));
                row.extend(rims[c].fields());
                row.push(("undefined", Value::Null));
                grip_n += rims[c].n();
            }
            Status::Blocked => {
                row.push(("blocked", Value::Bool(true)));
                row.extend(Rim::undefined());
                row.push(("undefined", text("cap_not_admissible")));
            }
            Status::Uncertain => {
                uncertain += 1;
                row.push(("blocked", Value::Null));
                row.extend(Rim::undefined());
                row.push(("undefined", text("uncertain_under_budget")));
            }
            other => return Err(format!("cap {c}: a classification has status {}", other.as_str()).into()),
        }
        rows.push(obj(row));
    }
    let grip_n_undefined = if selected.len() < POLES {
        Some("caps_selected")
    } else if uncertain > 0 {
        Some("uncertain_caps")
    } else {
        None
    };
    Ok(obj(vec![
        ("status", text("ok")),
        ("digest", text(&state.digest(ctx))),
        ("rows", Value::Array(rows)),
        ("complete", Value::Bool(uncertain == 0)),
        ("uncertain_caps", int(uncertain)),
        ("grip_n", if grip_n_undefined.is_none() { int(grip_n) } else { Value::Null }),
        ("grip_n_undefined", grip_n_undefined.map_or(Value::Null, text)),
    ]))
}

/// What a line over the steps of a solve shows of a state (ADR-D02.22): N and the pieces at each height.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Counts {
    /// N: the misaligned cut cells on all cuts, on a grip or off it.
    pub n: i64,
    /// How many pieces stand at each left height that occurs.
    pub heights: BTreeMap<i64, i64>,
}

impl Counts {
    /// The pieces above height 6.
    pub fn above_6(&self) -> i64 {
        self.heights.range(7..).map(|(_, pieces)| pieces).sum()
    }

    /// The largest height above 6 that a piece stands at, or `None` where none stands above 6.
    pub fn largest_above_6(&self) -> Option<i64> {
        self.heights.range(7..).next_back().map(|(&height, _)| height)
    }
}

/// What the three gauges of ADR-D02.22 show of a state: its counts and the status of every cap.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Standing {
    pub counts: Counts,
    /// The status of each of the 600 caps, by its number.
    pub caps: Vec<Status>,
}

impl Standing {
    /// The caps that cannot turn, ascending by their number.
    pub fn blocked(&self) -> Vec<u32> {
        (0..).zip(&self.caps).filter(|(_, &status)| status == Status::Blocked).map(|(cap, _)| cap).collect()
    }
}

/// The gauges of `state` in one read of its pose facts, which `cancel` ends between two items, a cap's pose groups
/// included. A stopped read leaves `state` with the caches that it had.
pub fn standing_until(ctx: &Context, state: &mut State, cancel: Cancel) -> Result<Standing, Halt> {
    let saved = state.cache_snapshot();
    let out = standing_inner(ctx, state, cancel);
    if matches!(out, Err(Halt::Cancelled)) {
        state.restore_cache(saved);
    }
    out
}

fn standing_inner(ctx: &Context, state: &mut State, cancel: Cancel) -> Result<Standing, Halt> {
    let counts = counts_until(ctx, state, cancel)?;
    let status = |c| Ok(state.classify_until(ctx, c, false, true, None, cancel)?.status());
    Ok(Standing { counts, caps: (0..POLES).map(status).collect::<Result<_, Halt>>()? })
}

/// N and the heights of `state` in one read of its pose facts, which `cancel` ends between two items.
pub fn counts_until(ctx: &Context, state: &State, cancel: Cancel) -> Result<Counts, Halt> {
    let t = tables_until(ctx, cancel)?;
    let facts = pose_facts_until(ctx, t, state, cancel)?;
    let heights = left_stats(&facts, &pose_counts(state)).counts;
    let dom = domains_until(ctx, t, state, &facts, cancel)?;
    let mut n = 0;
    seam_scan(t, &dom, cancel, |_, _, occ| n += i64::from(occ != 0))?;
    Ok(Counts { n, heights })
}

/// The rim of cap c on a state, counted over [`cap_cells`]; it is the cap's rim when c is admissible there.
fn cap_rim_until(ctx: &Context, t: &Tables, state: &State, c: usize, cancel: Cancel) -> Result<Rim, Halt> {
    let facts = pose_facts_until(ctx, t, state, cancel)?;
    let dom = domains_until(ctx, t, state, &facts, cancel)?;
    let mut rim = Rim::default();
    for (_, _, occ) in cap_cells_until(ctx, t, &dom, c, cancel)? {
        rim.add(occ);
    }
    Ok(rim)
}

/// JI.6 `release_check`: the one-letter [`word_check`] of a released letter, whose fields it carries unchanged
/// (JI.11), plus the rim of the letter's cap (its grip) before and after the letter, the cap's floor and the change
/// of N_c. The optional `cap` names the cap whose straddler count supplies delta-u, as in the word check. A refused
/// letter (its cap blocked, or uncertain under the budget) leaves the end state and both rims undefined, never zero,
/// with the reason in `rim_undefined`. A twist at an admissible cap moves its inside pieces rigidly, so the cap stays
/// admissible and its floor F_c is the same after the letter. A `cap` outside 0..599 is refused (JI.45) and nothing is
/// read; the start state never changes.
pub fn release_check(
    ctx: &Context,
    start: &State,
    letter: &([i64; 2], Twist),
    cap: Option<i64>,
    eval_budget: Option<u64>,
) -> Result<Value, String> {
    Ok(release_check_until(ctx, start, letter, cap, eval_budget, Cancel::NEVER)?)
}

/// [`release_check`], which `cancel` ends before the first item and between its steps without changing `start`.
pub fn release_check_until(
    ctx: &Context,
    start: &State,
    letter: &([i64; 2], Twist),
    cap: Option<i64>,
    eval_budget: Option<u64>,
    cancel: Cancel,
) -> Result<Value, Halt> {
    let (checked, end) =
        word_check_state_until(ctx, start, std::slice::from_ref(letter), None, cap, eval_budget, cancel)?;
    let Value::Object(mut fields) = checked else {
        return Err("a word check answers with an object".into());
    };
    if fields.get("status").and_then(Value::as_str) != Some("ok") {
        return Ok(Value::Object(fields));
    }
    let twist = &letter.1;
    let c = twist.grip;
    let rim: Vec<(&str, Value)> = match fields.get("failing_status").and_then(Value::as_str) {
        None => {
            let t = tables_until(ctx, cancel)?;
            let before = cap_rim_until(ctx, t, start, c, cancel)?;
            let end =
                end.ok_or_else(|| Halt::Failed(format!("cap {c}: an admissible letter produced no end state")))?;
            let after = cap_rim_until(ctx, t, &end, c, cancel)?;
            if after.floor() != before.floor() {
                return Err(format!("cap {c}: the floor changed under a twist at the cap").into());
            }
            vec![
                ("rim_before", obj(before.fields())),
                ("rim_after", obj(after.fields())),
                ("floor", int(before.floor())),
                ("delta_N_c", int(after.n() - before.n())),
                ("rim_undefined", Value::Null),
            ]
        }
        Some(status) => {
            let reason = match status {
                "blocked" => "cap_not_admissible",
                "uncertain" => "uncertain_under_budget",
                _ => "letter_refused",
            };
            vec![
                ("rim_before", Value::Null),
                ("rim_after", Value::Null),
                ("floor", Value::Null),
                ("delta_N_c", Value::Null),
                ("rim_undefined", text(reason)),
            ]
        }
    };
    fields.insert("letter_cap".to_owned(), int(c as i64));
    fields.extend(rim.into_iter().map(|(name, value)| (name.to_owned(), value)));
    Ok(Value::Object(fields))
}

// ------------------------------------------------------------------------------------------------ covers (JI.12)

/// A cover needs at least this many face pieces on each side (JI.12; J1's `THRESHOLD`).
const THRESHOLD: i64 = 10;

/// The number of caps that meet a cap: the 81st largest product n_0·n_x (the cap itself is the first) bounds them.
const MEETING: usize = 80;

/// KN7.10: a job whose declared allowance cannot admit further work is cut off with this budget's code.
const KERNEL_COST: &str = "KN7:budget.kernel_cost";

/// The caps meeting cap c (J1's `meeting_caps`), in cap-ID order: every other cap d whose product n_c·n_d is at least
/// the 81st largest product n_0·n_x, decided in Q(√5). Every cap meets 80.
fn meeting_caps(ctx: &Context, c: usize) -> Result<Vec<usize>, String> {
    let poles = &ctx.model.poles;
    let mut dots: Vec<Q5> = poles.iter().map(|n| dot(&poles[0], n)).collect();
    dots.sort_by(|x, y| cmp_q5(y, x));
    let threshold = &dots[MEETING];
    let caps: Vec<usize> =
        (0..POLES).filter(|&d| d != c && cmp_q5(&dot(&poles[c], &poles[d]), threshold) != Ordering::Less).collect();
    if caps.len() != MEETING {
        return Err(format!("cap {c} meets {} caps, not {MEETING}", caps.len()));
    }
    Ok(caps)
}

/// The piece of every domain's chamber: (domain, chamber) to piece.
fn holders(dom: &Domains) -> HashMap<(u32, u32), u32> {
    let mut holder = HashMap::with_capacity(NP);
    for (d, members) in dom.members.iter().enumerate() {
        for &p in members {
            holder.insert((d as u32, dom.cham[p as usize]), p);
        }
    }
    holder
}

/// One face piece of a cut (J1's `seams.face`): the piece, whether it holds its cell's upper side (inside the cap) or
/// its lower side (outside), and whether its domain holds the cell on both sides.
struct FacePiece {
    piece: u32,
    inside: bool,
    aligned: bool,
}

/// The face of an admissible cap from its cut cells: the holder of every held side of every cell. The core holds a
/// lattice cell's lower side and is no piece.
fn face(t: &Tables, holder: &HashMap<(u32, u32), u32>, cells: &[(u32, u32, u8)]) -> Result<Vec<FacePiece>, String> {
    let held = |d: u32, chamber: u32| {
        holder.get(&(d, chamber)).copied().ok_or_else(|| format!("no piece of domain {d} holds chamber {chamber}"))
    };
    let mut face = Vec::new();
    for &(d, ti, occ) in cells {
        let (lo, up) = (t.lo[ti as usize], t.up[ti as usize]);
        if occ != 1 {
            face.push(FacePiece { piece: held(d, up)?, inside: true, aligned: occ == 0 });
        }
        if occ != 2 && lo != CORE {
            face.push(FacePiece { piece: held(d, lo)?, inside: false, aligned: occ == 0 });
        }
    }
    Ok(face)
}

/// One direction of a cover (J1's `exact_covers`): the face pieces of the covered cap's cut that lie inside the
/// covering cap, counted by side and by alignment, and the face pieces among the covering cap's straddlers (a
/// straddler is not inside). The covering cap covers when the four counts are equal and at least [`THRESHOLD`].
fn cover_answer(face: &[FacePiece], inside: &[u32], straddlers: &[u32]) -> Value {
    let (mut n_in, mut n_out, mut a_in, mut a_out) = (0i64, 0i64, 0i64, 0i64);
    for f in face.iter().filter(|f| inside.binary_search(&f.piece).is_ok()) {
        if f.inside {
            n_in += 1;
            a_in += f.aligned as i64;
        } else {
            n_out += 1;
            a_out += f.aligned as i64;
        }
    }
    let mut on_face: Vec<u32> = face.iter().map(|f| f.piece).filter(|p| straddlers.binary_search(p).is_ok()).collect();
    on_face.sort_unstable();
    let counts = vec![
        ("inside", int(n_in)),
        ("outside", int(n_out)),
        ("aligned_inside", int(a_in)),
        ("aligned_outside", int(a_out)),
    ];
    obj(vec![
        ("covers", Value::Bool(n_in >= THRESHOLD && n_in == n_out && n_out == a_in && a_in == a_out)),
        ("counts", obj(counts)),
        ("straddlers", ids(&on_face)),
    ])
}

/// The rim of an admissible cap from its cut cells.
fn rim_of(cells: &[(u32, u32, u8)]) -> Rim {
    let mut rim = Rim::default();
    for &(_, _, occ) in cells {
        rim.add(occ);
    }
    rim
}

/// JI.12 `covers` (J1's `covers_query`): every cap d meeting the named cap c, in cap-ID order, with the exact answer in
/// both directions. "d covers c" counts the face pieces of c's cut that lie inside d, and names the face pieces that
/// straddle d when d is blocked; "c covers d" counts d's face pieces inside c and is not applicable, with its reason,
/// when d is blocked or closed (N_d = 0). The named cap must be admissible and misaligned: a blocked or closed cap
/// is an error with no answers. Nothing ranks, marks or orders the caps beyond their IDs. A cap outside 0..599 is
/// refused (JI.45). When the classification budget leaves a cap uncertain, the job is cut off with
/// `KN7:budget.kernel_cost` and has no answers (KN7.4). The state never changes.
pub fn covers(ctx: &Context, state: &mut State, cap: i64, eval_budget: Option<u64>) -> Result<Value, String> {
    Ok(covers_until(ctx, state, cap, eval_budget, Cancel::NEVER)?)
}

/// [`covers`], which `cancel` ends before the first item and between meeting caps and their classifications.
pub fn covers_until(
    ctx: &Context,
    state: &mut State,
    cap: i64,
    eval_budget: Option<u64>,
    cancel: Cancel,
) -> Result<Value, Halt> {
    let saved = state.cache_snapshot();
    let out = covers_inner(ctx, state, cap, eval_budget, cancel);
    if matches!(out, Err(Halt::Cancelled)) {
        state.restore_cache(saved);
    }
    out
}

fn covers_inner(
    ctx: &Context,
    state: &mut State,
    cap: i64,
    eval_budget: Option<u64>,
    cancel: Cancel,
) -> Result<Value, Halt> {
    cancel.check()?;
    let c = match cap_index("cap", cap) {
        Ok(c) => c,
        Err(refused) => return Ok(refused),
    };
    let t = tables_until(ctx, cancel)?;
    let menu = state.menu_arc();
    let pin = |value: Option<&String>| value.map_or(Value::Null, |s| text(s));
    let parameters = obj(vec![
        ("cap", int(c as i64)),
        ("threshold", int(THRESHOLD)),
        ("menu_identity", pin(menu.as_ref().map(|m| &m.identity))),
        ("menu_order_digest", pin(menu.as_ref().map(|m| &m.order))),
    ]);
    let domain = meeting_caps(ctx, c)?;
    let digest = state.digest(ctx);
    let result = |status: &str, answers: Vec<Value>, message: Option<String>, by: Option<&str>| {
        obj(vec![
            ("status", text(status)),
            ("input_digest", text(&digest)),
            ("parameters", parameters.clone()),
            ("domain", Value::Array(domain.iter().map(|&d| int(d as i64)).collect())),
            ("answers", Value::Array(answers)),
            ("message", message.map_or(Value::Null, |m| text(&m))),
            ("by", by.map_or(Value::Null, text)),
        ])
    };
    let cut_off = |x: usize| {
        let message = format!("cap {x}: the classification budget ends before the cap is classified");
        result("cut_off", Vec::new(), Some(message), Some(KERNEL_COST))
    };
    let named = state.classify_until(ctx, c, true, false, eval_budget, cancel)?;
    if named.uncertain > 0 {
        return Ok(cut_off(c));
    }
    if named.straddle.is_some() {
        return Ok(result("error", Vec::new(), Some(format!("cap {c}: blocked")), None));
    }
    let facts = pose_facts_until(ctx, t, state, cancel)?;
    let dom = domains_until(ctx, t, state, &facts, cancel)?;
    let cells_c = cap_cells_until(ctx, t, &dom, c, cancel)?;
    if rim_of(&cells_c).n() == 0 {
        return Ok(result("error", Vec::new(), Some(format!("cap {c}: closed (not misaligned)")), None));
    }
    let inside_c = named.inside.unwrap_or_default();
    let holder = holders(&dom);
    let face_c = face(t, &holder, &cells_c)?;
    let mut answers = Vec::with_capacity(domain.len());
    for &d in &domain {
        cancel.check()?;
        let cl = state.classify_until(ctx, d, true, false, eval_budget, cancel)?;
        if cl.uncertain > 0 {
            return Ok(cut_off(d));
        }
        let blocked = cl.straddle.is_some();
        let straddlers = if blocked {
            let set = state.straddler_set_until(ctx, d, eval_budget, cancel)?;
            if set.uncertain > 0 {
                return Ok(cut_off(d));
            }
            set.pieces
        } else {
            Vec::new()
        };
        let inside_d = cl.inside.unwrap_or_default();
        let c_covers_d = if blocked {
            obj(vec![("reason", text("blocked")), ("status", text("not_applicable"))])
        } else {
            let cells_d = cap_cells_until(ctx, t, &dom, d, cancel)?;
            if rim_of(&cells_d).n() == 0 {
                obj(vec![("reason", text("closed")), ("status", text("not_applicable"))])
            } else {
                cover_answer(&face(t, &holder, &cells_d)?, &inside_c, &[])
            }
        };
        answers.push(obj(vec![
            ("cap", int(d as i64)),
            ("d_covers_c", cover_answer(&face_c, &inside_d, &straddlers)),
            ("c_covers_d", c_covers_d),
        ]));
    }
    Ok(result("completed", answers, None, None))
}

// ------------------------------------------------------------------------------------------- repair list (JI.12)

/// The tie rule of a repair row's y and z (JI.12; J1's `TIE_RULE`).
const TIE_RULE: &str = "lowest value, then smaller pinned index";

/// The cut cells of pole 0 and the stabiliser of pole 0 in K⁺, which carry the cells of one domain's cut to the cells
/// they land on in another domain under a twist ([`score`]).
pub(super) struct CellIndex {
    /// The four poles nearest pole 0, ascending.
    near0: [u16; 4],
    /// The index of every cut cell of pole 0, by its upper chamber.
    local0: HashMap<u32, u32>,
    /// For each element s of the stabiliser, in `stab0` order, the index of the cell s carries each cell to.
    sigma: Vec<Vec<u32>>,
    /// The position in `stab0` of the element carrying near0[0] and near0[1] to near0[j1] and near0[j2].
    pair: [[usize; 4]; 4],
}

impl CellIndex {
    /// Builds the index once inside [`Tables::build_until`] and checks what [`score_until`] relies on: every frame F_e
    /// carries pole 0 to pole e, pole 0 has exactly four nearest poles, and its stabiliser acts on them sharply
    /// 2-transitively, so an element of the stabiliser is known by the images of the first two.
    pub(super) fn build_from_parts(
        ctx: &Context,
        up: &[u32],
        by_pole: &[Vec<u32>],
        piece_of: &[u32],
        cancel: Cancel,
    ) -> Result<CellIndex, Halt> {
        let (kp, poles) = (&ctx.kplus, &ctx.model.poles);
        if (0..POLES).any(|e| kp.perms[kp.frame_idx[e] as usize][0] as usize != e) {
            return Err("a frame does not carry pole 0 to its pole".into());
        }
        let mut by_dot: Vec<(Q5, usize)> = Vec::with_capacity(POLES - 1);
        for e in 1..POLES {
            if e % 64 == 0 {
                cancel.check()?;
            }
            by_dot.push((dot(&poles[0], &poles[e]), e));
        }
        by_dot.sort_by(|x, y| cmp_q5(&y.0, &x.0).then(x.1.cmp(&y.1)));
        if cmp_q5(&by_dot[0].0, &by_dot[3].0) != Ordering::Equal
            || cmp_q5(&by_dot[3].0, &by_dot[4].0) != Ordering::Greater
        {
            return Err("pole 0 does not have exactly four nearest poles".into());
        }
        let near0: [u16; 4] = std::array::from_fn(|j| by_dot[j].1 as u16);
        let cells = &by_pole[0];
        let local0: HashMap<u32, u32> = cells.iter().enumerate().map(|(i, &ti)| (up[ti as usize], i as u32)).collect();
        if local0.len() != cells.len() {
            return Err("two cut cells of pole 0 share an upper chamber".into());
        }
        let mut sigma = Vec::with_capacity(kp.stab0.len());
        let mut pair = [[usize::MAX; 4]; 4];
        for (pos, &s) in kp.stab0.iter().enumerate() {
            cancel.check()?;
            let perm = &kp.perms[s as usize];
            let at = |j: usize| near0.iter().position(|&n| n == perm[near0[j] as usize]);
            let (Some(j1), Some(j2)) = (at(0), at(1)) else {
                return Err(format!("stabiliser element {s} moves a nearest pole of pole 0 away").into());
            };
            if pair[j1][j2] != usize::MAX {
                return Err("the stabiliser of pole 0 is not sharply 2-transitive on its nearest poles".into());
            }
            pair[j1][j2] = pos;
            let prod = kp.products(s);
            let mut row = Vec::with_capacity(cells.len());
            for (idx, &ti) in cells.iter().enumerate() {
                if idx % 256 == 0 {
                    cancel.check()?;
                }
                let (o, tr) = ctx.regions.rep_of(up[ti as usize] as usize);
                let image = piece_of[o * ORDER + prod[tr as usize] as usize];
                let mapped = local0
                    .get(&image)
                    .copied()
                    .ok_or_else(|| format!("stabiliser element {s} moves a cut cell of pole 0"))?;
                row.push(mapped);
            }
            sigma.push(row);
        }
        if (0..4).any(|j1| (0..4).any(|j2| j1 != j2 && pair[j1][j2] == usize::MAX)) {
            return Err("the stabiliser of pole 0 is not transitive on pairs of its nearest poles".into());
        }
        Ok(CellIndex { near0, local0, sigma, pair })
    }
}

/// One domain's side of a cap's cut (an entry of rim.py's `rim_sets`): the world images of the four poles nearest the
/// cut's pole in the domain's frame (exact and proven 2^40 intervals), the cells the domain holds on the upper side
/// (inside the cap) by their index at pole 0, and a mark for each cell it holds on the lower side.
struct Side {
    near: [Vec4; 4],
    near_iv: Option<[Iv4; 4]>,
    ins: Vec<u32>,
    outs: Vec<bool>,
}

/// Reusable chamber-marking buffer (708 KB) owned by a single `RepairSearch` so scoring never reallocates it.
struct MarkBuf {
    stamp: Vec<u32>,
    epoch: u32,
}

impl MarkBuf {
    fn new() -> MarkBuf {
        MarkBuf { stamp: vec![0u32; NP + 1], epoch: 0 }
    }

    fn next_stamp(&mut self) -> u32 {
        if self.epoch == u32::MAX {
            self.stamp.fill(0);
            self.epoch = 0;
        }
        self.epoch += 1;
        self.epoch
    }
}

/// The sides of an admissible cap's cut, one for each domain with cut cells ([`cap_cells`] lists them domain by
/// domain). A cell at pole e of a domain's frame has the index of the cell at pole 0 that F_e⁻¹ carries it to.
fn sides_from_near(
    ctx: &Context,
    t: &Tables,
    ix: &CellIndex,
    dom_near: &[([Vec4; 4], Option<[Iv4; 4]>)],
    cells: &[(u32, u32, u8)],
) -> Result<Vec<Side>, String> {
    let kp = &ctx.kplus;
    let mut sides: Vec<Side> = Vec::new();
    let mut open: Option<(u32, u16)> = None;
    for &(d, ti, occ) in cells {
        let back = match open {
            Some((current, back)) if current == d => back,
            _ => {
                let frame = kp.frame_idx[t.pole[ti as usize] as usize] as usize;
                let (near, near_iv) = &dom_near[d as usize];
                sides.push(Side {
                    near: near.clone(),
                    near_iv: *near_iv,
                    ins: Vec::new(),
                    outs: vec![false; ix.local0.len()],
                });
                open = Some((d, kp.inv[frame]));
                kp.inv[frame]
            }
        };
        let up = t.up[ti as usize];
        let at0 = if back == 0 { up } else { t.image(ctx, up as usize, back)? };
        let i = *ix.local0.get(&at0).ok_or_else(|| format!("cut cell {ti} has no cell at pole 0"))?;
        let side = sides.last_mut().ok_or("a cut cell without a side")?;
        if occ != 1 {
            side.ins.push(i);
        }
        if occ != 2 {
            side.outs[i as usize] = true;
        }
    }
    Ok(sides)
}

/// Active cut cells and domain `near` frames for one cap `c` directly from `state`, without computing tree facts
/// or full-state domain IDs: a pose `P` contributes cells to cap `c` iff `Pᵀ n_c = n_e` for a pole `e` (checked
/// in O(log 600) by proven 2^40 interval rejection plus exact check), and two active poses lie in the same right
/// `K⁺`-coset iff their four world nearest poles `{P F_e u_j}` coincide as a set (O(1) hash lookup, yielding
/// `k = F_{e_rep} s F_e⁻¹` directly from `CellIndex::pair` with zero `matmul`).
fn cap_cells_direct_until(
    ctx: &Context,
    t: &Tables,
    state: &State,
    c: usize,
    mark: &mut MarkBuf,
    cancel: Cancel,
) -> Result<(Vec<([Vec4; 4], Option<[Iv4; 4]>)>, Vec<(u32, u32, u8)>), Halt> {
    let (cosets, coset_meta, coset_id, _k_id, slot) = state.coset_entries();
    let (kp, model, ix) = (&ctx.kplus, &ctx.model, &t.cell_index);
    let poles = &model.poles;
    let f_c = kp.frame_idx[c] as usize;
    let near_c: [Vec4; 4] = std::array::from_fn(|j| poles[kp.perms[f_c][ix.near0[j] as usize] as usize].clone());
    let near_c_iv: [Iv4; 4] = std::array::from_fn(|j| model.pole_iv[kp.perms[f_c][ix.near0[j] as usize] as usize]);
    let mut dom_near: Vec<([Vec4; 4], Option<[Iv4; 4]>)> = vec![(near_c, Some(near_c_iv))];
    let mut pole_of_dom: Vec<usize> = vec![c];
    let mut by_near: HashMap<[Vec4; 4], (u16, usize)> = HashMap::new();
    let mut dom_of_coset: Vec<u16> = vec![u16::MAX; cosets.len()];
    let mut kpart_of_coset: Vec<u16> = vec![0u16; cosets.len()];
    dom_of_coset[0] = 0;
    for (uid, h) in cosets.iter().enumerate().skip(1) {
        cancel.check()?;
        let m = h.as_deref().expect("off-lattice coset");
        let meta = coset_meta[uid].as_deref();
        let g_iv = meta.and_then(|x| x.iv.as_ref());
        let g_small = meta.and_then(|x| x.small.as_ref());
        let Some(ep) = model.pole_of_pullback(m, g_iv, g_small, c) else {
            continue;
        };
        let fe = kp.frame_idx[ep] as usize;
        let near_poles: [usize; 4] = std::array::from_fn(|j| kp.perms[fe][ix.near0[j] as usize] as usize);
        let near: [Vec4; 4] = std::array::from_fn(|j| {
            let np = near_poles[j];
            g_small
                .and_then(|sm| small_matvec_pole(sm, &model.n1[np], &model.n2[np]))
                .unwrap_or_else(|| matvec(m, &poles[np]))
        });
        let mut key = near.clone();
        key.sort_by(cmp_triples);
        if let Some(&(d, rep_e)) = by_near.get(&key) {
            let rep_near = &dom_near[d as usize].0;
            let j1 = rep_near
                .iter()
                .position(|v| *v == near[0])
                .ok_or("active coset near-set disagrees on first pole")?;
            let j2 = rep_near
                .iter()
                .position(|v| *v == near[1])
                .ok_or("active coset near-set disagrees on second pole")?;
            let s_pos = ix.pair[j1][j2];
            if s_pos >= kp.stab0.len() {
                return Err("active coset near-set mapped two nearest poles to one".into());
            }
            let s = kp.stab0[s_pos];
            let k = kp.compose(kp.frame_idx[rep_e], kp.compose(s, kp.inv[fe]));
            dom_of_coset[uid] = d;
            kpart_of_coset[uid] = k;
        } else {
            let d = u16::try_from(dom_near.len()).map_err(|_| "active domain count exceeds u16")?;
            let near_iv = g_iv.and_then(|iv| {
                let a = iv_matvec(iv, &model.pole_iv[near_poles[0]])?;
                let b = iv_matvec(iv, &model.pole_iv[near_poles[1]])?;
                let c2 = iv_matvec(iv, &model.pole_iv[near_poles[2]])?;
                let d2 = iv_matvec(iv, &model.pole_iv[near_poles[3]])?;
                Some([a, b, c2, d2])
            });
            dom_of_coset[uid] = d;
            kpart_of_coset[uid] = 0;
            dom_near.push((near, near_iv));
            pole_of_dom.push(ep);
            by_near.insert(key, (d, ep));
        }
    }
    let mut e_orig_of_coset: Vec<u16> = vec![u16::MAX; cosets.len()];
    for uid in 0..cosets.len() {
        let d = dom_of_coset[uid];
        if d != u16::MAX {
            let k = kpart_of_coset[uid];
            e_orig_of_coset[uid] = kp.perms[kp.inv[k as usize] as usize][pole_of_dom[d as usize]];
        }
    }
    let mut active_chambers: Vec<Vec<u32>> = vec![Vec::new(); dom_near.len()];
    let mut has_lattice = false;
    for (p, (&uid, &sp)) in coset_id.iter().zip(slot).enumerate() {
        if p % CHECKED == 0 {
            cancel.check()?;
        }
        let e_orig = e_orig_of_coset[uid as usize];
        if e_orig != u16::MAX {
            let d = dom_of_coset[uid as usize];
            if d == 0 {
                has_lattice = true;
            }
            if ((t.touch_bits[sp as usize][e_orig as usize / 64] >> (e_orig % 64)) & 1) != 0 {
                let k = kpart_of_coset[uid as usize];
                let q = if k == 0 {
                    sp
                } else {
                    let (o, tr) = ctx.regions.rep_of(sp as usize);
                    t.piece_of[o * ORDER + kp.compose(k, tr) as usize]
                };
                active_chambers[d as usize].push(q);
            }
        }
    }
    let mut cells = Vec::new();
    for (d, chambers) in active_chambers.iter().enumerate() {
        cancel.check()?;
        if chambers.is_empty() && !(d == 0 && has_lattice) {
            continue;
        }
        let stamp = mark.next_stamp();
        for &q in chambers {
            mark.stamp[q as usize] = stamp;
        }
        if d == 0 {
            mark.stamp[CORE as usize] = stamp;
        }
        for &ti in &t.by_pole[pole_of_dom[d]] {
            let lo_held = mark.stamp[t.lo[ti as usize] as usize] == stamp;
            let up_held = mark.stamp[t.up[ti as usize] as usize] == stamp;
            let occ = match (lo_held, up_held) {
                (false, false) => continue,
                (true, true) => 0u8,
                (true, false) => 1,
                (false, true) => 2,
            };
            cells.push((d as u32, ti, occ));
        }
    }
    Ok((dom_near, cells))
}

#[inline]
fn iv4_overlap(a: &Iv4, b: &Iv4) -> bool {
    (0..4).all(|k| a[k].0 <= b[k].1 && b[k].0 <= a[k].1)
}

enum Score {
    Blocked,
    Uncertain,
    Open { now: i64, after: Vec<i64>, inside: Vec<u32> },
}

struct Trial {
    state: State,
}

impl Trial {
    fn new(state: State) -> Trial {
        Trial { state }
    }
}

/// J1's `Restorer.scores(c)` on a trial state: c's status and, when c is admissible, N_c and N_c after each twist g of
/// `twists` (rim.py's `misalignment`). Uses proven 2^40 interval overlap to reject non-matching `(g, side)` pairs
/// before exact `Q5` equality verification; falls back to exact `HashMap` lookup if any interval is absent.
#[allow(clippy::too_many_arguments)]
fn score_until(
    ctx: &Context,
    t: &Tables,
    trial: &mut Trial,
    c: usize,
    twists: &[Twist],
    twist_ivs: &[Option<IvMat>],
    need_inside: bool,
    budget: Option<u64>,
    mark: &mut MarkBuf,
    cancel: Cancel,
) -> Result<Score, Halt> {
    let cl = trial.state.classify_until(ctx, c, need_inside, true, budget, cancel)?;
    match cl.status() {
        Status::Admissible => {}
        Status::Blocked => return Ok(Score::Blocked),
        Status::Uncertain => return Ok(Score::Uncertain),
        other => return Err(format!("cap {c}: a classification has status {}", other.as_str()).into()),
    }
    let inside = cl.inside.unwrap_or_default();
    let (dom_near, cells) = cap_cells_direct_until(ctx, t, &trial.state, c, mark, cancel)?;
    let rim = rim_of(&cells);
    let now = rim.n();
    if now == 0 {
        return Ok(Score::Open { now, after: Vec::new(), inside });
    }
    let ix = &t.cell_index;
    let sides = sides_from_near(ctx, t, ix, &dom_near, &cells)?;
    let mut target_ivs: Vec<(i64, i64, usize, usize)> = Vec::new();
    let mut all_targets_iv = true;
    for (s, side) in sides.iter().enumerate().filter(|(_, side)| side.outs.contains(&true)) {
        match &side.near_iv {
            Some(niv) => {
                for j in 0..4 {
                    target_ivs.push((niv[j][0].0, niv[j][0].1, s, j));
                }
            }
            None => all_targets_iv = false,
        }
    }
    if all_targets_iv {
        target_ivs.sort_unstable_by_key(|&(lo, _, _, _)| lo);
    }
    let mut targets_exact: Option<HashMap<&Vec4, Vec<(usize, usize)>>> = None;
    let identity = identity4();
    let mut after = Vec::with_capacity(twists.len());
    for (gi, g) in twists.iter().enumerate() {
        cancel.check()?;
        if *g.matrix == identity {
            after.push(now);
            continue;
        }
        let g_iv = twist_ivs.get(gi).copied().flatten();
        let mut matches = 0i64;
        for side in sides.iter().filter(|side| !side.ins.is_empty()) {
            if all_targets_iv {
                if let (Some(giv), Some(siv)) = (g_iv.as_ref(), side.near_iv.as_ref()) {
                    if let (Some(u1_iv), Some(u2_iv)) = (iv_matvec(giv, &siv[0]), iv_matvec(giv, &siv[1])) {
                        let end = target_ivs.partition_point(|&(t_lo, _, _, _)| t_lo <= u1_iv[0].1);
                        let mut exact_u1: Option<Vec4> = None;
                        let mut exact_u2: Option<Vec4> = None;
                        'cand: for &(_, t_hi, s2, j1) in &target_ivs[..end] {
                            if t_hi < u1_iv[0].0 {
                                continue;
                            }
                            let target = &sides[s2];
                            let tiv = target.near_iv.as_ref().expect("all targets have iv");
                            if !iv4_overlap(&u1_iv, &tiv[j1]) {
                                continue;
                            }
                            for j2 in 0..4 {
                                if j2 == j1 || !iv4_overlap(&u2_iv, &tiv[j2]) {
                                    continue;
                                }
                                let u1 = exact_u1.get_or_insert_with(|| matvec(&g.matrix, &side.near[0]));
                                if *u1 != target.near[j1] {
                                    continue 'cand;
                                }
                                let u2 = exact_u2.get_or_insert_with(|| matvec(&g.matrix, &side.near[1]));
                                if *u2 != target.near[j2] {
                                    continue;
                                }
                                let sigma =
                                    ix.sigma.get(ix.pair[j1][j2]).ok_or("a twist carries two nearest poles to one")?;
                                matches += side.ins.iter().filter(|&&i| target.outs[sigma[i as usize] as usize]).count()
                                    as i64;
                                break 'cand;
                            }
                        }
                        continue;
                    }
                }
            }
            let targets = targets_exact.get_or_insert_with(|| {
                let mut map: HashMap<&Vec4, Vec<(usize, usize)>> = HashMap::new();
                for (s, side) in sides.iter().enumerate().filter(|(_, side)| side.outs.contains(&true)) {
                    for (j, v) in side.near.iter().enumerate() {
                        map.entry(v).or_default().push((s, j));
                    }
                }
                map
            });
            let Some(found) = targets.get(&matvec(&g.matrix, &side.near[0])) else {
                continue;
            };
            let u2 = matvec(&g.matrix, &side.near[1]);
            for &(s2, j1) in found {
                let target = &sides[s2];
                let Some(j2) = target.near.iter().position(|v| *v == u2) else {
                    continue;
                };
                let sigma = ix.sigma.get(ix.pair[j1][j2]).ok_or("a twist carries two nearest poles to one")?;
                matches += side.ins.iter().filter(|&&i| target.outs[sigma[i as usize] as usize]).count() as i64;
                break;
            }
        }
        after.push(rim.n_in + rim.n_out - 2 * matches);
    }
    Ok(Score::Open { now, after, inside })
}

/// The item of lowest value, the smaller index on a tie ([`TIE_RULE`]).
fn lowest(values: &[i64]) -> Result<usize, String> {
    values.iter().enumerate().min_by_key(|&(k, &v)| (v, k)).map(|(k, _)| k).ok_or_else(|| "a cap without twists".into())
}

/// Why a repair list stopped before it completed.
enum Stop {
    /// The caller's cancellation, observed at a check.
    Cancelled,
    /// The pair budget is spent.
    Pairs,
    /// The classification budget leaves this cap uncertain.
    Uncertain(usize),
}

/// A repair list's input, its meeting caps once found, its budgets, and what it has tried so far.
struct RepairJob {
    digest: String,
    parameters: Value,
    meeting: Vec<usize>,
    max_pairs: Option<u64>,
    cancel_after: Option<u64>,
    checks: u64,
    outcomes: Vec<Value>,
    rows: Vec<Value>,
    done: Vec<Value>,
}

impl RepairJob {
    /// J1's check before an item is opened and before each later meeting cap: the cancellation first, observed at
    /// check number `cancel_after` + 1, then the pair budget.
    fn check(&mut self) -> Option<Stop> {
        self.checks += 1;
        if self.cancel_after.is_some_and(|n| self.checks > n) {
            Some(Stop::Cancelled)
        } else if self.max_pairs.is_some_and(|m| self.outcomes.len() as u64 >= m) {
            Some(Stop::Pairs)
        } else {
            None
        }
    }

    /// The answer: only a completed list has rows; the outcomes of a stopped one are coverage, never a negative claim.
    fn answer(self, status: &str, message: Option<String>, by: Option<&str>) -> Value {
        let coverage = obj(vec![
            ("pairs_tried", int(self.outcomes.len() as i64)),
            ("items_done", Value::Array(self.done)),
            ("meeting_caps", Value::Array(self.meeting.iter().map(|&d| int(d as i64)).collect())),
        ]);
        obj(vec![
            ("status", text(status)),
            ("input_digest", text(&self.digest)),
            ("parameters", self.parameters),
            ("coverage", coverage),
            ("rows", if status == "completed" { Value::Array(self.rows) } else { Value::Null }),
            ("outcomes", Value::Array(self.outcomes)),
            ("message", message.map_or(Value::Null, |m| text(&m))),
            ("by", by.map_or(Value::Null, text)),
        ])
    }

    fn stopped(self, stop: Stop) -> Value {
        match stop {
            Stop::Cancelled => self.answer("cancelled", None, None),
            Stop::Pairs => self.answer("cut_off", None, Some(KERNEL_COST)),
            Stop::Uncertain(x) => {
                let message = format!("cap {x}: the classification budget ends before the cap is classified");
                self.answer("cut_off", Some(message), Some(KERNEL_COST))
            }
        }
    }
}

/// JI.12 `repair_list` (J1's `repair_list`, ENG-0J section 4) at the named cap c, which must be admissible and
/// misaligned. Its meeting caps are the caps meeting c that are admissible and misaligned at the input. For each
/// non-identity item x in the pinned menu order, and each meeting cap d in cap-ID order, the outcome of the pair
/// (x, d) is read on copies of the state after x: y minimises N_d after x and z minimises N_c after x and y, ties to
/// the smaller pinned index; delta is the sum of the three own-cut changes, which is the exact change of N; and the
/// pair is a row (x, d, y, z, delta) when delta < 0. A pair has no delta when d is blocked or closed after x
/// (`d_blocked_or_closed`), when no item lowers N_d (`d_no_drop`), or when c is blocked or closed after x and y
/// (`c_blocked_or_closed`). Nothing chooses, ranks or scores a twist, and the input never changes.
///
/// Only a completed list has rows. Before each item is opened and before each later meeting cap, the job checks the
/// caller's cancellation (`cancel_after`: observed at check `cancel_after` + 1) and then the pair budget
/// (`max_pairs`): a cancelled or cut-off list keeps its outcomes as coverage and supplies no negative claim. A
/// classification budget that leaves a cap uncertain cuts the job off with `KN7:budget.kernel_cost` (KN7.10). A
/// blocked or closed named cap is an error with no outcomes, and so is free mode, which pins no menu order. A cap
/// outside 0..599 is refused (JI.45).
pub fn repair_list(
    ctx: &Context,
    state: &State,
    cap: i64,
    max_pairs: Option<u64>,
    cancel_after: Option<u64>,
    eval_budget: Option<u64>,
) -> Result<Value, String> {
    let mut search = RepairSearch::new_inner(ctx, state, cap, max_pairs, cancel_after, eval_budget, Cancel::NEVER)?;
    while search.status() == RepairStatus::Running {
        search.next_chunk(ctx, usize::MAX, Cancel::NEVER, &mut |_, _| {})?;
    }
    Ok(search.finish())
}

/// The status of a [`RepairSearch`] after construction or a chunk (K2 P7-06).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RepairStatus {
    /// More pairs remain to be checked.
    Running,
    /// Every pair was checked; [`RepairSearch::finish`] holds the complete list.
    Complete,
    /// Stopped by [`Cancel`] or `cancel_after`; coverage only, no negative claim.
    Cancelled,
    /// Cut off by `max_pairs` or `eval_budget`; coverage only, no negative claim.
    CutOff,
    /// Refused, blocked/closed/free-mode error, or engine failure; never a complete list.
    Failed,
}

impl RepairStatus {
    pub fn as_str(self) -> &'static str {
        match self {
            RepairStatus::Running => "running",
            RepairStatus::Complete => "complete",
            RepairStatus::Cancelled => "cancelled",
            RepairStatus::CutOff => "cut_off",
            RepairStatus::Failed => "failed",
        }
    }
}

/// One chunk of a [`RepairSearch`]: its status, up to `max_chunk` pairs `(x, d)` in pinned order, the negative-delta
/// rows they yielded, and cumulative progress.
#[derive(Clone, Debug, PartialEq)]
pub struct RepairChunk {
    pub status: RepairStatus,
    pub outcomes: Vec<Value>,
    pub rows: Vec<Value>,
    pub pairs_done: u64,
    pub total_pairs: u64,
}

impl RepairChunk {
    pub fn is_complete(&self) -> bool {
        self.status == RepairStatus::Complete
    }

    pub fn is_running(&self) -> bool {
        self.status == RepairStatus::Running
    }
}

struct ActiveRepair {
    cap: usize,
    eval_budget: Option<u64>,
    twists_c: Vec<Twist>,
    twist_ivs_c: Vec<Option<IvMat>>,
    now_c: i64,
    after_c: Vec<i64>,
    inside_c: Vec<u32>,
    base: Trial,
    neighbours: Vec<(usize, Vec<Twist>, Vec<Option<IvMat>>)>,
    items: Vec<usize>,
    item_pos: usize,
    nbr_pos: usize,
    current_sx: Option<Trial>,
    mark: MarkBuf,
}

/// A resumable repair search at a named cap, stepped in caller-chosen chunks of `(x, d)` pairs with live cancellation
/// and progress reporting (JI.12, K2 P7-06). One loop serves both [`repair_list`] and [`repair_list_until`].
pub struct RepairSearch {
    status: RepairStatus,
    job: Option<RepairJob>,
    active: Option<ActiveRepair>,
    terminal: Option<Value>,
    total_pairs: u64,
    pairs_done: u64,
}

impl RepairSearch {
    /// Prepares a repair search at `cap` on a copy of `state` (which is never changed). A live `cancel` asked in
    /// advance ends before setup work and yields [`RepairStatus::Cancelled`] with empty coverage and no negative claim.
    pub fn new(
        ctx: &Context,
        state: &State,
        cap: i64,
        max_pairs: Option<u64>,
        eval_budget: Option<u64>,
        cancel: Cancel,
    ) -> Result<RepairSearch, String> {
        RepairSearch::new_inner(ctx, state, cap, max_pairs, None, eval_budget, cancel)
    }

    fn new_inner(
        ctx: &Context,
        state: &State,
        cap: i64,
        max_pairs: Option<u64>,
        cancel_after: Option<u64>,
        eval_budget: Option<u64>,
        cancel: Cancel,
    ) -> Result<RepairSearch, String> {
        let ended = |status: RepairStatus, value: Value| RepairSearch {
            status,
            job: None,
            active: None,
            terminal: Some(value),
            total_pairs: 0,
            pairs_done: 0,
        };
        let c = match cap_index("cap", cap) {
            Ok(c) => c,
            Err(refused) => return Ok(ended(RepairStatus::Failed, refused)),
        };
        let menu = state.menu_arc();
        let pin = |value: Option<&String>| value.map_or(Value::Null, |s| text(s));
        let parameters = obj(vec![
            ("cap", int(c as i64)),
            ("menu_identity", pin(menu.as_ref().map(|m| &m.identity))),
            ("order_digest", pin(menu.as_ref().map(|m| &m.order))),
            ("tie_rule", text(TIE_RULE)),
            ("contract_revision", text(crate::CONTRACT_REVISION)),
        ]);
        let mut job = RepairJob {
            digest: state.digest(ctx),
            parameters,
            meeting: Vec::new(),
            max_pairs,
            cancel_after,
            checks: 0,
            outcomes: Vec::new(),
            rows: Vec::new(),
            done: Vec::new(),
        };
        if cancel.check().is_err() {
            return Ok(ended(RepairStatus::Cancelled, job.stopped(Stop::Cancelled)));
        }
        let Some(menu) = menu else {
            let message = "free mode pins no menu, so a repair list has no pinned order".to_owned();
            return Ok(ended(RepairStatus::Failed, job.answer("error", Some(message), None)));
        };
        let t = match tables_until(ctx, cancel) {
            Ok(t) => t,
            Err(Halt::Cancelled) => return Ok(ended(RepairStatus::Cancelled, job.stopped(Stop::Cancelled))),
            Err(Halt::Failed(e)) => return Err(e),
        };
        let twists_c = menu.for_cap(ctx, c).map_err(|e| e.to_string())?;
        let twist_ivs_c: Vec<Option<IvMat>> = twists_c.iter().map(|tw| mat_iv(&tw.matrix)).collect();
        let mut mark = MarkBuf::new();
        let mut base = Trial::new(state.clone());
        let (now_c, after_c, inside_c) =
            match score_until(ctx, t, &mut base, c, &twists_c, &twist_ivs_c, true, eval_budget, &mut mark, cancel) {
                Ok(Score::Uncertain) => return Ok(ended(RepairStatus::CutOff, job.stopped(Stop::Uncertain(c)))),
                Ok(Score::Blocked) => {
                    let msg = Some(format!("cap {c} is blocked or uncertain"));
                    return Ok(ended(RepairStatus::Failed, job.answer("error", msg, None)));
                }
                Ok(Score::Open { now: 0, .. }) => {
                    let message = format!("cap {c} is closed (N_c = 0), not misaligned");
                    return Ok(ended(RepairStatus::Failed, job.answer("error", Some(message), None)));
                }
                Ok(Score::Open { now, after, inside }) => (now, after, inside),
                Err(Halt::Cancelled) => return Ok(ended(RepairStatus::Cancelled, job.stopped(Stop::Cancelled))),
                Err(Halt::Failed(e)) => return Err(e),
            };
        let mut neighbours = Vec::new();
        for d in meeting_caps(ctx, c)? {
            match base.state.classify_until(ctx, d, false, true, eval_budget, cancel) {
                Ok(cl) => match cl.status() {
                    Status::Admissible => {}
                    Status::Blocked => continue,
                    Status::Uncertain => return Ok(ended(RepairStatus::CutOff, job.stopped(Stop::Uncertain(d)))),
                    other => return Err(format!("cap {d}: a classification has status {}", other.as_str())),
                },
                Err(Halt::Cancelled) => return Ok(ended(RepairStatus::Cancelled, job.stopped(Stop::Cancelled))),
                Err(Halt::Failed(e)) => return Err(e),
            }
            let (_, cells_d) = match cap_cells_direct_until(ctx, t, &base.state, d, &mut mark, cancel) {
                Ok(cells) => cells,
                Err(Halt::Cancelled) => return Ok(ended(RepairStatus::Cancelled, job.stopped(Stop::Cancelled))),
                Err(Halt::Failed(e)) => return Err(e),
            };
            if rim_of(&cells_d).n() > 0 {
                let twists_d = menu.for_cap(ctx, d).map_err(|e| e.to_string())?;
                let ivs_d: Vec<Option<IvMat>> = twists_d.iter().map(|tw| mat_iv(&tw.matrix)).collect();
                neighbours.push((d, twists_d, ivs_d));
            }
        }
        job.meeting = neighbours.iter().map(|(d, _, _)| *d).collect();
        let identity = identity4();
        let items: Vec<usize> = (0..twists_c.len()).filter(|&x| *twists_c[x].matrix != identity).collect();
        let total_pairs = (items.len() as u64) * (neighbours.len() as u64);
        Ok(RepairSearch {
            status: RepairStatus::Running,
            job: Some(job),
            active: Some(ActiveRepair {
                cap: c,
                eval_budget,
                twists_c,
                twist_ivs_c,
                now_c,
                after_c,
                inside_c,
                base,
                neighbours,
                items,
                item_pos: 0,
                nbr_pos: 0,
                current_sx: None,
                mark,
            }),
            terminal: None,
            total_pairs,
            pairs_done: 0,
        })
    }

    pub fn status(&self) -> RepairStatus {
        self.status
    }

    pub fn total_pairs(&self) -> u64 {
        self.total_pairs
    }

    pub fn pairs_done(&self) -> u64 {
        self.pairs_done
    }

    pub fn is_finished(&self) -> bool {
        self.status != RepairStatus::Running
    }

    fn fail_with(&mut self, error: String) -> String {
        self.status = RepairStatus::Failed;
        self.active = None;
        if let Some(job) = self.job.take() {
            self.terminal = Some(job.answer("failed", Some(error.clone()), None));
        }
        error
    }

    /// Evaluates up to `max_chunk` pairs `(x, d)` in pinned order, asking `cancel` between items, before each pair and
    /// inside every exact classification, and reporting `(pairs_done, total_pairs)` to `progress` after each pair.
    /// An engine error ends the search with [`RepairStatus::Failed`], and [`RepairSearch::finish`] reports `"failed"`.
    pub fn next_chunk(
        &mut self,
        ctx: &Context,
        max_chunk: usize,
        cancel: Cancel,
        progress: &mut dyn FnMut(u64, u64),
    ) -> Result<RepairChunk, String> {
        if max_chunk == 0 {
            return Err("max_chunk must be at least 1".to_owned());
        }
        if self.status != RepairStatus::Running {
            return Ok(RepairChunk {
                status: self.status,
                outcomes: Vec::new(),
                rows: Vec::new(),
                pairs_done: self.pairs_done,
                total_pairs: self.total_pairs,
            });
        }
        let t = match tables_until(ctx, cancel) {
            Ok(t) => t,
            Err(Halt::Cancelled) => {
                self.status = RepairStatus::Cancelled;
                self.active = None;
                if let Some(job) = self.job.take() {
                    self.terminal = Some(job.stopped(Stop::Cancelled));
                }
                return Ok(RepairChunk {
                    status: self.status,
                    outcomes: Vec::new(),
                    rows: Vec::new(),
                    pairs_done: self.pairs_done,
                    total_pairs: self.total_pairs,
                });
            }
            Err(Halt::Failed(e)) => return Err(self.fail_with(e)),
        };
        let mut chunk_outcomes = Vec::new();
        let mut chunk_rows = Vec::new();
        let mut tried = 0usize;
        let mut stop: Option<Stop> = None;
        let mut failed: Option<String> = None;

        {
            let (Some(job), Some(run)) = (self.job.as_mut(), self.active.as_mut()) else {
                return Err(self.fail_with("repair search missing active state".to_owned()));
            };

            'items: while tried < max_chunk && run.item_pos < run.items.len() {
                let x = run.items[run.item_pos];
                if run.neighbours.is_empty() {
                    if cancel.check().is_err() {
                        stop = Some(Stop::Cancelled);
                        break;
                    }
                    job.done.push(int(x as i64));
                    run.item_pos += 1;
                    continue;
                }
                if run.current_sx.is_none() {
                    if cancel.check().is_err() {
                        stop = Some(Stop::Cancelled);
                        break;
                    }
                    if let Some(s) = job.check() {
                        stop = Some(s);
                        break;
                    }
                    let mut sx = Trial::new(run.base.state.clone());
                    match sx.state.commit_known(ctx, &run.twists_c[x], &run.inside_c, cancel) {
                        Ok(()) => run.current_sx = Some(sx),
                        Err(Halt::Cancelled) => {
                            stop = Some(Stop::Cancelled);
                            break;
                        }
                        Err(Halt::Failed(e)) => {
                            failed = Some(e);
                            break;
                        }
                    }
                }
                while tried < max_chunk && run.nbr_pos < run.neighbours.len() {
                    if cancel.check().is_err() {
                        stop = Some(Stop::Cancelled);
                        break 'items;
                    }
                    if run.nbr_pos > 0 {
                        if let Some(s) = job.check() {
                            stop = Some(s);
                            break 'items;
                        }
                    }
                    let (d, twists_d, twist_ivs_d) = &run.neighbours[run.nbr_pos];
                    let sx = run.current_sx.as_mut().expect("opened item has trial state");
                    let scored = match score_until(
                        ctx,
                        t,
                        sx,
                        *d,
                        twists_d,
                        twist_ivs_d,
                        true,
                        run.eval_budget,
                        &mut run.mark,
                        cancel,
                    ) {
                        Ok(s) => s,
                        Err(Halt::Cancelled) => {
                            stop = Some(Stop::Cancelled);
                            break 'items;
                        }
                        Err(Halt::Failed(e)) => {
                            failed = Some(e);
                            break 'items;
                        }
                    };
                    let (delta, info) = match scored {
                        Score::Uncertain => {
                            stop = Some(Stop::Uncertain(*d));
                            break 'items;
                        }
                        Score::Blocked | Score::Open { now: 0, .. } => (None, text("d_blocked_or_closed")),
                        Score::Open { now: n_d, after: a_d, inside: inside_d } => {
                            let y = match lowest(&a_d) {
                                Ok(y) => y,
                                Err(e) => {
                                    failed = Some(e);
                                    break 'items;
                                }
                            };
                            if a_d[y] >= n_d {
                                (None, text("d_no_drop"))
                            } else {
                                let mut sxy = Trial::new(sx.state.clone());
                                match sxy.state.commit_known(ctx, &twists_d[y], &inside_d, cancel) {
                                    Ok(()) => {}
                                    Err(Halt::Cancelled) => {
                                        stop = Some(Stop::Cancelled);
                                        break 'items;
                                    }
                                    Err(Halt::Failed(e)) => {
                                        failed = Some(e);
                                        break 'items;
                                    }
                                }
                                let scored_c = match score_until(
                                    ctx,
                                    t,
                                    &mut sxy,
                                    run.cap,
                                    &run.twists_c,
                                    &run.twist_ivs_c,
                                    false,
                                    run.eval_budget,
                                    &mut run.mark,
                                    cancel,
                                ) {
                                    Ok(s) => s,
                                    Err(Halt::Cancelled) => {
                                        stop = Some(Stop::Cancelled);
                                        break 'items;
                                    }
                                    Err(Halt::Failed(e)) => {
                                        failed = Some(e);
                                        break 'items;
                                    }
                                };
                                match scored_c {
                                    Score::Uncertain => {
                                        stop = Some(Stop::Uncertain(run.cap));
                                        break 'items;
                                    }
                                    Score::Open { now: n_c, after: a_c, .. } if n_c > 0 => {
                                        let z = match lowest(&a_c) {
                                            Ok(z) => z,
                                            Err(e) => {
                                                failed = Some(e);
                                                break 'items;
                                            }
                                        };
                                        let delta = (run.after_c[x] - run.now_c) + (a_d[y] - n_d) + (a_c[z] - n_c);
                                        if delta < 0 {
                                            let row = Value::Array(
                                                [x as i64, *d as i64, y as i64, z as i64, delta]
                                                    .into_iter()
                                                    .map(int)
                                                    .collect(),
                                            );
                                            job.rows.push(row.clone());
                                            chunk_rows.push(row);
                                        }
                                        (Some(delta), pair(y as i64, z as i64))
                                    }
                                    _ => (None, text("c_blocked_or_closed")),
                                }
                            }
                        }
                    };
                    let outcome =
                        Value::Array(vec![int(x as i64), int(*d as i64), delta.map_or(Value::Null, int), info]);
                    job.outcomes.push(outcome.clone());
                    chunk_outcomes.push(outcome);
                    run.nbr_pos += 1;
                    tried += 1;
                    self.pairs_done = job.outcomes.len() as u64;
                    progress(self.pairs_done, self.total_pairs);
                }
                if run.nbr_pos == run.neighbours.len() {
                    job.done.push(int(x as i64));
                    run.item_pos += 1;
                    run.nbr_pos = 0;
                    run.current_sx = None;
                }
            }
        }

        if let Some(error) = failed {
            return Err(self.fail_with(error));
        }
        let completed = stop.is_none() && self.active.as_ref().is_some_and(|r| r.item_pos >= r.items.len());
        if let Some(stop) = stop {
            self.status = match stop {
                Stop::Cancelled => RepairStatus::Cancelled,
                Stop::Pairs | Stop::Uncertain(_) => RepairStatus::CutOff,
            };
            let job = self.job.take().expect("job");
            self.active = None;
            self.terminal = Some(job.stopped(stop));
        } else if completed {
            self.status = RepairStatus::Complete;
            let job = self.job.take().expect("job");
            self.active = None;
            self.terminal = Some(job.answer("completed", None, None));
        }
        Ok(RepairChunk {
            status: self.status,
            outcomes: chunk_outcomes,
            rows: chunk_rows,
            pairs_done: self.pairs_done,
            total_pairs: self.total_pairs,
        })
    }

    /// Consumes the search and returns the JSON answer (`completed`, `cancelled`, `cut_off`, `failed`, `error`, or
    /// refusal). Finishing an unfinished search returns `"cancelled"` with its coverage and makes no negative claim.
    pub fn finish(self) -> Value {
        if let Some(value) = self.terminal {
            return value;
        }
        self.job.expect("unfinished search holds its job").stopped(Stop::Cancelled)
    }
}

/// [`repair_list`], with a live [`Cancel`] asked before the first item, between items, before each pair and inside
/// every exact classification, and a `progress` callback called with `(pairs_done, total_pairs)` after each pair.
/// Stopped, it answers `"cancelled"` with its coverage and makes no negative claim (`"rows": null`).
pub fn repair_list_until(
    ctx: &Context,
    state: &State,
    cap: i64,
    max_pairs: Option<u64>,
    eval_budget: Option<u64>,
    cancel: Cancel,
    progress: &mut dyn FnMut(u64, u64),
) -> Result<Value, String> {
    let mut search = RepairSearch::new(ctx, state, cap, max_pairs, eval_budget, cancel)?;
    while search.status() == RepairStatus::Running {
        search.next_chunk(ctx, usize::MAX, cancel, progress)?;
    }
    Ok(search.finish())
}

#[cfg(test)]
mod tests {
    use super::*;

    /// An engine error during a chunk ends the search as `RepairStatus::Failed` and `finish()` reports
    /// `"failed"` with `rows: null` rather than claiming a complete list.
    #[test]
    fn engine_error_marks_repair_search_failed_and_finish_says_so() {
        let root = std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("../..");
        let ctx = Context::load(&root.join("assets")).expect("model");
        let fixture =
            c600_kernel::json::parse(&std::fs::read(root.join("research/jumbling/fixtures/wj-I_a.json")).unwrap())
                .unwrap();
        let menu = Arc::new(crate::twist::Menu::from_record(&ctx, fixture.get("menu").unwrap()).unwrap());
        let records = fixture.get("journal").and_then(|j| j.get("records")).and_then(Value::as_array).unwrap();
        let mut state = State::new(Some(menu));
        for r in &records[..3] {
            let tw = Twist::from_record(&ctx, r).unwrap();
            assert_eq!(state.apply(&ctx, &tw, None, &[]).unwrap().status, Status::Admissible);
        }
        let mut search = RepairSearch::new(&ctx, &state, 57, None, None, Cancel::NEVER).expect("start");
        assert_eq!(search.status(), RepairStatus::Running);
        // Plant an empty twist list on the first neighbour so `lowest(&a_d)` raises an engine error.
        search.active.as_mut().unwrap().neighbours[0].1.clear();
        let err = search.next_chunk(&ctx, 1, Cancel::NEVER, &mut |_, _| {}).expect_err("engine error");
        assert!(err.contains("a cap without twists"), "{err}");
        assert_eq!(search.status(), RepairStatus::Failed);
        let follow = search.next_chunk(&ctx, 1, Cancel::NEVER, &mut |_, _| {}).unwrap();
        assert_eq!(follow.status, RepairStatus::Failed);
        let finished = search.finish();
        assert_eq!(finished.get("status").and_then(Value::as_str), Some("failed"));
        assert_eq!(finished.get("rows"), Some(&Value::Null));
        assert_eq!(finished.get("message").and_then(Value::as_str), Some(err.as_str()));
    }
}
