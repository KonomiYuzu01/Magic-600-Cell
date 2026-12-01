use c600_kernel::json::{self, Value as Json};
use c600_migrate::sqlite::{Database, SqliteError, Value};
use std::fs;
use std::path::Path;

const PAGE_SIZE: usize = 512;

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
    for name in [
        "plain",
        "overflow",
        "interior",
        "wal-only",
        "wal-torn",
        "wal-bad-checksum",
        "wal-uncommitted",
        "wal-big-endian",
        "wal-mixed",
    ] {
        let fixture = Fixture::load(name);
        let db = fixture.open().unwrap_or_else(|error| panic!("{name}: {error}"));
        compare(name, &db, &fixture.expected);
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

#[test]
fn wal_salt_mismatch_discards_frame_and_suffix() {
    let mut fixture = Fixture::load("wal-only");
    let wal = fixture.wal.as_mut().unwrap();
    let frame = wal.len() - 2 * (PAGE_SIZE + 24);
    assert_eq!(&wal[frame + 4..frame + 8], &[0; 4]);
    wal[frame + 8] ^= 1;
    let retained = Fixture::load("wal-torn");
    compare("WAL salt mismatch", &fixture.open().unwrap(), &retained.expected);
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
