//! The chain is read once, and what stays of a long unit does not grow with its length.
use super::*;

fn json(s: &str) -> Value {
    json::parse(s.as_bytes()).unwrap()
}
fn chain(bodies: &[Value]) -> Vec<u8> {
    let mut lines = vec![r#"{"format":"c600-k2-evidence-1","unit":"run1/ES/1"}"#.to_owned()];
    for (body, n) in bodies.iter().zip(1..) {
        let prev = text(&sha256_hex(lines.last().unwrap().as_bytes()));
        lines.push(object([("body", body.clone()), ("n", int(n)), ("prev", prev)]).canonical());
    }
    (lines.join("\n") + "\n").into_bytes()
}
fn seal(bytes: &[u8]) -> Value {
    Value::Array(vec![int(bytes.len() as u64), text(&sha256_hex(bytes))])
}
fn read(bytes: &[u8], sealed: &Value, before: &[&Value]) -> std::result::Result<Vec<Value>, (u8, String)> {
    let mut bodies = Vec::new();
    sealed_rows(bytes, sealed, before, false, |body| bodies.push(body)).map(|_| bodies).map_err(|f| (f.exit, f.detail))
}

#[test]
fn a_chain_is_read_once_under_its_seal() {
    let bodies: Vec<Value> = (0..9).map(|at| object([("at", int(at)), ("kind", text("look"))])).collect();
    let whole = chain(&bodies);
    assert_eq!(read(&whole, &seal(&whole), &[]).unwrap(), bodies);
    let ends: Vec<usize> = (0..whole.len()).filter(|&at| whole[at] == b'\n').map(|at| at + 1).collect();
    let told = |bytes: &[u8], sealed: &Value, before: &[&Value]| read(bytes, sealed, before).unwrap_err();
    // What the file is by its seal comes before what stands in it: one that was cut is missing, and one that was changed is not the unit's.
    assert_eq!(told(&whole[..ends[4] + 7], &seal(&whole), &[]).0, 4);
    assert_eq!(told(&[], &seal(&whole), &[]).0, 4);
    let mut changed = whole.clone();
    changed[ends[3] + 12] ^= 1;
    assert!(told(&changed, &seal(&whole), &[]).1.contains("damaged or altered"));
    assert!(told(&[&whole[..], b"{}\n"].concat(), &seal(&whole), &[]).1.contains("damaged or altered"));
    // Under a seal of its own each fault of a row is still one.
    let line = |at: usize| whole[ends[at - 1]..ends[at]].to_vec();
    let swapped = [&whole[..ends[2]], &line(4), &line(3), &whole[ends[4]..]].concat();
    for (bytes, why) in [
        (swapped, "chain"),
        ([&whole[..ends[2]], &whole[ends[3]..]].concat(), "chain"),
        (whole[..whole.len() - 1].to_vec(), "cut row"),
        ([&whole[..], &[b' '; 10_000][..]].concat(), "limit"),
        ([&whole[..], b" {}\n"].concat(), "read"),
        (whole[ends[0]..].to_vec(), "header"),
        (vec![], "empty"),
    ] {
        let said = told(&bytes, &seal(&bytes), &[]);
        assert!(said.0 == 2 && said.1.contains(why), "{why}: {said:?}");
    }
    // It has to go on from each rest of the unit, whose files ended with a row.
    let rest = |to: usize| seal(&whole[..to]);
    read(&whole, &seal(&whole), &[&rest(ends[2]), &rest(ends[5]), &rest(whole.len())]).unwrap();
    for (rest, exit) in [
        (rest(ends[2] + 5), 2), (rest(0), 2), (Value::Array(vec![int(ends[2] as u64), text(&sha256_hex(b"other"))]), 2),
        (Value::Array(vec![int(whole.len() as u64 + 1), text(&sha256_hex(b"more"))]), 4), (Value::Null, 4),
    ] {
        assert_eq!(told(&whole, &seal(&whole), &[&rest]).0, exit, "{}", rest.canonical());
    }
}

#[test]
fn a_window_holds_the_newest_frames() {
    let mut window = Window::default();
    let key = |at: usize| [1, 1, 1, at as u64];
    for at in 0..3 * WAITING { window.put(key(at), at); }
    assert_eq!((window.own.len(), window.order.len()), (WAITING, WAITING));
    assert_eq!((window.get(&key(2 * WAITING - 1)), window.get(&key(2 * WAITING))), (None, Some(&(2 * WAITING))));
    // One that was put in again is as new as its last time, and one that was taken out is gone.
    window.put(key(2 * WAITING), 0);
    assert_eq!(window.take(&key(3 * WAITING - 1)), Some(3 * WAITING - 1));
    for at in 1..WAITING { window.put(key(4 * WAITING + at), at); }
    assert_eq!((window.get(&key(2 * WAITING)), window.get(&key(3 * WAITING - 1))), (Some(&0), None));
}

/// A picture moves for a hundred thousand frames, and the solver has one of them in a thousand and presses a key after it.
#[test]
fn a_moving_picture_leaves_what_the_solver_saw_and_no_more() {
    const FRAMES: u64 = 100_000;
    let pictures: BTreeSet<Key> = (1..=FRAMES / 1000).map(|at| [7, 8, 9, 1000 * at]).collect();
    let mut kept = Kept::new(&pictures);
    let mut add = |kind: &str, own: String| kept.add(json(&format!(r#"{{"from":"host","kind":"{kind}","launch":1{own}}}"#)));
    add("done", r#","id":5"#.into());
    for at in 1..=FRAMES {
        let own = format!(r#","epoch":7,"frame":{at},"id":8,"row":9"#);
        add("frame", format!(r#"{own},"actions":1,"order":5"#));
        // The display passes every third one over.
        if at % 3 != 0 { add("delivery", own) }
        if at % 1000 == 500 { add("press", format!(r#","id":{at}"#)) }
    }
    let held = kept.screens[&1].drawn.own.len();
    let rows = kept.rows();
    let of = |kind: &str| rows.iter().filter(|r| r.get("kind") == Some(&text(kind))).count() as u64;
    // For each press what stood there, for each picture its own frame and the next one, and the first result.
    assert_eq!((of("press"), of("done"), held), (100, 1, WAITING));
    assert!((300..=304).contains(&of("frame")) && (160..=202).contains(&of("delivery")), "{} {}", of("frame"), of("delivery"));
}
