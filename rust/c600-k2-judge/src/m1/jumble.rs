//! Short Jumble tasks. Only the original solve's current opening counts.
use super::*;
use c600_jumble::{observe::cuts, q5, state::State, twist::Twist};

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
                        initial:&Value, input:&mut impl FnMut(&Value)->Check<u64>) -> Check<()> {
    let host = |k:&'static str| rows.iter().copied().filter(move |r| is(r,k));
    let by = |r:&Value,id:&Value| s(r,"work") == Ok("dispatch") && r.get("id") == id.get("id");
    let prepared = if lines.len()==3 { 0 } else { 3 };
    let at = |r:&Value| host("action").rev().find(|a| seq(a)<seq(r)).and_then(|a| n(a,"order").ok()).unwrap_or(prepared);
    if lines.len() == 3 {
        let Some(on) = moved.iter().position(|e| is(e,"jumble_on")) else { lines.fill(Failed); return Ok(()) };
        let episode = &moved[on..];
        let end = episode.iter().position(|e| is(e,"jumble_off"));
        let middle = &episode[1..end.unwrap_or(episode.len())];
        lines[0] = verdict(middle.iter().any(|e| n(e,"off_lattice")==Ok(1)));
        // A successful exit already checked exact projection, centres and nu at the preceding head.
        lines[2] = verdict(end.is_some_and(|i| episode[i].get("after")==episode[0].get("before"))
            && middle.last().is_some_and(|e| matches!(s(e,"kind"),Ok("turn"|"undo"|"redo"|"word")) && n(e,"off_lattice")==Ok(0)));
        for off in host("dispatch").filter(|r| route(r,"jumble.off")) {
            let done = one(host("end").filter(|r| by(r,off)))?;
            if s(done,"fate")? != "refused" { continue }
            let why = one(host("refused").filter(|r| by(r,off)))?;
            input(off)?;
            let order = at(off);
            let blocked = middle.iter().any(|e| n(e,"number")==Ok(order) && n(e,"off_lattice")==Ok(1));
            let code = sha256_hex(b"KN5:input.jumble_off_pieces_off_lattice");
            lines[1] = verdict(blocked && seq(off)<seq(why) && seq(why)<seq(done) && at(done)==order
                && n(why,"actions")? == 0 && s(why,"command")? == code);
            if lines[1] == Passed { break }
        }
        return Ok(())
    }

    lines[4] = verdict(history(moved,initial)?);
    let marked = host("events").any(|r| n(r,"actions")!=Ok(0));
    if marked { lines[0] = Failed; lines[1] = Failed }
    let mut requests = BTreeMap::new();
    for d in host("dispatch").filter(|r| route(r,"jumble.repair.list")) {
        let admitted = one(host("end").filter(|r| by(r,d)))?;
        if s(admitted,"fate")? == "refused" { continue }
        let named = host("decision").rev().find(|r| seq(r)<seq(d)).ok_or(Unprovable)?;
        if n(named,"press")? == 0 || n(d,"press")? == 0 || n(d,"decision")? != 1 || named.get("look") != d.get("look") {
            lines[0] = Failed;
            return Ok(())
        }
        input(named)?;
        input(d)?;
        let begin = one(host("begin").filter(|r| by(r,d)))?;
        let job = one(host("begin").filter(|r| s(r,"work")==Ok("job") && r.get("command")==begin.get("command")))?;
        if seq(named)>=seq(begin) || seq(job)<=seq(d) { lines[0]=Failed; return Ok(()) }
        requests.insert(s(begin,"command")?,d);
    }
    for r in host("rows") {
        let d = requests.get(s(r,"command")?).ok_or(Unprovable)?;
        if seq(d)>=seq(r) || r.get("look")!=d.get("look") { lines[0]=Failed; return Ok(()) }
    }
    if !requests.is_empty() { lines[0]=verdict(!marked) }
    let list = host("rows").next_back().ok_or(Unprovable)?;
    let job = n(list,"id")?;
    let cap = n(list,"look")?;
    let request = *requests.get(s(list,"command")?).ok_or(Unprovable)?;
    let base = one(entries.iter().filter(|e| n(e,"number")==Ok(at(request))))?;
    let displayed = host("events").find(|r| n(r,"id")==Ok(job)).ok_or(Unprovable)?;
    let fresh = |r:&Value| entries.iter().find(|e| n(e,"number")==Ok(at(r))).is_some_and(|e|
        e.get("revision")==list.get("order") && e.get("protection")==list.get("epoch") && e.get("after")==Some(initial));
    let valid = cap == 57 && seq(list)<seq(displayed) && fresh(request) && fresh(list) && fresh(displayed)
        && n(list,"actions")? == 0 && !marked && list.get("state")==base.get("after");
    if !valid { lines[1] = Failed; return Ok(()) }
    let exact = Exact::load(&Path::new(env!("CARGO_MANIFEST_DIR")).join("../..")).map_err(|_| Unprovable)?;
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
    let Some(commit) = moved.first() else { lines[2]=Failed; return Ok(()) };
    let action = one(host("action").filter(|a| a.get("order")==commit.get("number")))?;
    let execute = one(host("dispatch").filter(|d| by(action,d)))?;
    if !is(commit,"word") || !route(execute,"jumble.word.commit") || !commit.get("origin").is_some_and(|o| is(o,"repair")) {
        lines[2]=Failed; return Ok(())
    }
    let preview = one(host("previews").filter(|r| r.get("id")==execute.get("previews")))?;
    let build = host("dispatch").rev().find(|d| route(d,"operation.preview") && seq(d)<seq(preview)).ok_or(Unprovable)?;
    if n(build,"decision")? != 1 { lines[2]=Failed; return Ok(()) }
    let pick = host("actions").rev().find(|p| seq(p)<seq(execute)).ok_or(Unprovable)?;
    let chosen = seq(displayed)<input(pick)? && seq(pick)<seq(build) && n(pick,"id")? == job
        && fresh(pick) && fresh(execute) && n(pick,"row")? > 0
        && !host("events").any(|r| seq(r)>seq(displayed) && seq(r)<seq(execute) && n(r,"id")!=Ok(job))
        && !requests.values().any(|d| seq(d)>seq(request) && seq(d)<seq(execute));
    if !chosen { lines[2] = Failed; return Ok(()) }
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
    let before = count(&mut state)?;
    apply(&mut state,commit)?;
    let after = count(&mut state)?;
    lines[3] = verdict(before.checked_sub(after)==Some(n(pick,"events")?) && delta.as_i64()==Some(after as i64-before as i64));
    Ok(())
}
