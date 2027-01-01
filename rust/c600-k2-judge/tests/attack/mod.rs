//! Two attacks on every judge. One changes the serialized rows under the driver's independently kept seal ([`changes`]). The other changes
//! a row and closes the record again as the driver does ([`edits`]), so that the judge itself has to see it.
use c600_digest::sha256_hex;
use c600_k2_judge::{m1::Outcome, stream};
use c600_kernel::json::{self, object, Value};

fn text(s: &str) -> Value { Value::String(s.into()) }

fn sealed_rows(bytes: &[u8], seal: &Value, choices: bool) -> Result<Vec<Value>, c600_k2_judge::Failure> {
    let mut rows = Vec::new();
    stream::sealed_rows(bytes, seal, &[], choices, |row| rows.push(row)).map(|_| rows)
}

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

/// The fields that a line can depend on. The clock, the numbers of the rows and the digests of the commands stay the program's.
const FIELDS: [&str; 26] = ["press","events","id","order","state","frame","previews","look","decision","fate","row","work","code","lost","command",
    "epoch","opening","actions","outcome","handed","delivery","keys","last","now","was","rows"];

/// Each sender counts its rows of a launch from 1.
fn numbered(mut rows:Vec<Value>) -> Vec<Value> {
    let mut last = std::collections::BTreeMap::new();
    for r in rows.iter_mut() {
        let Value::Object(own) = r else { panic!() };
        let seq:&mut i64 = last.entry((own.get("launch").map(Value::canonical),own.get("from").map(Value::canonical))).or_default();
        *seq += 1;
        if own.contains_key("seq") { own.insert("seq".into(),Value::Int(*seq)); }
    }
    rows
}

/// The rows after each change of one of them, numbered again: a row left out, repeated or in the place of the next one, or one field with
/// the value that another row of its kind has, or with the next number. From more than `most` rows it takes evenly spaced ones.
pub fn edits(rows:&[Value], most:usize, mut check: impl FnMut(&str, usize, Vec<Value>)) {
    let mut give = |what:&str, i:usize, rows:Vec<Value>| check(what,i,numbered(rows));
    for (i,row) in rows.iter().enumerate() {
        if rows.len()>most && i>0 && i*(most-1)/(rows.len()-1)==(i-1)*(most-1)/(rows.len()-1) { continue }
        let with = |own:&[Value],after:usize| [&rows[..i],own,&rows[after..]].concat();
        give("omit",i,with(&[],i+1));
        give("repeat",i,with(&[row.clone(),row.clone()],i+1));
        if let Some(next) = rows.get(i+1) { give("swap",i,with(&[next.clone(),row.clone()],i+2)); }
        for name in FIELDS {
            let Some(own) = row.get(name) else { continue };
            let alike = rows[i..].iter().chain(&rows[..i]).filter(|r| r.get("kind")==row.get("kind")).filter_map(|r| r.get(name));
            let to = match (alike.into_iter().find(|&to| to!=own),own) {
                (Some(to),_) => to.clone(),
                (None,Value::Int(number)) => Value::Int(number+1),
                _ => continue,
            };
            let mut changed = row.clone();
            let Value::Object(fields) = &mut changed else { panic!() };
            fields.insert(name.into(),to);
            give(name,i,with(&[changed],i+1));
        }
    }
}

/// A record that was sealed again says what its rows say. So where a line failed or was open, no change of one row may prove it. The only
/// one that can is the one that gives back the whole record, `rows`.
fn resealed(task:&str, most:usize, rows:&[Value], choices:&[Value], failed:&[Value], judge: &(impl Fn(&[Value], &[Value])->Outcome + Sync)) {
    let closed = |driver:bool, rows:&[Value]| {
        let bytes = chain(task,driver,rows);
        let seal = Value::Array(vec![Value::Int(bytes.len() as i64),text(&sha256_hex(&bytes))]);
        sealed_rows(&bytes,&seal,driver).unwrap()
    };
    // The twins: what failed, and the record without the row of a step of the solve, which stays in the journal whatever the rows say, or
    // without the solver's press for it. What only a command needs that left nothing would be gone with that command.
    let without = |own:&[Value],at:usize| [&own[..at],&own[at+1..]].concat();
    let time = |r:&Value| r.get("at").and_then(Value::as_i64).unwrap_or(0);
    let is = |r:&Value,kind:&str| r.get("kind")==Some(&text(kind));
    let steps = (0..rows.len()).rev().filter(|&at| is(&rows[at],"action"));
    let open = |stream:&[Value],sent:&[Value]| judge(stream,sent)==Outcome::Unprovable;
    let step = steps.into_iter().find(|&at| open(&without(rows,at),choices)).unwrap_or_else(|| panic!("{task}: no step needs its row"));
    let mut twins = vec![(failed.to_vec(),choices.to_vec(),Outcome::Failed),(without(rows,step),choices.to_vec(),Outcome::Unprovable)];
    let press = choices.iter().rposition(|r| is(r,"press") && time(r)<=time(&rows[step]));
    if let Some(sent) = press.map(|at| without(choices,at)).filter(|sent| open(rows,sent)) { twins.push((rows.to_vec(),sent,Outcome::Unprovable)) }
    let mut proven = Vec::new();
    for (stream,sent,was) in &twins {
        assert_eq!(judge(stream,sent),*was,"{task}");
        let mut all = Vec::new();
        for (driver,source,whole) in [(false,stream,rows),(true,sent,choices)] {
            let whole = numbered(whole.to_vec());
            edits(source,most,|what,i,edited| if edited!=whole {
                all.push((driver,edited,format!("{was:?} choices={driver} {what} row {i}: {}",source[i].canonical())));
            });
        }
        // Some judges take a third of a second.
        std::thread::scope(|scope| {
            let parts: Vec<_> = all.chunks(all.len().div_ceil(4).max(1)).map(|part| scope.spawn(|| {
                let passes = |(driver,edited,_):&&(bool,Vec<Value>,String)| {
                    let edited = closed(*driver,edited);
                    (if *driver { judge(stream,&edited) } else { judge(&edited,sent) })==Outcome::Passed
                };
                part.iter().filter(passes).map(|(.., name)| name.clone()).collect::<Vec<_>>()
            })).collect();
            proven.extend(parts.into_iter().flat_map(|part| part.join().unwrap()));
        });
    }
    assert!(proven.is_empty(),"{task}: {} edits prove it\n{}",proven.len(),proven.join("\n"));
}

/// `most` is how many rows of each file are changed and sealed again.
pub fn pair(task:&str, most:usize, rows:&[Value], choices:&[Value], failed:&[Value],
            judge: impl Fn(&[Value], &[Value])->Outcome + Sync) {
    resealed(task,most,rows,choices,failed,&judge);
    for (whole, expected) in [(rows,Outcome::Passed),(failed,Outcome::Failed)] {
        for (driver,source) in [(false,whole),(true,choices)] {
            let bytes = chain(task,driver,source);
            let seal = Value::Array(vec![Value::Int(bytes.len() as i64),text(&sha256_hex(&bytes))]);
            let verdict = |b:&[u8]| match sealed_rows(b,&seal,driver) {
                Ok(body) => if driver { judge(whole,&body) } else { judge(&body,choices) },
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
