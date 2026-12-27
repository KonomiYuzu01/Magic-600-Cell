//! Canonical `c600-macro-set` and `c600-macro` export and check over FP.5 and FP.17 (K2).

use std::collections::{BTreeMap, BTreeSet};

use c600_command::documents::{CheckedFile, MacroEntry, MacroImportPlan, MacroSnap, MACRO_SET_SUFFIX};
use c600_command::layer::macro_notes::{MacroNote, Tile, NOTE_LENGTH};
use c600_command::macros::{literal_digest, Alphabet, Macro, MENU_ITEMS};
use c600_command::{assistance, code as cmd_code, identity_from_json, identity_json, Error};
use c600_digest::sha256_hex;
use c600_kernel::{
    json::{self, Value},
    IdentityBlock, Kernel,
};
use c600_run::provenance::{self, field, Json};

use super::codes::{DIGEST, FORMAT, IDENTITY, PROVENANCE, SIZE, VERSION};
use super::record::{read_record, write_record, Read};

pub const FORMAT_SET: &str = "c600-macro-set";
pub const MAX_BYTES: usize = 8 * 1024 * 1024;
pub const MAX_ENTRIES: usize = 1_000;
pub const MAX_BLOCKS: usize = 4_000;
pub const MAX_LETTERS: usize = 100_000;
pub const MAX_TOTAL_LETTERS: usize = 500_000;

fn s(t: &str) -> Value {
    Value::String(t.into())
}
fn req(ok: bool, c: &'static str, m: &str) -> Result<(), Error> {
    ok.then_some(()).ok_or_else(|| Error::new(c, m))
}
fn obj<'a>(v: &'a Value, k: &[&str]) -> Result<&'a BTreeMap<String, Value>, Error> {
    let ok = |o: &&BTreeMap<String, Value>| o.len() == k.len() && k.iter().all(|x| o.contains_key(*x));
    v.as_object().filter(ok).ok_or_else(|| Error::new(FORMAT, "bad fields"))
}

fn collect_parts(root: &Json, parts: &BTreeMap<String, String>) -> Result<(Vec<String>, bool), Error> {
    let (mut out, mut seen) = (Vec::new(), BTreeSet::new());
    let mut prog = field::producer(root) == "program" || field::has_pick(root);
    let mut todo: Vec<([u8; 32], usize)> = field::parts(root).into_iter().map(|d| (d, 1)).collect();
    while let Some((d, depth)) = todo.pop() {
        req(depth <= 64, PROVENANCE, "part depth > 64")?;
        let hex = provenance::hex(&d);
        if seen.insert(hex.clone()) {
            let raw = parts.get(&hex).ok_or_else(|| Error::new(PROVENANCE, "missing part"))?;
            let b = provenance::read(raw.as_bytes()).map_err(|c| Error::new(c, "bad part"))?;
            prog |= field::producer(&b) == "program" || field::has_pick(&b);
            out.push(hex);
            todo.extend(field::parts(&b).into_iter().map(|p| (p, depth + 1)));
        }
    }
    Ok((out, prog))
}

fn wrap_import(orig: &Json, orig_sha: &str, file_sha: &str) -> Result<String, Error> {
    let c = orig.get("block").and_then(|b| b.get("contract")).ok_or_else(|| Error::new(PROVENANCE, "no contract"))?;
    let contract = String::from_utf8(provenance::canonical(c)).expect("UTF-8");
    let origin = format!(r#"{{"role":"bytes","sha256":"{file_sha}"}}"#);
    let raw = format!(
        r#"{{"author":"{}","block":{{"checker":null,"contract":{},"form":"capability_separation","version":1}},"declassified":[],"depends":{{"kind":"not_recorded"}},"legacy":{{"labels":[],"missing":["producing_run","dependency_history"],"source":{origin}}},"parts":[{{"role":"content","sha256":"{orig_sha}"}}],"pick":null,"producer":{{"kind":"import","origin":{origin}}},"profile":"none"}}"#,
        field::author(orig),
        contract.trim_end(),
    ) + "\n";
    provenance::read(raw.as_bytes()).map_err(|c| Error::new(c, "bad import block"))?;
    Ok(raw)
}

/// Encodes marked macros into canonical `c600-macro-set` bytes under equal read/write limits.
pub fn write(id: &IdentityBlock, entries: &[MacroEntry], parts: &BTreeMap<String, String>) -> Result<Vec<u8>, Error> {
    req(entries.len() <= MAX_ENTRIES && parts.len() <= MAX_BLOCKS, SIZE, "entry or part limit")?;
    let mut parts_obj = BTreeMap::new();
    for (d, raw) in parts {
        req(sha256_hex(raw.as_bytes()) == *d, DIGEST, "part digest mismatch")?;
        provenance::read(raw.as_bytes()).map_err(|c| Error::new(c, "bad part"))?;
        parts_obj.insert(d.clone(), json::parse(raw.as_bytes()).map_err(|_| Error::new(PROVENANCE, "bad part"))?);
    }
    let (mut list, mut names, mut total) = (Vec::with_capacity(entries.len()), BTreeSet::new(), 0);
    for (m, note, prov) in entries {
        req(!m.name.is_empty() && names.insert(m.name.as_str()), FORMAT, "bad or duplicate name")?;
        total += m.letters.len();
        req(m.letters.len() <= MAX_LETTERS && total <= MAX_TOTAL_LETTERS, SIZE, "letter limit")?;
        collect_parts(&provenance::read(prov.as_bytes()).map_err(|c| Error::new(c, "bad block"))?, parts)?;
        let Value::Object(mut p) = m.to_payload() else { unreachable!() };
        let mid = p.remove("identity").unwrap();
        p.retain(|k, _| k != "source" && k != "start");
        p.extend([("note".into(), s(&note.note)), ("tile".into(), note.tile.map_or(Value::Null, Tile::to_json))]);
        let pv = json::parse(prov.as_bytes()).map_err(|_| Error::new(PROVENANCE, "bad block"))?;
        let mut r = BTreeMap::from([("format".into(), s("c600-macro")), ("identity".into(), mid)]);
        r.extend([("payload".into(), Value::Object(p)), ("provenance".into(), pv), ("version".into(), Value::Int(1))]);
        list.push(Value::Object(r));
    }
    let pl = json::object([("entries", Value::Array(list)), ("parts", Value::Object(parts_obj))]);
    let mut set = BTreeMap::from([("format".into(), s(FORMAT_SET)), ("identity".into(), identity_json(id))]);
    set.extend([("payload".into(), pl), ("provenance".into(), Value::Null), ("version".into(), Value::Int(1))]);
    let raw = provenance::parse(Value::Object(set).canonical().as_bytes()).ok_or_else(|| Error::new(FORMAT, "bad"))?;
    let bytes = write_record(&raw).map_err(|r| Error::new(r.code, r.to_string()))?;
    req(bytes.len() <= MAX_BYTES, SIZE, "macro set exceeds byte limit")?;
    Ok(bytes)
}

/// Validates a `.c600macros` file against `kernel` and `snap`, computing effects locally and reporting every entry.
pub fn check(file: &str, bytes: &[u8], kernel: &Kernel, snap: &MacroSnap) -> (Value, Result<MacroImportPlan, Error>) {
    let (sha, full_id) = (sha256_hex(bytes), kernel.identity());
    let ans = |macros: Vec<Value>, probs: Vec<Value>| {
        let mut m = BTreeMap::from([
            ("file".into(), s(file)),
            ("format".into(), s(FORMAT_SET)),
            ("library".into(), s(&snap.1)),
        ]);
        m.extend([("macros".into(), Value::Array(macros)), ("passed".into(), Value::Bool(probs.is_empty()))]);
        m.extend([("problems".into(), Value::Array(probs)), ("sha256".into(), s(&sha))]);
        Value::Object(m)
    };
    let (raw_entries, parts) = match (|| -> Result<(Vec<Value>, BTreeMap<String, String>), Error> {
        req(file.ends_with(MACRO_SET_SUFFIX), FORMAT, "not a `.c600macros` file")?;
        req(bytes.len() <= MAX_BYTES, SIZE, "file exceeds byte limit")?;
        let rec = read_record(bytes, FORMAT_SET).map_err(|r| Error::new(r.code, r.to_string()))?;
        req(matches!(rec, Read::Active(_)), VERSION, "unsupported version")?;
        let root = json::parse(bytes).map_err(|_| Error::new(FORMAT, "bad JSON"))?;
        req(root.get("identity").and_then(identity_from_json).as_ref() == Some(&full_id), IDENTITY, "another model")?;
        let p = obj(root.get("payload").unwrap_or(&Value::Null), &["entries", "parts"])?;
        let es = p["entries"].as_array().ok_or_else(|| Error::new(FORMAT, "bad entries"))?;
        let ps = p["parts"].as_object().ok_or_else(|| Error::new(FORMAT, "bad parts"))?;
        req(es.len() <= MAX_ENTRIES && ps.len() <= MAX_BLOCKS, SIZE, "entry or part limit")?;
        let mut parts = BTreeMap::new();
        for (k, v) in ps {
            let raw = format!("{}\n", v.canonical());
            provenance::read(raw.as_bytes()).map_err(|c| Error::new(c, "bad part"))?;
            req(sha256_hex(raw.as_bytes()) == *k, DIGEST, "part digest mismatch")?;
            parts.insert(k.clone(), raw);
        }
        Ok((es.to_vec(), parts))
    })() {
        Ok(ok) => ok,
        Err(e) => {
            let p = json::object([("at", s(file)), ("code", s(e.code)), ("message", s(&e.detail))]);
            return (ans(vec![], vec![p]), Err(e));
        }
    };
    let (mut rows, mut probs, mut entries, mut seen, mut total) = (vec![], vec![], vec![], BTreeSet::new(), 0);
    let (mut plan_parts, mut first_err) = (parts.clone(), None);
    for (i, entry) in raw_entries.iter().enumerate() {
        let hint = entry.get("payload").and_then(|p| p.get("name")).and_then(Value::as_str).unwrap_or("");
        let at = if hint.is_empty() { format!("entries[{i}]") } else { hint.to_owned() };
        match check_entry(entry, (&sha, kernel, &full_id, snap, &parts), (&mut seen, &mut total)) {
            Ok((row, built, needed, orig_sha, orig_raw)) => {
                plan_parts.entry(orig_sha).or_insert(orig_raw);
                rows.push(row);
                entries.push((built, needed));
            }
            Err(e) => {
                first_err.get_or_insert_with(|| e.clone());
                let p = json::object([("code", s(e.code)), ("message", s(&e.detail))]);
                probs.push(json::object([("at", s(&at)), ("code", s(e.code)), ("message", s(&e.detail))]));
                rows.push(json::object([("action", s("damaged")), ("name", s(&at)), ("problem", p)]));
            }
        }
    }
    let checked = CheckedFile { file: file.to_owned(), sha256: sha.clone() };
    let ok = Ok((checked, snap.1.clone(), full_id, snap.0.as_ref().map(|(id, _)| id.clone()), entries, plan_parts));
    (ans(rows, probs), first_err.map_or(ok, Err))
}

type Ctx<'a> = (&'a str, &'a Kernel, &'a IdentityBlock, &'a MacroSnap, &'a BTreeMap<String, String>);
type EntryOut = (Value, MacroEntry, Vec<String>, String, String);

fn check_entry(
    entry: &Value,
    (file_sha, kernel, full_id, snap, parts): Ctx<'_>,
    (seen, total): (&mut BTreeSet<String>, &mut usize),
) -> Result<EntryOut, Error> {
    let fmt = |m: &str| Error::new(FORMAT, m);
    let e = obj(entry, &["format", "identity", "payload", "provenance", "version"])?;
    req(e["format"].as_str() == Some("c600-macro"), FORMAT, "bad format")?;
    req(e["version"].as_i64() == Some(1), VERSION, "unsupported version")?;
    let p = obj(&e["payload"], &["alphabet", "keys", "length", "letters", "literal", "name", "note", "tile"])?;
    let name = p["name"].as_str().filter(|n| !n.is_empty()).ok_or_else(|| fmt("bad name"))?;
    req(seen.insert(name.to_owned()), FORMAT, "duplicate macro name")?;
    let len = p["length"].as_i64().and_then(|n| usize::try_from(n).ok()).ok_or_else(|| fmt("bad length"))?;
    *total += len;
    req(len <= MAX_LETTERS && *total <= MAX_TOTAL_LETTERS, SIZE, "letter limit")?;
    let note = p["note"].as_str().filter(|t| t.chars().count() <= NOTE_LENGTH).ok_or_else(|| fmt("bad note"))?;
    let tile = match &p["tile"] {
        Value::Null => None,
        t => {
            let t = obj(t, &["colour", "lit"])?;
            let (c, l) = t["colour"].as_i64().zip(t["lit"].as_i64()).ok_or_else(|| fmt("bad tile"))?;
            req((0..4).contains(&c) && (0..16).contains(&l), FORMAT, "bad tile")?;
            Some(Tile { lit: l as u8, colour: c as u8 })
        }
    };
    let alpha = match p["alphabet"].as_str() {
        Some("full") => Alphabet::Full,
        Some("menu") => Alphabet::Menu,
        _ => return Err(fmt("bad alphabet")),
    };
    let id = identity_from_json(&e["identity"]).ok_or_else(|| fmt("bad identity"))?;
    let id_ok = if alpha == Alphabet::Full { id == *full_id } else { snap.0.as_ref().map(|(m, _)| m) == Some(&id) };
    req(id_ok, IDENTITY, "wrong model or menu")?;
    let k = alpha.contracts();
    let want = json::object([("relation", s(&k.relation)), ("trace", s(&k.trace)), ("word", s(&k.word))]);
    req(p["keys"] == want, cmd_code::KEY_CONTRACT_MISMATCH, "key contract mismatch")?;
    let raw_l = p["letters"].as_array().filter(|a| a.len() == len).ok_or_else(|| fmt("bad letters"))?;
    let letters: Vec<i64> = raw_l.iter().map(Value::as_i64).collect::<Option<_>>().ok_or_else(|| fmt("bad letter"))?;
    let lit = literal_digest(alpha, &letters);
    req(p["literal"].as_str() == Some(&lit), DIGEST, "literal digest mismatch")?;
    let mut m_obj = p.clone();
    m_obj.retain(|k, _| k != "note" && k != "tile");
    m_obj.extend([("identity".into(), e["identity"].clone()), ("source".into(), Value::Null), ("start".into(), s(""))]);
    let mac = Macro::read(&Value::Object(m_obj)).map_err(fmt)?;
    let effect = if alpha == Alphabet::Full {
        let ef = kernel.effect(&kernel.word(&mac.letters)?).map_err(|e| fmt(&e.to_string()))?;
        let sup = Value::Array(ef.support.iter().map(|r| Value::Int(r.orbit as i64)).collect());
        let (mp, ms) = (Value::Int(ef.moved_pieces as i64), Value::Int(ef.moved_stickers() as i64));
        let mut m = BTreeMap::from([("moved_pieces".into(), mp), ("moved_stickers".into(), ms)]);
        m.extend([("net_sha256".into(), s(&ef.net_sha256)), ("support".into(), sup)]);
        Value::Object(m)
    } else {
        let items = snap.0.as_ref().map_or(0, |(_, n)| *n).min(MENU_ITEMS);
        req(mac.letters.iter().all(|&c| (c as usize % MENU_ITEMS) < items), FORMAT, "bad menu letter")?;
        Value::Null
    };
    req(!matches!(e["provenance"], Value::Null), PROVENANCE, "no provenance")?;
    let orig_raw = format!("{}\n", e["provenance"].canonical());
    let prov = provenance::read(orig_raw.as_bytes()).map_err(|c| Error::new(c, "bad block"))?;
    let (mut needed, prog) = collect_parts(&prov, parts)?;
    let orig_sha = sha256_hex(orig_raw.as_bytes());
    let import_block = wrap_import(&prov, &orig_sha, file_sha)?;
    needed.push(orig_sha.clone());
    let label = json::parse(assistance::label(orig_raw.as_bytes(), parts).as_bytes()).unwrap_or(Value::Null);
    let own = label.get("classes").and_then(Value::as_array) == Some(&[s("own")][..]);
    let who = match (prog, field::producer(&prov), field::author(&prov)) {
        (true, _, _) => "program",
        (_, "import", _) => "imported",
        (_, "manual", "own") if own => "own",
        _ => "unknown",
    };
    let action = match snap.2.get(name) {
        None => "new",
        Some(v) if v.as_ref() == Some(&(alpha, id.clone(), lit.clone())) => "same",
        Some(_) => "conflict",
    };
    let mut row = BTreeMap::from([("action".into(), s(action)), ("alphabet".into(), s(alpha.name()))]);
    row.extend([("effect".into(), effect), ("literal".into(), s(&lit)), ("name".into(), s(name))]);
    row.extend([("note".into(), s(note)), ("problem".into(), Value::Null), ("provenance".into(), label)]);
    row.extend([("tile".into(), tile.map_or(Value::Null, Tile::to_json)), ("turns".into(), Value::Int(len as i64))]);
    row.insert("who".into(), s(who));
    Ok((Value::Object(row), (mac, MacroNote { tile, note: note.into() }, import_block), needed, orig_sha, orig_raw))
}
