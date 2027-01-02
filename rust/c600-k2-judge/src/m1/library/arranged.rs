//! M2 from run 2 on (owner, 31 December 2026, Q2.3). What the solver arranges by hand is kept with the solve and is no step of a
//! history, and one press brings the stored layout back. Every pair of turns is tried with every arrangement and every restart. At the end
//! the two turns stand and no other, and the layout as that press left it.
use super::*;
use histories::{looks, redone, reopened, same, step, targeted, undone, PUZZLE};

/// What the window says of an arrangement that it stores (`layout_parts`, the sum of what changed): another layout by its name, the
/// panels, and that the press was the one back to the stored layout.
const NAMED: u64 = 2;
const PANELS: u64 = 4;
const BACK: u64 = 32;
/// All parts together, with the look, the names in the views and the keys.
const ALL: u64 = 63;
/// What says of the arrangement which one stands: what its steps made, and the window's own record.
const STANDS: &[&str] = &["layout_digest","arranged"];

/// The solver arranged the panels, by these parts. Where more changed at once, nobody knows whether it was the pull at a panel.
fn arranged(parts:u64) -> Check<bool> {
    if parts & PANELS == 0 || parts & (NAMED|BACK) != 0 { return Ok(false) }
    if parts == PANELS { Ok(true) } else { Err(Unprovable) }
}

/// The press back to the stored layout brought the panels back. It can have changed a colour too, but one that took another layout by its
/// name, or that says nothing of the panels, leaves it open what stood before or after it.
fn way_back(parts:u64) -> Check<bool> {
    if parts & BACK == 0 { return Ok(false) }
    if parts & (NAMED|PANELS) == PANELS { Ok(true) } else { Err(Unprovable) }
}

/// Whether one of them holds. Where none is known to, one that nobody can tell leaves it open.
fn some(all:impl Iterator<Item=Check<bool>>) -> Check<bool> {
    let all:Vec<_> = all.collect();
    if all.contains(&Ok(true)) { return Ok(true) }
    all.into_iter().find(|one|one.is_err()).unwrap_or(Ok(false))
}

struct Arranged<'a> {
    actions: &'a [&'a Value],
    /// What stood before each action: the action before it, or a reopening between them.
    was: Vec<Option<&'a Value>>,
    proof: &'a Proof,
}

impl Arranged<'_> {
    fn parts(&self, at:usize) -> Check<u64> {
        self.proof.parts.get(&n(self.actions[at],"number")?).copied().filter(|&parts|parts<=ALL).ok_or(Unprovable)
    }

    /// The solver's own press stored another arrangement, which is no step and leaves the puzzle as it was.
    fn by_hand(&self, at:usize, meant:fn(u64)->Check<bool>) -> Check<bool> {
        let e = self.actions[at];
        if !stored(e) { return Ok(false) }
        let was = self.was[at].ok_or(Unprovable)?;
        both([
            same(was,e,PUZZLE),
            same(was,e,&["layout"]),
            same(was,e,STANDS).map(|same|!same),
            self.proof.input(e),
            self.parts(at).and_then(meant),
        ].into_iter())
    }

    /// What the action changed of the arrangement, 0 for nothing. The window writes its record also where the same arrangement stands,
    /// after a step of the layout and after the way back or forth of one, and says 0 then. What a script does nobody can tell here.
    fn changed(&self, at:usize) -> Check<u64> {
        if same(self.was[at].ok_or(Unprovable)?,self.actions[at],STANDS)? { return Ok(0) }
        if stored(self.actions[at]) { self.parts(at) } else { Err(Unprovable) }
    }

    /// Whether the action leaves the panels as the solver arranged them. They may go on arranging.
    fn leaves(&self, at:usize) -> Check<bool> {
        let parts = self.changed(at)?;
        if parts & BACK == 0 && parts & NAMED != 0 { return Err(Unprovable) }
        Ok(parts & BACK == 0)
    }

    /// Whether the stored layout still stands after the action, once it was brought back.
    fn stays(&self, at:usize) -> Check<bool> {
        let parts = self.changed(at)?;
        if parts & NAMED != 0 { return Err(Unprovable) }
        Ok(parts & PANELS == 0 || parts & BACK != 0)
    }

    /// Whether the two turns and no other stand after the entry `last`, with the state that the second one, `b`, gave. The first one is the
    /// action `a`, and what stood below it is no action of the solver's.
    fn only(&self, last:Option<&Value>, a:usize, b:&Value) -> Check<bool> {
        let below = self.was[a].map(|was|get(was,"head")).transpose()?;
        Ok(same(last.ok_or(Unprovable)?,b,&["after","head"])? && !self.actions.iter().any(|e|e.get("number")==below))
    }
}

pub(super) fn judge(lines:&mut Lines, entries:&[Value], actions:&[&Value], proof:&Proof, rows:&[Value]) -> Check<Outcome> {
    let (mut was,mut last) = (Vec::new(),None);
    for e in entries.iter().filter(|e|is(e,"epoch") || e.get("number").is_some()) {
        if e.get("number").is_some() { was.push(last) }
        last = Some(e);
    }
    let played = Arranged { actions, was, proof };
    // What breaks no line comes before what breaks one, and then the one with more lines.
    let rank = |trial:&Lines| (!trial.contains(&Failed),trial.iter().filter(|&&line|line==Passed).count());
    lines.fill(Failed);
    let mut consider = |trial:Lines| if rank(&trial)>rank(lines) { *lines = trial };
    let hands = (0..actions.len()).filter(|&at|stored(actions[at])).map(|at|Ok((Some(at),told(played.by_hand(at,arranged))?)));
    let hands = hands.chain([Ok((None,Failed))]).collect::<Check<Vec<_>>>()?;
    for (i,&b) in actions.iter().enumerate().skip(1).filter(|(_,e)|step(e)) {
        let parent = get(actions[i-1],"head")?;
        let Some(under) = actions[..i].iter().position(|e|e.get("number")==Some(parent) && step(e)) else { continue };
        let a = actions[under];
        let turns = [own(a),own(b),proof.input(a),proof.input(b),Ok(n(a,"effect_size")?!=0 && n(b,"effect_size")?!=0),
            Ok(get(a,"after")?==get(b,"before")?)];
        let turns = told(both(turns.into_iter()))?;
        let look = looks(proof,a,b,actions)?;
        let viewed = if proof.views.is_empty() { Unprovable } else { verdict(look.is_some()) };
        let after = look.unwrap_or(n(b,"number")?);
        let taken = |until:usize| told(undone(&actions[..until],after,"session.undo",b,proof));
        for &(hand,arranged) in &hands {
            let first = match (turns,arranged) { (Failed,_) | (_,Failed) => Failed, (Passed,Passed) => Passed, _ => Unprovable };
            consider([first,viewed,taken(actions.len())?,Failed,Failed]);
            for (idx,epoch) in entries.iter().enumerate().filter(|(_,e)|is(e,"epoch")) {
                let frame = n(epoch,"frame")?;
                let cut = actions.partition_point(|e|n(e,"frame").is_ok_and(|f|f<frame));
                if cut<=i || hand.is_some_and(|at|cut<=at) { continue }
                let before = actions[cut-1];
                let Some(restored) = reopened(rows,entries,idx,before)? else { continue };
                let stands = hand.map_or(Ok(false),|at|both((at+1..cut).map(|later|played.leaves(later))));
                let again = both([stands,same(before,a,&["after","head"]),Ok(get(get(before,"moves")?,"redo")?==get(b,"number")?),
                    if restored==Unprovable { Err(Unprovable) } else { Ok(restored==Passed) }].into_iter());
                let put = (cut..actions.len()).find(|&at|targeted(actions[at],"session.redo",b));
                let back = put.map_or(Ok(false),|put|some((put+1..actions.len()).map(|at|
                    both(std::iter::once(played.by_hand(at,way_back)).chain((at+1..actions.len()).map(|later|played.stays(later)))))));
                let end = both([redone(actions,cut,b,proof,false),back,played.only(last,under,b)].into_iter());
                consider([first,viewed,taken(cut)?,told(again)?,told(end)?]);
            }
        }
    }
    Ok(if lines.contains(&Failed) { Failed } else if lines.contains(&Unprovable) { Unprovable } else { Passed })
}
