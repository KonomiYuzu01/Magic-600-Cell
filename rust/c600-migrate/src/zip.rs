//! FP.23's stored ZIP framing, used by the FP.24 migration package.

use std::collections::BTreeSet;

use c600_kernel::archive::crc32;
use c600_session::persist::codec::charge;
use c600_session::persist::codes::{DIGEST, FORMAT};
use c600_session::persist::Refusal;

const LOCAL: &[u8; 4] = b"PK\x03\x04";
const CENTRAL: &[u8; 4] = b"PK\x01\x02";
const END: &[u8; 4] = b"PK\x05\x06";
// Version needed, UTF-8 flag, STORE, 00:00:00, 1980-01-01.
const PROFILE: &[u8; 10] = &[20, 0, 0, 8, 0, 0, 0, 0, 33, 0];
const LOCAL_SIZE: usize = 30;
const CENTRAL_SIZE: usize = 46;
const END_SIZE: usize = 22;

/// A UTF-8 member name and its exact stored bytes, in archive order.
pub type Member<'a> = (&'a str, &'a [u8]);

pub(crate) fn require(condition: bool, code: &'static str) -> Result<(), Refusal> {
    if condition {
        Ok(())
    } else {
        Err(Refusal::new(code))
    }
}

fn checked_name(name: &str, seen: &mut BTreeSet<String>) -> Result<(), Refusal> {
    require(!name.contains(['\\', ':', '\0']) && name.split('/').all(|part| !matches!(part, "" | "." | "..")), FORMAT)?;
    // Full Unicode case folding for aliases, including multi-scalar mappings. Upper-then-lower gives the
    // default fold with the dotless i, capital sharp s and Cherokee mappings handled explicitly.
    let mut folded = String::with_capacity(name.len());
    for ch in name.chars() {
        match ch {
            '\u{131}' => folded.push(ch),
            '\u{1e9e}' => folded.push_str("ss"),
            '\u{13a0}'..='\u{13ff}' | '\u{ab70}'..='\u{abbf}' => folded.extend(ch.to_uppercase()),
            _ => folded.extend(ch.to_uppercase().flat_map(char::to_lowercase)),
        }
    }
    require(seen.insert(folded), FORMAT)
}

/// Writes the exact FP.23 framing, preserving member order. The first member occupies the manifest slot in FP.9.
pub fn write(members: &[Member<'_>]) -> Result<Vec<u8>, Refusal> {
    require(!members.is_empty(), FORMAT)?;
    charge("bundle_members", (members.len() - 1) as u128)?;
    let mut seen = BTreeSet::new();
    let (mut body_size, mut directory_size) = (0u128, 0u128);
    for &(name, bytes) in members {
        require(u16::try_from(name.len()).is_ok(), FORMAT)?;
        checked_name(name, &mut seen)?;
        charge("record_stored", bytes.len() as u128)?;
        body_size += (LOCAL_SIZE + name.len()) as u128 + bytes.len() as u128;
        directory_size += (CENTRAL_SIZE + name.len()) as u128;
    }
    let size = body_size + directory_size + END_SIZE as u128;
    charge("bundle_stored", size)?;

    let mut body = Vec::with_capacity(size as usize);
    let mut directory = Vec::with_capacity(directory_size as usize);
    for &(name, bytes) in members {
        let mut common = [0; LOCAL_SIZE - 4];
        common[..10].copy_from_slice(PROFILE);
        common[10..14].copy_from_slice(&crc32(bytes).to_le_bytes());
        let size = (bytes.len() as u32).to_le_bytes();
        common[14..18].copy_from_slice(&size);
        common[18..22].copy_from_slice(&size);
        common[22..24].copy_from_slice(&(name.len() as u16).to_le_bytes());

        directory.extend_from_slice(CENTRAL);
        directory.extend_from_slice(&20u16.to_le_bytes());
        directory.extend_from_slice(&common);
        directory.extend_from_slice(&[0; 10]); // comment, disk, internal and external attributes
        directory.extend_from_slice(&(body.len() as u32).to_le_bytes());
        directory.extend_from_slice(name.as_bytes());

        body.extend_from_slice(LOCAL);
        body.extend_from_slice(&common);
        body.extend_from_slice(name.as_bytes());
        body.extend_from_slice(bytes);
    }
    body.extend_from_slice(&directory);
    body.extend_from_slice(END);
    body.extend_from_slice(&[0; 4]); // disk numbers
    let count = (members.len() as u16).to_le_bytes();
    body.extend_from_slice(&count);
    body.extend_from_slice(&count);
    body.extend_from_slice(&(directory_size as u32).to_le_bytes());
    body.extend_from_slice(&(body_size as u32).to_le_bytes());
    body.extend_from_slice(&[0; 2]); // no comment
    Ok(body)
}

fn le16(bytes: &[u8], at: usize) -> usize {
    u16::from_le_bytes([bytes[at], bytes[at + 1]]) as usize
}

fn le32(bytes: &[u8], at: usize) -> u32 {
    u32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]])
}

fn take<'a>(bytes: &mut &'a [u8], size: usize) -> Result<&'a [u8], Refusal> {
    let (part, rest) = bytes.split_at_checked(size).ok_or_else(|| Refusal::new(FORMAT))?;
    *bytes = rest;
    Ok(part)
}

/// Reads only FP.23 framing. Member names and bytes borrow the archive and are never used as filesystem paths.
pub fn read(data: &[u8]) -> Result<Vec<Member<'_>>, Refusal> {
    charge("bundle_stored", data.len() as u128)?;
    require(data.len() >= END_SIZE, FORMAT)?;
    let (body, end) = data.split_at(data.len() - END_SIZE);
    let count = le16(end, 10);
    require(
        &end[..4] == END && end[4..8] == [0; 4] && le16(end, 8) == count && count > 0 && le16(end, 20) == 0,
        FORMAT,
    )?;
    let offset = le32(end, 16) as usize;
    let (mut local, mut directory) = body.split_at_checked(offset).ok_or_else(|| Refusal::new(FORMAT))?;
    require(directory.len() == le32(end, 12) as usize, FORMAT)?;
    charge("bundle_members", (count - 1) as u128)?;

    let mut members = Vec::with_capacity(count);
    let mut seen = BTreeSet::new();
    for _ in 0..count {
        let entry = take(&mut directory, CENTRAL_SIZE)?;
        let common = &entry[6..32];
        let name = take(&mut directory, le16(common, 22))?;
        let size = le32(common, 14);
        require(
            &entry[..4] == CENTRAL
                && le16(entry, 4) == 20
                && &common[..10] == PROFILE
                && size == le32(common, 18)
                && le16(common, 24) == 0
                && entry[32..42] == [0; 10]
                && le32(entry, 42) as usize == offset - local.len(),
            FORMAT,
        )?;
        let header = take(&mut local, LOCAL_SIZE)?;
        require(&header[..4] == LOCAL && &header[4..] == common, FORMAT)?;
        require(take(&mut local, name.len())? == name, FORMAT)?;
        let bytes = take(&mut local, size as usize)?;
        charge("record_stored", size as u128)?;
        require(crc32(bytes) == le32(common, 10), DIGEST)?;
        let name = std::str::from_utf8(name).map_err(|_| Refusal::new(FORMAT))?;
        checked_name(name, &mut seen)?;
        members.push((name, bytes));
    }
    require(local.is_empty() && directory.is_empty(), FORMAT)?;
    Ok(members)
}
