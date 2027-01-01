//! M2 to M4 on made entries. The plays of a whole unit are in `tests/joint`, and they need Windows.
use super::*;

fn change<'a>(e:&'a mut Value, key:&str) -> &'a mut Value {
    let Value::Object(fields) = e else { panic!() };
    fields.entry(key.into()).or_insert(Value::Null)
}
fn hash(s:&str) -> Value { text(&sha256_hex(s.as_bytes())) }
fn ints(list:&[i64]) -> Value { Value::Array(list.iter().map(|&m|Value::Int(m)).collect()) }
fn pin(name:&str,version:u64) -> Value {
    object([("record",text(name)),("version",int(version)),("digest",hash(&format!("{name} {version}")))])
}

/// An action after which the puzzle has the state `after`. It writes `records`, each in the version of its own number.
fn entry(number:u64, kind:&str, row:&str, states:[&str;2], records:&[(&str,Value)]) -> Value {
    let written = records.iter().map(|(name,value)| ((*name).to_owned(),object([("pin",pin(name,number)),("value",value.clone())]))).collect();
    let origin = object([("kind",text(if kind=="word" {"typed"} else {"workspace"}))]);
    object([("number",int(number)),("kind",text(kind)),("row",text(row)),("before",hash(states[0])),("after",hash(states[1])),
        ("records",Value::Object(written)),("origin",origin),("import",Value::Null),("epoch",int(7)),("frame",int(number)),
        ("orbits",Value::Array(vec![])),("protection",int(1)),("recording",Value::Null),("origin_digest",Value::Null),
        ("head",int(number)),("effect_size",int(3)),("target",Value::Null),("history",text("moves"))])
}

fn proof(entries:&[Value], start_order:u64) -> Proof {
    let numbers = entries.iter().filter_map(|e|n(e,"number").ok()).filter(|&number|number>start_order);
    Proof { start_order, prepared:start_order, launches:BTreeMap::from([(7,1),(8,2)]), checks:numbers.map(|number|(number,Passed)).collect(),
        ..Proof::default() }
}
fn preview(entries:&[Value], commit:&Value, phases:[Option<u64>;3], pin:Value) -> Value {
    let phase = |(name,version):(&str,Option<u64>)| version.map_or_else(
        || object([("record",text(name)),("version",int(0)),("digest",text(""))]), |version|self::pin(name,version));
    let reads = std::iter::once(pin).chain(PHASES.into_iter().zip(phases).map(phase)).collect();
    object([("order",int(entries.len() as u64)),("command",text(&draft_digest(&commit.get("steps").unwrap().clone(),reads)))])
}
fn numbered(entries:&mut [Value], number:u64) -> &mut Value {
    entries.iter_mut().find(|e|n(e,"number")==Ok(number)).unwrap()
}

/// X stands away from home, a macro was saved before the start, and the solver makes the four choices and commits.
fn m3() -> (Vec<Value>,Value,Proof) {
    let still = ["start","start"];
    let mut all = vec![object([("kind",text("genesis")),("after",hash("solved"))])];
    all.push(entry(1,"record","macro.save",still,&[("macro/m",ints(&[5,6,7]))]));
    all.extend((2..=5).map(|number|entry(number,"record","work.note",still,&[])));
    all.push(entry(6,"record","buffer.assign",still,&[(BUFFERS[0],object([("position",int(30))]))]));
    all.push(entry(7,"record","buffer.assign",still,&[(BUFFERS[1],object([("position",int(40))]))]));
    all.push(entry(8,"record","target.current.set",still,&[(TARGET,object([("piece",int(10)),("destination",int(10))]))]));
    all.push(entry(9,"record","macro.add",still,&[(PHASES[1],object([("parts",Value::Array(vec![pin("macro/m",1)]))]))]));
    let way = object([("letters",ints(&[1,2])),("way",int(9))]);
    let side = |part:Value| object([("parts",Value::Array(vec![part]))]);
    all.push(entry(10,"record","setup.row.use",still,&[(PHASES[0],side(way.clone())),(PHASES[2],side(way))]));
    let mut commit = entry(11,"word","operation.execute",["start","solved"],&[]);
    *change(&mut commit,"steps") = ints(&[-2,-1,5,6,7,1,2]);
    let from = object([("kind",text("macro")),("record",text("macro/m")),("version",int(1))]);
    *change(&mut commit,"origin") = object([("kind",text("way")),("ways",Value::Array(vec![int(9)])),("from",from)]);
    *change(&mut commit,"origin_digest") = hash("macro/m 1");
    all.push(commit);
    for e in all.iter_mut().skip(1) {
        let home = |piece:u64,right:bool| (piece.to_string(),Value::Bool(right));
        *change(e,"home") = Value::Object([home(10,n(e,"number")==Ok(11)),home(20,true)].into());
    }
    let mut proof = proof(&all,5);
    proof.previews.insert(11,preview(&all[..all.len()-1],&all[11],[Some(10),Some(9),Some(10)],pin("macro/m",1)));
    (all,object([("X",int(10)),("Z",int(20)),("A",int(30)),("B",int(40))]),proof)
}
fn homed(all:&[Value], named:&Value, proof:&Proof) -> Lines {
    let mut lines = [Unprovable;5];
    let actions:Vec<_> = all.iter().filter(|e|n(e,"number").is_ok_and(|v|v>5)).collect();
    home(&mut lines,all,&actions,proof,named).unwrap();
    lines
}

#[test]
fn m3_needs_to_know_who_made_the_macro_and_each_choice() {
    let (all,named,proof) = m3();
    assert_eq!(homed(&all,&named,&proof),[Passed;5]);
    for (number,line) in [(1,0),(9,0),(10,0)] {
        let mut all = all.clone();
        *change(numbered(&mut all,number),"origin") = Value::Null;
        let mut wanted = [Unprovable,Unprovable,Passed,Passed,Passed];
        assert_eq!(homed(&all,&named,&proof),wanted,"action {number}");
        // What the journal alone says stands: the puzzle is not as it was before the start.
        *change(&mut all[0],"after") = hash("another state");
        wanted[4] = Failed;
        assert_eq!(homed(&all,&named,&proof),wanted,"action {number}");
        // An import is known, whatever the origin.
        *change(numbered(&mut all,number),"import") = text("parts");
        assert_eq!(homed(&all,&named,&proof)[line],Failed,"action {number}");
    }
}

/// Two turns are recorded, the recording is saved as a macro, and after a restart the macro is added and committed.
fn m4() -> (Vec<Value>,Proof) {
    let (still,later) = (["after","after"],["after","more"]);
    let mut take = object([("kind",text("recording")),("steps",ints(&[1,3])),("effect_size",int(6)),("frame",int(2))]);
    for (key,to) in [("recording","take"),("before","after"),("after","after")] { *change(&mut take,key) = hash(to); }
    let mut all = vec![entry(1,"turn","twist.apply",["solved","after"],&[]),take,
        entry(2,"record","recording.convert",still,&[]),entry(3,"record","macro.save",still,&[("macro/m",ints(&[1,3]))]),
        entry(4,"record","macro.add",still,&[(PHASES[1],object([("parts",Value::Array(vec![pin("macro/m",3)]))]))]),
        entry(5,"word","operation.execute",later,&[])];
    for number in [2,3,5] { *change(numbered(&mut all,number),"recording") = hash("take"); }
    for number in [4,5] { *change(numbered(&mut all,number),"epoch") = int(8); }
    let commit = all.last_mut().unwrap();
    *change(commit,"steps") = ints(&[1,3]);
    *change(commit,"origin") = object([("kind",text("macro")),("record",text("macro/m")),("version",int(3))]);
    *change(commit,"origin_digest") = hash("macro/m 3");
    let mut proof = proof(&all,0);
    let mut shown = preview(&all,&all[5],[None,Some(4),None],pin("macro/m",3));
    *change(&mut shown,"order") = int(4);
    proof.previews.insert(5,shown);
    (all,proof)
}
fn recorded(all:&[Value], proof:&Proof) -> Lines {
    let mut lines = [Unprovable;5];
    let actions:Vec<_> = all.iter().filter(|e|e.get("number").is_some()).collect();
    recording(&mut lines,all,&actions,proof).unwrap();
    lines
}

#[test]
fn m4_needs_to_know_who_made_the_macro_and_its_use() {
    let (all,proof) = m4();
    assert_eq!(recorded(&all,&proof),[Passed;5]);
    for (number,line) in [(2,2),(3,2),(4,3)] {
        let mut all = all.clone();
        *change(numbered(&mut all,number),"origin") = Value::Null;
        let mut wanted = [Passed;5];
        wanted[line] = Unprovable;
        assert_eq!(recorded(&all,&proof),wanted,"action {number}");
        *change(numbered(&mut all,number),"import") = text("whole");
        assert_eq!(recorded(&all,&proof)[line],Failed,"action {number}");
    }
}

#[test]
fn m2_needs_to_know_where_a_word_came_from() {
    let two = |kind:&str,row:&str| {
        let mut all = vec![entry(1,kind,row,["solved","one"],&[]),entry(2,kind,row,["one","two"],&[]),entry(3,"layout_change","work.layout.set",["two","two"],&[])];
        *change(&mut all[2],"history") = text("layout");
        all
    };
    let judged = |all:&[Value]| {
        let mut lines = [Unprovable;5];
        let said = histories::judge(&mut lines,all,&all.iter().collect::<Vec<_>>(),&proof(all,0),&[]);
        (lines[0],said)
    };
    let mut words = two("word","operation.execute");
    assert_eq!(judged(&words).0,Passed);
    for nth in [0,1] {
        let mut all = words.clone();
        *change(&mut all[nth],"origin") = Value::Null;
        assert_eq!(judged(&all),(Unprovable,Ok(Unprovable)));
        // Whoever made it, a word is no import where the journal has none before it.
        for (free,line) in [(true,Passed),(false,Unprovable)] {
            *change(&mut all[nth],"nothing_imported") = Value::Bool(free);
            assert_eq!(judged(&all).0,line);
        }
        // The other one was imported, so the two are no pair of the solver's own.
        *change(&mut all[1-nth],"import") = text("whole");
        assert_eq!(judged(&all),(Failed,Ok(Failed)));
    }
    // An honest pair behind them stands for itself.
    *change(&mut words[0],"origin") = Value::Null;
    words.insert(2,entry(3,"word","operation.execute",["two","three"],&[]));
    *change(&mut words[3],"number") = int(4);
    assert_eq!(judged(&words).0,Passed);
    // The press of a turn gives the turn itself.
    let mut turns = two("turn","twist.apply");
    for e in &mut turns { *change(e,"origin") = Value::Null; }
    assert_eq!(judged(&turns).0,Passed);
}

/// Run 2's M2 as it is meant: turns 10 and 20, the panels arranged at 30, a look back while 20 stood, the second turn undone at 40, a
/// restart, the turn put back at 50 and the stored layout at 60. The numbers leave room for what else a solver does.
struct Two { all:Vec<Value>, rows:Vec<Value>, proof:Proof }

fn two() -> Two {
    let standing = |mut e:Value, head:u64, redo:u64, layout:&str| {
        let known = |number:u64| if number==0 { Value::Null } else { int(number) };
        for (key,to) in [("head",int(head)),("moves",object([("undo",known(head)),("redo",known(redo))])),
            ("layout",object([("undo",Value::Null),("redo",Value::Null)])),("layout_digest",hash("steps")),("arranged",hash(layout)),("revision",int(head))] { *change(&mut e,key) = to; }
        e
    };
    let opened = |epoch:u64, frame:u64, state:&str| object([("kind",text("epoch")),("epoch",int(epoch)),("frame",int(frame)),
        ("before",hash(state)),("after",hash(state)),("orbits",Value::Array(vec![])),("protection",int(1))]);
    let turned = |number:u64,row:&str,kind:&str,states:[&str;2]| {
        let mut e = entry(number,kind,row,states,&[]);
        if kind!="turn" { *change(&mut e,"target") = int(20); }
        e
    };
    let arranged = |number:u64,state:&str| {
        let mut e = entry(number,"layout_change","work.layout.set",[state,state],&[("overlay/hand1",Value::Null)]);
        for (key,to) in [("history",text("layout")),("stored_layout",Value::Bool(true))] { *change(&mut e,key) = to; }
        e
    };
    let mut all = vec![
        standing(opened(7,1,"solved"),0,0,"stored"),
        standing(turned(10,"twist.apply","turn",["solved","one"]),10,0,"stored"),
        standing(turned(20,"twist.apply","turn",["one","two"]),20,0,"stored"),
        standing(arranged(30,"two"),20,0,"by hand"),
        standing(turned(40,"session.undo","undo",["two","one"]),10,20,"by hand"),
        standing(opened(8,45,"one"),10,20,"by hand"),
        standing(turned(50,"session.redo","redo",["one","two"]),20,0,"by hand"),
        standing(arranged(60,"two"),20,0,"stored again"),
    ];
    for number in [50,60] { *change(numbered(&mut all,number),"epoch") = int(8); }
    let row = |launch:u64,seq:u64,kind:&str,more:&[(&str,Value)]| {
        let all = [("kind",text(kind)),("launch",int(launch)),("seq",int(seq)),("opening",text(&format!("o{launch}")))];
        Value::Object(all.into_iter().chain(more.iter().cloned()).map(|(k,to)|(k.to_owned(),to)).collect())
    };
    let rows = [1,2].into_iter().flat_map(|launch| {
        let draft = |end:u64,of:&str| [("end",int(end)),("state",hash(of))];
        let [first,last] = if launch==1 { ["","unsaved"] } else { ["unsaved","unsaved"] };
        [row(launch,1,"opening",&[("epoch",int(launch+6)),("genesis",hash("genesis"))]),row(launch,2,"state",&draft(0,first)),
            row(launch,8,"state",&draft(1,last)),row(launch,9,"closing",&[]),row(launch,10,"stop",&[("lost",int(0))]),row(launch,11,"exit",&[("code",int(0))])]
    }).collect();
    let mut proof = proof(&all,0);
    proof.views.push((object([("order",int(10)),("state",hash("one"))]),20,30,true));
    proof.parts = BTreeMap::from([(30,4),(60,36)]);
    Two { all, rows, proof }
}

impl Two {
    fn judged(&self) -> (Lines,Check<Outcome>) {
        let actions:Vec<_> = self.all.iter().filter(|e|e.get("number").is_some()).collect();
        let mut lines = [Unprovable;5];
        let said = arranged::judge(&mut lines,&self.all,&actions,&self.proof,&self.rows);
        (lines,said)
    }
    fn at(&mut self,number:u64) -> &mut Value { numbered(&mut self.all,number) }
    /// From this frame on every entry has this.
    fn from(&mut self,frame:u64,key:&str,to:Value) {
        for e in self.all.iter_mut().filter(|e|n(e,"frame").unwrap()>=frame) { *change(e,key) = to.clone(); }
    }
    /// One more arrangement, which stands until the stored layout comes back at 60.
    fn more(&mut self,number:u64,parts:Option<u64>) {
        let to = self.all.iter().position(|e|n(e,"frame").unwrap()>number).unwrap_or(self.all.len());
        let mut e = self.all[to-1].clone();
        let made = self.at(30).clone();
        for key in ["number","frame"] { *change(&mut e,key) = int(number); }
        for key in ["kind","row","records","origin","import","history","stored_layout","target"] { *change(&mut e,key) = made.get(key).unwrap().clone(); }
        let state = get(&e,"after").unwrap().clone();
        *change(&mut e,"before") = state;
        self.all.insert(to,e);
        for e in &mut self.all[to..] { if n(e,"frame")!=Ok(60) { *change(e,"arranged") = hash(&format!("more at {number}")); } }
        self.proof.checks.insert(number,Passed);
        if let Some(parts) = parts { self.proof.parts.insert(number,parts); }
    }
    /// One more action of the history of turns: a turn that gives the state `to`, or with a target what takes that turn back. Then `head` stands.
    fn turn(&mut self,number:u64,target:Option<u64>,head:u64,to:&str) {
        let at = self.all.iter().position(|e|n(e,"frame").unwrap()>number).unwrap_or(self.all.len());
        let (mut e,state) = (self.at(20).clone(),get(&self.all[at-1],"after").unwrap().clone());
        for key in ["layout","layout_digest","arranged","orbits","protection","epoch"] { *change(&mut e,key) = self.all[at-1].get(key).unwrap().clone(); }
        if let Some(target) = target {
            for (key,to) in [("kind",text("undo")),("row",text("session.undo")),("target",int(target))] { *change(&mut e,key) = to; }
        }
        for (key,to) in [("number",int(number)),("frame",int(number)),("before",state),("after",hash(to)),("head",int(head))] { *change(&mut e,key) = to; }
        self.all.insert(at,e);
        self.proof.checks.insert(number,Passed);
    }
    fn row(&mut self,launch:u64,kind:&str,key:&str,to:Value) {
        let found = self.rows.iter_mut().rfind(|r|n(r,"launch")==Ok(launch) && is(r,kind));
        *change(found.unwrap(),key) = to;
    }
}

#[test]
fn m2_of_run_2_needs_every_part_of_its_wording() {
    let whole = two();
    assert_eq!(whole.judged(),([Passed;5],Ok(Passed)));
    let step = |undo:u64| object([("undo",int(undo)),("redo",Value::Null)]);
    type Case<'a> = (&'a str,usize,Outcome,&'a dyn Fn(&mut Two));
    let cases:&[Case] = &[
        ("the first turn was imported",1,Failed,&|u| *change(u.at(10),"import") = text("whole")),
        ("nobody knows the press of the first turn",1,Unprovable,&|u| { u.proof.checks.remove(&10); }),
        ("the second turn began elsewhere",1,Failed,&|u| *change(u.at(20),"before") = hash("elsewhere")),
        ("nobody knows the press of the second turn",1,Unprovable,&|u| { u.proof.checks.remove(&20); }),
        ("the first turn moved nothing",1,Failed,&|u| *change(u.at(10),"effect_size") = int(0)),
        ("the arrangement made a step",1,Failed,&|u| u.from(30,"layout",step(30))),
        ("the arrangement took a lock away",1,Failed,&|u| u.from(30,"orbits",ints(&[3]))),
        ("the arrangement changed the policy",1,Failed,&|u| u.from(30,"protection",int(2))),
        ("the same arrangement was stored again",1,Failed,&|u| {
            for e in u.all.iter_mut().filter(|e|n(e,"frame").unwrap()<30) { *change(e,"arranged") = hash("by hand"); }
        }),
        ("nobody knows whose arrangement it is",1,Unprovable,&|u| { u.proof.checks.insert(30,Unprovable); }),
        ("the window does not say what changed",1,Unprovable,&|u| { u.proof.parts.remove(&30); }),
        ("only a colour changed",1,Failed,&|u| { u.proof.parts.insert(30,1); }),
        ("a colour changed with the panels",1,Unprovable,&|u| { u.proof.parts.insert(30,5); }),
        ("the sum has a part that nobody knows",1,Unprovable,&|u| { u.proof.parts.insert(30,68); }),
        ("the window's record alone was written, and no panel moved",1,Failed,&|u| { u.proof.parts.insert(30,0); }),
        ("another layout was taken by its name",1,Failed,&|u| { u.proof.parts.insert(30,6); }),
        ("the window told no view",2,Unprovable,&|u| u.proof.views.clear()),
        ("the view shows another state",2,Failed,&|u| *change(&mut u.proof.views[0].0,"state") = hash("solved")),
        ("the view had no picture of the present beside it",2,Failed,&|u| u.proof.views[0].3 = false),
        ("the second turn was not live any more",2,Failed,&|u| u.proof.views[0].1 = 10),
        ("another command took the turn back",3,Failed,&|u| *change(u.at(40),"row") = text("session.rollback")),
        ("nobody knows the press of the undo",3,Unprovable,&|u| { u.proof.checks.remove(&40); }),
        ("the first turn did not stand at the restart",4,Failed,&|u| for at in [4,5] { *change(&mut u.all[at],"after") = hash("elsewhere"); }),
        ("another arrangement stood after the restart",4,Failed,&|u| *change(&mut u.all[5],"arranged") = hash("another")),
        ("another layout stood after the restart",4,Failed,&|u| *change(&mut u.all[5],"layout_digest") = hash("another")),
        ("another lock stood after the restart",4,Failed,&|u| *change(&mut u.all[5],"orbits") = ints(&[3])),
        ("another unsaved text stood after the restart",4,Failed,&|u| u.rows[7] = { let mut r = u.rows[7].clone(); *change(&mut r,"state") = hash("lost"); r }),
        ("there was no unsaved text",4,Failed,&|u| for at in [2,7] { *change(&mut u.rows[at],"state") = hash(""); }),
        ("the program did not end",4,Failed,&|u| for r in &mut u.rows[6..] { *change(r,"launch") = int(1); }),
        ("nobody knows how the program ended",4,Unprovable,&|u| u.row(1,"exit","code",int(1))),
        ("the way back was before the restart",4,Failed,&|u| u.more(35,Some(36))),
        ("another layout by its name before the restart",4,Unprovable,&|u| u.more(35,Some(2))),
        ("nobody knows what changed before the restart",4,Unprovable,&|u| u.more(35,None)),
        ("a script changed the layout before the restart",4,Unprovable,&|u| { u.more(35,Some(4)); *change(u.at(35),"row") = text("theme.select"); }),
        ("another command put the turn back",5,Failed,&|u| *change(u.at(50),"row") = text("session.rollback")),
        ("the redo changed the arrangement",5,Failed,&|u| *change(u.at(50),"arranged") = hash("another")),
        ("the redo changed the layout",5,Failed,&|u| *change(u.at(50),"layout_digest") = hash("another")),
        ("nobody knows the press of the redo",5,Unprovable,&|u| { u.proof.checks.remove(&50); }),
        ("no way back",5,Failed,&|u| { u.all.pop(); }),
        ("another command in its place",5,Failed,&|u| *change(u.at(60),"stored_layout") = Value::Bool(false)),
        ("the panels were only moved again",5,Failed,&|u| { u.proof.parts.insert(60,4); }),
        ("the window does not say that it was the way back",5,Unprovable,&|u| { u.proof.parts.remove(&60); }),
        ("nobody knows whose way back it was",5,Unprovable,&|u| { u.proof.checks.insert(60,Unprovable); }),
        ("the way back made a step",5,Failed,&|u| u.from(60,"layout",step(60))),
        ("the last record is the window's own",5,Failed,&|u| { u.proof.parts.insert(60,0); }),
        ("the way back says nothing of the panels",5,Unprovable,&|u| { u.proof.parts.insert(60,32); }),
        ("the way back took another layout by its name",5,Unprovable,&|u| { u.proof.parts.insert(60,38); }),
        ("the way back has a part that nobody knows",5,Unprovable,&|u| { u.proof.parts.insert(60,100); }),
        ("the way back came before the turn",5,Failed,&|u| { u.more(47,Some(36)); u.all.pop(); }),
        // What stands at the end: the two turns and no other, and the layout as the way back left it.
        ("the second turn was taken back once more",5,Failed,&|u| u.turn(70,Some(20),10,"one")),
        ("a third turn stood at the end",5,Failed,&|u| u.turn(70,None,70,"three")),
        ("another turn stood below the two",5,Failed,&|u| u.turn(5,None,5,"solved")),
        ("two more turns that undo each other stood at the end",5,Failed,&|u| { u.turn(70,None,70,"three"); u.turn(80,None,80,"two"); }),
        ("the state at the end is not that of the two",5,Failed,&|u| u.turn(70,None,20,"elsewhere")),
        ("the panels were pulled after the way back",5,Failed,&|u| u.more(70,Some(4))),
        ("the panels were pulled and a colour changed after it",5,Failed,&|u| u.more(70,Some(5))),
        ("another layout by its name after the way back",5,Unprovable,&|u| u.more(70,Some(6))),
        ("nobody knows what changed after the way back",5,Unprovable,&|u| u.more(70,None)),
        ("a script changed the layout after the way back",5,Unprovable,&|u| { u.more(70,Some(4)); *change(u.at(70),"row") = text("theme.select"); }),
        // What else a solver does takes nothing from the unit.
        ("the way back changed a colour too",0,Passed,&|u| { u.proof.parts.insert(60,37); }),
        ("a colour changed after the way back",0,Passed,&|u| u.more(70,Some(1))),
        ("the stored layout was brought back once more by no press",0,Passed,&|u| { u.more(70,Some(36)); u.proof.checks.insert(70,Failed); }),
        ("the way back came twice",0,Passed,&|u| { u.more(70,Some(4)); u.more(80,Some(36)); }),
        ("a turn before the two was taken back",0,Passed,&|u| { u.turn(5,None,5,"zero"); u.turn(6,Some(5),0,"solved"); }),
        ("a third turn was taken back",0,Passed,&|u| { u.turn(70,None,70,"three"); u.turn(80,Some(70),20,"two"); }),
        ("the panels were moved twice",0,Passed,&|u| u.more(35,Some(4))),
        ("a colour changed as well",0,Passed,&|u| u.more(35,Some(1))),
        ("the window wrote its record once more by itself",0,Passed,&|u| { u.more(35,Some(0)); u.proof.checks.insert(35,Unprovable); }),
        ("it did so after the way back",0,Passed,&|u| { u.more(70,Some(0)); u.proof.checks.insert(70,Unprovable); }),
        ("a panel was opened after the restart",0,Passed,&|u| u.more(47,Some(4))),
        ("a panel was opened after the redo",0,Passed,&|u| u.more(55,Some(4))),
    ];
    for (what,line,outcome,edit) in cases {
        let mut unit = two();
        edit(&mut unit);
        let mut lines = [Passed;5];
        if *line>0 { lines[line-1] = *outcome }
        assert_eq!(unit.judged(),(lines,Ok(*outcome)),"{what}");
    }
    // A step that writes another record too is no arrangement by hand, and without one none can stand after the restart.
    let mut unit = two();
    *change(unit.at(30),"stored_layout") = Value::Bool(false);
    assert_eq!(unit.judged(),([Failed,Passed,Passed,Failed,Passed],Ok(Failed)));
    // A turn that cannot be put back at the restart is not put back behind it.
    let mut unit = two();
    for at in [4,5] { *change(change(&mut unit.all[at],"moves"),"redo") = Value::Null; }
    assert_eq!(unit.judged(),([Passed,Passed,Passed,Failed,Failed],Ok(Failed)));
}

/// An arrangement that can have been the right one keeps the unit open, whatever another one shows.
#[test]
fn m2_of_run_2_is_failed_only_where_no_arrangement_can_be_the_right_one() {
    let mut unit = two();
    unit.proof.parts.insert(30,1);
    unit.more(35,None);
    unit.proof.parts.insert(35,4);
    assert_eq!(unit.judged(),([Passed;5],Ok(Passed)));
    unit.proof.checks.insert(35,Unprovable);
    assert_eq!(unit.judged(),([Unprovable,Passed,Passed,Passed,Passed],Ok(Unprovable)));
    unit.proof.parts.insert(35,1);
    assert_eq!(unit.judged(),([Failed,Passed,Passed,Passed,Passed],Ok(Failed)));
}

/// The window says beside the press what an arrangement changed. A row without it, or with a word in its place, says nothing.
#[test]
fn what_an_arrangement_changed_is_read_beside_its_press() {
    let row = |kind:&str,time:u64,more:&[(&str,Value)]| {
        let all = [("kind",text(kind)),("launch",int(1)),("at",int(time)),("seq",int(time))];
        Value::Object(all.into_iter().chain(more.iter().cloned()).map(|(k,to)|(k.to_owned(),to)).collect())
    };
    let shown = |frame:u64| [("epoch",int(1)),("id",int(1)),("row",int(1)),("frame",int(frame)),("order",int(5)),("actions",int(1))];
    let (open,work) = (("opening",text("o1")),("work",text("dispatch")));
    let store = [("id",int(3)),("row",text(&sha256_hex(b"work.layout.set"))),("press",int(0)),("events",int(0)),("layout_press",int(9))];
    let rows = |parts:Option<Value>| {
        let store:Vec<_> = store.iter().cloned().chain(parts.map(|parts|("layout_parts",parts))).collect();
        vec![row("opening",1,&[open.clone(),("epoch",int(7))]),row("handed",2,&[open.clone(),("id",int(5)),("order",int(0))]),
            row("done",3,&[("id",int(5)),("state",hash("solved"))]),row("frame",4,&shown(1)),row("delivery",5,&shown(1)),
            row("press",12,&[("id",int(9))]),row("begin",13,&[work.clone(),("id",int(3)),open.clone()]),row("dispatch",14,&store),
            row("action",15,&[work.clone(),("id",int(3)),("order",int(1)),("state",hash("solved"))]),
            row("end",16,&[work.clone(),("id",int(3)),("fate",text("completed"))]),row("frame",17,&shown(2)),row("delivery",18,&shown(2)),
            row("closing",30,&[open.clone()]),row("stop",31,&[("lost",int(0))]),row("exit",32,&[("code",int(0))])]
    };
    let driver = [row("look",6,&[("look",int(1)),("frame",text("first"))]),row("decision",8,&[("decision",int(1))]),
        row("press",11,&[("press",int(1)),("decision",int(1)),("input",text("click"))]),
        row("pressed",13,&[("press",int(1)),("events",int(2)),("outcome",text("done"))]),row("look",20,&[("look",int(2)),("frame",text("second"))])];
    let pictures = [(1,text("first"),[1,1,1,1],0),(2,text("second"),[1,1,1,2],1)];
    let mut e = entry(1,"layout_change","work.layout.set",["solved","solved"],&[("overlay/hand1",Value::Null)]);
    for (key,to) in [("history",text("layout")),("stored_layout",Value::Bool(true)),("caller",text("shell"))] { *change(&mut e,key) = to; }
    let report = object([("exit",int(0)),("entries",Value::Array(vec![e]))]);
    let told = |parts:Option<Value>| {
        let mut proof = Proof { epoch:7, histories:true, ..Proof::default() };
        let rows = rows(parts);
        opening(&report,&rows,&driver,&pictures,Ok(&hash("solved")),true,&mut [],Some(&mut proof));
        assert_eq!(proof.checks.get(&1),Some(&Passed));
        proof.parts.get(&1).copied()
    };
    assert_eq!((told(Some(int(4))),told(Some(int(36))),told(None),told(Some(text("4")))),(Some(4),Some(36),None,None));
}
