//! Full drafts. Input and presentation are local to an opening, record versions span restarts.
use super::*;
mod arranged;
mod histories;
#[cfg(test)]
mod tests;

type Lines = [Outcome;5];
pub(crate) const PHASES: [&str;3] = ["solving/draft/prepare","solving/draft/core","solving/draft/cleanup"];
const TARGET: &str = "solving/target";
const BUFFERS: [&str;2] = ["solving/buffer/a","solving/buffer/b"];

#[derive(Default)]
pub(crate) struct Proof {
    pub prepared: u64,
    pub start_order: u64,
    pub epoch: u64,
    pub launches: BTreeMap<u64, u64>,
    pub checks: BTreeMap<u64,Outcome>,
    pub incidental: BTreeSet<u64>,
    pub previews: BTreeMap<u64,Value>,
    pub automatic_selection: bool,
    pub histories: bool,
    pub views: Vec<(Value,u64,u64,bool)>,
    /// What the window says that a stored arrangement changed, by the number of its action.
    pub parts: BTreeMap<u64,u64>,
}

pub(crate) fn get<'a>(r:&'a Value, key:&str) -> Check<&'a Value> { r.get(key).ok_or(Unprovable) }
pub(crate) fn list<'a>(r:&'a Value, key:&str) -> Check<&'a [Value]> { get(r,key)?.as_array().ok_or(Unprovable) }
fn written<'a>(e:&'a Value,name:&str) -> Option<&'a Value> { e.get("records")?.get(name) }
pub(crate) fn verdict(ok:bool) -> Outcome { if ok { Passed } else { Failed } }
/// Whether the solver made it here and imported nothing for it. A note that knows no origin and no import knows neither: the program
/// writes it for a word that it had handed out and that somebody then entered, and for a draft that names a macro which a script had a
/// part in beside other turns. The row of a turn says it without the note, since the press gives the turn itself. For another word the
/// journal says it where nothing before it was imported: then the solver made it, or a script did, and neither is an import.
fn own(e:&Value) -> Check<bool> {
    match get(e,"import")? {
        Value::Null if get(e,"origin")?==&Value::Null && !is(e,"turn")
            && !(is(e,"word") && e.get("nothing_imported")==Some(&Value::Bool(true))) => Err(Unprovable),
        Value::Null => Ok(true),
        Value::String(v) if v=="whole" || v=="parts" => Ok(false),
        _ => Err(Unprovable),
    }
}
/// What nobody knows leaves its line open. It does not end the reading, or a fault that the record proves elsewhere would hide behind it.
fn told(found:Check<bool>) -> Check<Outcome> {
    match found {
        Ok(ok) => Ok(verdict(ok)),
        Err(Unprovable) => Ok(Unprovable),
        Err(other) => Err(other),
    }
}
/// Whether all of them hold. One that does not is enough, whatever nobody knows of the others.
fn both(all:impl Iterator<Item=Check<bool>>) -> Check<bool> {
    let all:Vec<_> = all.collect();
    if all.contains(&Ok(false)) { return Ok(false) }
    all.into_iter().try_fold(true,|_,one|one)
}
pub(super) fn choice(e:&Value) -> Check<bool> {
    Ok(matches!(s(e,"row")?, "macro.add"|"macro.replace"|"setup.row.use"|"buffer.assign"|"recording.convert"|"macro.save")
        || !get(e,"records")?.as_object().ok_or(Unprovable)?.is_empty())
}
pub(super) fn target_matches(e:&Value,route:&Value) -> Check<bool> {
    let value = get(written(e,TARGET).ok_or(Unprovable)?,"value")?;
    Ok(n(value,"piece")?==n(route,"look")? && n(value,"destination")?==n(route,"decision")?)
}

enum Task<'a> { Histories, Arranged, Home(&'a Value), Recording }
/// Run 1's M2: two turns and a step of the layout, both undone and both done again.
pub fn m2(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>) -> (Outcome,Lines) {
    judge_unit(report,rows,driver,pictures,start,Task::Histories)
}
/// M2 from run 2 on: the panels that the solver arranges by hand are no step of a history.
pub fn m2_arranged(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>) -> (Outcome,Lines) {
    judge_unit(report,rows,driver,pictures,start,Task::Arranged)
}
pub fn m3(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>, operands:&Value) -> (Outcome,Lines) {
    judge_unit(report,rows,driver,pictures,start,Task::Home(operands))
}
pub fn m4(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>) -> (Outcome,Lines) {
    judge_unit(report,rows,driver,pictures,start,Task::Recording)
}

fn judge_unit(report:&Value, rows:&[Value], driver:&[Value], pictures:&[Picture], start:Result<&Value>, task:Task) -> (Outcome,Lines) {
    let mut lines = [Unprovable;5];
    let check = || -> Check<Outcome> {
        if n(report,"exit")?==2 || matches!(&start,Err(e) if e.exit==2) { return Err(Contradiction) }
        let initial = start.map_err(|_|Unprovable)?;
        if n(report,"exit")?!=0 { return Err(Unprovable) }
        let entries = list(report,"entries")?;
        let start_order = if matches!(task,Task::Home(_)) { 5 } else { 0 };
        let mut proof = Proof { prepared: start_order, start_order, histories:matches!(task,Task::Histories|Task::Arranged), ..Proof::default() };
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
                proof.launches.insert(proof.epoch, id);
                let state = get(e,"before")?;
                if actions.is_empty() && state!=initial { return Err(Contradiction) }
                let ok = opening(report,&launch(rows,id),&launch(driver,id),pictures,Ok(state),true,&mut [],Some(&mut proof));
                if ok!=Passed { return Err(ok) }
            }
            actions.push(e);
        }
        if actions.is_empty() { lines.fill(Failed); return Err(Failed) }
        if proof.histories {
            let judge = if matches!(task,Task::Arranged) { arranged::judge } else { histories::judge };
            let said = judge(&mut lines,entries,&actions,&proof,rows)?;
            // A reused press fails even on a step that no line needs. A stored layout consumes none.
            for e in &actions {
                let (number,layout) = (n(e,"number")?,is(e,"layout_change"));
                let automatic = layout && (stored(e) || proof.incidental.contains(&number));
                if !automatic && proof.checks.get(&number) == Some(&Failed) { return Ok(Failed) }
            }
            return Ok(said)
        }
        if let Task::Home(named) = task {
            if actions.iter().any(|e| n(e,"target").is_ok_and(|v| v<=5)
                || e.get("partial").is_some_and(|p| n(p,"entry").is_ok_and(|v|v<=5))) || !unit::astray(entries.iter(),5).is_empty() { return Err(Failed) }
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

/// Who made what stands in a record now: `at` holds the standing pin (whose version advances on undo/redo),
/// `maker` is the non-inverse action that undo/redo leads back to (or `None` when undone to empty), and
/// `steps` holds every action walked from `at` back to `maker`.
struct Standing<'a> {
    at: &'a Value,
    maker: Option<&'a Value>,
    pin: &'a Value,
    value: &'a Value,
    steps: Vec<&'a Value>,
}

fn standing<'a>(entries:&'a [Value], before:u64, name:&str) -> Check<Option<Standing<'a>>> {
    let last_before = |limit: u64| {
        entries.iter().rev().find(|e| n(e,"number").is_ok_and(|num| num < limit) && written(e,name).is_some())
    };
    let Some(at) = last_before(before) else { return Ok(None) };
    let record = written(at,name).unwrap();
    let (pin, value) = (get(record,"pin")?, get(record,"value")?);
    let (mut cur, mut steps) = (at, vec![at]);
    let maker = loop {
        let dir = match s(cur,"kind")? {
            "undo" => Some("undo"),
            "redo" => Some("redo"),
            "rollback_step" => Some(s(get(cur,"rollback")?,"direction")?),
            _ => None,
        };
        match dir {
            Some("redo") => {
                let target = n(cur,"target")?;
                let orig = one(entries.iter().filter(|e| n(e,"number")==Ok(target)))?;
                steps.push(orig);
                cur = orig;
            }
            Some("undo") => match last_before(n(cur,"target")?) {
                Some(earlier) => { steps.push(earlier); cur = earlier; }
                None => break None,
            },
            _ => break Some(cur),
        }
    };
    Ok(Some(Standing { at, maker, pin, value, steps }))
}

pub(crate) fn draft_digest(letters:&Value, reads:Vec<Value>) -> String {
    let draft = object([("letters",letters.clone()),("reads",Value::Array(reads)),
        ("source",object([("record",text("solving/draft"))]))]);
    sha256_hex(draft.canonical().as_bytes())
}

fn pin_matches(commit:&Value,pin:&Value) -> Check<bool> {
    let origin = get(commit,"origin")?;
    let source = origin.get("from").unwrap_or(origin);
    Ok(is(source,"macro") && get(source,"record")?==get(pin,"record")? && get(source,"version")?==get(pin,"version")?
        && get(commit,"origin_digest")?==get(pin,"digest")?)
}

impl Proof {
    fn launch(&self,e:&Value) -> Check<u64> {
        self.launches.get(&n(e,"epoch")?).copied().ok_or(Unprovable)
    }
    fn input(&self,e:&Value) -> Check<bool> {
        match self.checks.get(&n(e,"number")?) {
            None | Some(Unprovable) => Err(Unprovable),
            Some(&found) => Ok(found==Passed),
        }
    }
    fn chain_input(&self,st:&Standing, allow_prepared:bool) -> Check<bool> {
        for &e in &st.steps {
            if allow_prepared && n(e,"number")? <= self.start_order { continue }
            if !self.input(e)? { return Ok(false) }
        }
        Ok(true)
    }
    fn chain_own(&self,st:&Standing) -> Check<bool> {
        both(st.steps.iter().map(|e| own(e)))
    }
    fn draft(&self,entries:&[Value],commit:&Value,pin:&Value) -> Check<bool> {
        if !self.input(commit)? || !own(commit)? { return Ok(false) }
        let limit = n(commit,"number")?;
        let p = self.previews.get(&limit).ok_or(Unprovable)?;
        let shown = n(p,"order")?;
        let head = one(entries.iter().filter(|e| n(e,"number")==Ok(shown)))?;
        if get(head,"protection")?!=get(commit,"protection")? { return Ok(false) }
        let mut reads = vec![pin.clone()];
        for name in PHASES {
            let read = if let Some(st) = standing(entries,limit,name)? {
                if n(st.at,"number")?>shown || !self.chain_own(&st)? || !self.chain_input(&st,false)? { return Ok(false) }
                st.pin.clone()
            } else { object([("record",text(name)),("version",int(0)),("digest",text(""))]) };
            reads.push(read);
        }
        let draft = draft_digest(get(commit,"steps")?, reads);
        if let Some(binding) = commit.get("draft_binding") {
            return Ok(s(binding,"pins")? == draft && s(p,"command")? == s(binding,"command")?)
        }
        Ok(s(p,"command")? == draft)
    }
}

fn added<'a>(entries:&'a [Value], before:u64, phase:&str, proof:&Proof) -> Check<Option<(Standing<'a>,&'a Value)>> {
    let Some(st) = standing(entries,before,phase)? else { return Ok(None) };
    let Some(maker) = st.maker else { return Ok(None) };
    if !matches!(s(maker,"row")?,"macro.add"|"macro.replace") || !proof.chain_input(&st,false)? || !proof.chain_own(&st)? {
        return Ok(None)
    }
    let [pin] = list(st.value,"parts")? else { return Ok(None) };
    Ok(pin.get("version").map(|_| (st,pin)))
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
        for e in &actions[i..] {
            if written(e, TARGET).is_some() {
                let allowed = !is(e, "word")
                    && proof.input(e)?
                    && matches!(
                        s(e, "row")?,
                        "target.current.set"
                            | "orbit.switch"
                            | "session.undo"
                            | "session.redo"
                            | "session.rollback"
                            | "desk.undo"
                            | "desk.redo"
                    );
                if !allowed {
                    lines[3] = Failed
                }
            }
        }
    }
    match choices(lines,entries,actions,proof,named,brought) {
        // The lines from the journal alone stand also where nobody knows who made one of the choices.
        Err(Unprovable) => { lines[..2].iter_mut().filter(|l|**l==Failed).for_each(|l|*l=Unprovable); Ok(()) }
        said => said,
    }
}

/// The first two lines of M3: the choices before the commit that brought X home, and its word.
fn choices(lines:&mut Lines, entries:&[Value], actions:&[&Value], proof:&Proof, named:&Value, brought:Option<usize>) -> Check<()> {
    // A solver can make all four choices and still miss X.
    let until = brought.or_else(|| actions.iter().rposition(|e| is(e,"word"))).unwrap_or(actions.len());
    let before = if until < actions.len() { n(actions[until],"number")? } else { u64::MAX };
    let Some((core,pin)) = added(entries,before,PHASES[1],proof)? else { return Ok(()) };
    let core_maker = core.maker.unwrap();
    let Some(cleanup) = standing(entries,before,PHASES[2])? else { return Ok(()) };
    let Some(prepare) = standing(entries,before,PHASES[0])? else { return Ok(()) };
    let (Some(setup), Some(prep_maker)) = (cleanup.maker, prepare.maker) else { return Ok(()) };
    if s(setup,"row")?!="setup.row.use" || prep_maker!=setup
        || !proof.chain_input(&cleanup,false)? || !proof.chain_input(&prepare,false)?
        || !proof.chain_own(&cleanup)? || !proof.chain_own(&prepare)? { return Ok(()) }
    let Some(target) = standing(entries,before,TARGET)? else { return Ok(()) };
    let Some(t_maker) = target.maker else { return Ok(()) };
    if s(t_maker,"row")?!="target.current.set" || target.value.get("piece")!=named.get("X")
        || target.value.get("destination")!=named.get("X") || !proof.chain_input(&target,false)? { return Ok(()) }
    let mut bufs = Vec::with_capacity(2);
    for name in BUFFERS {
        let Some(buf) = standing(entries,before,name)? else { return Ok(()) };
        let Some(b_maker) = buf.maker else { return Ok(()) };
        if s(b_maker,"row")?!="buffer.assign" || !proof.chain_input(&buf,false)? { return Ok(()) }
        bufs.push(n(buf.value,"position")?);
    }
    let (a, b) = (n(named,"A")?, n(named,"B")?);
    if !((bufs[0]==a && bufs[1]==b) || (bufs[0]==b && bufs[1]==a)) { return Ok(()) }
    let Some(save_st) = standing(entries,n(core_maker,"number")?,s(pin,"record")?)? else { return Ok(()) };
    let Some(save) = save_st.maker else { return Ok(()) };
    if save_st.pin!=pin || s(save,"row")?!="macro.save"
        || !proof.chain_own(&save_st)? || !proof.chain_input(&save_st,true)? || proof.automatic_selection { return Ok(()) }
    lines[0]=Passed;
    let Some(i) = brought else { return Ok(()) };
    let commit = actions[i];
    let [part] = list(cleanup.value,"parts")? else { return Ok(()) };
    let path = list(part,"letters")?;
    let mut word = Vec::new();
    for m in path.iter().rev() { word.push(Value::Int(-m.as_i64().ok_or(Unprovable)?)); }
    word.extend_from_slice(save_st.value.as_array().ok_or(Unprovable)?);
    word.extend_from_slice(path);
    let origin = get(commit,"origin")?;
    if origin == &Value::Null && word == list(commit,"steps")? {
        lines[1] = Unprovable;
        return Ok(())
    }
    lines[1] = verdict(word==list(commit,"steps")? && is(origin,"way") && list(origin,"ways")?.contains(get(part,"way")?)
        && pin_matches(commit,pin)? && proof.draft(entries,commit,pin)?);
    Ok(())
}

fn recording(lines:&mut Lines, entries:&[Value], actions:&[&Value], proof:&Proof) -> Check<()> {
    let score = |trial:&Lines| trial.iter().map(|o| match o { Passed=>6, Unprovable=>1, _=>0 }).sum::<usize>();
    lines.fill(Failed);
    for (index,take) in entries.iter().enumerate().filter(|(_,e)| is(e,"recording")) {
        let steps = list(take,"steps")?;
        let changed = steps.windows(2).any(|w|w[0]!=w[1]) && n(take,"effect_size")?>0;
        let mut trial = [Failed;5];
        trial[0] = verdict(changed);
        if score(&trial)>score(lines) { *lines=trial }
        let mut quiet = get(take,"before")?==get(take,"after")?;
        let mut converted = Ok(false);
        let mut save_state = BTreeMap::new();
        let mut first_save = None;
        for entry in &entries[index+1..] {
            quiet &= !is(entry,"turn") && get(entry,"before")?==get(take,"before")? && get(entry,"after")?==get(take,"after")?;
            let Some(num) = entry.get("number").and_then(Value::as_i64).and_then(|v| u64::try_from(v).ok()) else { continue };
            let same = get(entry,"recording")?==get(take,"recording")?;
            if is(entry,"record") && s(entry,"row")?=="recording.convert" && same {
                converted = own(entry).and_then(|own| Ok(own && proof.input(entry)?));
            }
            if is(entry,"record") && s(entry,"row")?=="macro.save" {
                save_state.insert(num, (quiet, converted));
                if same { first_save.get_or_insert(num); }
            }
            let macros: Vec<&str> = get(entry,"records")?.as_object().ok_or(Unprovable)?.keys()
                .filter(|k| k.starts_with("macro/")).map(String::as_str).collect();
            for name in macros {
                let Some(st) = standing(entries, num + 1, name)? else { continue };
                let Some(save) = st.maker else { continue };
                let Some(&(save_quiet, save_conv)) = save_state.get(&n(save,"number")?) else { continue };
                let same_save = get(save,"recording")?==get(take,"recording")?;
                let pin = st.pin;
                trial[1] = verdict(save_quiet);
                let kept = || Ok(same_save && st.value.as_array().ok_or(Unprovable)?==steps && save_conv?
                    && proof.chain_own(&st)? && proof.chain_input(&st,false)?);
                trial[2] = told(kept())?;
                trial[3..].fill(Failed);
                let (mut uses, mut unknown) = (0,0);
                for commit in actions.iter().copied().filter(|e| is(e,"word")) {
                    let number = n(commit,"number")?;
                    if commit.get("recording")==take.get("recording") && first_save.is_some_and(|save| number>save) {
                        uses+=1;
                    }
                    if n(commit,"frame")? <= n(entry,"frame")? { continue }
                    if get(commit,"origin")? == &Value::Null && list(commit,"steps")? == steps {
                        if commit.get("recording")!=take.get("recording") { unknown+=1 }
                        if trial[4]!=Passed { trial[4]=Unprovable }
                        if proof.launch(commit)? > proof.launch(save)? && trial[3]!=Passed { trial[3]=Unprovable }
                        continue
                    }
                    let tied = pin_matches(commit,pin)? && commit.get("recording")==take.get("recording");
                    if tied { trial[4]=Passed }
                    if !tied || proof.launch(commit)? <= proof.launch(save)? || commit.get("epoch")==save.get("epoch")
                        || list(commit,"steps")?!=steps { continue }
                    for phase in PHASES {
                        let used = || {
                            let Some((add,read)) = added(entries,number,phase,proof)? else { return Ok(false) };
                            let add_maker = add.maker.unwrap();
                            Ok(read==pin && add_maker.get("epoch")==commit.get("epoch")
                                && add.at.get("epoch")==commit.get("epoch") && !proof.automatic_selection
                                && proof.draft(entries,commit,pin)?)
                        };
                        match told(used())? {
                            Passed => trial[3]=Passed,
                            Unprovable if trial[3]!=Passed => trial[3]=Unprovable,
                            _ => (),
                        }
                    }
                }
                if uses>1 || uses+unknown==0 { trial[3]=Failed }
                else if unknown>0 && trial[3]==Passed { trial[3]=Unprovable }
                if score(&trial)>score(lines) { *lines=trial }
                if *lines==[Passed;5] { return Ok(()) }
            }
        }
    }
    Ok(())
}
