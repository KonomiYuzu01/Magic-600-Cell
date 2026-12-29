use super::*;
use c600_k2_judge::m1::{Outcome,Picture};

pub(super) fn trials(twin:&str, report:&Value, rows:&[Value], choices:&[Value], pictures:&[Picture], initial:&Value) {
    let mut errors = vec![];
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
    if twin=="M2" {
        for (line,name) in [(1,"twist.apply"),(1,"density.preset.set"),(3,"session.undo"),
                            (3,"layout.undo"),(5,"session.redo"),(5,"layout.redo")] {
            let mut stream = rows.to_vec();
            let r = stream.iter_mut().find(|r|is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(name.as_bytes()))).unwrap();
            *change(r,"press")=int(0);
            check(name,line,Failed,report,&stream);
        }
        // The window stores its own layout later than the press that changed it, and its dispatch names none.
        let (mut stored,mut stream) = (report.clone(),rows.to_vec());
        let Value::Array(entries) = change(&mut stored,"entries") else { unreachable!() };
        *change(entries.iter_mut().find(|e| e.get("row")==Some(&text("density.preset.set"))).unwrap(),"row") = text("work.layout.set");
        let r = stream.iter_mut().find(|r|is(r,"dispatch") && v(r,"row")==&text(&sha256_hex(b"density.preset.set"))).unwrap();
        *change(r,"press")=int(0);
        *change(r,"row")=text(&sha256_hex(b"work.layout.set"));
        check("layout without a press",1,Unprovable,&stored,&stream);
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
        for field in ["head","orbits","layout","moves","layout_digest"] {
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
}
