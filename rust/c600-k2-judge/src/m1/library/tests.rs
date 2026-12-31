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
