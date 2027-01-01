//! A picture as the bytes of a PNG: the header, the pixels and the end, and nothing that tells where it was made.
//!
//! No crate of this program writes DEFLATE, and a picture is large without it. This writer knows one block with the
//! format's fixed codes, and finds a repetition by the last place that began with the same four bytes. That shrinks what a
//! picture of the puzzle mostly is, its background and its plain faces.

use c600_kernel::archive::crc32;

const SIGNATURE: &[u8; 8] = b"\x89PNG\r\n\x1a\n";
/// How far back a repetition may lie, and how long it may be.
const WINDOW: usize = 32_768;
const LONGEST: usize = 258;
const SHORTEST: usize = 4;

/// The PNG of `rgba`, `width` pixels a row, four bytes a pixel and the top row first. The fourth byte is left out: the
/// picture has a background and no holes.
pub(crate) fn png(width: u32, rgba: &[u8]) -> Vec<u8> {
    let height = (rgba.len() / 4 / width as usize) as u32;
    let mut header = [width.to_be_bytes(), height.to_be_bytes()].concat();
    // Eight bits a channel, three channels, and the format's only compression, filters and order.
    header.extend([8, 2, 0, 0, 0]);
    let mut out = SIGNATURE.to_vec();
    chunk(&mut out, b"IHDR", &header);
    chunk(&mut out, b"IDAT", &zlib(&filtered(width as usize, rgba)));
    chunk(&mut out, b"IEND", &[]);
    out
}

fn chunk(out: &mut Vec<u8>, kind: &[u8; 4], data: &[u8]) {
    out.extend((data.len() as u32).to_be_bytes());
    let from = out.len();
    out.extend(kind);
    out.extend(data);
    let sum = crc32(&out[from..]);
    out.extend(sum.to_be_bytes());
}

/// Each row after the number of its filter: what it differs from the pixel on its left (1), or from the row above (2),
/// whichever is less.
fn filtered(width: usize, rgba: &[u8]) -> Vec<u8> {
    let bytes = width * 3;
    let mut out = Vec::with_capacity((bytes + 1) * (rgba.len() / (width * 4)));
    let (mut above, mut row) = (vec![0; bytes], vec![0; bytes]);
    let (mut left, mut up) = (vec![0; bytes], vec![0; bytes]);
    let weight = |line: &[u8]| line.iter().map(|&b| u64::from((b as i8).unsigned_abs())).sum::<u64>();
    for pixels in rgba.chunks_exact(width * 4) {
        for (to, from) in row.chunks_exact_mut(3).zip(pixels.chunks_exact(4)) {
            to.copy_from_slice(&from[..3]);
        }
        for i in 0..bytes {
            left[i] = row[i].wrapping_sub(if i < 3 { 0 } else { row[i - 3] });
            up[i] = row[i].wrapping_sub(above[i]);
        }
        let (kind, line) = if weight(&up) <= weight(&left) { (2, &up) } else { (1, &left) };
        out.push(kind);
        out.extend(line);
        std::mem::swap(&mut above, &mut row);
    }
    out
}

fn zlib(data: &[u8]) -> Vec<u8> {
    let mut out = vec![0x78, 0x01];
    out.extend(deflate(data));
    // Adler-32. So many sums fit before the remainder is taken.
    let (mut a, mut b) = (1u32, 0u32);
    for part in data.chunks(5_552) {
        for &byte in part {
            a += u32::from(byte);
            b += a;
        }
        (a, b) = (a % 65_521, b % 65_521);
    }
    out.extend((b << 16 | a).to_be_bytes());
    out
}

#[derive(Default)]
struct Bits {
    out: Vec<u8>,
    held: u64,
    count: u32,
}

impl Bits {
    fn put(&mut self, bits: u32, count: u32) {
        self.held |= u64::from(bits) << self.count;
        self.count += count;
        while self.count >= 8 {
            self.out.push(self.held as u8);
            self.held >>= 8;
            self.count -= 8;
        }
    }

    /// A code goes with its first bit first.
    fn code(&mut self, code: u32, count: u32) {
        self.put(code.reverse_bits() >> (32 - count), count);
    }

    /// A symbol of the fixed literal and length code.
    fn symbol(&mut self, symbol: u32) {
        match symbol {
            0..=143 => self.code(0x30 + symbol, 8),
            144..=255 => self.code(0x190 + symbol - 144, 9),
            256..=279 => self.code(symbol - 256, 7),
            _ => self.code(0xc0 + symbol - 280, 8),
        }
    }

    /// The bytes that stood `distance` before, `length` of them.
    fn copy(&mut self, length: usize, distance: usize) {
        let (l, d) = (length as u32 - 3, distance as u32 - 1);
        if length == LONGEST {
            self.symbol(285);
        } else {
            let extra = l.max(1).ilog2().saturating_sub(2);
            self.symbol(257 + 4 * extra + (l >> extra));
            self.put(l & ((1 << extra) - 1), extra);
        }
        let extra = d.max(1).ilog2().saturating_sub(1);
        self.code(2 * extra + (d >> extra), 5);
        self.put(d & ((1 << extra) - 1), extra);
    }
}

/// `data` as one DEFLATE block with the fixed codes.
fn deflate(data: &[u8]) -> Vec<u8> {
    let mut bits = Bits { out: Vec::with_capacity(data.len() / 4), ..Bits::default() };
    bits.put(0b011, 3);
    // The last place of each four bytes, by their hash, one more than it is.
    let mut last = vec![0u32; 1 << 15];
    let mut at = 0;
    while at < data.len() {
        let mut same = 0;
        if let Some(four) = data[at..].first_chunk::<SHORTEST>() {
            let hash = (u32::from_le_bytes(*four).wrapping_mul(0x9e37_79b1) >> 17) as usize;
            let before = std::mem::replace(&mut last[hash], at as u32 + 1) as usize;
            if before != 0 && at + 1 - before <= WINDOW {
                let from = before - 1;
                let room = data.len().min(at + LONGEST);
                same = data[at..room].iter().zip(&data[from..]).take_while(|(a, b)| a == b).count();
                if same >= SHORTEST {
                    bits.copy(same, at - from);
                    at += same;
                }
            }
        }
        if same < SHORTEST {
            bits.symbol(u32::from(data[at]));
            at += 1;
        }
    }
    bits.symbol(256);
    bits.put(0, 7);
    bits.out
}

#[cfg(test)]
mod tests {
    use super::*;
    use c600_kernel::archive::inflate;

    /// Bytes that follow no pattern, the same in each run.
    fn noise(count: usize) -> Vec<u8> {
        let mut x = 0x2545_f491u32;
        let mut next = || {
            x ^= x << 13;
            x ^= x >> 17;
            x ^= x << 5;
            (x >> 11) as u8
        };
        (0..count).map(|_| next()).collect()
    }

    /// Reads the three chunks as another program does, checks their sums, and answers the size and the pixels.
    fn read(png: &[u8]) -> (u32, u32, Vec<u8>) {
        let mut rest = png.strip_prefix(SIGNATURE).unwrap();
        let mut chunks = Vec::new();
        while !rest.is_empty() {
            let length = u32::from_be_bytes(rest[..4].try_into().unwrap()) as usize;
            let (body, sum) = (&rest[4..8 + length], &rest[8 + length..12 + length]);
            assert_eq!(crc32(body).to_be_bytes(), sum);
            chunks.push((&body[..4], &body[4..]));
            rest = &rest[12 + length..];
        }
        let kinds: Vec<_> = chunks.iter().map(|(kind, _)| *kind).collect();
        assert_eq!(kinds, [b"IHDR", b"IDAT", b"IEND"], "a picture says nothing else");
        let side = |at: usize| u32::from_be_bytes(chunks[0].1[at..at + 4].try_into().unwrap());
        let (width, height) = (side(0), side(4));
        assert_eq!(chunks[0].1[8..], [8, 2, 0, 0, 0]);
        let data = chunks[1].1;
        assert_eq!((u32::from(data[0]) * 256 + u32::from(data[1])) % 31, 0, "zlib's own check of its header");
        let bytes = width as usize * 3;
        let (rows, used) = inflate(&data[2..], (bytes + 1) * height as usize).unwrap();
        assert_eq!((rows.len(), used + 6), ((bytes + 1) * height as usize, data.len()));
        let adler = rows.iter().fold((1u32, 0u32), |(a, b), &x| {
            let a = (a + u32::from(x)) % 65_521;
            (a, (b + a) % 65_521)
        });
        assert_eq!((adler.1 << 16 | adler.0).to_be_bytes(), data[data.len() - 4..]);
        let (mut above, mut out) = (vec![0u8; bytes], Vec::new());
        for row in rows.chunks_exact(bytes + 1) {
            let mut line = row[1..].to_vec();
            for i in 0..bytes {
                let from = match row[0] {
                    1 => if i < 3 { 0 } else { line[i - 3] },
                    2 => above[i],
                    other => panic!("filter {other}"),
                };
                line[i] = line[i].wrapping_add(from);
            }
            out.extend(&line);
            above = line;
        }
        (width, height, out)
    }

    /// Never: a picture reads back as another one. Each length and distance of a repetition has a code of its own, so they
    /// are all tried.
    #[test]
    fn a_picture_reads_back_to_the_last_byte() {
        let opaque = |rgba: &[u8]| rgba.chunks_exact(4).flat_map(|p| [p[0], p[1], p[2]]).collect::<Vec<_>>();
        let plain = vec![[20, 30, 40, 255]; 64 * 48].concat();
        let steps: Vec<u8> = (0..64u32 * 48).flat_map(|i| [(i % 64) as u8 * 3, (i / 64) as u8, (i % 7) as u8, 0]).collect();
        for (width, pixels) in [(64, plain), (64, steps), (61, noise(61 * 33 * 4)), (1, noise(4)), (1, noise(40)), (9, noise(36))] {
            let (w, h, back) = read(&png(width, &pixels));
            assert_eq!((w, h as usize), (width, pixels.len() / 4 / width as usize));
            assert!(back == opaque(&pixels), "{width} wide");
        }
    }

    #[test]
    fn every_length_and_distance_of_a_repetition_reads_back() {
        let source = noise(40_000);
        for length in SHORTEST..=LONGEST + 3 {
            let data = [&source[..300], &source[10..10 + length], &[7]].concat();
            assert_eq!(inflate(&deflate(&data), data.len()).unwrap().0, data, "length {length}");
        }
        let powers = (0..15).flat_map(|n| [1usize << n, (1 << n) + 1, 3 << n >> 1]);
        for distance in powers.chain([WINDOW - 1, WINDOW, WINDOW + 1]).filter(|d| *d >= 8) {
            let data = [&source[..distance], &source[..40]].concat();
            assert_eq!(inflate(&deflate(&data), data.len()).unwrap().0, data, "distance {distance}");
        }
        for run in [1, 2, 3, 4, 5, 258, 259, 300, 1_000, 70_000] {
            let data = vec![0xab; run];
            assert_eq!(inflate(&deflate(&data), run).unwrap().0, data, "a run of {run}");
        }
        assert_eq!(inflate(&deflate(&[]), 1).unwrap().0, []);
    }

    /// A background costs almost nothing.
    #[test]
    fn a_plain_picture_is_small() {
        let pixels = vec![[9, 9, 12, 255]; 1024 * 256].concat();
        assert!(png(1024, &pixels).len() < pixels.len() / 100);
    }
}
