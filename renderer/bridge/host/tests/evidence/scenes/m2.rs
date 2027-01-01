//! Two launches of the real host. Only the display device, settings template and window are fixtures.
use super::*;
use c600_shell_host::films::*;
use c600_shell_host::overlay::*;
use c600_shell_host::past::{m6h_bind_references,m6h_set_pane_record};
use c600_shell_host::services::m6h_edit_document_on;

#[allow(dead_code)]
mod references { include!("../../references/mod.rs"); }

const VIEW_ID: &str = "then";
const PRODUCT: &str = r#"{
    "format":"magic600-overlay-product","version":1,
    "layouts":[{"id":"solve","name":"Solve","arrangement":{
        "docks":{"left":"library","right":"history","bottom":null},
        "pair":{"arrangement":"side","ratio":0.5},"focus":false,"centre":{"tabs":["pair"],"active":0}}}],
    "keymap":[],"commands":{"twist.apply":"commit","session.undo":"commit","session.redo":"commit",
        "layout.undo":"commit","layout.redo":"commit"},
    "theme":{"families":{"instrument":{"contrast":[0,1]}},"densities":["compact","default","comfortable"],
        "scenes":["solving"],"roles":["state.stale"],"scale":[0.5,4]}
}"#;

pub(super) fn resume(run: &Run, root: &Path) {
    let user = path(&root.join("overlay")); // as in a unit's world, where the driver looks at the file before each start
    let table = references::table();
    // SAFETY: live shim, sized callbacks and readable strings.
    unsafe {
        run.ok(m6h_bind_references(run.host,&table,size_of_val(&table)));
        run.ok(m6h_overlay_open(run.host,user.as_ptr(),user.len(),0));
        run.ok(m6h_overlay_lay(run.host,PRODUCT.as_ptr(),PRODUCT.len()));
    }
    run.resume(&root.join("M1/session"));
}

pub(super) fn start(root: &Path) {
    let run = preview_host();
    resume(&run,root);
    let opened = run.answer();
    for stack in ["mechanical","workspace"] { assert_eq!(number(&opened,&format!("{stack}/length")),0); }
    assert_eq!(at(&opened,"protection"),&Value::Array(vec![]));
    let inventory = json::object([("active",Value::Null),("tabs",Value::Array(vec![])),
        ("start_actions",Value::Array(vec![])),("preferences",json::parse(PRODUCT.as_bytes()).unwrap())]);
    let data = json::object([("revision",at(&opened,"revision").clone()),("inventory",inventory)]).canonical();
    // SAFETY: readable request to this session.
    run.ok(unsafe { c600_shell_host::lifecycle::m6h_session_inventory(run.host,data.as_ptr(),data.len()) });
    run.invoke("file.document.new",args([("kind","script")]));
    let receipt = run.answer();
    let Value::Object(mut mark) = at(&receipt,"document").clone() else { unreachable!() };
    mark.retain(|key,_| ["document","number","edit","sha256","file"].contains(&key.as_str()));
    let expect = json::object([("opening",at(&receipt,"opening").clone()),("document",Value::Object(mark))]).canonical();
    let contents = "edition \"6cs-1\";\n// unsaved M2 fixture";
    // SAFETY: live handle and buffers, the second call has the size the first returned.
    run.read(|buf,len,out| unsafe {
        m6h_edit_document_on(run.host,expect.as_ptr(),expect.len(),contents.as_ptr(),contents.len(),buf,len,out)
    });
    run.close();
}

fn layout(run: &Run, preset:&str) {
    let check = "a".repeat(64);
    let closure = "c".repeat(64);
    let operation = json::object([("op",text("density")),("preset",text(preset)),("version",Value::Int(1))]);
    let done = json::object([("operations",Value::Array(vec![operation])),("module",text("customise")),
        ("entry",text("studio")),("author",text("own")),("source",text(&"5".repeat(64))),
        ("closure",text(&closure)),("policy",Value::Null)]);
    // SAFETY: fixture of a completed template in this open session, between host calls.
    let host = unsafe { &mut *run.host };
    activated(host,"customise",&closure,&check);
    let launch = launched(host,&check).unwrap();
    let number = completed(host,&done,launch).unwrap();
    let ask = json::object([("run",Value::Int(number as i64)),("layout",text("solve"))]).canonical();
    let mut id = 0;
    // SAFETY: readable request and writable id.
    unsafe {
        run.ok(m6h_overlay_preview(run.host,ask.as_ptr(),ask.len(),&mut id));
        run.ok(m6h_overlay_commit(run.host,id));
    }
}

fn earlier(run:&Run, show:&impl Fn()) {
    let (view,len) = (VIEW_ID.as_ptr(),VIEW_ID.len());
    run.invoke("view.open",json::object([("view",text(VIEW_ID)),("source",args([("built_in","record/0")]))]));
    let end = Instant::now()+Duration::from_secs(60);
    // SAFETY: a static id and two panes of this live host.
    unsafe {
        run.ok(m6h_film_open(run.host,view,len));
        loop {
            run.ok(m6h_film_state(run.host,view,len));
            if word(&run.answer(),"status")!="pending" { break }
            assert!(Instant::now()<end);
            std::thread::sleep(Duration::from_millis(5));
        }
        let half = SIZE.0/2;
        run.ok(m6h_set_pane(run.host,0,VIEW.0,0,0,half,SIZE.1,0));
        run.ok(m6h_set_pane(run.host,1,VIEW.0,half as i32,0,half,SIZE.1,0));
        run.ok(m6h_set_pane_record(run.host,1,view,len));
        for position in [1,0,1] {
            run.ok(m6h_film_at(run.host,view,len,position));
            loop {
                show();
                run.ok(m6h_film_state(run.host,view,len));
                if at(&run.answer(),"drawn").get("position")==Some(&Value::Int(position as i64)) { break }
                assert!(Instant::now()<end,"{}",run.answer().canonical());
                std::thread::sleep(Duration::from_millis(20));
            }
        }
        run.ok(m6h_set_pane_record(run.host,1,view,0));
        run.ok(m6h_clear_pane(run.host,1));
        run.ok(m6h_film_close(run.host,view,len));
    }
}

pub(super) fn play(run:&Run,twin:&str,mut press:impl FnMut(),show:impl Fn()) {
    // SAFETY: attach the laid overlay to the newly opened layer before stepping its history.
    run.ok(unsafe { m6h_overlay_state(run.host) });
    let again = twin=="M2_again";
    let key = |press:&mut dyn FnMut(), chord:&str| {
        press();
        // The layout history has no key: a button sends its row with the hint of the last receipt.
        if let Some(way) = chord.strip_prefix("layout.") {
            let hint = at(run.receipts().last().unwrap(), &format!("history/workspace/{way}")).clone();
            run.invoke(chord, json::object([("hint", hint)]));
            // SAFETY: collect and publish the layout change, like the window.
            run.ok(unsafe { m6h_overlay_state(run.host) });
            assert_eq!(at(&run.answer(),"fault"),&Value::Null);
            let last = run.receipts().pop().unwrap();
            assert_eq!(word(&last,"status"),"committed","{}",at(&last,"status").canonical());
        } else {
            run.key(chord);
        }
        show();
    };
    match std::env::var("J5_PHASE").unwrap().as_str() {
        "undo" => {
            key(&mut press,"KeyK");
            if again {
                press();
                run.invoke("view.open",json::object([("view",text("map")),("source",args([("built_in","orbits/0")]))]));
                assert_eq!(word(&run.answer(),"status/name"),"accepted");
                show();
                m6h_evidence(1,0,0);
                layout(run,"comfortable");
                show();
            }
            press();
            layout(run,"compact");
            show();
            key(&mut press,"KeyL");
            if twin=="M2_redo" {
                for k in ["Ctrl+KeyZ","Ctrl+KeyY"] { key(&mut press,k); }
            }
            press();
            earlier(run,&show);
            if again {
                for k in ["Ctrl+KeyZ", "Ctrl+KeyY", "layout.undo", "Ctrl+KeyZ"] {
                    key(&mut press, k);
                }
            } else {
                for k in ["Ctrl+KeyZ", "layout.undo"] {
                    key(&mut press, k);
                }
            }
        }
        "look" => (),
        _ => {
            let mut keys = ["layout.redo", "Ctrl+KeyY"];
            if again {
                keys.reverse();
            }
            for k in keys {
                key(&mut press, k);
            }
        }
    }
    run.close();
}
