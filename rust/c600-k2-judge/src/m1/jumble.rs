//! Short Jumble tasks. Only the original solve's current opening counts.
use super::*;
use c600_jumble::{observe::cuts, q5, state::State, twist::Twist};
#[cfg(test)]
mod tests;

pub fn m7(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>) -> (Outcome,[Outcome;3]) {
    let mut lines = [Unprovable;3];
    (prove(report,rows,driver,pictures,start,true,&mut lines),lines)
}

pub fn m8(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>) -> (Outcome,[Outcome;5]) {
    let mut lines = [Unprovable;5];
    (prove(report,rows,driver,pictures,start,true,&mut lines),lines)
}

fn verdict(ok: bool) -> Outcome { if ok { Passed } else { Failed } }
fn seq(r:&Value) -> u64 { n(r,"seq").unwrap_or(0) }
fn route(r:&Value, row:&str) -> bool { is(r,"dispatch") && s(r,"row").ok() == Some(&sha256_hex(row.as_bytes())) }
fn array<'a>(v:&'a Value,k:&str) -> Check<&'a [Value]> { v.get(k).and_then(Value::as_array).ok_or(Unprovable) }

pub(super) fn sentences(lines:&mut [Outcome], entries:&[Value], moved:&[&Value], rows:&[&Value],
                        initial:&Value, input:&mut impl FnMut(&Value)->Check<(u64,u64)>) -> Check<()> {
    let host = |k:&'static str| rows.iter().copied().filter(move |r| is(r,k));
    let by = |r:&Value,id:&Value| s(r,"work") == Ok("dispatch") && r.get("id") == id.get("id");
    let prepared = if lines.len()==3 { 0 } else { 3 };
    let at = |r:&Value| host("action").rev().find(|a| seq(a)<seq(r)).and_then(|a| n(a,"order").ok()).unwrap_or(prepared);
    if lines.len() == 3 {
        lines.fill(Failed);
        let score = |trial:&[Outcome]| trial.iter().filter(|&&v| v == Passed).count();
        for (i,on) in moved.iter().enumerate().filter(|(_,e)| is(e,"jumble_on")) {
            let rest = &moved[i+1..];
            let end = rest.iter().position(|e| is(e,"jumble_off"));
            let middle = &rest[..end.unwrap_or(rest.len())];
            let mut trial = [Failed;3];
            trial[0] = verdict(middle.iter().any(|e| n(e,"off_lattice")==Ok(1)));
            // A successful exit already checked exact projection, centres and nu at the preceding head.
            trial[2] = verdict(end.is_some_and(|j| rest[j].get("after")==on.get("before"))
                && middle.last().is_some_and(|e| matches!(s(e,"kind"),Ok("turn"|"undo"|"redo"|"word")) && n(e,"off_lattice")==Ok(0)));
            let until = end.map(|j| n(rest[j],"number")).transpose()?.unwrap_or(u64::MAX);
            let range = n(on,"number")?..until;
            for off in host("dispatch").filter(|r| route(r,"jumble.off")) {
                let order = at(off);
                if !range.contains(&order) { continue }
                let done = one(host("end").filter(|r| by(r,off)))?;
                if s(done,"fate")? != "refused" { continue }
                let why = one(host("refused").filter(|r| by(r,off)))?;
                // A layout or draft can be the latest journal head without moving any piece.
                let head = one(entries.iter().filter(|e| n(e,"number")==Ok(order)))?;
                if n(head,"off_lattice")? != 1 || seq(off)>=seq(why) || seq(why)>=seq(done) || at(done)!=order
                    || n(why,"actions")? != 0 || s(why,"command")? != sha256_hex(b"KN5:input.jumble_off_pieces_off_lattice") { continue }
                match input(off) {
                    Ok(_) => { trial[1]=Passed; break }
                    Err(Unprovable) => trial[1]=Unprovable,
                    Err(other) => return Err(other),
                }
            }
            if score(&trial) > score(lines) { lines.copy_from_slice(&trial) }
            if score(lines) == 3 { break }
        }
        return Ok(())
    }

    // One way there and back or more, each of the whole word, which stands at the end.
    lines[4] = match moved {
        [commit,ways @ ..] if !ways.is_empty() && ways.len()%2 == 0 => {
            let whole = ways.chunks(2).map(|way| history(&[*commit,way[0],way[1]],initial)).collect::<Check<Vec<_>>>()?;
            verdict(!whole.contains(&false))
        }
        _ => Failed,
    };
    if let Some(first) = host("events").next() {
        // Even a sample (job zero) is a display. An unexplained name cannot prove
        // that the solver named a cap, and a contradictory input stays contradictory.
        let mut prior = host("decision").take_while(|r| seq(r)<seq(first)).peekable();
        if prior.peek().is_none() { lines[0]=Failed; return Ok(()) }
        let mut named = false;
        for decision in prior {
            match input(decision) {
                Ok(_) => { named=true; break }
                Err(Unprovable) => continue,
                Err(other) => return Err(other),
            }
        }
        if !named { return Err(Unprovable) }
    }
    // Coverage can rebuild the same list with the solver's focus. Only the first
    // mount of each job says whether the program marked anything on open.
    let mut displays = BTreeMap::new();
    for shown in host("events") {
        displays.entry(n(shown,"id")?).or_insert(shown);
    }
    let mut requests = BTreeMap::new();
    let mut cancelled = BTreeMap::new();
    for d in host("dispatch").filter(|r| route(r,"jumble.repair.list")) {
        let admitted = one(host("end").filter(|r| by(r,d)))?;
        if s(admitted,"fate")? == "refused" { continue }
        let named = host("decision").rev().find(|r| seq(r)<seq(d)).ok_or(Unprovable)?;
        if n(d,"decision")? != 1 || named.get("look") != d.get("look") {
            lines[0] = Failed;
            return Ok(())
        }
        input(named)?;
        input(d)?;
        let begin = one(host("begin").filter(|r| by(r,d)))?;
        let job = one(host("begin").filter(|r| s(r,"work")==Ok("job") && r.get("command")==begin.get("command")))?;
        if seq(named)>=seq(begin) || seq(job)<=seq(d) { lines[0]=Failed; return Ok(()) }
        if let Some(end) = host("end").find(|r| s(r,"work")==Ok("job") && r.get("id")==job.get("id")) {
            if s(end,"fate")?=="cancelled" && seq(job)<seq(end) && !host("rows").any(|r| r.get("command")==begin.get("command")) {
                cancelled.insert(seq(d),seq(end));
            }
        }
        requests.insert(s(begin,"command")?,d);
    }
    let mut lists = BTreeMap::new();
    for r in host("rows") {
        let d = requests.get(s(r,"command")?).ok_or(Unprovable)?;
        if seq(d)>=seq(r) || r.get("look")!=d.get("look") { lines[0]=Failed; return Ok(()) }
        // Reading a result again does not replace the handoff that led to its display.
        lists.entry(n(r,"id")?).or_insert((r,*d));
    }
    if !requests.is_empty() { lines[0]=verdict(displays.values().all(|r| n(r,"actions")==Ok(0))) }
    let fresh = |list:&Value,r:&Value| entries.iter().find(|e| n(e,"number")==Ok(at(r))).is_some_and(|e|
        e.get("revision")==list.get("order") && e.get("protection")==list.get("epoch") && e.get("after")==Some(initial));
    let live = |list:&Value,request:&Value,shown:&Value| n(list,"look")==Ok(57) && seq(list)<seq(shown)
        && fresh(list,request) && fresh(list,list) && fresh(list,shown)
        && n(list,"actions")==Ok(0) && list.get("state")==Some(initial);
    let choice = if let Some(commit) = moved.first() {
        let action = one(host("action").filter(|a| a.get("order")==commit.get("number")))?;
        let execute = one(host("dispatch").filter(|d| by(action,d)))?;
        if !is(commit,"word") || !route(execute,"jumble.word.commit")
            || commit.get("origin").is_some_and(|o| *o!=Value::Null && !is(o,"repair")) {
            lines[2]=Failed; return Ok(())
        }
        let pick = host("actions").rev().find(|p| seq(p)<seq(execute)).ok_or(Unprovable)?;
        Some((commit,execute,pick))
    } else { None };
    let job = if let Some((_,_,pick)) = choice {
        let job = n(pick,"id")?;
        if !lists.contains_key(&job) && !displays.contains_key(&job) && !displays.is_empty() {
            lines[2]=Failed; return Ok(())
        }
        job
    } else {
        lines[2]=Failed;
        // Without a commit, assess the newest C58 list actually displayed while live.
        *displays.iter().filter(|(id,shown)| lists.get(id).is_some_and(|&(list,d)| live(list,d,shown)))
            .max_by_key(|(_,shown)| seq(shown)).ok_or(Unprovable)?.0
    };
    let &(list,request) = lists.get(&job).ok_or(Unprovable)?;
    let displayed = *displays.get(&job).ok_or(Unprovable)?;
    let cap = n(list,"look")?;
    if !live(list,request,displayed) || n(displayed,"actions")? != 0 { lines[1] = Failed; return Ok(()) }
    let exact = Exact::shared().ok_or(Unprovable)?;
    let ctx = &exact.ctx;
    // M8 starts at the prepared crossing and two pose moves. Rebuild only from checked matrices.
    let mut state = State::new(Some(exact.menu.clone()));
    let apply = |state:&mut State,e:&Value| -> Check<()> {
        for step in array(e,"steps")? {
            let matrix = q5::matrix_from_json(step.get("matrix").ok_or(Unprovable)?).map_err(|_| Unprovable)?;
            let twist = Twist::new(ctx,n(step,"cap")? as usize,matrix).map_err(|_| Unprovable)?;
            state.apply(ctx,&twist,None,&[]).map_err(|_| Unprovable)?;
        }
        if state.digest(ctx) != s(e,"after")? { return Err(Contradiction) }
        Ok(())
    };
    for e in entries.iter().filter(|e| n(e,"number").is_ok_and(|v| v<=3)) { apply(&mut state,e)? }
    let kernel = cuts::repair_list(ctx,&state,cap as i64,None,None,None).map_err(|_| Unprovable)?;
    let pairs = array(&kernel,"rows")?;
    let hash = sha256_hex(kernel.get("rows").unwrap().canonical().as_bytes());
    let tag = u64::from_str_radix(&hash[..15],16).unwrap();
    lines[1] = verdict(s(&kernel,"status")?=="completed" && n(list,"rows")? == pairs.len() as u64
        && s(list,"last")? == hash && n(displayed,"row")? == tag);
    let Some((commit,execute,pick)) = choice else { return Ok(()) };
    let preview = one(host("previews").filter(|r| r.get("id")==execute.get("previews")))?;
    let build = host("dispatch").rev().find(|d| route(d,"operation.preview") && seq(d)<seq(preview)).ok_or(Unprovable)?;
    if n(build,"decision")? != 1 { lines[2]=Failed; return Ok(()) }
    // One press picks a row and asks for its preview, and the window tells the pick when the host has taken it.
    let first = seq(pick)<seq(build) || n(pick,"press")? != 0 && pick.get("press")==build.get("press");
    let (had,handed) = input(pick)?;
    let chosen = seq(displayed)<had.max(handed) && first
        && fresh(list,pick) && fresh(list,execute) && n(pick,"row")? > 0
        && !host("events").any(|r| seq(r)>seq(displayed) && seq(r)<seq(execute) && n(r,"id")!=Ok(job))
        // Cancelling a new computation publishes no list and does not revoke an already staged preview.
        && !requests.values().any(|d| seq(d)>seq(request) && seq(d)<seq(execute)
            && !(seq(d)>seq(pick) && cancelled.get(&seq(d)).is_some_and(|&end| end<seq(execute))));
    if !chosen { lines[2] = Failed; return Ok(()) }
    // The list was on its way to the solver, and nobody knows that it arrived.
    if seq(displayed)>=had { return Err(Unprovable) }
    input(build)?;
    let Some(row) = pairs.get(n(pick,"row")? as usize-1).and_then(Value::as_array) else { lines[2]=Failed; return Ok(()) };
    let [x,d,y,z,delta] = row else { return Err(Unprovable) };
    let mut word = vec![(cap,x),(d.as_i64().ok_or(Unprovable)? as u64,y)];
    if z.as_i64()!=Some(0) { word.push((cap,z)) }
    let steps = array(commit,"steps")?;
    lines[2] = verdict(["look","order","decision","frame"].iter().zip(row).all(|(k,v)| pick.get(k)==Some(v))
        && steps.len()==word.len() && steps.iter().zip(word).all(|(step,(c,i))|
            n(step,"cap")==Ok(c) && exact.menu.item_at(ctx,c as usize,i.as_i64().unwrap() as usize)
                .is_ok_and(|t| step.get("matrix")==Some(&q5::matrix_json(&t.matrix)))));
    let count = |state:&mut State| n(&cuts::rim_summary(ctx,state,None,None).map_err(|_| Unprovable)?,"grip_n");
    if lines[2]==Passed && commit.get("origin").is_none_or(|o| *o==Value::Null) { lines[2]=Unprovable }
    let before = count(&mut state)?;
    apply(&mut state,commit)?;
    let after = count(&mut state)?;
    lines[3] = verdict(before.checked_sub(after)==Some(n(pick,"events")?) && delta.as_i64()==Some(after as i64-before as i64));
    Ok(())
}
