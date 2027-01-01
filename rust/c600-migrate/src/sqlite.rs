//! A read-only reader of the SQLite 3 file format and its WAL, over the staged copy only (LP6, I0).
//!
//! The reader handles UTF-8 rowid tables and returns the values as stored in each record. It reads
//! the schema as data, leaving SQL interpretation and the 0.4 schema check to the caller.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::sync::Mutex;

const DATABASE_HEADER: usize = 100;
const WAL_HEADER: usize = 32;
const FRAME_HEADER: usize = 24;
const MISSING_PAGE: SqliteError = SqliteError("SQLite page is missing from the main file and committed WAL");
const REUSED_PAGE: SqliteError = SqliteError("Cycle or reused page in SQLite table or overflow chain");

/// A static reason why SQLite data was refused.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct SqliteError(pub &'static str);

impl fmt::Display for SqliteError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.0)
    }
}

impl std::error::Error for SqliteError {}

/// A commit mark of this WAL stands behind a frame that does not check. SQLite leaves out what is there and says nothing.
pub const LATER_COMMIT: SqliteError = SqliteError("Damaged SQLite WAL frame before a later commit");

/// An entry in `sqlite_schema`, including automatic indexes.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Table {
    /// The `type` column, for example `table` or `index`.
    pub kind: String,
    pub name: String,
    /// The `tbl_name` column.
    pub table_name: String,
    /// The `rootpage` column. SQLite uses zero or NULL for objects without a B-tree.
    pub root_page: Option<u32>,
    /// The SQL text as stored in SQLite, or NULL for an automatic index.
    pub sql: Option<String>,
}

/// A table record. A column declared `INTEGER PRIMARY KEY` is stored as NULL and takes its value from `rowid`.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Row {
    pub rowid: i64,
    pub values: Vec<Value>,
}

/// The storage class and bytes of a recorded value.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Value {
    Null,
    Integer(i64),
    /// The eight stored big-endian IEEE 754 binary64 bytes.
    Real([u8; 8]),
    Text(String),
    Blob(Vec<u8>),
}

/// The main file with an overlay from the last valid WAL commit, borrowing the staged bytes.
pub struct Database<'a> {
    main: &'a [u8],
    wal_pages: WalPages<'a>,
    page_size: usize,
    usable: usize,
    page_count: u32,
    has_commit: bool,
    // Each walked page belongs to the schema (owner 0) or to a specific schema entry.
    page_owners: Mutex<BTreeMap<u32, usize>>,
}

impl<'a> Database<'a> {
    /// Check the headers and locate the committed WAL pages. Tables are read on demand.
    /// A missing or empty WAL uses the main file. A partial or invalid frame ends WAL recovery, and with a commit behind it
    /// is refused as [`LATER_COMMIT`].
    pub fn open(main: &'a [u8], wal: Option<&'a [u8]>) -> Result<Self, SqliteError> {
        let (page_size, usable) = layout(main)?;
        if main.len() < page_size || main.len() % page_size != 0 {
            return Err(SqliteError("SQLite main file ends inside a page"));
        }
        let physical_pages =
            u32::try_from(main.len() / page_size).map_err(|_| SqliteError("Too many pages in SQLite main file"))?;
        let (commit, wal_pages) = match wal {
            Some(bytes) if !bytes.is_empty() => committed_pages(bytes, page_size)?,
            _ => (None, BTreeMap::new()),
        };
        let page_count = if let Some(count) = commit {
            count
        } else {
            let declared = header_page_count(main).unwrap_or(physical_pages);
            if declared > physical_pages {
                return Err(SqliteError("SQLite database size exceeds the main file"));
            }
            declared
        };

        let db = Self {
            main,
            wal_pages,
            page_size,
            usable,
            page_count,
            has_commit: commit.is_some(),
            page_owners: Mutex::default(),
        };
        let page_one = db.page(1)?;
        if let Some(page) = db.wal_pages.get(&1) {
            if layout(page)? != (page_size, usable) {
                return Err(SqliteError("SQLite WAL page one changes the page layout"));
            }
        }
        if db.has_commit && header_page_count(page_one).is_some_and(|declared| declared != page_count) {
            return Err(SqliteError("SQLite WAL page count disagrees with the database header"));
        }
        match be32(page_one, 56) {
            1 => {}
            // SQLite leaves the encoding unset before the first schema is written.
            0 if page_count == 1 && page_one[DATABASE_HEADER] == 0x0d && be16(page_one, DATABASE_HEADER + 3) == 0 => {}
            _ => return Err(SqliteError("Unsupported SQLite text encoding (expected UTF-8)")),
        }
        if be32(page_one, 44) > 4 {
            return Err(SqliteError("Unsupported SQLite schema format version"));
        }
        if page_count > physical_pages
            && db.wal_pages.range((physical_pages + 1)..).count() != (page_count - physical_pages) as usize
        {
            return Err(MISSING_PAGE);
        }
        Ok(db)
    }

    /// Return the complete main file with the last committed WAL transaction checkpointed.
    pub fn image(&self) -> Vec<u8> {
        if !self.has_commit {
            return self.main.to_vec();
        }
        let size = self.page_count as usize * self.page_size;
        let mut image = self.main[..self.main.len().min(size)].to_vec();
        image.resize(size, 0);
        for (&number, page) in &self.wal_pages {
            let start = (number - 1) as usize * self.page_size;
            image[start..start + self.page_size].copy_from_slice(page);
        }
        image
    }

    /// List the schema entries in schema rowid order, including index entries.
    pub fn tables(&self) -> Result<Vec<Table>, SqliteError> {
        let tables =
            self.table_rows(1, 0)?.into_iter().map(|row| schema_entry(row.values)).collect::<Result<Vec<_>, _>>()?;
        let mut owners = self.page_owners.lock().unwrap();
        for (index, table) in tables.iter().enumerate() {
            if let Some(root @ 2..) = table.root_page {
                owners.entry(root).or_insert(index + 1);
            }
        }
        Ok(tables)
    }

    /// Read a rowid table by its exact name in the schema and return its records in signed rowid order.
    pub fn rows(&self, table: &str) -> Result<Vec<Row>, SqliteError> {
        let (index, entry) = self
            .tables()?
            .into_iter()
            .enumerate()
            .find(|(_, entry)| entry.name == table && entry.kind != "trigger")
            .ok_or(SqliteError("SQLite table not found"))?;
        match entry.kind.as_str() {
            "table" => {}
            "index" => return Err(SqliteError("SQLite indexes are unsupported")),
            "view" => return Err(SqliteError("SQLite views are unsupported")),
            _ => return Err(SqliteError("Unsupported SQLite schema object type")),
        }
        let root = match entry.root_page {
            Some(root) if root != 0 => root,
            _ => return Err(SqliteError("SQLite virtual tables are unsupported")),
        };
        self.table_rows(root, index + 1)
    }

    fn page(&self, number: u32) -> Result<&'a [u8], SqliteError> {
        if number == 0 || number > self.page_count {
            return Err(SqliteError("SQLite page number out of range"));
        }
        let page = match self.wal_pages.get(&number) {
            Some(page) => page,
            None => self.main.chunks_exact(self.page_size).nth((number - 1) as usize).ok_or(MISSING_PAGE)?,
        };
        Ok(&page[..self.usable])
    }

    fn table_rows(&self, root: u32, owner: usize) -> Result<Vec<Row>, SqliteError> {
        // A separator is an inclusive upper bound on the rowids in its left child.
        struct Branch {
            page: u32,
            after: Option<i64>,
            through: Option<i64>,
        }

        let mut owners = self.page_owners.lock().unwrap();
        let mut visited = BTreeSet::new();
        let mut visit = |number| {
            let page = self.page(number)?;
            if owners.get(&number).is_some_and(|&previous| previous != owner) || !visited.insert(number) {
                return Err(REUSED_PAGE);
            }
            Ok(page)
        };
        let mut pending = vec![Branch { page: root, after: None, through: None }];
        let mut occupied = vec![false; self.usable];
        let mut rows = Vec::new();
        while let Some(branch) = pending.pop() {
            let page = visit(branch.page)?;
            let header = if branch.page == 1 { DATABASE_HEADER } else { 0 };
            let right = match page[header] {
                0x0d => None,
                0x05 => Some(be32(page, header + 8)),
                0x02 | 0x0a => {
                    return Err(SqliteError("SQLite index B-trees and WITHOUT ROWID tables are unsupported"))
                }
                _ => return Err(SqliteError("Unsupported SQLite B-tree page type")),
            };
            let start = header + if right.is_some() { 12 } else { 8 };
            let end = start + 2 * usize::from(be16(page, header + 3));
            let content = match be16(page, header + 5) {
                0 => 65_536,
                offset => usize::from(offset),
            };
            if end > content || content > page.len() {
                return Err(SqliteError("Invalid SQLite B-tree cell area"));
            }
            occupied[content..].fill(false);
            let first_child = pending.len();
            let mut after = branch.after;
            for pointer in page[start..end].chunks_exact(2) {
                let offset = usize::from(be16(pointer, 0));
                let mut cell = page
                    .get(offset..)
                    .filter(|_| offset >= content)
                    .ok_or(SqliteError("Invalid SQLite B-tree cell pointer"))?;
                let (child, payload_size) = if right.is_some() {
                    (Some(u32::from_be_bytes(take_array(&mut cell)?)), 0)
                } else {
                    (None, size_varint(&mut cell)?)
                };
                let rowid = varint(&mut cell)? as i64;
                if after.is_some_and(|lower| rowid <= lower) || branch.through.is_some_and(|upper| rowid > upper) {
                    return Err(SqliteError("SQLite B-tree rowid out of order or outside its child range"));
                }
                if let Some(child) = child {
                    claim_cell(&mut occupied, offset, page.len() - cell.len())?;
                    pending.push(Branch { page: child, after, through: Some(rowid) });
                } else {
                    let local = take(&mut cell, local_size(payload_size, self.usable))?;
                    let next = if local.len() < payload_size {
                        Some(u32::from_be_bytes(take_array(&mut cell)?))
                    } else {
                        None
                    };
                    claim_cell(&mut occupied, offset, page.len() - cell.len())?;
                    let values = match next {
                        Some(next) => record(&self.overflow_payload(local, payload_size, next, &mut visit)?)?,
                        None => record(local)?,
                    };
                    rows.push(Row { rowid, values });
                }
                after = Some(rowid);
            }
            if let Some(page) = right {
                pending.push(Branch { page, after, through: branch.through });
                pending[first_child..].reverse();
            }
        }
        // Re-reading a table is allowed. A failed walk cannot claim any new pages.
        owners.extend(visited.into_iter().map(|page| (page, owner)));
        Ok(rows)
    }

    fn overflow_payload(
        &self,
        local: &[u8],
        size: usize,
        mut next: u32,
        visit: &mut impl FnMut(u32) -> Result<&'a [u8], SqliteError>,
    ) -> Result<Vec<u8>, SqliteError> {
        let mut payload = local.to_vec();
        while payload.len() < size {
            let page = visit(next)?;
            next = be32(page, 0);
            let len = (size - payload.len()).min(page.len() - 4);
            payload.extend_from_slice(&page[4..4 + len]);
        }
        if next != 0 {
            return Err(SqliteError("SQLite overflow chain continues past its payload"));
        }
        Ok(payload)
    }
}

fn layout(bytes: &[u8]) -> Result<(usize, usize), SqliteError> {
    let header = bytes.first_chunk::<DATABASE_HEADER>().ok_or(SqliteError("Truncated SQLite database header"))?;
    if &header[..16] != b"SQLite format 3\0" {
        return Err(SqliteError("Bad SQLite database magic"));
    }
    let page_size = match be16(header, 16) {
        1 => 65_536,
        size => usize::from(size),
    };
    if page_size < 512 || !page_size.is_power_of_two() {
        return Err(SqliteError("Invalid SQLite page size"));
    }
    if !matches!(header[18], 1 | 2) || !matches!(header[19], 1 | 2) {
        return Err(SqliteError("Unsupported SQLite read or write format version"));
    }
    if header[21..24] != [64, 32, 32] {
        return Err(SqliteError("Unsupported SQLite payload fractions"));
    }
    let usable = page_size - usize::from(header[20]);
    if usable < 480 {
        return Err(SqliteError("SQLite usable page size is too small"));
    }
    Ok((page_size, usable))
}

fn header_page_count(page_one: &[u8]) -> Option<u32> {
    let declared = be32(page_one, 28);
    (declared != 0 && be32(page_one, 24) == be32(page_one, 92)).then_some(declared)
}

type WalPages<'a> = BTreeMap<u32, &'a [u8]>;

fn committed_pages(wal: &[u8], page_size: usize) -> Result<(Option<u32>, WalPages<'_>), SqliteError> {
    let header = wal.first_chunk::<WAL_HEADER>().ok_or(SqliteError("Truncated SQLite WAL header"))?;
    let big_endian = match be32(header, 0) {
        0x377f_0682 => false,
        0x377f_0683 => true,
        _ => return Err(SqliteError("Bad SQLite WAL magic")),
    };
    if be32(header, 4) != 3_007_000 {
        return Err(SqliteError("Unsupported SQLite WAL version"));
    }
    if be32(header, 8) != page_size as u32 {
        return Err(SqliteError("SQLite WAL page size differs from the main file"));
    }
    let mut state = checksum(&header[..24], big_endian, [0, 0]);
    if state != [be32(header, 24), be32(header, 28)] {
        return Err(SqliteError("Bad SQLite WAL header checksum"));
    }

    let frames = wal[WAL_HEADER..].chunks_exact(FRAME_HEADER + page_size);
    let mut commit = None;
    let mut read = 0;
    for (index, frame) in frames.clone().enumerate() {
        if frame[8..16] != header[16..24] || be32(frame, 0) == 0 {
            break;
        }
        state = checksum(&frame[..8], big_endian, state);
        state = checksum(&frame[FRAME_HEADER..], big_endian, state);
        if state != [be32(frame, 16), be32(frame, 20)] {
            break;
        }
        let size = be32(frame, 4);
        if size != 0 {
            commit = Some((index + 1, size));
        }
        read = index + 1;
    }
    // Of what SQLite itself leaves behind the last frame that checks, the frames of a transaction that was taken back have no
    // commit mark, and those of the log before have other salts. A commit that a power loss tore may leave its mark there,
    // and nothing in the file tells it from a commit that is missing.
    let later = |frame: &[u8]| frame[8..16] == header[16..24] && be32(frame, 0) != 0 && be32(frame, 4) != 0;
    if frames.clone().skip(read + 1).any(later) {
        return Err(LATER_COMMIT);
    }

    // Keep only the committed prefix. A page image later in that prefix replaces an earlier image.
    let mut pages = BTreeMap::new();
    let Some((count, size)) = commit else {
        return Ok((None, pages));
    };
    for frame in frames.take(count) {
        let number = be32(frame, 0);
        if number <= size {
            pages.insert(number, &frame[FRAME_HEADER..]);
        }
    }
    Ok((Some(size), pages))
}

fn checksum(bytes: &[u8], big_endian: bool, [mut s0, mut s1]: [u32; 2]) -> [u32; 2] {
    let word = if big_endian { u32::from_be_bytes } else { u32::from_le_bytes };
    for pair in bytes.chunks_exact(8) {
        s0 = s0.wrapping_add(word(pair[..4].try_into().unwrap())).wrapping_add(s1);
        s1 = s1.wrapping_add(word(pair[4..].try_into().unwrap())).wrapping_add(s0);
    }
    [s0, s1]
}

fn schema_entry(values: Vec<Value>) -> Result<Table, SqliteError> {
    let malformed = SqliteError("Malformed SQLite schema entry");
    let Ok([Value::Text(kind), Value::Text(name), Value::Text(table_name), root, sql]) = <[Value; 5]>::try_from(values)
    else {
        return Err(malformed);
    };
    let root_page = match root {
        Value::Integer(root) => Some(u32::try_from(root).map_err(|_| malformed.clone())?),
        Value::Null => None,
        _ => return Err(malformed),
    };
    let sql = match sql {
        Value::Text(sql) => Some(sql),
        Value::Null => None,
        _ => return Err(malformed),
    };
    Ok(Table { kind, name, table_name, root_page, sql })
}

fn claim_cell(occupied: &mut [bool], start: usize, end: usize) -> Result<(), SqliteError> {
    let cell = occupied.get_mut(start..end.max(start + 4)).ok_or(SqliteError("Truncated SQLite B-tree cell"))?;
    if cell.contains(&true) {
        return Err(SqliteError("Overlapping SQLite B-tree cells"));
    }
    cell.fill(true);
    Ok(())
}

fn local_size(payload: usize, usable: usize) -> usize {
    let max = usable - 35;
    if payload <= max {
        return payload;
    }
    let min = ((usable - 12) * 32 / 255) - 23;
    let candidate = min + (payload - min) % (usable - 4);
    if candidate <= max {
        candidate
    } else {
        min
    }
}

fn record(payload: &[u8]) -> Result<Vec<Value>, SqliteError> {
    let mut rest = payload;
    let header_size = size_varint(&mut rest)?;
    let start = payload.len() - rest.len();
    let serial_bytes = header_size.checked_sub(start).ok_or(SqliteError("Invalid SQLite record header size"))?;
    let mut serials = take(&mut rest, serial_bytes)?;
    let mut values = Vec::new();
    while !serials.is_empty() {
        let serial = varint(&mut serials)?;
        let value = match serial {
            0 => Value::Null,
            1..=6 => {
                let len = [1, 2, 3, 4, 6, 8][serial as usize - 1];
                let bytes = take(&mut rest, len)?;
                let mut word = [if bytes[0] & 0x80 != 0 { 0xff } else { 0 }; 8];
                word[8 - len..].copy_from_slice(bytes);
                Value::Integer(i64::from_be_bytes(word))
            }
            7 => Value::Real(take_array(&mut rest)?),
            8 => Value::Integer(0),
            9 => Value::Integer(1),
            10 | 11 => return Err(SqliteError("Reserved SQLite record serial type")),
            _ => {
                let len =
                    usize::try_from((serial - 12) / 2).map_err(|_| SqliteError("SQLite value size out of range"))?;
                let data = take(&mut rest, len)?;
                if serial & 1 == 0 {
                    Value::Blob(data.to_vec())
                } else {
                    let text = std::str::from_utf8(data).map_err(|_| SqliteError("Invalid UTF-8 in SQLite record"))?;
                    Value::Text(text.to_owned())
                }
            }
        };
        values.push(value);
    }
    if !rest.is_empty() {
        return Err(SqliteError("Trailing bytes in SQLite record"));
    }
    Ok(values)
}

fn size_varint(bytes: &mut &[u8]) -> Result<usize, SqliteError> {
    usize::try_from(varint(bytes)?).map_err(|_| SqliteError("SQLite size out of range"))
}

fn varint(bytes: &mut &[u8]) -> Result<u64, SqliteError> {
    let mut value = 0;
    for _ in 0..8 {
        let [byte] = take_array(bytes)?;
        value = (value << 7) | u64::from(byte & 0x7f);
        if byte & 0x80 == 0 {
            return Ok(value);
        }
    }
    let [byte] = take_array(bytes)?;
    Ok((value << 8) | u64::from(byte))
}

fn take<'a>(bytes: &mut &'a [u8], length: usize) -> Result<&'a [u8], SqliteError> {
    let (item, rest) = bytes.split_at_checked(length).ok_or(SqliteError("Truncated SQLite cell or record"))?;
    *bytes = rest;
    Ok(item)
}

fn take_array<const N: usize>(bytes: &mut &[u8]) -> Result<[u8; N], SqliteError> {
    Ok(take(bytes, N)?.try_into().unwrap())
}

// Fixed-width fields are read after checking the enclosing header or page size.
fn be16(bytes: &[u8], at: usize) -> u16 {
    u16::from_be_bytes(bytes[at..at + 2].try_into().unwrap())
}

fn be32(bytes: &[u8], at: usize) -> u32 {
    u32::from_be_bytes(bytes[at..at + 4].try_into().unwrap())
}
