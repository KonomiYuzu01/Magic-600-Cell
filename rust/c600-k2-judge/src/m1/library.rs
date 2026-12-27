//! Full drafts. Input and presentation are local to an opening, record versions span restarts.
use super::*;

type Lines = [Outcome;5];
const PHASES: [&str;3] = ["solving/draft/prepare","solving/draft/core","solving/draft/cleanup"];
const TARGET: &str = "solving/target";
const BUFFERS: [&str;2] = ["solving/buffer/a","solving/buffer/b"];

#[derive(Default)]
pub(super) struct Proof {
    pub prepared: u64,
    pub epoch: u64,
    pub checks: BTreeMap<u64,Outcome>,
    pub previews: BTreeMap<u64,Value>,
    pub automatic_selection: bool,
}

fn get<'a>(r:&'a Value, key:&str) -> Check<&'a Value> { r.get(key).ok_or(Unprovable) }
fn list<'a>(r:&'a Value, key:&str) -> Check<&'a [Value]> { get(r,key)?.as_array().ok_or(Unprovable) }
fn written<'a>(e:&'a Value,name:&str) -> Option<&'a Value> { e.get("records")?.get(name) }
fn verdict(ok:bool) -> Outcome { if ok { Passed } else { Failed } }
fn own(e:&Value) -> Check<bool> {
    Ok(get(e,"imported")? == &Value::Bool(false) && get(e,"imported_parts")? == &Value::Bool(false))
}
pub(super) fn choice(e:&Value) -> Check<bool> {
    Ok(matches!(s(e,"row")?, "macro.add"|"macro.replace"|"setup.row.use"|"buffer.assign"|"recording.convert"|"macro.save")
        || written(e,TARGET).is_some())
}
pub(super) fn target_matches(e:&Value,route:&Value) -> Check<bool> {
    let value = get(written(e,TARGET).ok_or(Unprovable)?,"value")?;
    Ok(n(value,"piece")?==n(route,"look")? && n(value,"destination")?==n(route,"decision")?)
}

pub fn m3(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>, operands:&Value) -> (Outcome,Lines) {
    judge_unit(report,rows,driver,pictures,start,Some(operands))
}
pub fn m4(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>) -> (Outcome,Lines) {
    judge_unit(report,rows,driver,pictures,start,None)
}

fn launch(rows:&[Value],id:u64) -> &[Value] {
    let start = rows.partition_point(|r| n(r,"launch").is_ok_and(|v|v<id));
    let end = rows.partition_point(|r| n(r,"launch").is_ok_and(|v|v<=id));
    &rows[start..end]
}

fn judge_unit(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>, operands:Option<&Value>) -> (Outcome,Lines) {
    let mut lines = [Unprovable;5];
    let check = || -> Check<Outcome> {
        if n(report,"exit")?==2 || matches!(&start,Err(e) if e.exit==2) { return Err(Contradiction) }
        let initial = start.map_err(|_|Unprovable)?;
        if n(report,"exit")?!=0 { return Err(Unprovable) }
        let entries = list(report,"entries")?;
        let mut proof = Proof { prepared: if operands.is_some() {5} else {0}, ..Proof::default() };
        let mut actions = Vec::new();
        for e in entries.iter().filter(|e| e.get("number").is_some()) {
            let number = n(e,"number")?;
            get(e,"records")?;
            if number<=proof.prepared { continue }
            if proof.epoch != n(e,"epoch")? {
                proof.epoch = n(e,"epoch")?;
                proof.prepared = number-1;
                let opened = one(rows.iter().filter(|r| is(r,"opening") && r.get("epoch")==e.get("epoch")))?;
                let id = n(opened,"launch")?;
                let state = get(e,"before")?;
                if actions.is_empty() && state!=initial { return Err(Contradiction) }
                let ok = opening(report,launch(rows,id),launch(driver,id),pictures,Ok(state),true,&mut [],Some(&mut proof));
                if ok!=Passed { return Err(ok) }
            }
            actions.push(e);
        }
        if actions.is_empty() { lines.fill(Failed); return Err(Failed) }
        if let Some(named) = operands {
            if actions.iter().any(|e| n(e,"target").is_ok_and(|v| v<=5)
                || e.get("partial").is_some_and(|p| n(p,"entry").is_ok_and(|v|v<=5))) { return Err(Failed) }
            home(&mut lines,entries,&actions,&proof,named)?;
        } else {
            recording(&mut lines,entries,&actions,&proof)?;
        }
        if proof.checks.values().any(|&v| v==Failed) || proof.automatic_selection || lines.contains(&Failed) { return Ok(Failed) }
        Ok(if lines.contains(&Unprovable) { Unprovable } else { Passed })
    };
    match check() {
        Err(Unprovable) => (Unprovable,[Unprovable;5]),
        result => (result.unwrap_or_else(|v|v),lines),
    }
}

// The records that were actually read, including the versions of empty phases.
// Writing a phase again and undoing it restores the value but still advances its version.
fn last<'a>(before:&[&'a Value],name:&str) -> Option<&'a Value> {
    before.iter().rev().copied().find(|e| written(e,name).is_some())
}
fn saved(e:&Value) -> Check<&Value> {
    one(get(e,"records")?.as_object().ok_or(Unprovable)?.values())
}
fn pin_matches(commit:&Value,pin:&Value) -> Check<bool> {
    let origin = get(commit,"origin")?;
    let source = origin.get("from").unwrap_or(origin);
    Ok(is(source,"macro") && get(source,"record")?==get(pin,"record")? && get(source,"version")?==get(pin,"version")?
        && get(commit,"origin_digest")?==get(pin,"digest")?)
}
impl Proof {
    fn input(&self,e:&Value) -> Check<bool> {
        Ok(*self.checks.get(&n(e,"number")?).ok_or(Unprovable)?==Passed)
    }
    fn draft(&self,before:&[&Value],commit:&Value,pin:&Value) -> Check<bool> {
        if !self.input(commit)? || !own(commit)? { return Ok(false) }
        let p = self.previews.get(&n(commit,"number")?).ok_or(Unprovable)?;
        let shown = n(p,"order")?;
        let head = one(before.iter().copied().filter(|e| n(e,"number")==Ok(shown)))?;
        if get(head,"protection")?!=get(commit,"protection")? { return Ok(false) }
        let mut reads = vec![pin.clone()];
        for name in PHASES {
            let read = if let Some(e) = last(before,name) {
                if n(e,"number")?>shown || !own(e)? { return Ok(false) }
                get(written(e,name).unwrap(),"pin")?.clone()
            } else { object([("record",text(name)),("version",int(0)),("digest",text(""))]) };
            reads.push(read);
        }
        let draft = object([("letters",get(commit,"steps")?.clone()),("reads",Value::Array(reads)),
            ("source",object([("record",text("solving/draft"))]))]);
        Ok(s(p,"command")?==sha256_hex(draft.canonical().as_bytes()))
    }
}

fn added<'a>(before:&[&'a Value],phase:&str, proof:&Proof) -> Check<Option<(&'a Value,&'a Value)>> {
    let Some(e) = last(before,phase) else { return Ok(None) };
    if !matches!(s(e,"row")?,"macro.add"|"macro.replace") || !proof.input(e)? || !own(e)? { return Ok(None) }
    let [pin] = list(get(written(e,phase).unwrap(),"value")?,"parts")? else { return Ok(None) };
    Ok(pin.get("version").map(|_| (e,pin)))
}

fn home(lines:&mut Lines, entries:&[Value], actions:&[&Value], proof:&Proof, named:&Value) -> Check<()> {
    for key in ["X","Z","A","B"] { n(named,key)?; }
    let start = one(entries.iter().filter(|e| n(e,"number")==Ok(5)))?;
    let solved = get(entries.first().ok_or(Unprovable)?,"after")?;
    let end = actions.last().ok_or(Unprovable)?;
    lines[4] = verdict(get(end,"after")?==solved);
    let at = |e:&Value,key:&str| -> Check<bool> {
        Ok(get(get(e,"home")?,&n(named,key)?.to_string())?==&Value::Bool(true))
    };
    let mut protected = true;
    let mut here = at(start,"X")?;
    let mut brought = None;
    for (i,e) in actions.iter().enumerate() {
        let locks = list(e,"orbits")?;
        protected &= list(start,"orbits")?.iter().all(|p| locks.contains(p));
        let now = at(e,"X")?;
        if !here && now && is(e,"word") { brought=Some(i) }
        here=now;
    }
    lines[2] = verdict(here && at(end,"Z")? && protected);
    lines[0]=Failed;
    lines[1]=Failed;
    if let Some(i) = brought {
        lines[3] = Passed;
        for e in &actions[i+1..] {
            if written(e,TARGET).is_some() && !proof.input(e)? { lines[3]=Failed }
        }
    }
    // A solver can make all four choices and still miss X.
    let until = brought.or_else(|| actions.iter().rposition(|e| is(e,"word"))).unwrap_or(actions.len());
    let before = &actions[..until];
    let Some((core,pin)) = added(before,PHASES[1],proof)? else { return Ok(()) };
    let Some(setup) = last(before,PHASES[2]) else { return Ok(()) };
    if s(setup,"row")?!="setup.row.use" || last(before,PHASES[0])!=Some(setup) || !proof.input(setup)? { return Ok(()) }
    for (name,key) in [(TARGET,"X"),(BUFFERS[0],"A"),(BUFFERS[1],"B")] {
        let Some(e) = last(before,name) else { return Ok(()) };
        let value = get(written(e,name).unwrap(),"value")?;
        let matches = if name==TARGET {
            s(e,"row")?=="target.current.set" && value.get("piece")==named.get(key) && value.get("destination")==named.get(key)
        } else { s(e,"row")?=="buffer.assign" && value.get("position")==named.get(key) };
        if !matches || !proof.input(e)? { return Ok(()) }
    }
    let earlier = entries.iter().take_while(|e| e.get("number")!=core.get("number"));
    let Some(save) = earlier.filter(|e| s(e,"row")==Ok("macro.save"))
        .find(|e| saved(e).is_ok_and(|r| r.get("pin")==Some(pin))) else { return Ok(()) };
    if !own(save)? || !own(setup)? || proof.automatic_selection { return Ok(()) }
    lines[0]=Passed;
    let Some(i) = brought else { return Ok(()) };
    let commit = actions[i];
    let [part] = list(get(written(setup,PHASES[2]).unwrap(),"value")?,"parts")? else { return Ok(()) };
    let path = list(part,"letters")?;
    let mut word = Vec::new();
    for m in path.iter().rev() { word.push(Value::Int(-m.as_i64().ok_or(Unprovable)?)); }
    word.extend_from_slice(list(saved(save)?,"value")?);
    word.extend_from_slice(path);
    let origin = get(commit,"origin")?;
    lines[1] = verdict(word==list(commit,"steps")? && is(origin,"way") && list(origin,"ways")?.contains(get(part,"way")?)
        && pin_matches(commit,pin)? && proof.draft(before,commit,pin)?);
    Ok(())
}

fn recording(lines:&mut Lines, entries:&[Value], actions:&[&Value], proof:&Proof) -> Check<()> {
    let score = |trial:&Lines| trial.iter().filter(|&&v|v==Passed).count();
    lines.fill(Failed);
    for (index,take) in entries.iter().enumerate().filter(|(_,e)| is(e,"recording")) {
        let steps = list(take,"steps")?;
        let changed = steps.windows(2).any(|w|w[0]!=w[1]) && n(take,"effect_size")?>0;
        let mut trial = [Failed;5];
        trial[0] = verdict(changed);
        if score(&trial)>score(lines) { *lines=trial }
        let mut quiet = get(take,"before")?==get(take,"after")?;
        let mut converted = false;
        for save in &entries[index+1..] {
            quiet &= !is(save,"turn") && get(save,"before")?==get(take,"before")? && get(save,"after")?==get(take,"after")?;
            if !is(save,"record") { continue }
            let same = get(save,"recording")?==get(take,"recording")?;
            if s(save,"row")?=="recording.convert" && same { converted=own(save)? }
            if s(save,"row")?!="macro.save" { continue }
            let record = saved(save)?;
            let pin = get(record,"pin")?;
            trial[1]=verdict(quiet);
            trial[2]=verdict(converted && same && own(save)? && list(record,"value")?==steps);
            trial[3..].fill(Failed);
            let mut uses = 0;
            for (i,commit) in actions.iter().enumerate().filter(|(_,e)| is(e,"word")) {
                if n(commit,"frame")? <= n(save,"frame")? { continue }
                let tied = pin_matches(commit,pin)? && commit.get("recording")==take.get("recording");
                if tied { uses+=1; trial[4]=Passed }
                if !tied || commit.get("epoch")==save.get("epoch") || list(commit,"steps")?!=steps { continue }
                for phase in PHASES {
                    if let Some((add,read)) = added(&actions[..i],phase,proof)? {
                        if read==pin && add.get("epoch")==commit.get("epoch") && !proof.automatic_selection
                            && proof.draft(&actions[..i],commit,pin)? { trial[3]=Passed }
                    }
                }
            }
            if uses!=1 { trial[3]=Failed }
            if score(&trial)>score(lines) { *lines=trial }
            if score(lines)==5 { return Ok(()) }
        }
    }
    Ok(())
}
