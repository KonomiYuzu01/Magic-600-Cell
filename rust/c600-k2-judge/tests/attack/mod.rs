//! Change the actual serialized rows, retaining the driver's independently kept seal.
//! Separate semantic twins in each suite change the facts *before* the driver seals them.
use c600_digest::sha256_hex;
use c600_k2_judge::{m1::Outcome, unit::sealed_rows};
use c600_kernel::json::{self, object, Value};

fn text(s: &str) -> Value { Value::String(s.into()) }

fn chain(task: &str, choices: bool, rows: &[Value]) -> Vec<u8> {
    let format = if choices { "c600-k2-choices-1" } else { "c600-k2-evidence-1" };
    let head = object([("format",text(format)),("unit",text(task))]).canonical();
    let mut prev = sha256_hex(head.as_bytes());
    let mut out = head + "\n";
    for (i,row) in rows.iter().enumerate() {
        let line = object([("n",Value::Int(i as i64+1)),("body",row.clone()),("prev",text(&prev))]).canonical();
        prev = sha256_hex(line.as_bytes());
        out.push_str(&line);
        out.push('\n');
    }
    out.into_bytes()
}

/// Each boundary up to 300 rows, then 300 evenly spaced positions including both ends.
pub fn changes(bytes: &[u8], mut check: impl FnMut(&str, usize, &[u8])) {
    let rows: Vec<_> = bytes.split_inclusive(|&b| b==b'\n').collect();
    mutations(bytes, &rows, |row| {
        let Value::Object(mut fields) = json::parse(row).unwrap() else { panic!() };
        // Keep the row valid JSON and its size unchanged, even on the last row.
        let body = match fields.get_mut("body") { Some(Value::Object(o)) => o, _ => &mut fields };
        let value = if body.contains_key("kind") { "kind" } else { "format" };
        let word = body.get_mut(value).unwrap();
        *word = text(&"x".repeat(word.as_str().unwrap().len()));
        (Value::Object(fields).canonical()+"\n").into_bytes()
    }, &mut check);
}

pub fn mutations(bytes: &[u8], rows: &[&[u8]], field: impl Fn(&[u8])->Vec<u8>,
                 mut check: impl FnMut(&str, usize, &[u8])) {
    assert_eq!(bytes,rows.concat());
    let mut start = 0;
    for (i,&row) in rows.iter().enumerate() {
        let end = start + row.len();
        let at = start;
        start = end;
        if rows.len()>300 && i>0 && i*299/(rows.len()-1)==(i-1)*299/(rows.len()-1) { continue }
        let (before,after) = (&bytes[..at], &bytes[end..]);
        check("cut", i, before);
        check("omit", i, &[before,after].concat());
        check("repeat", i, &[before,row,row,after].concat());
        if let Some(&next) = rows.get(i+1) {
            check("swap", i, &[before,next,row,&after[next.len()..]].concat());
        }
        check("field", i, &[before,&field(row),after].concat());
    }
}

pub fn pair(task:&str, rows:&[Value], choices:&[Value], failed:&[Value],
            judge: impl Fn(&[Value], &[Value])->Outcome) {
    for (whole, expected) in [(rows,Outcome::Passed),(failed,Outcome::Failed)] {
        for (driver,source) in [(false,whole),(true,choices)] {
            let bytes = chain(task,driver,source);
            let seal = Value::Array(vec![Value::Int(bytes.len() as i64),text(&sha256_hex(&bytes))]);
            let verdict = |b:&[u8]| match sealed_rows(b,&seal,driver) {
                Ok((_,body)) => if driver { judge(whole,&body) } else { judge(&body,choices) },
                Err(f) if f.exit==4 => Outcome::Unprovable,
                Err(_) => Outcome::Contradiction,
            };
            assert_eq!(verdict(&bytes),expected,"{task} original");
            changes(&bytes, |kind,i,b| {
                assert_ne!(verdict(b),Outcome::Passed,"{task} {expected:?} choices={driver} {kind} row {i}");
            });
        }
    }
}
