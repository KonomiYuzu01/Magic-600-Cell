//! Exact left action on pieces. The cut classifier, K+ tables and the A3
//! projection are shared. Neither State::apply nor State::digest is used.
use super::*;
use c600_digest::{hex, Sha256};
use c600_jumble::{
    levels::{self, Partial},
    nu, q5, rotation,
    state::{Pose, Status},
    twist::{Menu, Twist},
    Context, CONTRACT_REVISION,
};
use c600_kernel::PIECES;
use std::collections::HashMap;
use std::sync::Arc;

pub(crate) struct Exact {
    ctx: Context,
    menu: Arc<Menu>,
    identity: Value,
}

impl Exact {
    pub fn load(root: &Path) -> Result<Self> {
        let ctx = Context::load(&root.join("assets")).map_err(engine)?;
        let data = fs::read(root.join("research/jumbling/fixtures/wj-I_a.json"))?;
        let fixture = json::parse(&data).map_err(engine)?;
        let menu = Arc::new(Menu::from_record(&ctx, field(&fixture, "menu")?).map_err(engine)?);
        let identity = object([
            ("puzzle", text("jumbling")),
            ("model_id", text(&ctx.model.model_id)),
            ("menu_id", text(&menu.identity)),
            ("menu_order", text(&menu.order)),
            ("contract_rev", text(CONTRACT_REVISION)),
        ]);
        Ok(Self { ctx, menu, identity })
    }

    pub fn pin(&self, expect: &Value) -> Result<()> {
        ensure(required(expect, "jumble")? == &self.identity, "foreign expected Jumble identity")
    }

    fn rotation(&self, record: &Value) -> Result<Twist> {
        let t = rotation::replay(&self.ctx, record).map_err(engine)?;
        let pin = field(field(record, "binding")?, "menu")?;
        let index = nat(field(record, "choice")?, "index")? as usize;
        ensure(
            string(pin, "set")? == self.menu.identity
                && string(pin, "order")? == self.menu.order
                && t.kidx != Some(0)
                && self
                    .menu
                    .for_cap(&self.ctx, t.grip)
                    .map_err(engine)?
                    .get(index)
                    .is_some_and(|item| item.matrix == t.matrix),
            "rotation disagrees with pinned menu",
        )?;
        Ok(t)
    }

    pub fn retained(&self, record: &Value, letters: &[i32]) -> Result<()> {
        let turn = self.rotation(record)?;
        let word = turn.kidx.and_then(|k| self.ctx.kplus.a4_word(turn.grip, k));
        ensure(
            word.is_some_and(|w| w.iter().copied().eq(letters.iter().map(|&m| i64::from(m)))),
            "turn differs from its retained word",
        )
    }

    fn twists(&self, tx: &Value, undo: bool) -> Result<Vec<Twist>> {
        let records = match tx.get("rotation") {
            Some(r) => std::slice::from_ref(r),
            None => field(tx, "rotations")?.as_array().ok_or_else(|| bad("rotations"))?,
        };
        let mut word = records.iter().map(|r| self.rotation(r)).collect::<Result<Vec<_>>>()?;
        if undo {
            word.reverse();
            for t in &mut word {
                *t = Twist::new(&self.ctx, t.grip, q5::transpose(&t.matrix)).map_err(engine)?;
            }
        }
        Ok(word)
    }
}

/// What an exit proved of the active branch, which every later crossing on that branch begins with.
struct Exit {
    /// The exact word from the start to the exit, and its number of letters.
    word: Sha256,
    count: u64,
    /// The SHA-256 of the exit's record.
    record: String,
}

pub(crate) struct Poses {
    pieces: Vec<Pose>,
    occupant: Vec<usize>,
    exits: HashMap<u64, Exit>,
}

fn feed(h: &mut Sha256, t: &Twist) {
    h.update(&(t.grip as u32).to_le_bytes());
    h.update(q5::matrix_compact(&t.matrix).as_bytes());
    h.update(b"\n");
}

impl Poses {
    pub fn solved() -> Self {
        Self { pieces: vec![Pose::K(0); PIECES], occupant: (0..PIECES).collect(), exits: HashMap::new() }
    }

    pub fn are_solved(&self) -> bool {
        self.pieces.iter().all(|pose| *pose == Pose::K(0))
    }

    // Retained turns after an exit also move invisible frames. Never
    // reconstruct a pose from a sticker permutation.
    pub fn retained(&mut self, exact: &Exact, moves: &[i32]) -> Result<()> {
        let ctx = &exact.ctx;
        let table = levels::tables(ctx).map_err(engine)?;
        let mut next = Vec::new();
        for &m in moves {
            let twist = levels::primitive(ctx, m as i64).map_err(engine)?;
            let t = twist.kidx.ok_or_else(|| bad("non-lattice primitive"))?;
            for &c in ctx.model.cap_members(twist.grip) {
                let p = self.occupant[c as usize];
                let old = self.pieces[p].kidx().ok_or_else(|| bad("non-lattice Full pose"))?;
                self.pieces[p] = Pose::K(ctx.kplus.compose(t, old));
                next.push((table.image(ctx, c as usize, t) as usize, p));
            }
            for (c, p) in next.drain(..) {
                self.occupant[c] = p;
            }
        }
        Ok(())
    }

    pub fn apply(&mut self, exact: &Exact, tx: &Value, undo: bool, locks: &[usize], strict: bool) -> Result<Effect> {
        let ctx = &exact.ctx;
        let word = exact.twists(tx, undo)?;
        let protected = |p: usize| locks.contains(&(ctx.model.orbit_id[p] as usize));
        let mut before = HashMap::new();
        let mut steps = Vec::new();
        let mut hash = Sha256::new();
        for t in &word {
            let mut state = levels::state_of(ctx, Some(exact.menu.clone()), &self.pieces).map_err(engine)?;
            let cut = state.classify(ctx, t.grip, true, true, None).map_err(engine)?;
            ensure(cut.status() == Status::Admissible, "blocked Jumble cut")?;
            let mut changed = HashMap::new();
            for piece in cut.inside.ok_or_else(|| bad("cut membership"))? {
                let p = piece as usize;
                ensure(!strict || !protected(p), "protected pose prefix")?;
                before.entry(p).or_insert_with(|| self.pieces[p].clone());
                let id = state.pose_ids()[p];
                let new = changed.entry(id).or_insert_with(|| {
                    if let (Some(t), Some(k)) = (t.kidx, self.pieces[p].kidx()) {
                        Pose::K(ctx.kplus.compose(t, k))
                    } else {
                        let m = q5::matmul(&t.matrix, state.pose_matrix(ctx, id));
                        ctx.kplus.index_of_matrix(&m, &ctx.model).map_or_else(|| Pose::M(Arc::new(m)), Pose::K)
                    }
                });
                self.pieces[p] = new.clone();
            }
            feed(&mut hash, t);
            steps.push(object([("cap", int(t.grip as u64)), ("matrix", q5::matrix_json(&t.matrix))]));
        }
        let mut size = 0;
        for (p, old) in before {
            if old != self.pieces[p] {
                ensure(!protected(p), "protected pose net")?;
                size += 1;
            }
        }
        Ok(Effect { steps, size, literal: hex(&hash.finish()), ..Effect::default() })
    }

    pub fn hash(&self, exact: &Exact) -> String {
        let mut members: HashMap<&Pose, Vec<u32>> = HashMap::new();
        for (p, pose) in self.pieces.iter().enumerate() {
            if *pose != Pose::K(0) {
                members.entry(pose).or_default().push(p as u32);
            }
        }
        let ctx = &exact.ctx;
        let mut groups: Vec<_> = members
            .into_iter()
            .map(|(pose, ids)| {
                let matrix = match pose {
                    Pose::K(k) => ctx.kplus.matrix(*k, &ctx.model),
                    Pose::M(m) => m,
                };
                (q5::matrix_spaced(matrix), ids)
            })
            .collect();
        groups.sort_unstable();
        let mut hash = Sha256::new();
        for (key, ids) in groups {
            hash.update(key.as_bytes());
            for p in ids {
                hash.update(&p.to_le_bytes());
            }
        }
        hex(&hash.finish())
    }

    pub fn project(&mut self, exact: &Exact, exit: bool) -> Result<Vec<i32>> {
        let ctx = &exact.ctx;
        let state = levels::state_of(ctx, Some(exact.menu.clone()), &self.pieces).map_err(engine)?;
        let Partial::Total(labels) = levels::labels(ctx, &state).map_err(engine)? else {
            return Err(bad("incomplete exit labels"));
        };
        if exit {
            ensure(levels::displaced_centres(ctx, &state).map_err(engine)?.is_empty(), "displaced centres")?;
            ensure(
                matches!(nu::value(ctx,&state).map_err(engine)?,Partial::Total(v) if v.values().iter().all(|&n| n==0)),
                "nonzero or undefined exit invariant",
            )?;
        }
        let table = levels::tables(ctx).map_err(engine)?;
        for (p, pose) in self.pieces.iter().enumerate() {
            let k = pose.kidx().ok_or_else(|| bad("off-lattice piece"))?;
            self.occupant[table.image(ctx, p, k) as usize] = p;
        }
        Ok(labels.labels)
    }

    // Entry proves the retained suffix since the last active exit. Exit
    // binds the whole active exact word, even across previous episodes. Both
    // read the branch from that exit on, so each letter is read once or twice.
    pub fn witness(
        &mut self,
        exact: &Exact,
        kernel: &Kernel,
        index: &mut Index,
        action: &Value,
        first: bool,
    ) -> Result<()> {
        let crossing = field(action, "crossing")?;
        ensure(field(crossing, "identity")? == &exact.identity, "crossing identity")?;
        let exit = string(action, "kind")? == "exit";
        let (mut since, mut root) = (Vec::new(), index.head);
        while root != 0 && !self.exits.contains_key(&root) {
            since.push(root);
            root = index.get(root)?.parent;
        }
        let (mut count, mut hash, mut episode) = (0, Sha256::new(), 0);
        if let Some(last) = self.exits.get(&root).filter(|_| exit) {
            (count, hash) = (last.count, last.word.clone());
        }
        for at in since.into_iter().rev() {
            let tx = index.action(at)?;
            match string(&tx, "kind")? {
                "commit" => {
                    let moves = letters(kernel, &tx)?;
                    if first {
                        self.retained(exact, &moves)?;
                    }
                    count += moves.len() as u64;
                    for m in moves {
                        if exit {
                            feed(&mut hash, &levels::primitive(&exact.ctx, m as i64).map_err(engine)?);
                        } else {
                            hash.update(&m.to_le_bytes());
                        }
                    }
                }
                "crossing" => episode = at,
                "exit" => return Err(bad("an exit without its witness")),
                "jumble_move" | "jumble_word" if exit => {
                    for t in exact.twists(&tx, false)? {
                        feed(&mut hash, &t);
                        count += 1;
                    }
                }
                _ => {}
            }
        }
        let witness = if exit {
            ensure(string(crossing, "episode")? == format!("e{episode}"), "exit episode")?;
            let cert = field(crossing, "certificate")?;
            ensure(
                string(cert, "contract_revision")? == CONTRACT_REVISION
                    && string(cert, "program")? == nu::CERTIFICATE_PROGRAM_SHA256
                    && string(cert, "c5_convention")? == nu::C5_CONVENTION,
                "exit certificate identity",
            )?;
            field(crossing, "journal")?
        } else {
            ensure(
                match self.exits.get(&root) {
                    Some(last) => {
                        string(crossing, "entrance")? == "exit_root"
                            && string(crossing, "crossing")? == format!("e{root}")
                            && string(crossing, "exit")? == last.record
                    }
                    None => string(crossing, "entrance")? == "solved_witness",
                },
                "Jumble entrance",
            )?;
            crossing
        };
        ensure(
            nat(witness, "letters")? == count && string(witness, "word")? == hex(&hash.clone().finish()),
            "crossing word",
        )?;
        if exit {
            let record = sha256_hex(crossing.canonical().as_bytes());
            self.exits.insert(nat(action, "order")?, Exit { word: hash, count, record });
        }
        Ok(())
    }
}
