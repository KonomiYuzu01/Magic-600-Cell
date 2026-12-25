//! Source linkage under EV1.10 and RM.10. A range is a half-open UTF-8 byte range on scalar boundaries, bound to the
//! digest of the producing source. Admission checks its bounds and boundaries against the pinned bytes; a malformed
//! range is `EV3:input.display_plan_invalid`. Navigation opens the producing version, never a nearby declaration in
//! newer source; applying a range to other source returns `EV3:stale.source_link` before any conversion.

use std::cell::Cell;
use std::collections::BTreeMap;
use std::sync::Arc;

use c600_digest::sha256_hex;

use crate::error::{codes, Error};
use crate::plan::SourceLink;

thread_local! {
    static ADMISSIONS: Cell<u64> = const { Cell::new(0) };
}

/// How often this thread has admitted a pinned source, which hashes and decodes its bytes.
pub fn admissions() -> u64 {
    ADMISSIONS.with(Cell::get)
}

/// One range in the three host units of EV1.10: UTF-8 bytes, UTF-16 code units and Unicode scalars.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct HostRange {
    pub utf8: (u64, u64),
    pub utf16: (u64, u64),
    pub scalar: (u64, u64),
}

/// Where a followed link leads.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Followed {
    /// The range in the producing version, with the selected text.
    Range { digest: String, range: HostRange, text: String },
    /// RM.10's `source_missing(reason)`, with the producing digest.
    Missing { digest: String, reason: String },
}

/// The UTF-16 and scalar offsets of a UTF-8 offset, or `None` off a scalar boundary or past the end.
pub fn boundary(source: &str, utf8: u64) -> Option<(u64, u64)> {
    let utf8 = usize::try_from(utf8).ok()?;
    if utf8 > source.len() || !source.is_char_boundary(utf8) {
        return None;
    }
    let prefix = &source[..utf8];
    Some((prefix.encode_utf16().count() as u64, prefix.chars().count() as u64))
}

/// Converts a range of `bytes` to host units, checking EV1.10's rules: valid UTF-8, `start <= end <= len` and both
/// ends on scalar boundaries.
pub fn convert(bytes: &[u8], start: u64, end: u64) -> Result<HostRange, Error> {
    let source = decode(bytes)?;
    in_source(source, start, end)?;
    let at = |utf8| boundary(source, utf8).expect("a scalar boundary of the source");
    let (from, to) = (at(start), at(end));
    Ok(HostRange { utf8: (start, end), utf16: (from.0, to.0), scalar: (from.1, to.1) })
}

fn decode(bytes: &[u8]) -> Result<&str, Error> {
    std::str::from_utf8(bytes).map_err(|_| Error::invalid("the pinned source is not UTF-8"))
}

/// EV1.10's rules for a range of a decoded source, without reading the source.
fn in_source(source: &str, start: u64, end: u64) -> Result<(), Error> {
    if start > end {
        return Err(Error::invalid(format!("source range [{start},{end}) is reversed")));
    }
    if ![start, end].iter().all(|&at| usize::try_from(at).is_ok_and(|at| source.is_char_boundary(at))) {
        return Err(Error::invalid(format!("source range [{start},{end}) is out of bounds or splits a scalar")));
    }
    Ok(())
}

/// The pinned sources of one publication. Each is admitted once, when it is first asked for: its bytes are hashed and
/// decoded, and every link that names it is checked against that result.
pub struct Pinned<'a> {
    bytes: &'a BTreeMap<String, Arc<Vec<u8>>>,
    admitted: BTreeMap<&'a str, Admitted<'a>>,
}

/// What a source's admission found: whether its bytes have the digest they are pinned under, and their text.
struct Admitted<'a> {
    matches: bool,
    text: Result<&'a str, Error>,
}

impl<'a> Pinned<'a> {
    pub fn new(bytes: &'a BTreeMap<String, Arc<Vec<u8>>>) -> Pinned<'a> {
        Pinned { bytes, admitted: BTreeMap::new() }
    }

    /// The check of the bytes pinned under `digest`, whether or not a link names them.
    pub fn admit_bytes(&mut self, digest: &str) -> Result<(), Error> {
        self.matching(digest).map(|_| ())
    }

    fn matching(&mut self, digest: &str) -> Result<&Admitted<'a>, Error> {
        let (digest, bytes) = self
            .bytes
            .get_key_value(digest)
            .ok_or_else(|| Error::invalid(format!("source range names {digest}, which has no pinned bytes")))?;
        let source = self.admitted.entry(digest).or_insert_with(|| {
            ADMISSIONS.with(|c| c.set(c.get() + 1));
            Admitted { matches: sha256_hex(bytes) == *digest, text: decode(bytes) }
        });
        if !source.matches {
            return Err(Error::invalid("pinned source bytes do not match their digest"));
        }
        Ok(source)
    }

    /// Admission's check of one link (RM.10): a present range names pinned bytes with its digest and lies on scalar
    /// boundaries; missing source names its producing digest and a reason.
    pub fn admit(&mut self, link: &SourceLink) -> Result<(), Error> {
        match link {
            SourceLink::Range { digest, start, end } => {
                let text = self.matching(digest)?.text.clone()?;
                in_source(text, *start, *end)
            }
            SourceLink::Missing { digest, reason } => {
                if digest.is_empty() || reason.is_empty() {
                    return Err(Error::invalid("missing source must name its producing digest and a reason"));
                }
                Ok(())
            }
        }
    }
}

/// Navigation: opens the producing version that the publication pinned, whatever the newest source is (RM.10).
pub fn follow(link: &SourceLink, pinned: &BTreeMap<String, Arc<Vec<u8>>>) -> Result<Followed, Error> {
    match link {
        SourceLink::Range { digest, start, end } => {
            let bytes = pinned.get(digest).ok_or_else(|| Error::invalid("the pinned source is gone"))?;
            let range = convert(bytes, *start, *end)?;
            let text = String::from_utf8_lossy(&bytes[*start as usize..*end as usize]).into_owned();
            Ok(Followed::Range { digest: digest.clone(), range, text })
        }
        SourceLink::Missing { digest, reason } => {
            Ok(Followed::Missing { digest: digest.clone(), reason: reason.clone() })
        }
    }
}

/// A source action against `current` source bytes: `EV3:stale.source_link` when they are not the producing version;
/// the host-unit conversion follows the digest check.
pub fn apply(link: &SourceLink, current: &[u8]) -> Result<HostRange, Error> {
    let digest = sha256_hex(current);
    if digest != link.digest() {
        return Err(Error::new(codes::STALE_SOURCE, "the source changed since this output was produced")
            .with("producing", link.digest())
            .with("current", digest));
    }
    match link {
        SourceLink::Range { start, end, .. } => convert(current, *start, *end),
        SourceLink::Missing { reason, .. } => Err(Error::invalid(format!("no range: source missing ({reason})"))),
    }
}
