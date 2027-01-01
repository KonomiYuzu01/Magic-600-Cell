//! M2. A trial keeps both original targets throughout, even across intervening attempts.
use super::*;

pub(super) fn same(a:&Value,b:&Value,fields:&[&str]) -> Check<bool> {
    for field in fields {
        if get(a,field)?!=get(b,field)? { return Ok(false) }
    }
    Ok(true)
}

pub(super) fn targeted(e:&Value, row:&str, target:&Value) -> bool {
    s(e,"row")==Ok(row) && e.get("target")==target.get("number")
}

pub(super) fn looks(proof:&Proof,a:&Value,b:&Value,actions:&[&Value]) -> Check<Option<u64>> {
    let numbered = |number:u64| actions.iter().copied().find(|e| n(e,"number")==Ok(number));
    for (pane,at,last,live) in &proof.views {
        if !live || n(pane,"order")?!=n(a,"number")? || get(pane,"state")?!=get(a,"after")? { continue }
        // The live puzzle can come back to b by an undo and its redo, or by an opening, and has the number of that action then.
        let Some(handed) = numbered(*at) else { continue };
        let now = numbered(*last).ok_or(Unprovable)?;
        if same(handed,b,&["head","after"])? && same(now,handed,&["head","after","revision"])? { return Ok(Some(*last)) }
    }
    Ok(None)
}

pub(super) const PUZZLE: &[&str] = &["moves","head","orbits","protection","after"];
const LAYOUT: &[&str] = &["layout","layout_digest","arranged"];

// The open and close are identified within their launch. Host and driver sequence numbers are independent.
fn draft<'a>(rows:&'a [Value], open:&Value, end:u64) -> Check<&'a str> {
    let part:Vec<_> = rows.iter().filter(|r|r.get("launch")==open.get("launch")).collect();
    let mine = |r:&&Value| r.get("opening")==open.get("opening");
    let close = one(part.iter().copied().filter(|r|is(r,"closing")).filter(mine))?;
    let stamp = one(part.iter().copied().filter(|r|is(r,"state") && n(r,"end")==Ok(end)).filter(mine))?;
    if !(n(open,"seq")?..n(close,"seq")?).contains(&n(stamp,"seq")?) { return Err(Unprovable) }
    let [..,stop,exit] = part[..] else { return Err(Unprovable) };
    if !is(stop,"stop") || n(stop,"lost")?!=0 || !is(exit,"exit") || n(exit,"code")?!=0 { return Err(Unprovable) }
    s(stamp,"state")
}

fn resumed(rows:&[Value], before:&Value, epoch:&Value) -> Check<bool> {
    let opened = |e:&Value| one(rows.iter().filter(|r|is(r,"opening") && r.get("epoch")==e.get("epoch")));
    let (old,new) = (opened(before)?,opened(epoch)?);
    if n(old,"launch")? >= n(new,"launch")? || old.get("epoch")==new.get("epoch")
        || !same(old,new,&["genesis"])? || !same(before,epoch,PUZZLE)? || !same(before,epoch,LAYOUT)? { return Ok(false) }
    let kept = draft(rows,old,1)?;
    Ok(kept!=sha256_hex(b"") && kept==draft(rows,new,0)?)
}

/// The chain of reopenings behind `before`, of which the one at `idx` is the first: a run of empty ones counts once, and every link holds.
/// None where another entry stands between them.
pub(super) fn reopened(rows:&[Value], entries:&[Value], idx:usize, before:&Value) -> Check<Option<Outcome>> {
    let prior = |e:&Value| is(e,"epoch") || e.get("number").is_some();
    if entries[..idx].iter().rev().find(|e|prior(e))!=Some(before) { return Ok(None) }
    let mut old = before;
    let mut restored = Passed;
    for next in entries[idx..].iter().filter(|e|prior(e)).take_while(|e|is(e,"epoch")) {
        restored = told(resumed(rows,old,next))?;
        if restored != Passed { break }
        old = next;
    }
    Ok(Some(restored))
}

pub(super) fn step(e:&Value) -> bool { is(e,"turn") || is(e,"word") }

pub(super) fn undone(actions:&[&Value], after:u64, row:&str, target:&Value, proof:&Proof) -> Check<bool> {
    let last = actions.iter().rev().find(|e| e.get("target")==target.get("number"));
    let Some(e) = last else { return Ok(false) };
    Ok(is(e,"undo") && targeted(e,row,target) && n(e,"number")?>after && proof.input(e)?)
}

pub(super) fn redone(actions:&[&Value], cut:usize, target:&Value, proof:&Proof, layout:bool) -> Check<bool> {
    let (row,stack,other) = if layout { ("layout.redo","layout",PUZZLE) } else { ("session.redo","moves",LAYOUT) };
    for i in cut..actions.len() {
        let e = actions[i];
        if !targeted(e,row,target) { continue }
        let prev = actions[i-1];
        if !is(e,"redo") || !proof.input(e)? || !same(prev,e,other)?
            || get(get(prev,stack)?,"redo")?!=get(target,"number")?
            || get(get(e,stack)?,"undo")?!=get(target,"number")? { return Ok(false) }
        return if layout { same(e,target,&["layout_digest"]) } else { same(e,target,&["after","head"]) }
    }
    Ok(false)
}

pub(super) fn judge(lines:&mut Lines, entries:&[Value], actions:&[&Value], proof:&Proof, rows:&[Value]) -> Check<Outcome> {
    let score = |trial:&Lines| trial.iter().filter(|&&v|v==Passed).count();
    lines.fill(Failed);
    let mut nameless = false;
    for (i,&b) in actions.iter().enumerate().skip(1).filter(|(_,e)|step(e)) {
        let parent = get(actions[i-1],"head")?;
        let Some(&a) = actions[..i].iter().find(|e|e.get("number")==Some(parent) && step(e)) else { continue };
        let made = told(both([a,b].into_iter().map(own)))?;
        if made==Failed || !proof.input(a)? || !proof.input(b)?
            || n(a,"effect_size")?==0 || n(b,"effect_size")?==0 || get(a,"after")?!=get(b,"before")? { continue }
        if made!=Passed { nameless=true; continue }
        let look = looks(proof,a,b,actions)?;
        let viewed = if proof.views.is_empty() { Unprovable } else { verdict(look.is_some()) };
        let after = look.unwrap_or(n(b,"number")?);
        for &layout in actions.iter().filter(|e|is(e,"layout_change") && s(e,"history")==Ok("layout")) {
            match proof.input(layout) {
                Err(Unprovable) => { nameless=true; continue }
                pressed => if !pressed? { continue },
            }
            let mut trial = [Passed,viewed,Failed,Failed,Failed];
            let undos = |prefix:&[&Value]| -> Check<bool> {
                Ok(undone(prefix,after,"session.undo",b,proof)? && undone(prefix,after,"layout.undo",layout,proof)?)
            };
            if undos(actions)? { trial[2]=Passed }
            if score(&trial)>score(lines) { *lines=trial }
            for (idx,epoch) in entries.iter().enumerate().filter(|(_,e)|is(e,"epoch")) {
                let frame = n(epoch,"frame")?;
                let cut = actions.partition_point(|e|n(e,"frame").is_ok_and(|f|f<frame));
                if cut<=i || !undos(&actions[..cut])? { continue }
                let before = actions[cut-1];
                trial[2]=Passed;
                if score(&trial)>score(lines) { *lines=trial }
                if !same(before,a,&["after","head"])? || get(get(before,"moves")?,"redo")?!=get(b,"number")?
                    || get(get(before,"layout")?,"redo")?!=get(layout,"number")? { continue }
                let Some(restored) = reopened(rows,entries,idx,before)? else { continue };
                trial[3]=restored;
                trial[4]=if restored==Passed {
                    verdict(redone(actions,cut,b,proof,false)? && redone(actions,cut,layout,proof,true)?)
                } else { restored };
                if score(&trial)>score(lines) || score(&trial)==score(lines) && restored==Unprovable { *lines=trial }
                if score(lines)==5 { return Ok(Passed) }
            }
        }
    }
    // The window told no press for one of the layout steps, or nobody knows where one of the steps came from. It may be the solver's.
    if nameless { lines.iter_mut().filter(|l|**l==Failed).for_each(|l|*l=Unprovable) }
    Ok(if lines.contains(&Unprovable) { Unprovable } else { Failed })
}
