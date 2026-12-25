//! The admission of pinned sources (RM.10): each distinct source of a publication is hashed and decoded once, however
//! many source map entries and nodes name it, and every link is still checked by itself, with the same refusals in the
//! same order.

mod common;

use std::collections::BTreeMap;
use std::sync::Arc;

use c600_digest::sha256_hex;
use c600_display::codes;
use c600_display::plan::*;
use c600_display::source::admissions;
use c600_display::validate::validate;

use common::*;

const NOT_UTF8: &[u8] = b"a\xffb";

fn range(digest: &str, start: u64, end: u64) -> SourceLink {
    SourceLink::Range { digest: digest.to_owned(), start, end }
}

/// A sheet whose instance `i + 1` links to `links[i]`; [`SOURCE`], [`EDITED`] and [`NOT_UTF8`] are pinned, and the map
/// names every linked source.
fn linked(links: &[SourceLink]) -> Publication {
    let mut publication = sheet(1, &revision(12), links.len() as u64);
    publication.sources = BTreeMap::from([pinned(SOURCE), pinned(EDITED)]);
    publication.sources.insert(sha256_hex(NOT_UTF8), Arc::new(NOT_UTF8.to_vec()));
    let map = &mut publication.maps[0];
    map.sources = links.iter().map(|link| link.digest().to_owned()).collect();
    for (id, link) in (1..).zip(links) {
        map.entries.get_mut(&InstanceId(id)).expect("an entry").source = link.clone();
    }
    publication
}

/// The node `id` of `publication`, whose source is `link`.
fn node(publication: &Publication, id: u64, link: SourceLink) -> ViewNode {
    ViewNode {
        node: NodeId(id),
        base: publication.base.clone(),
        kind: NodeKind::Object,
        content: Vec::new(),
        plans: Vec::new(),
        children: Vec::new(),
        source: Some(link),
        commands: Vec::new(),
        claims: Vec::new(),
    }
}

/// The summary of the refusal, which is `EV3:input.display_plan_invalid`.
fn refusal(publication: &Publication) -> String {
    let error = validate(publication, &context()).expect_err("the publication is refused");
    assert_eq!(error.code, codes::PLAN_INVALID, "{error:?}");
    error.summary
}

#[test]
fn each_distinct_source_is_admitted_once_however_many_entries_name_it() {
    let links: Vec<SourceLink> =
        (0..4096).map(|i| if i % 2 == 0 { range(SOURCE_DIGEST, 0, 1) } else { range(EDITED_DIGEST, 5, 6) }).collect();
    let mut publication = linked(&links);
    publication.sources.remove(&sha256_hex(NOT_UTF8));
    publication.nodes = (1..=3).map(|id| node(&publication, id, range(SOURCE_DIGEST, 1, 5))).collect();
    let before = admissions();
    let validated = validate(&publication, &context()).expect("every link is in range");
    assert_eq!(validated.counts["map_entries"], 4096);
    assert_eq!(admissions() - before, 2, "two distinct sources, named by 4,096 entries and 3 nodes");
}

/// A source that no link names needs its digest only, so one that is not UTF-8 is still accepted.
#[test]
fn an_unnamed_source_is_checked_against_its_digest_only() {
    validate(&linked(&[range(SOURCE_DIGEST, 0, 1)]), &context()).expect("the unnamed bytes match their digest");
    let mut forged = linked(&[range(SOURCE_DIGEST, 0, 1)]);
    forged.sources.insert(EDITED_DIGEST.to_owned(), Arc::new(b"other".to_vec()));
    assert_eq!(refusal(&forged), "pinned source bytes do not match their digest");
}

/// Every refusal of a link, after 63 entries of the same source that are in range: an entry's own range and digest are
/// checked although its source was admitted before.
#[test]
fn every_entry_keeps_its_own_refusal() {
    let unknown = sha256_hex(b"nowhere");
    let not_utf8 = sha256_hex(NOT_UTF8);
    for (link, summary) in [
        (range(SOURCE_DIGEST, 5, 1), "source range [5,1) is reversed".to_owned()),
        (range(SOURCE_DIGEST, 2, 5), "source range [2,5) is out of bounds or splits a scalar".to_owned()),
        (range(SOURCE_DIGEST, 1, 7), "source range [1,7) is out of bounds or splits a scalar".to_owned()),
        (
            range(SOURCE_DIGEST, 1, u64::MAX),
            format!("source range [1,{}) is out of bounds or splits a scalar", u64::MAX),
        ),
        (range(&unknown, 0, 1), format!("source range names {unknown}, which has no pinned bytes")),
        (range(&not_utf8, 0, 1), "the pinned source is not UTF-8".to_owned()),
        (
            SourceLink::Missing { digest: SOURCE_DIGEST.to_owned(), reason: String::new() },
            "missing source must name its producing digest and a reason".to_owned(),
        ),
    ] {
        let mut links = vec![range(SOURCE_DIGEST, 0, 1); 64];
        links[63] = link.clone();
        assert_eq!(refusal(&linked(&links)), summary);

        let mut on_a_node = linked(&links[..63]);
        on_a_node.nodes = vec![node(&on_a_node, 1, range(SOURCE_DIGEST, 0, 1)), node(&on_a_node, 2, link)];
        assert_eq!(refusal(&on_a_node), summary);
    }

    let mut unlisted = linked(&[range(SOURCE_DIGEST, 0, 1), range(EDITED_DIGEST, 0, 1)]);
    unlisted.maps[0].sources = vec![SOURCE_DIGEST.to_owned()];
    assert_eq!(refusal(&unlisted), "instance 2's source is not a producing source of the map");
}

/// The first refusal is the one reported: a node's before the pinned bytes' and those before an entry's; among the
/// entries the first one's; and of one link its digest's before its range's.
#[test]
fn the_refusals_keep_their_order() {
    let mut publication = linked(&[range(SOURCE_DIGEST, 0, 1), range(SOURCE_DIGEST, 5, 1), range(SOURCE_DIGEST, 2, 5)]);
    assert_eq!(refusal(&publication), "source range [5,1) is reversed");

    publication.sources.insert(SOURCE_DIGEST.to_owned(), Arc::new(b"other".to_vec()));
    assert_eq!(refusal(&publication), "pinned source bytes do not match their digest");

    publication.nodes = vec![node(&publication, 1, range(EDITED_DIGEST, 9, 9))];
    assert_eq!(refusal(&publication), "source range [9,9) is out of bounds or splits a scalar");

    publication.nodes = vec![node(&publication, 1, range(SOURCE_DIGEST, 9, 1))];
    assert_eq!(refusal(&publication), "pinned source bytes do not match their digest");
}
