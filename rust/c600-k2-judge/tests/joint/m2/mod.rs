use super::*;
use c600_k2_judge::m1::{Outcome,Picture};

pub(super) fn trials(twin:&str, report:&Value, rows:&[Value], choices:&[Value], pictures:&[Picture], initial:&Value) {
    let (mut errors,mut wrong) = (vec![],0);
    let steps:Vec<_> = actions(report).into_iter().map(|e|v(e,"row").as_str().unwrap()).collect();
    assert!(steps.contains(&"layout.redo") && steps.contains(&"session.redo"),"{steps:?}");
    let digest = sha256_hex(b"edition \"6cs-1\";\n// unsaved M2 fixture");
    for r in rows.iter().filter(|r| is(r,"state")) {
        assert_eq!(v(r,"state"),&text(&sha256_hex(digest.as_bytes())));
    }
    let mut check = |name:&str, line:usize, want:Outcome, journal:&Value, stream:&[Value]| {
        let (all,lines) = c600_k2_judge::m1::m2(journal,stream,choices,pictures,Ok(initial));
        if all!=want || lines[line-1]!=want || want==Passed && lines!=[Passed;5] {
            errors.push(format!("{twin}.{line} {name} got {all:?} {lines:?}, wanted {want:?}"));
        }
    };
    check("joint",1,Passed,report,rows);
    // One press makes one commit. A step whose press another one had already used fails the unit, also where the task needs no such
    // step, and so does one without any press. Only a layout can change by itself, and names no press then.
    let own = |r:&Value,name:&str| v(r,"row")==&text(&sha256_hex(name.as_bytes()));
    for (i,step) in rows.iter().enumerate().filter(|(_,r)| is(r,"dispatch") && !own(r,"work.layout.set")) {
        let acted = |r:&Value| rows.iter().any(|a| is(a,"action") && v(a,"work")==&text("dispatch") && v(a,"launch")==v(r,"launch") && v(a,"id")==v(r,"id"));
        if !acted(step) { continue }
        let before = rows[..i].iter().rfind(|r| is(r,"dispatch") && v(r,"launch")==v(step,"launch") && acted(r) && v(r,"press")!=&int(0));
        for (name,press) in [("a used press",before.map(|r| v(r,"press").clone())),("no press",Some(int(0)))] {
            let Some(press) = press else { continue };
            if press==int(0) && own(step,"density.preset.set") { continue }
            let mut stream = rows.to_vec();
            *change(&mut stream[i],"press") = press;
            *change(&mut stream[i],"events") = int(0);
            let (all,lines) = c600_k2_judge::m1::m2(report,&stream,choices,pictures,Ok(initial));
            if all!=Failed { eprintln!("{twin} {name} at row {i}: {all:?} {lines:?}"); wrong += 1; }
        }
    }
    if twin=="M2" {
        for (line,name) in [(1,"twist.apply"),(1,"density.preset.set"),(3,"session.undo"),
                            (3,"layout.undo"),(5,"session.redo"),(5,"layout.redo")] {
            let mut stream = rows.to_vec();
            let r = stream.iter_mut().find(|r|is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(name.as_bytes()))).unwrap();
            *change(r,"press")=int(0);
            check(name,line,Failed,report,&stream);
        }
        // The window stored a layout without naming a press. Only the last press before it can explain it, and only alone.
        let (mut stored,mut stream) = (report.clone(),rows.to_vec());
        let Value::Array(entries) = change(&mut stored,"entries") else { unreachable!() };
        let hand = entries.iter_mut().find(|e| e.get("row")==Some(&text("density.preset.set"))).unwrap();
        *change(hand,"row") = text("work.layout.set");
        *change(hand,"stored_layout") = Value::Bool(true);
        let r = stream.iter_mut().find(|r|is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"density.preset.set"))).unwrap();
        *change(r,"press")=int(0);
        *change(r,"row")=text(&sha256_hex(b"work.layout.set"));
        layouts(&stored,&stream,choices,pictures,initial,&mut wrong);
        let mut stream = rows.to_vec();
        stream.retain(|r| !is(r,"past"));
        check("missing past",2,Unprovable,report,&stream);
        for (key,value) in [("order",int(0)),("state",initial.clone()),("frame",int(5000))] {
            let mut stream = rows.to_vec();
            for r in stream.iter_mut().filter(|r|is(r,"past")) { *change(r,key)=value.clone(); }
            check(key,2,if key=="frame" {Unprovable} else {Failed},report,&stream);
        }
        let mut stream = rows.to_vec();
        let keys:Vec<_> = rows.iter().filter(|r|is(r,"past")).map(|r|v(r,"frame")).collect();
        assert!(rows.iter().filter(|r|is(r,"past") && v(r,"order")==&int(1)).count()>=2);
        let mut hidden = rows.to_vec();
        hidden.retain(|r|!is(r,"delivery") || v(r,"launch")!=&int(1) || !keys.contains(&v(r,"frame")));
        check("unconfirmed past",2,Unprovable,report,&hidden);
        for r in stream.iter_mut().filter(|r|is(r,"frame") && v(r,"launch")==&int(1) && keys.contains(&v(r,"frame"))) {
            *change(r,"actions")=int(0);
        }
        check("reference alone",2,Failed,report,&stream);
        for (kind,key,value,want) in [("state","state",initial.clone(),Failed),("opening","genesis",initial.clone(),Failed),
                                     ("stop","lost",int(1),Unprovable),("exit","code",int(1),Unprovable)] {
            let mut stream = rows.to_vec();
            let r = stream.iter_mut().find(|r|is(r,kind) && v(r,"launch")==&int(2)).unwrap();
            *change(r,key)=value;
            check(kind,4,want,report,&stream);
        }
        let mut stream = rows.to_vec();
        stream.retain(|r| !is(r,"state") || v(r,"launch")==&int(1));
        check("missing drafts",4,Unprovable,report,&stream);
        let (_,partial) = c600_k2_judge::m1::m2(report,&stream,choices,pictures,Ok(initial));
        assert_eq!(&partial[..3],&[Passed;3]);
        let mut stream = rows.to_vec();
        for r in stream.iter_mut().filter(|r|is(r,"state")) { *change(r,"state")=text(&sha256_hex(b"")); }
        check("no unsaved script",4,Failed,report,&stream);
        let mut stream = rows.to_vec();
        let i = stream.iter().position(|r|is(r,"stop")).unwrap();
        stream.swap(i,i+1);
        check("exit before stop",4,Unprovable,report,&stream);
        for field in ["head","orbits","layout","moves","layout_digest","arranged"] {
            let mut journal = report.clone();
            let Value::Array(entries) = change(&mut journal,"entries") else { unreachable!() };
            let Value::Object(e) = entries.iter_mut().rev().find(|e|is(e,"epoch")).unwrap() else { unreachable!() };
            e.insert(field.into(),int(999));
            check(field,4,Failed,&journal,rows);
        }
        let mut journal = report.clone();
        let Value::Array(entries) = change(&mut journal,"entries") else { unreachable!() };
        let Value::Object(e) = entries.iter_mut().find(|e|e.get("row")==Some(&text("session.redo"))).unwrap() else { unreachable!() };
        e.insert("layout_digest".into(),initial.clone());
        check("layout digest changed",5,Failed,&journal,rows);
        for (kind,field) in [("session.redo","layout"),("layout.redo","moves")] {
            let mut journal = report.clone();
            let Value::Array(entries) = change(&mut journal,"entries") else { unreachable!() };
            let e = entries.iter_mut().find(|e|e.get("row")==Some(&text(kind))).unwrap();
            *change(change(e,field),"undo")=int(999);
            check(kind,5,Failed,&journal,rows);
        }
    }
    assert!(errors.is_empty(),"{}",errors.join("\n"));
    assert_eq!(wrong,0,"{twin}: steps without a press of their own that failed nothing");
}

/// The first step of the task's layout, which the window stored after a click without naming it, and what can stand beside it.
fn layouts(stored:&Value, stream:&[Value], choices:&[Value], pictures:&[Picture], initial:&Value, wrong:&mut usize) {
    let put = |r:&mut Value,key:&str,to:Value| { let Value::Object(o) = r else { panic!() }; o.insert(key.into(),to); };
    let time = |r:&Value| v(r,"at").as_i64().unwrap() as usize;
    let at = stream.iter().position(|r|is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"work.layout.set"))).unwrap();
    let launch = v(&stream[at],"launch").clone();
    let heard = stream[..at].iter().rposition(|r|is(r,"press")).unwrap();
    let mut clicked = choices.to_vec();
    for r in clicked.iter_mut().filter(|r|is(r,"press")) { put(r,"input",text("click")); }
    let by = clicked.iter().rposition(|r|is(r,"press") && v(r,"launch")==&launch && time(r)<=time(&stream[heard])).unwrap();
    let sent = clicked.iter().position(|r|is(r,"pressed") && v(r,"press")==v(&clicked[by],"press")).unwrap();
    // The real host answers at once, so the driver's receipt is moved to the press where it came after the storage.
    let store = time(&stream[at]);
    if time(&clicked[sent])>=store { put(&mut clicked[sent],"at",int(time(&stream[heard]))); }
    let seqs = |rows:&mut Vec<Value>| {
        let mut last = std::collections::BTreeMap::new();
        for r in rows.iter_mut() {
            let seq:&mut usize = last.entry((v(r,"launch").canonical(),v(r,"from").canonical())).or_default();
            *seq += 1;
            put(r,"seq",int(*seq));
        }
    };
    let mut check = |name:&str,want:Outcome,edit:&dyn Fn(&mut Vec<Value>,&mut Vec<Value>)| {
        let (mut rows,mut driver) = (stream.to_vec(),clicked.clone());
        edit(&mut rows,&mut driver);
        seqs(&mut rows);
        let (all,lines) = c600_k2_judge::m1::m2(stored,&rows,&driver,pictures,Ok(initial));
        if all!=want { eprintln!("M2 {name}: got {all:?} {lines:?}, wanted {want:?}"); *wrong += 1; }
    };
    let id = v(&stream[heard],"id").clone();
    // One input more, which began at `from` and was over at `to`, with as many `events` as it put in.
    let more = |driver:&mut Vec<Value>,from:usize,to:usize,events:usize| {
        let (mut press,mut done) = (driver[by].clone(),driver[sent].clone());
        for r in [&mut press,&mut done] { put(r,"press",int(98765)); }
        put(&mut press,"at",int(from));
        put(&mut done,"at",int(to));
        put(&mut done,"events",int(events));
        driver.extend([press,done]);
    };
    let (began,over) = (time(&clicked[by]),time(&clicked[sent]));
    check("a layout stored after its click",Passed,&|_,_|());
    check("an automatic store after an idle click",Unprovable,&|rows,_| put(&mut rows[at],"layout_press",int(0)));
    check("an unrelated earlier click",Unprovable,&|rows,_| put(&mut rows[at],"layout_press",int(9900)));
    check("the click actually changed the layout",Passed,&|rows,_| put(&mut rows[at],"layout_press",id.clone()));
    check("a click with two presses",Passed,&|rows,_| {
        let mut second = rows[heard].clone();
        put(&mut second,"id",int(98765));
        rows.insert(heard,second);
    });
    // Escape, a wait and a drag since the picture, and then the storage: run 1 has it.
    check("a key before the click, and waits",Passed,&|rows,driver| {
        let mut second = rows[heard].clone();
        put(&mut second,"id",int(98765));
        put(&mut second,"at",int(began-1));
        rows.insert(heard,second);
        more(driver,began-1,began-1,2);
        put(driver.iter_mut().rfind(|r|is(r,"press")).unwrap(),"input",text("press"));
    });
    // The command that the click answers was typed: the window hears a key for each letter.
    check("typed text before the click",Passed,&|rows,driver| {
        let mut second = rows[heard].clone();
        put(&mut second,"id",int(98765));
        put(&mut second,"at",int(began-1));
        rows.insert(heard,second);
        more(driver,began-1,began-1,2);
        put(driver.iter_mut().rfind(|r|is(r,"press")).unwrap(),"input",text("type"));
    });
    check("a wait before the storage",Passed,&|_,driver| more(driver,over,store+5,0));
    // The driver lets everything go after each reply.
    check("a key that was held for an earlier reply",Passed,&|_,driver| {
        more(driver,1,2,1);
        put(driver.iter_mut().rfind(|r|is(r,"press")).unwrap(),"input",text("hold"));
    });
    check("another input before the storage",Unprovable,&|_,driver| more(driver,over+1,store+5,1));
    check("another input that was still on",Unprovable,&|_,driver| more(driver,began-1,began+1,1));
    check("a click that was still on",Unprovable,&|_,driver| put(&mut driver[sent],"at",int(store+1)));
    check("an input that nobody knows the end of",Unprovable,&|_,driver| put(&mut driver[sent],"outcome",text("unknown")));
    check("a key was held",Unprovable,&|_,driver| put(&mut driver[by],"held",Value::Bool(true)));
    check("no press",Unprovable,&|rows,_| { rows.remove(heard); });
    check("a press that the driver did not put in",Unprovable,&|rows,_| put(&mut rows[heard],"at",int(began-1)));
    check("an earlier press that the driver did not put in",Unprovable,&|rows,driver| {
        let mut second = rows[heard].clone();
        put(&mut second,"id",int(98765));
        rows.insert(heard,second);
        driver.retain(|r| !(is(r,"press") || is(r,"pressed")) || v(r,"launch")!=&launch || time(r)>=began);
        put(&mut rows[heard],"at",int(began-1));
    });
    // A key is named, and Escape moves nothing. What the window stores by itself later can inherit the name.
    let key = |driver:&mut Vec<Value>,key:&str| { put(&mut driver[by],"input",text("press")); put(&mut driver[by],"key",text(key)); };
    check("Escape and the window's own storage",Unprovable,&|_,driver| key(driver,"Escape"));
    check("Escape by its name",Unprovable,&|rows,driver| { key(driver,"Escape"); put(&mut rows[at],"press",id.clone()); });
    check("a key without its name",Unprovable,&|_,driver| key(driver,"F2"));
    check("a key by its name",Passed,&|rows,driver| { key(driver,"F2"); put(&mut rows[at],"press",id.clone()); });
    for kind in ["type","scroll","move","hold"] {
        check(kind,Unprovable,&|_,driver| put(&mut driver[by],"input",text(kind)));
    }
    // Other work that ended between them can have changed the layout.
    check("a job that ended before the storage",Unprovable,&|rows,_| {
        let end = rows[at..].iter().find(|r|is(r,"end")).unwrap().clone();
        let begun = rows[..at].iter().rfind(|r|is(r,"begin")).unwrap().clone();
        for (place,mut r) in [(heard+1,end),(heard,begun)] {
            put(&mut r,"work",text("job"));
            put(&mut r,"id",int(98765));
            put(&mut r,"command",text(&sha256_hex(b"another job")));
            rows.insert(place,r);
        }
    });
    // Nobody waits so long for the storage of a click.
    check("much later",Unprovable,&|rows,driver| {
        for r in rows[at-1..].iter_mut() { let late = time(r)+2_000_000_000; put(r,"at",int(late)); }
        for r in driver.iter_mut().filter(|r| time(r)>over) { let late = time(r)+2_000_000_000; put(r,"at",int(late)); }
    });
}
