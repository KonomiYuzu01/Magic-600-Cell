//! P6 stores a 4 MiB window and reads one more 1 MiB line on reopening.
//! This is a portability filter, never an attribution lookup. Only P6's
//! recall_handed_out interprets words, in the original order, on opening.
use super::*;

const LINE: usize = 1 << 20;
pub(super) const LIMIT: usize = (4 << 20) + LINE;

fn portable(line: &[u8]) -> Option<()> {
    if line.len() + 2 > LINE {
        return None;
    }
    let v = json::parse(line).ok()?;
    if v.as_object()?.len() != 4 || v.get("v")? != &Value::Int(1) || v.canonical().as_bytes() != line {
        return None;
    }
    let block = v.get("block")?.as_str()?;
    let parsed = json::parse(block.as_bytes()).ok()?;
    if !inventory::portable(&parsed)
        || parsed.as_object().is_none()
        || c600_log::wire::json_bytes(&parsed).ok()? != block.as_bytes()
    {
        return None;
    }
    match v.get("document")? {
        Value::Null => (),
        Value::String(s) if inventory::leaf(s) == Some(s) => (),
        _ => return None,
    }
    v.get("words")?.as_array()?.iter().all(|w| w.as_str().is_some_and(object_name)).then_some(())
}

pub(super) fn filtered(bytes: &[u8], job: &Job<'_>) -> Result<(Vec<u8>, bool)> {
    let mut kept = vec![];
    let mut unknown = false;
    for line in bytes.split(|&b| b == b'\n').filter(|s| !s.is_empty()) {
        job.check()?;
        if portable(line).is_some() {
            if kept.len() + line.len() + 2 > LIMIT {
                return Err(Error::new(SIZE, "handed evidence limit"));
            }
            kept.push(b'\n');
            kept.extend_from_slice(line);
            kept.push(b'\n');
        } else {
            unknown = true;
        }
    }
    Ok((kept, unknown))
}
