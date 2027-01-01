use c600_kernel::json::{self, Value as Json};
use c600_migrate::sqlite::{Database, SqliteError, Value};
use std::fs;
use std::path::Path;

const PAGE_SIZE: usize = 512;
const WAL_HEADER: usize = 32;
const FRAME_HEADER: usize = 24;
const FRAME_SIZE: usize = FRAME_HEADER + PAGE_SIZE;
const REUSED: &str = "Cycle or reused page in SQLite table or overflow chain";
const ROWID_RANGE: &str = "SQLite B-tree rowid out of order or outside its child range";
const CASES: [&str; 10] = [
    "plain",
    "overflow",
    "interior",
    "wal-only",
    "wal-torn",
    "wal-uncommitted",
    "wal-big-endian",
    "wal-mixed",
    "wal-rolled-back",
    "wal-restarted",
];

struct Fixture {
    main: Vec<u8>,
    wal: Option<Vec<u8>>,
    expected: Json,
}

impl Fixture {
    fn load(name: &str) -> Self {
        let dir = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/sqlite").join(name);
        Self {
            main: fs::read(dir.join("main.bin")).unwrap(),
            wal: name.starts_with("wal-").then(|| fs::read(dir.join("wal.bin")).unwrap()),
            expected: json::parse(&fs::read(dir.join("expected.json")).unwrap()).unwrap(),
        }
    }

    fn open(&self) -> Result<Database<'_>, SqliteError> {
        Database::open(&self.main, self.wal.as_deref())
    }
}

fn encoded(value: Value) -> Json {
    fn hex(bytes: &[u8]) -> Json {
        use std::fmt::Write;

        let mut text = String::with_capacity(2 * bytes.len());
        for byte in bytes {
            write!(&mut text, "{byte:02x}").unwrap();
        }
        Json::String(text)
    }

    match value {
        Value::Null => Json::Null,
        Value::Integer(value) => Json::Int(value),
        Value::Real(bytes) => json::object([("real", hex(&bytes))]),
        Value::Text(value) => Json::String(value),
        Value::Blob(bytes) => json::object([("blob", hex(&bytes))]),
    }
}

fn compare(name: &str, db: &Database<'_>, expected: &Json) {
    let entries = db.tables().unwrap_or_else(|error| panic!("{name} schema: {error}"));
    let mut schema = Vec::new();
    let mut tables = std::collections::BTreeMap::new();
    for entry in entries {
        if entry.kind == "table" {
            let rows = db.rows(&entry.name).unwrap_or_else(|error| panic!("{name} table {}: {error}", entry.name));
            let rows = rows
                .into_iter()
                .map(|row| {
                    Json::Array(
                        std::iter::once(Json::Int(row.rowid)).chain(row.values.into_iter().map(encoded)).collect(),
                    )
                })
                .collect();
            tables.insert(entry.name.clone(), Json::Array(rows));
        }
        schema.push(Json::Array(vec![
            Json::String(entry.kind),
            Json::String(entry.name),
            Json::String(entry.table_name),
            entry.root_page.map_or(Json::Null, |page| Json::Int(i64::from(page))),
            entry.sql.map_or(Json::Null, Json::String),
        ]));
    }
    assert_eq!(Some(&Json::Array(schema)), expected.get("schema"), "{name} schema");
    assert_eq!(Some(&Json::Object(tables)), expected.get("rows"), "{name} rows");
}

#[test]
fn fixtures_match_pythons_sqlite() {
    for name in CASES {
        let fixture = Fixture::load(name);
        let db = fixture.open().unwrap_or_else(|error| panic!("{name}: {error}"));
        compare(name, &db, &fixture.expected);
    }
}

#[test]
fn i0_committed_legacy_databases_open() {
    // A `<name>-wal.bin` file is the WAL of `<name>.bin`, never a main database: open each pair together, so a real
    // SQLite WAL also meets the page-one size rule.
    let directory = Path::new(env!("CARGO_MANIFEST_DIR")).join("fixtures/legacy");
    for entry in fs::read_dir(&directory).unwrap() {
        let path = entry.unwrap().path();
        let Some(stem) = path.file_name().and_then(|name| name.to_str()).and_then(|name| name.strip_suffix(".bin"))
        else {
            continue;
        };
        if stem.ends_with("-wal") {
            continue;
        }
        let main = fs::read(&path).unwrap();
        let wal = fs::read(directory.join(format!("{stem}-wal.bin"))).ok();
        assert!(Database::open(&main, wal.as_deref()).is_ok(), "{}", path.display());
    }
}

#[test]
fn rejects_bad_main_magic() {
    let mut fixture = Fixture::load("plain");
    fixture.main[0] ^= 1;
    assert_eq!(fixture.open().err(), Some(SqliteError("Bad SQLite database magic")));
}

#[test]
fn rejects_bad_page_size() {
    let mut fixture = Fixture::load("plain");
    fixture.main[16..18].copy_from_slice(&768u16.to_be_bytes());
    assert_eq!(fixture.open().err(), Some(SqliteError("Invalid SQLite page size")));
}

#[test]
fn rejects_utf16() {
    let mut fixture = Fixture::load("plain");
    fixture.main[56..60].copy_from_slice(&2u32.to_be_bytes());
    assert_eq!(fixture.open().err(), Some(SqliteError("Unsupported SQLite text encoding (expected UTF-8)")));
}

fn root_page(fixture: &Fixture, name: &str) -> u32 {
    fixture.open().unwrap().tables().unwrap().into_iter().find(|table| table.name == name).unwrap().root_page.unwrap()
}

fn page_offset(page: u32) -> usize {
    (page as usize - 1) * PAGE_SIZE
}

#[test]
fn rejects_overflow_cycle() {
    let mut fixture = Fixture::load("overflow");
    let leaf = page_offset(root_page(&fixture, "snapshots"));
    assert_eq!(&fixture.main[leaf + 3..leaf + 5], &[0, 1]);
    // The only cell was inserted into an empty page, so its overflow pointer ends the page.
    let end = leaf + PAGE_SIZE;
    let first = u32::from_be_bytes(fixture.main[end - 4..end].try_into().unwrap());
    let overflow = page_offset(first);
    assert_ne!(&fixture.main[overflow..overflow + 4], &[0; 4]);
    fixture.main[overflow..overflow + 4].copy_from_slice(&first.to_be_bytes());
    let error = fixture.open().unwrap().rows("snapshots").unwrap_err();
    assert_eq!(error, SqliteError("Cycle or reused page in SQLite table or overflow chain"));
}

#[test]
fn lists_indexes_and_refuses_index_btrees() {
    let mut fixture = Fixture::load("plain");
    let root = page_offset(root_page(&fixture, "meta"));
    let index = page_offset(root_page(&fixture, "sqlite_autoindex_meta_1"));
    let db = fixture.open().unwrap();
    assert_eq!(db.rows("sqlite_autoindex_meta_1").unwrap_err(), SqliteError("SQLite indexes are unsupported"));
    fixture.main.copy_within(index..index + PAGE_SIZE, root);
    let error = fixture.open().unwrap().rows("meta").unwrap_err();
    assert_eq!(error, SqliteError("SQLite index B-trees and WITHOUT ROWID tables are unsupported"));
}

#[test]
fn rejects_child_page_past_end() {
    let mut fixture = Fixture::load("interior");
    let root = page_offset(root_page(&fixture, "samples"));
    assert_eq!(fixture.main[root], 0x05);
    let beyond = (fixture.main.len() / PAGE_SIZE + 1) as u32;
    fixture.main[root + 8..root + 12].copy_from_slice(&beyond.to_be_bytes());
    assert_eq!(fixture.open().unwrap().rows("samples").unwrap_err(), SqliteError("SQLite page number out of range"));
}

#[test]
fn rejects_btree_cycle() {
    let mut fixture = Fixture::load("interior");
    let page = root_page(&fixture, "samples");
    let root = page_offset(page);
    fixture.main[root + 8..root + 12].copy_from_slice(&page.to_be_bytes());
    let error = fixture.open().unwrap().rows("samples").unwrap_err();
    assert_eq!(error, SqliteError("Cycle or reused page in SQLite table or overflow chain"));
}

const LATER_COMMIT: SqliteError = SqliteError("Damaged SQLite WAL frame before a later commit");

/// SQLite ends its reading at a damaged frame and says nothing of the commits behind it, as `expected.json` shows for two of
/// them. An import that did the same would leave turns out in silence.
#[test]
fn a_damaged_frame_before_a_later_commit_is_refused() {
    assert_eq!(Fixture::load("wal-bad-checksum").open().err(), Some(LATER_COMMIT));
    let whole = Fixture::load("wal-only");
    let wal = whole.wal.as_ref().unwrap();
    // The last commit has more than one frame, and its mark is in the last.
    let frame = wal.len() - 2 * FRAME_SIZE;
    assert_eq!(&wal[frame + 4..frame + 8], &[0; 4]);
    for (what, at) in [("page number", 3), ("salt", 8), ("checksum", 16), ("page", FRAME_HEADER + 100)] {
        let mut wal = wal.clone();
        wal[frame + at] ^= if what == "page number" { wal[frame + at] } else { 1 };
        let fixture = Fixture { main: whole.main.clone(), wal: Some(wal), expected: Json::Null };
        assert_eq!(fixture.open().err(), Some(LATER_COMMIT), "{what}");
    }
}

/// The last frame alone may be one that was being written when the machine stopped, so it is left out as SQLite does.
#[test]
fn a_damaged_last_frame_ends_the_log() {
    let mut fixture = Fixture::load("wal-only");
    let wal = fixture.wal.as_mut().unwrap();
    let last = wal.len() - FRAME_SIZE;
    wal[last + 8] ^= 1;
    compare("damaged last frame", &fixture.open().unwrap(), &Fixture::load("wal-torn").expected);
}

#[test]
fn rejects_bad_wal_header_checksum() {
    let mut fixture = Fixture::load("wal-only");
    fixture.wal.as_mut().unwrap()[24] ^= 1;
    assert_eq!(fixture.open().err(), Some(SqliteError("Bad SQLite WAL header checksum")));
}

#[test]
fn uses_actual_file_size_with_stale_header_page_count() {
    let mut fixture = Fixture::load("plain");
    fixture.main[28..32].copy_from_slice(&1u32.to_be_bytes());
    fixture.main[92] = fixture.main[24] ^ 1;
    let db = Database::open(&fixture.main, Some(&[])).unwrap();
    compare("stale main page count", &db, &fixture.expected);
}

#[test]
fn reads_maximum_page_size_and_empty_schema() {
    let mut main = Fixture::load("wal-only").main;
    main.resize(65_536, 0);
    main[16..18].copy_from_slice(&1u16.to_be_bytes());
    main[105..107].fill(0);
    let db = Database::open(&main, None).unwrap();
    assert!(db.tables().unwrap().is_empty());
}

fn cell_offset(main: &[u8], page: u32, cell: usize) -> usize {
    let start = page_offset(page);
    let header = start + if page == 1 { 100 } else { 0 };
    let pointers = header + if main[header] == 0x05 { 12 } else { 8 };
    let pointer = pointers + 2 * cell;
    start + usize::from(u16::from_be_bytes(main[pointer..pointer + 2].try_into().unwrap()))
}

fn assert_rows_refused(fixture: &Fixture, table: &str, reason: &'static str) {
    assert_eq!(fixture.open().unwrap().rows(table).unwrap_err(), SqliteError(reason));
}

#[test]
fn i0_reserved_bytes_are_excluded_from_the_usable_page() {
    let mut fixture = Fixture::load("wal-only");
    fixture.main[20] = 32;
    fixture.main[105..107].copy_from_slice(&480u16.to_be_bytes());
    fixture.main[480..].fill(0xa5);
    let db = Database::open(&fixture.main, None).unwrap();
    assert!(db.tables().unwrap().is_empty());
    assert_eq!(db.image(), fixture.main);
}

#[test]
fn i0_usable_size_below_480_is_refused() {
    let mut fixture = Fixture::load("plain");
    fixture.main[20] = 33;
    assert_eq!(fixture.open().err(), Some(SqliteError("SQLite usable page size is too small")));
}

#[test]
fn i0_unsupported_payload_fractions_are_refused() {
    for offset in 21..=23 {
        let mut fixture = Fixture::load("plain");
        fixture.main[offset] ^= 1;
        assert_eq!(fixture.open().err(), Some(SqliteError("Unsupported SQLite payload fractions")), "byte {offset}");
    }
}

#[test]
fn i0_unsupported_read_and_write_versions_are_refused() {
    for offset in [18, 19] {
        let mut fixture = Fixture::load("plain");
        fixture.main[offset] = 3;
        assert_eq!(
            fixture.open().err(),
            Some(SqliteError("Unsupported SQLite read or write format version")),
            "byte {offset}",
        );
    }
}

#[test]
fn i0_schema_format_above_four_is_refused() {
    let mut fixture = Fixture::load("plain");
    fixture.main[44..48].copy_from_slice(&5u32.to_be_bytes());
    assert_eq!(fixture.open().err(), Some(SqliteError("Unsupported SQLite schema format version")));
}

#[test]
fn i0_reserved_record_serial_types_are_refused() {
    for serial in [10, 11] {
        let mut fixture = Fixture::load("plain");
        let cell = cell_offset(&fixture.main, root_page(&fixture, "meta"), 0);
        fixture.main[cell + 3] = serial;
        assert_rows_refused(&fixture, "meta", "Reserved SQLite record serial type");
    }
}

#[test]
fn i0_invalid_utf8_in_a_record_is_refused() {
    let mut fixture = Fixture::load("plain");
    let cell = cell_offset(&fixture.main, root_page(&fixture, "meta"), 0);
    assert_eq!(&fixture.main[cell + 5..cell + 10], b"model");
    fixture.main[cell + 5] = 0xff;
    assert_rows_refused(&fixture, "meta", "Invalid UTF-8 in SQLite record");
}

#[test]
fn i0_trailing_record_bytes_are_refused() {
    let mut fixture = Fixture::load("plain");
    let cell = cell_offset(&fixture.main, root_page(&fixture, "meta"), 0);
    fixture.main[cell + 3] -= 2; // Shorten the first text value by one byte.
    assert_rows_refused(&fixture, "meta", "Trailing bytes in SQLite record");
}

#[test]
fn i0_bad_record_header_size_is_refused() {
    let mut fixture = Fixture::load("plain");
    let cell = cell_offset(&fixture.main, root_page(&fixture, "meta"), 0);
    fixture.main[cell + 2] = 0;
    assert_rows_refused(&fixture, "meta", "Invalid SQLite record header size");
}

#[test]
fn i0_negative_integers_of_every_width_and_integer_constants_are_read() {
    let fixture = Fixture::load("interior");
    let rows = fixture.open().unwrap().rows("samples").unwrap();
    let integers = [0, 1, -43, -300, -100_000, -10_000_000, -4_000_000_000, i64::MIN];
    for (row, value) in rows[1..9].iter().zip(integers) {
        assert_eq!(row.values[0], Value::Integer(value), "rowid {}", row.rowid);
    }
}

#[test]
fn i0_negative_nine_byte_varint_rowid_is_read() {
    let fixture = Fixture::load("interior");
    let rows = fixture.open().unwrap().rows("samples").unwrap();
    assert_eq!(rows[0].rowid, i64::MIN);
    assert_eq!(rows[1].rowid, -84);
    assert_eq!(rows.last().unwrap().rowid, i64::MAX);
}

#[test]
fn i0_out_of_order_rowids_are_refused() {
    let mut fixture = Fixture::load("plain");
    let page = root_page(&fixture, "meta");
    let second = cell_offset(&fixture.main, page, 1);
    fixture.main[second + 1] = 1; // Same rowid as the first cell.
    assert_rows_refused(&fixture, "meta", ROWID_RANGE);
}

#[test]
fn i0_rowid_outside_its_child_range_is_refused() {
    let mut fixture = Fixture::load("interior");
    let root = root_page(&fixture, "samples");
    let separator = cell_offset(&fixture.main, root, 0) + 4;
    assert_eq!(fixture.main[separator + 8], 0xe8);
    fixture.main[separator + 8] -= 1;
    assert_rows_refused(&fixture, "samples", ROWID_RANGE);
}

#[test]
fn i0_overlapping_cells_are_refused() {
    let mut fixture = Fixture::load("plain");
    let root = root_page(&fixture, "meta");
    let first = cell_offset(&fixture.main, root, 0);
    let second = first + 5;
    // A cell with rowid 2 begins inside the first cell's text.
    fixture.main[second..second + 4].copy_from_slice(&[1, 2, 1, 0]);
    let second_pointer = page_offset(root) + 10;
    fixture.main[second_pointer..second_pointer + 2].copy_from_slice(&((second % PAGE_SIZE) as u16).to_be_bytes());
    assert_rows_refused(&fixture, "meta", "Overlapping SQLite B-tree cells");
}

#[test]
fn i0_bad_cell_area_or_pointer_is_refused() {
    for (offset, reason) in [(5, "Invalid SQLite B-tree cell area"), (8, "Invalid SQLite B-tree cell pointer")] {
        let mut fixture = Fixture::load("plain");
        let root = page_offset(root_page(&fixture, "meta"));
        fixture.main[root + offset..root + offset + 2].copy_from_slice(&1u16.to_be_bytes());
        assert_rows_refused(&fixture, "meta", reason);
    }
}

#[test]
fn i0_overflow_chain_past_its_payload_is_refused() {
    let mut fixture = Fixture::load("overflow");
    let end = page_offset(root_page(&fixture, "snapshots")) + PAGE_SIZE;
    let first = u32::from_be_bytes(fixture.main[end - 4..end].try_into().unwrap());
    let mut next = first;
    loop {
        let offset = page_offset(next);
        next = u32::from_be_bytes(fixture.main[offset..offset + 4].try_into().unwrap());
        if next == 0 {
            fixture.main[offset..offset + 4].copy_from_slice(&first.to_be_bytes());
            break;
        }
    }
    assert_rows_refused(&fixture, "snapshots", "SQLite overflow chain continues past its payload");
}

// The first schema child contains meta, whose root page uses a one-byte integer.
fn meta_schema_cell(main: &[u8]) -> usize {
    let branch = cell_offset(main, 1, 0);
    let child = u32::from_be_bytes(main[branch..branch + 4].try_into().unwrap());
    let cell = cell_offset(main, child, 0);
    assert_eq!(&main[cell + 9..cell + 23], b"tablemetameta\x02");
    cell
}

#[test]
fn i0_zero_or_null_rootpage_is_refused_as_a_virtual_table() {
    for null in [false, true] {
        let mut fixture = Fixture::load("plain");
        let cell = meta_schema_cell(&fixture.main);
        let rootpage = cell + 22;
        if null {
            let end = cell + 2 + usize::from(fixture.main[cell]);
            fixture.main.copy_within(rootpage + 1..end, rootpage);
            fixture.main[cell] -= 1;
            fixture.main[cell + 6] = 0;
        } else {
            fixture.main[rootpage] = 0;
        }
        let db = fixture.open().unwrap();
        assert_eq!(db.tables().unwrap()[0].root_page, if null { None } else { Some(0) });
        assert_eq!(db.rows("meta").unwrap_err(), SqliteError("SQLite virtual tables are unsupported"));
    }
}

#[test]
fn i0_views_are_refused() {
    let mut fixture = Fixture::load("plain");
    let cell = meta_schema_cell(&fixture.main);
    let end = cell + 2 + usize::from(fixture.main[cell]);
    fixture.main.copy_within(cell + 14..end, cell + 13);
    fixture.main[cell + 9..cell + 13].copy_from_slice(b"view");
    fixture.main[cell] -= 1;
    fixture.main[cell + 3] -= 2;
    assert_rows_refused(&fixture, "meta", "SQLite views are unsupported");
}

#[test]
fn i0_rootpage_one_on_a_table_is_refused() {
    let mut fixture = Fixture::load("plain");
    let cell = meta_schema_cell(&fixture.main);
    fixture.main[cell + 22] = 1;
    assert_rows_refused(&fixture, "meta", REUSED);
}

#[test]
fn i0_schema_pages_cannot_be_reused_as_table_children() {
    for child in [1u32, 5] {
        let mut fixture = Fixture::load("plain");
        let root = page_offset(root_page(&fixture, "events"));
        fixture.main[root..root + 12].copy_from_slice(&[0x05, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0]);
        fixture.main[root + 8..root + 12].copy_from_slice(&child.to_be_bytes());
        assert_rows_refused(&fixture, "events", REUSED);
    }
}

#[test]
fn i0_other_table_root_cannot_be_reused_as_a_child() {
    let mut fixture = Fixture::load("plain");
    let root = page_offset(root_page(&fixture, "events"));
    let child = root_page(&fixture, "meta");
    fixture.main[root..root + 12].copy_from_slice(&[0x05, 0, 0, 0, 0, 2, 0, 0, 0, 0, 0, 0]);
    fixture.main[root + 8..root + 12].copy_from_slice(&child.to_be_bytes());
    let db = fixture.open().unwrap();
    assert_eq!(db.rows("events").unwrap_err(), SqliteError(REUSED));
    assert_eq!(db.rows("meta").unwrap(), db.rows("meta").unwrap());
}

#[test]
fn i0_page_one_cannot_be_reused_as_overflow() {
    let mut fixture = Fixture::load("overflow");
    let end = page_offset(root_page(&fixture, "snapshots")) + PAGE_SIZE;
    fixture.main[end - 4..end].copy_from_slice(&1u32.to_be_bytes());
    assert_rows_refused(&fixture, "snapshots", REUSED);
}

#[test]
fn i0_overflow_pages_cannot_be_shared_by_tables() {
    let mut fixture = Fixture::load("overflow");
    let source = page_offset(root_page(&fixture, "snapshots"));
    let dest = page_offset(root_page(&fixture, "events"));
    fixture.main.copy_within(source..source + PAGE_SIZE, dest);
    let db = fixture.open().unwrap();
    let rows = db.rows("snapshots").unwrap();
    assert_eq!(db.rows("events").unwrap_err(), SqliteError(REUSED));
    assert_eq!(db.rows("snapshots").unwrap(), rows);
}

#[test]
fn i0_wal_magic_version_and_page_size_are_checked() {
    for (offset, reason) in [
        (0, "Bad SQLite WAL magic"),
        (4, "Unsupported SQLite WAL version"),
        (8, "SQLite WAL page size differs from the main file"),
    ] {
        let mut fixture = Fixture::load("wal-only");
        fixture.wal.as_mut().unwrap()[offset] ^= 1;
        assert_eq!(fixture.open().err(), Some(SqliteError(reason)));
    }
}

fn last_wal_page_one(wal: &mut [u8]) -> &mut [u8] {
    let frame = wal[WAL_HEADER..].chunks_exact_mut(FRAME_SIZE).rfind(|frame| frame[..4] == 1u32.to_be_bytes()).unwrap();
    &mut frame[FRAME_HEADER..]
}

fn rechecksum_wal(wal: &mut [u8]) {
    let checksum = |bytes: &[u8], state: &mut [u32; 2]| {
        for pair in bytes.chunks_exact(8) {
            let a = u32::from_le_bytes(pair[..4].try_into().unwrap());
            let b = u32::from_le_bytes(pair[4..].try_into().unwrap());
            state[0] = state[0].wrapping_add(a).wrapping_add(state[1]);
            state[1] = state[1].wrapping_add(b).wrapping_add(state[0]);
        }
    };
    assert_eq!(&wal[..4], &0x377f_0682u32.to_be_bytes());
    let mut state = [0, 0];
    checksum(&wal[..24], &mut state);
    for frame in wal[WAL_HEADER..].chunks_exact_mut(FRAME_SIZE) {
        checksum(&frame[..8], &mut state);
        checksum(&frame[FRAME_HEADER..], &mut state);
        frame[16..20].copy_from_slice(&state[0].to_be_bytes());
        frame[20..24].copy_from_slice(&state[1].to_be_bytes());
    }
}

#[test]
fn i0_committed_wal_page_one_cannot_change_layout() {
    let mut fixture = Fixture::load("wal-only");
    let wal = fixture.wal.as_mut().unwrap();
    last_wal_page_one(wal)[20] = 1; // Change the usable size without changing the WAL header.
    rechecksum_wal(wal);
    assert_eq!(fixture.open().err(), Some(SqliteError("SQLite WAL page one changes the page layout")));
}

#[test]
fn i0_refuses_wal_size_mismatches_with_page_one() {
    let error = SqliteError("SQLite WAL page count disagrees with the database header");

    // A committed WAL frame supplies page one here. Its valid in-header size must match the commit.
    let mut fixture = Fixture::load("wal-only");
    let wal = fixture.wal.as_mut().unwrap();
    let page_one = last_wal_page_one(wal);
    assert_eq!(&page_one[28..32], &8u32.to_be_bytes());
    page_one[28..32].copy_from_slice(&7u32.to_be_bytes());
    rechecksum_wal(wal);
    assert_eq!(fixture.open().err(), Some(error.clone()));

    let wal = fixture.wal.as_mut().unwrap();
    last_wal_page_one(wal)[92] ^= 1; // The size becomes advisory when the counters disagree.
    rechecksum_wal(wal);
    let image = fixture.open().unwrap().image();
    compare("stale WAL page count", &Database::open(&image, None).unwrap(), &fixture.expected);

    // With no WAL page one, the header in the main file still constrains the resulting image.
    let mut fixture = Fixture::load("wal-mixed");
    let wal = fixture.wal.as_mut().unwrap();
    let commit = wal[WAL_HEADER..].chunks_exact_mut(FRAME_SIZE).last().unwrap();
    assert_eq!(&commit[4..8], &8u32.to_be_bytes());
    commit[4..8].copy_from_slice(&7u32.to_be_bytes());
    rechecksum_wal(wal);
    assert_eq!(fixture.open().err(), Some(error));
}

#[test]
fn i0_wal_commit_can_shrink_the_database_image() {
    let mut fixture = Fixture::load("wal-only");
    // The WAL commits eight pages over a twelve-page main file.
    fixture.main = Fixture::load("overflow").main;
    let db = fixture.open().unwrap();
    let image = db.image();
    assert!(image.len() < fixture.main.len());
    assert_eq!(image.len(), Fixture::load("plain").main.len());
    compare("shrunk image", &Database::open(&image, None).unwrap(), &fixture.expected);
}

#[test]
fn i0_image_reopens_with_the_committed_tables_and_rows_of_every_fixture() {
    for name in CASES {
        let fixture = Fixture::load(name);
        let db = fixture.open().unwrap();
        let image = db.image();
        if fixture.wal.is_none() {
            assert_eq!(image, fixture.main, "{name} without a WAL");
        }
        let reopened = Database::open(&image, None).unwrap_or_else(|error| panic!("{name}: {error}"));
        let tables = db.tables().unwrap();
        assert_eq!(reopened.tables().unwrap(), tables, "{name} schema");
        for table in tables.iter().filter(|table| table.kind == "table") {
            assert_eq!(reopened.rows(&table.name).unwrap(), db.rows(&table.name).unwrap(), "{name} {}", table.name);
        }
    }
}
