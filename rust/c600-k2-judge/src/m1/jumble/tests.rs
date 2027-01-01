//! M8's choice from the list, on made rows and the real kernel. The plays of a whole unit are in `tests/joint`, and they need Windows.
use super::*;
use c600_kernel::json;

fn json(s:&str) -> Value { json::parse(s.as_bytes()).unwrap() }
fn put(r:&mut Value,key:&str,to:Value) {
    let Value::Object(fields) = r else { panic!() };
    fields.insert(key.into(),to);
}

/// The prepared start, the solver's list for cap 57, and the pair that they picked from it, with its commit.
#[derive(Clone)]
struct Scene {
    entries: Vec<Value>,
    rows: Vec<Value>,
}

impl Scene {
    fn new() -> Self {
        let (exact,mut entries) = (Exact::shared().unwrap(),Vec::new());
        let ctx = &exact.ctx;
        let mut state = State::new(Some(exact.menu.clone()));
        let mut play = |number:u64,kind:&str,steps:Vec<(u64,Value)>| {
            let before = state.digest(ctx);
            for (cap,matrix) in &steps {
                let twist = Twist::new(ctx,*cap as usize,q5::matrix_from_json(matrix).unwrap()).unwrap();
                state.apply(ctx,&twist,None,&[]).unwrap();
            }
            let steps = steps.into_iter().map(|(cap,matrix)| object([("cap",int(cap)),("matrix",matrix)])).collect();
            entries.push(object([("number",int(number)),("kind",text(kind)),("before",text(&before)),("after",text(&state.digest(ctx))),
                ("steps",Value::Array(steps)),("revision",int(20)),("protection",int(1)),("origin",Value::Null)]));
            state.clone()
        };
        let menu = std::fs::read(Path::new(env!("CARGO_MANIFEST_DIR")).join("../../research/jumbling/fixtures/wj-I_a.json")).unwrap();
        let menu = json::parse(&menu).unwrap();
        let turns = menu.get("journal").unwrap().get("records").unwrap().as_array().unwrap();
        let turn = |r:&Value| vec![(n(r,"grip").unwrap(),r.get("matrix").unwrap().clone())];
        play(1,"jumble_on",vec![]);
        play(2,"turn",turn(&turns[0]));
        let start = play(3,"turn",turn(&turns[1]));
        let list = cuts::repair_list(ctx,&start,57,None,None,None).unwrap();
        let list = list.get("rows").unwrap();
        let hash = sha256_hex(list.canonical().as_bytes());
        // The last pair has a third twist, so that no step is missing from the word.
        let (at,row) = list.as_array().unwrap().iter().enumerate().rfind(|(_,row)| row.as_array().unwrap()[3] != Value::Int(0)).unwrap();
        let [x,d,y,z,delta] = [0,1,2,3,4].map(|i| row.as_array().unwrap()[i].as_i64().unwrap());
        let step = |cap:i64,item:i64| (cap as u64,q5::matrix_json(&exact.menu.item_at(ctx,cap as usize,item as usize).unwrap().matrix));
        play(4,"word",vec![step(57,x),step(d,y),step(57,z)]);
        put(&mut entries[3],"origin",object([("kind",text("repair"))]));
        let (state,count) = (entries[2].get("after").unwrap().canonical(),list.as_array().unwrap().len());
        let (tag,done) = (u64::from_str_radix(&hash[..15],16).unwrap(),["jumble.repair.list","operation.preview","jumble.word.commit"].map(|r| sha256_hex(r.as_bytes())));
        let rows = format!(r#"
            {{"kind":"decision","press":1,"look":57}}
            {{"kind":"begin","work":"dispatch","id":2,"command":"list"}}
            {{"kind":"dispatch","id":2,"press":1,"events":0,"decision":1,"look":57,"row":"{0}"}}
            {{"kind":"end","work":"dispatch","id":2,"fate":"running"}}
            {{"kind":"begin","work":"job","id":3,"command":"list"}}
            {{"kind":"end","work":"job","id":3,"fate":"completed"}}
            {{"kind":"rows","id":3,"command":"list","look":57,"state":{state},"order":20,"epoch":1,"rows":{count},"last":"{hash}","actions":0}}
            {{"kind":"events","id":3,"row":{tag},"actions":0}}
            {{"kind":"actions","press":4,"id":3,"row":{1},"look":{x},"order":{d},"decision":{y},"frame":{z},"events":{2}}}
            {{"kind":"dispatch","id":5,"press":5,"events":0,"decision":1,"look":0,"row":"{3}"}}
            {{"kind":"previews","id":6,"command":"word"}}
            {{"kind":"dispatch","id":7,"press":7,"events":0,"decision":0,"look":0,"previews":6,"row":"{4}"}}
            {{"kind":"action","id":7,"work":"dispatch","order":4}}
        "#,done[0],at+1,-delta,done[1],done[2]);
        let rows = rows.lines().map(str::trim).filter(|l| !l.is_empty()).enumerate().map(|(i,line)| {
            let mut row = json(line);
            put(&mut row,"seq",int(10*(i as u64+1)));
            row
        });
        Self { rows:rows.collect(), entries }
    }
    fn commit(&mut self) -> &mut Value { &mut self.entries[3] }
    fn row(&mut self,kind:&str) -> &mut Value { self.rows.iter_mut().find(|r| is(r,kind)).unwrap() }
    fn other(&mut self,key:&str) {
        let pick = self.row("actions");
        put(pick,key,int(n(pick,key).unwrap()+1));
    }
    fn step(&mut self,nth:usize) -> &mut Value {
        let Value::Object(commit) = self.commit() else { panic!() };
        let Some(Value::Array(steps)) = commit.get_mut("steps") else { panic!() };
        &mut steps[nth]
    }
    /// The choice of the solver, and what it brought.
    fn choice(&self) -> [Outcome;2] {
        let rows:Vec<_> = self.rows.iter().collect();
        let picked = seq(self.rows.iter().find(|r| is(r,"actions")).unwrap());
        let initial = self.entries[2].get("after").unwrap();
        let mut lines = [Unprovable;5];
        // The picture with the list came just before the pick.
        // Another word than the entry's own state is a contradiction in the end. Its line is told before.
        let _ = sentences(&mut lines,&self.entries,&[&self.entries[3]],&rows,initial,&mut |_| Ok((picked-1,0)));
        [lines[2],lines[3]]
    }
}

#[test]
fn m8_commits_the_picked_pair_by_every_condition() {
    let whole = Scene::new();
    assert_eq!(whole.choice(),[Passed,Passed]);
    type Edit = fn(&mut Scene);
    let cases:[(&str,Outcome,Edit);12] = [
        ("nobody knows where the word came from",Unprovable,|s| put(s.commit(),"origin",Value::Null)),
        ("the note is gone",Unprovable,|s| { let Value::Object(e) = s.commit() else { panic!() }; e.remove("origin"); }),
        ("the word was typed",Failed,|s| put(s.commit(),"origin",object([("kind",text("typed"))]))),
        ("it is no word",Failed,|s| put(s.commit(),"kind",text("turn"))),
        ("the pick has another item x",Failed,|s| s.other("look")),
        ("the pick has another cap d",Failed,|s| s.other("order")),
        ("the pick has another item y",Failed,|s| s.other("decision")),
        ("the pick has another item z",Failed,|s| s.other("frame")),
        ("the word is short of a twist",Failed,|s| {
            let Value::Object(e) = s.commit() else { panic!() };
            let Some(Value::Array(steps)) = e.get_mut("steps") else { panic!() };
            steps.pop();
        }),
        ("a twist turns another cap",Failed,|s| put(s.step(1),"cap",int(599))),
        ("a twist is another item of its cap",Failed,|s| { let other = s.step(0).get("matrix").unwrap().clone(); put(s.step(2),"matrix",other); }),
        ("the last twist is another item too",Failed,|s| { let other = s.step(2).get("matrix").unwrap().clone(); put(s.step(0),"matrix",other); }),
    ];
    // Each reading makes the whole list again, so they go side by side.
    std::thread::scope(|scope| for part in cases.chunks(4) {
        let whole = &whole;
        scope.spawn(move || for (what,wanted,edit) in part {
            let mut scene = whole.clone();
            edit(&mut scene);
            assert_eq!(scene.choice()[0],*wanted,"{what}");
        });
    });
}

/// The solver can take the word back and put it back more than once. What counts is that each way moves the whole word, and that it stands
/// at the end.
#[test]
fn m8_undo_and_redo_move_the_whole_word_however_often() {
    let scene = Scene::new();
    let (commit,start) = (&scene.entries[3],scene.entries[2].get("after").unwrap());
    let end = commit.get("after").unwrap();
    let way = |row:&str,kind:&str,before:&Value,after:&Value| object([("row",text(row)),("kind",text(kind)),("target",int(4)),
        ("before",before.clone()),("after",after.clone())]);
    let (undo,redo) = (way("session.undo","undo",end,start),way("session.redo","redo",start,end));
    let other = { let mut other = redo.clone(); put(&mut other,"target",int(5)); other };
    let rows:Vec<_> = scene.rows.iter().collect();
    for (wanted,moved) in [
        (Passed,&[commit,&undo,&redo][..]), (Passed,&[commit,&undo,&redo,&undo,&redo]), (Failed,&[commit]), (Failed,&[commit,&undo]),
        (Failed,&[commit,&undo,&redo,&undo]), (Failed,&[commit,&undo,&other]), (Failed,&[commit,&undo,&redo,&undo,&other]), (Failed,&[]),
    ] {
        // The solver named no cap, so the reading ends behind this line.
        let mut lines = [Unprovable;5];
        sentences(&mut lines,&scene.entries,moved,&rows[6..],start,&mut |_| Ok((0,0))).unwrap();
        assert_eq!((lines[0],lines[4]),(Failed,wanted),"{}",moved.len());
    }
}
