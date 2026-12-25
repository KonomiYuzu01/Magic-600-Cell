//! Exact 2D layout and scale encoding for script-drawn views (V1-05):
//!
//! - [`encode_scale`] maps exact numbers into colour buckets (`cuts` -> `ink`) and radius units (`radii` -> 1..=4)
//!   using [`c600_run::value::compare`], keeping missing values explicitly missing.
//! - [`CapSheet`] ports the 20×30 Hopf ring sheet of `tools/looklab/app/Chrome/Model/CapMap.cs`.
//! - [`fit`] and [`fit_clipped`] compute `xy`, `caps` and `table` layouts using exact `c600_run::value` arithmetic for
//!   min/max, spans, equal-scale choice, constant-axis centring, and Liang–Barsky segment clipping, converting only the
//!   final normalized coordinates to finite binary32 floats.

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::sync::OnceLock;

use c600_kernel::json::{self, Value as JsonValue};
use c600_run::value::{add, compare, mul, q5_of, q5_parts, to_approx, Value};

use super::record::{
    ExactNumber, RefusalKind, ResolvedColumns, ResolvedLink, RowStatus, ViewLayout, ViewRefusal, MAX_CAPS,
};

/// Number of Hopf-ring rows on the cap sheet (`CapLayout.Rows`).
pub const CAP_ROWS: usize = 20;
/// Number of cyclic columns per Hopf ring (`CapLayout.Columns`).
pub const CAP_COLS: usize = 30;
/// Total caps on the ring sheet (`CapLayout.Caps`).
pub const CAP_COUNT: usize = CAP_ROWS * CAP_COLS;

/// Default chart-dot radius unit when `size` is empty.
pub const DEFAULT_RADIUS_UNIT: u8 = 1;

/// The shipped 20×30 ring sheet (`tools/looklab/data/samples/jumble/cap-layout.json`, from `hopf-rings.json`).
pub const CAP_RING_SHEET: [[u16; CAP_COLS]; CAP_ROWS] = [
    [
        0, 1, 3, 20, 53, 63, 132, 194, 248, 351, 417, 471, 540, 565, 590, 596, 595, 597, 584, 559, 523, 448, 390, 320,
        221, 170, 106, 45, 38, 10,
    ],
    [
        13, 7, 11, 16, 55, 98, 144, 234, 304, 368, 457, 514, 549, 586, 594, 599, 598, 589, 577, 532, 493, 433, 340,
        274, 206, 118, 79, 39, 8, 5,
    ],
    [
        4, 2, 22, 28, 66, 123, 151, 236, 300, 358, 455, 489, 533, 575, 573, 591, 592, 572, 571, 534, 475, 458, 373,
        299, 258, 160, 114, 86, 32, 29,
    ],
    [
        19, 52, 47, 85, 158, 177, 255, 332, 374, 459, 492, 519, 569, 566, 567, 587, 553, 545, 524, 450, 414, 344, 254,
        235, 150, 97, 102, 41, 57, 24,
    ],
    [
        15, 48, 62, 109, 201, 214, 289, 383, 402, 476, 527, 531, 576, 583, 578, 588, 561, 543, 522, 436, 387, 321, 227,
        195, 124, 65, 54, 14, 18, 23,
    ],
    [
        76, 143, 131, 193, 252, 270, 378, 391, 418, 498, 504, 512, 546, 525, 535, 528, 468, 477, 415, 355, 348, 239,
        189, 179, 92, 108, 61, 51, 81, 69,
    ],
    [
        112, 204, 218, 247, 350, 353, 412, 474, 445, 515, 521, 508, 544, 506, 505, 507, 427, 393, 369, 277, 256, 187,
        133, 137, 75, 72, 84, 46, 78, 110,
    ],
    [
        149, 225, 253, 354, 413, 462, 537, 542, 560, 582, 570, 574, 568, 517, 520, 451, 388, 376, 268, 188, 178, 91,
        67, 35, 12, 27, 21, 25, 71, 83,
    ],
    [
        175, 266, 287, 372, 440, 470, 539, 548, 551, 580, 555, 554, 557, 499, 467, 434, 345, 315, 228, 171, 154, 74,
        60, 56, 17, 33, 43, 58, 128, 121,
    ],
    [
        292, 330, 400, 485, 502, 552, 581, 579, 593, 585, 562, 564, 518, 463, 430, 326, 271, 207, 125, 100, 49, 30, 26,
        6, 9, 37, 42, 103, 139, 185,
    ],
    [
        310, 364, 386, 480, 483, 497, 556, 541, 550, 547, 513, 529, 488, 425, 398, 313, 249, 231, 135, 96, 89, 34, 73,
        50, 40, 80, 87, 115, 197, 226,
    ],
    [
        426, 446, 510, 530, 526, 563, 558, 536, 538, 469, 456, 454, 357, 342, 281, 196, 172, 94, 68, 64, 31, 36, 59,
        44, 105, 117, 161, 259, 282, 343,
    ],
    [
        407, 405, 420, 491, 478, 486, 503, 441, 461, 416, 349, 366, 303, 291, 309, 211, 168, 155, 77, 134, 101, 90,
        146, 129, 141, 220, 205, 275, 327, 314,
    ],
    [
        509, 466, 516, 511, 472, 494, 419, 397, 403, 297, 246, 233, 142, 184, 138, 127, 120, 70, 82, 111, 93, 163, 186,
        210, 318, 312, 339, 432, 431, 464,
    ],
    [
        490, 449, 453, 460, 375, 392, 362, 276, 306, 215, 200, 192, 130, 147, 173, 119, 167, 174, 148, 224, 203, 217,
        305, 293, 334, 409, 365, 447, 452, 435,
    ],
    [
        363, 273, 356, 301, 290, 302, 260, 267, 288, 213, 269, 251, 223, 285, 264, 261, 329, 265, 286, 324, 242, 337,
        316, 296, 360, 347, 341, 389, 322, 346,
    ],
    [
        336, 244, 232, 237, 152, 183, 162, 122, 176, 157, 156, 216, 202, 241, 323, 278, 367, 394, 371, 439, 429, 423,
        465, 408, 428, 421, 361, 410, 359, 319,
    ],
    [
        166, 113, 136, 99, 88, 116, 104, 140, 209, 169, 263, 280, 325, 422, 424, 442, 495, 481, 501, 496, 443, 487,
        437, 404, 406, 308, 294, 295, 198, 212,
    ],
    [
        164, 107, 126, 159, 95, 180, 190, 219, 311, 317, 333, 396, 380, 444, 473, 438, 500, 484, 479, 482, 395, 379,
        381, 284, 298, 243, 181, 191, 145, 153,
    ],
    [
        229, 208, 272, 257, 250, 307, 283, 338, 384, 331, 401, 382, 377, 411, 352, 370, 399, 328, 385, 335, 262, 279,
        222, 230, 240, 182, 199, 238, 165, 245,
    ],
];

/// Port of `Magic600.Chrome.CapLayout` (`tools/looklab/app/Chrome/Model/CapMap.cs`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapSheet {
    grid: [[u32; CAP_COLS]; CAP_ROWS],
    place: [(usize, usize); CAP_COUNT],
}

impl CapSheet {
    /// The shipped 20×30 cap ring sheet.
    pub fn shipped() -> &'static CapSheet {
        static SHEET: OnceLock<CapSheet> = OnceLock::new();
        SHEET.get_or_init(|| CapSheet::from_rows(&CAP_RING_SHEET).expect("shipped cap sheet is a valid bijection"))
    }

    /// Builds a cap sheet from 20 rows of 30 cap IDs, enforcing bijection onto `0..600`.
    pub fn from_rows(rows: &[[u16; CAP_COLS]; CAP_ROWS]) -> Result<CapSheet, ViewRefusal> {
        let mut grid = [[0u32; CAP_COLS]; CAP_ROWS];
        let mut place = [(0usize, 0usize); CAP_COUNT];
        let mut seen = [false; CAP_COUNT];
        for (r, row) in rows.iter().enumerate() {
            for (c, &cap) in row.iter().enumerate() {
                let id = usize::from(cap);
                if id >= CAP_COUNT || seen[id] {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidLink,
                        format!("cap sheet is not a bijection onto 0..{CAP_COUNT} at ({r}, {c}): {cap}"),
                    ));
                }
                seen[id] = true;
                grid[r][c] = u32::from(cap);
                place[id] = (r, c);
            }
        }
        Ok(CapSheet { grid, place })
    }

    /// Parses `cap-layout.json` (`CapLayout.Read` in `CapMap.cs`).
    pub fn from_json(bytes: &[u8]) -> Result<CapSheet, ViewRefusal> {
        let doc = json::parse(bytes)
            .map_err(|_| ViewRefusal::new(RefusalKind::NoncanonicalInput, "cap-layout JSON is malformed"))?;
        let Some(rows) = doc.get("rows").and_then(JsonValue::as_array) else {
            return Err(ViewRefusal::new(RefusalKind::MissingField, "cap-layout JSON lacks `rows`"));
        };
        if rows.len() != CAP_ROWS {
            return Err(ViewRefusal::new(
                RefusalKind::SchemaMismatch,
                format!("a cap layout has {CAP_ROWS} rows, not {}", rows.len()),
            ));
        }
        let mut table = [[0u16; CAP_COLS]; CAP_ROWS];
        for (r, row) in rows.iter().enumerate() {
            let Some(cells) = row.as_array() else {
                return Err(ViewRefusal::new(RefusalKind::InvalidType, "cap layout row must be an array"));
            };
            if cells.len() != CAP_COLS {
                return Err(ViewRefusal::new(
                    RefusalKind::SchemaMismatch,
                    format!("a cap layout row has {CAP_COLS} caps, not {}", cells.len()),
                ));
            }
            for (c, cell) in cells.iter().enumerate() {
                let Some(id) = cell.as_i64().and_then(|n| u16::try_from(n).ok()) else {
                    return Err(ViewRefusal::new(RefusalKind::InvalidLink, "cap id is not a u16"));
                };
                table[r][c] = id;
            }
        }
        CapSheet::from_rows(&table)
    }

    /// `CapLayout.At(row, column)` with cyclic column wrap `((column % 30) + 30) % 30`.
    pub fn at(&self, row: usize, column: isize) -> Option<u32> {
        if row >= CAP_ROWS {
            return None;
        }
        let wrapped = column.rem_euclid(CAP_COLS as isize) as usize;
        Some(self.grid[row][wrapped])
    }

    /// `CapLayout.Of(cap)` returning `(row, column)` for `cap < 600`.
    pub fn of(&self, cap: u32) -> Option<(usize, usize)> {
        (cap < MAX_CAPS).then(|| self.place[cap as usize])
    }
}

/// Viewport dimensions and uniform padding, in positive integer pixels (exact).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Viewport {
    pub width: u32,
    pub height: u32,
    pub padding: u32,
}

impl Viewport {
    pub fn new(width: u32, height: u32, padding: u32) -> Result<Viewport, ViewRefusal> {
        if width == 0 || height == 0 {
            return Err(ViewRefusal::new(RefusalKind::InvalidViewport, "viewport width and height must be positive"));
        }
        let double_pad = u64::from(padding) * 2;
        if double_pad >= u64::from(width) || double_pad >= u64::from(height) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidViewport,
                "viewport padding leaves no inner drawable area",
            ));
        }
        Ok(Viewport { width, height, padding })
    }
}

/// Exact clipping window in normalized viewport coordinates (default `[0, 1] × [0, 1]`).
#[derive(Clone, Debug)]
pub struct ExactRect {
    pub min_x: Value,
    pub max_x: Value,
    pub min_y: Value,
    pub max_y: Value,
}

impl ExactRect {
    pub fn unit() -> ExactRect {
        ExactRect { min_x: Value::int(0), max_x: Value::int(1), min_y: Value::int(0), max_y: Value::int(1) }
    }
}

/// Encoded colour bucket for a row's `value` column.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodedInk {
    Bucket {
        index: usize,
        token: String,
    },
    /// No `value` column declared: uses default host/single ink token.
    Default {
        token: Option<String>,
    },
    /// `value` was missing (`[]`): receives a host missing-state glyph and no numeric encoding.
    Missing,
}

/// Encoded chart-dot radius unit (1..=4) for a row's `size` column.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodedRadius {
    Units(u8),
    /// `size` was missing (`[]`): receives a host missing-state glyph and no numeric encoding.
    Missing,
}

/// Scale encoding for one row, produced by [`encode_scale`].
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaleEncoding {
    pub ink: EncodedInk,
    pub radius: EncodedRadius,
}

/// Declared scale legend retained for host display.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaleLegend {
    pub value_column: String,
    pub cuts: Vec<ExactNumber>,
    pub ink: Vec<String>,
    pub size_column: String,
    pub radii: Vec<ExactNumber>,
}

/// Exact bucket index: the count of thresholds `<= value` under [`c600_run::value::compare`].
pub fn bucket_index(value: &ExactNumber, thresholds: &[ExactNumber]) -> usize {
    thresholds.iter().take_while(|t| t.exact_cmp(value) != Ordering::Greater).count()
}

/// Encodes every row's `value` and `size` columns against `cuts`/`ink` and `radii` using exact comparison.
///
/// Missing values (`None`) always remain [`EncodedInk::Missing`] / [`EncodedRadius::Missing`] and receive no numeric
/// encoding.
pub fn encode_scale(resolved: &ResolvedColumns) -> Vec<ScaleEncoding> {
    let has_value = !resolved.selectors.value.is_empty();
    let has_size = !resolved.selectors.size.is_empty();
    let default_token = resolved.ink.first().cloned();

    resolved
        .rows
        .iter()
        .map(|row| {
            let ink = if !has_value {
                EncodedInk::Default { token: default_token.clone() }
            } else {
                match &row.value {
                    None => EncodedInk::Missing,
                    Some(v) => {
                        let idx = bucket_index(v, &resolved.cuts);
                        EncodedInk::Bucket { index: idx, token: resolved.ink[idx].clone() }
                    }
                }
            };
            let radius = if !has_size {
                EncodedRadius::Units(DEFAULT_RADIUS_UNIT)
            } else {
                match &row.size {
                    None => EncodedRadius::Missing,
                    Some(s) => {
                        let idx = bucket_index(s, &resolved.radii);
                        EncodedRadius::Units((idx + 1) as u8)
                    }
                }
            };
            ScaleEncoding { ink, radius }
        })
        .collect()
}

/// One placed mark in normalized `[0, 1] × [0, 1]` viewport coordinates (y upwards).
#[derive(Clone, Debug, PartialEq)]
pub struct PlacedMark {
    pub row: usize,
    /// Present when coordinates exist (`None` when a row's x or y is missing in `xy`).
    pub position: Option<[f32; 2]>,
    /// For `caps` layout, `(ring_row, ring_col)` from [`CapSheet::of`].
    pub cap_cell: Option<(usize, usize)>,
    pub link: Option<ResolvedLink>,
    pub status: Option<RowStatus>,
    pub label: Option<String>,
    pub encoding: ScaleEncoding,
}

/// One clipped line segment between two row indices in normalized viewport coordinates.
#[derive(Clone, Debug, PartialEq)]
pub struct ClippedEdge {
    pub from_row: usize,
    pub to_row: usize,
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub clipped: bool,
}

/// One row of a `table` layout in the solver's supplied order.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRow {
    pub row: usize,
    pub link: Option<ResolvedLink>,
    pub status: Option<RowStatus>,
    pub cells: Vec<(String, Option<String>)>,
    pub encoding: ScaleEncoding,
}

/// Exact bounds summary of the fitted view.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FitBounds {
    Empty,
    Xy {
        min_x: ExactNumber,
        max_x: ExactNumber,
        min_y: ExactNumber,
        max_y: ExactNumber,
        singleton: bool,
        constant_x: bool,
        constant_y: bool,
    },
    Caps {
        rows: usize,
        cols: usize,
        present_caps: usize,
    },
    Table {
        row_count: usize,
        columns: Vec<String>,
    },
}

/// Complete fitted 2D view output produced by [`fit`] or [`fit_clipped`].
#[derive(Clone, Debug)]
pub struct FittedView {
    pub layout: ViewLayout,
    pub viewport: Viewport,
    pub empty: bool,
    pub bounds: FitBounds,
    pub legend: ScaleLegend,
    pub marks: Vec<PlacedMark>,
    pub edges: Vec<ClippedEdge>,
    pub table_rows: Vec<TableRow>,
    /// Cell size in normalized viewport units for `caps` layout (for hit testing).
    pub cap_cell_size: Option<[f32; 2]>,
}

// ----- exact arithmetic helpers over `c600_run::value::Value` (zero floats in decisions)

fn exact_neg(v: &Value) -> Value {
    mul(v, &Value::int(-1)).expect("exact negation")
}

pub(crate) fn exact_sub(a: &Value, b: &Value) -> Value {
    add(a, &exact_neg(b)).expect("exact subtraction")
}

/// Exact division `a / b` in `Q(√5)` for any nonzero exact `b`, using only `c600_run::value` functions.
pub(crate) fn exact_div(a: &Value, b: &Value) -> Option<Value> {
    if compare(b, &Value::int(0)) == Some(Ordering::Equal) {
        return None;
    }
    let Value::Record(parts) = q5_parts(b)? else { return None };
    let pa = parts.get("a")?;
    let pb = parts.get("b")?;
    let pd = parts.get("d")?;
    // 1 / ((pa + pb*sqrt5)/pd) = (pd*pa - pd*pb*sqrt5) / (pa^2 - 5*pb^2)
    let norm = exact_sub(&mul(pa, pa)?, &mul(&Value::int(5), &mul(pb, pb)?)?);
    let inv_a = mul(pd, pa)?;
    let inv_b = exact_neg(&mul(pd, pb)?);
    let inv = q5_of(&inv_a, &inv_b, &norm)?;
    mul(a, &inv)
}

/// Converts an exact `Value` (`Int`, `Rat` or `Q5`) to a finite `f32`, refusing non-finite overflow.
pub fn exact_to_f32(value: &Value, field: &str) -> Result<f32, ViewRefusal> {
    let approx = to_approx(value, 53).ok_or_else(|| {
        ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "cannot convert non-exact value to float").in_field(field)
    })?;
    if approx.is_zero() {
        return Ok(0.0f32);
    }
    let sig_bits = (128 - approx.mantissa.leading_zeros()) as i128;
    let top_exp = approx.exponent + sig_bits - 1;
    // Below half of f32's smallest subnormal (2^-149) rounds cleanly to 0.0.
    if top_exp < -150 {
        return Ok(0.0f32);
    }
    if top_exp > 127 {
        return Err(ViewRefusal::new(
            RefusalKind::NonFiniteCoordinate,
            "normalized coordinate overflows finite binary32",
        )
        .in_field(field));
    }
    let bits = approx.f64_bits().ok_or_else(|| {
        ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "coordinate is outside binary64 range").in_field(field)
    })?;
    let v = f64::from_bits(bits) as f32;
    if !v.is_finite() {
        return Err(
            ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "coordinate is not finite in binary32").in_field(field)
        );
    }
    Ok(v)
}

/// Exact Liang–Barsky clipping of the segment `(x0, y0) -> (x1, y1)` against `rect`.
///
/// Every inequality is decided with [`c600_run::value::compare`]; returns `None` when the segment lies completely
/// outside `rect`, or `Some((start, end, was_clipped))` in exact `Value` coordinates.
pub fn clip_segment_exact(
    p0: (&Value, &Value),
    p1: (&Value, &Value),
    rect: &ExactRect,
) -> Option<([Value; 2], [Value; 2], bool)> {
    let dx = exact_sub(p1.0, p0.0);
    let dy = exact_sub(p1.1, p0.1);
    let zero = Value::int(0);
    let one = Value::int(1);
    let mut t0 = zero.clone();
    let mut t1 = one.clone();

    let checks = [
        (exact_neg(&dx), exact_sub(p0.0, &rect.min_x)),
        (dx.clone(), exact_sub(&rect.max_x, p0.0)),
        (exact_neg(&dy), exact_sub(p0.1, &rect.min_y)),
        (dy.clone(), exact_sub(&rect.max_y, p0.1)),
    ];

    for (p, q) in &checks {
        match compare(p, &zero)? {
            Ordering::Equal => {
                if compare(q, &zero)? == Ordering::Less {
                    return None;
                }
            }
            Ordering::Less => {
                let r = exact_div(q, p)?;
                if compare(&r, &t1)? == Ordering::Greater {
                    return None;
                }
                if compare(&r, &t0)? == Ordering::Greater {
                    t0 = r;
                }
            }
            Ordering::Greater => {
                let r = exact_div(q, p)?;
                if compare(&r, &t0)? == Ordering::Less {
                    return None;
                }
                if compare(&r, &t1)? == Ordering::Less {
                    t1 = r;
                }
            }
        }
    }

    let clipped = compare(&t0, &zero)? != Ordering::Equal || compare(&t1, &one)? != Ordering::Equal;
    let sx = add(p0.0, &mul(&t0, &dx)?)?;
    let sy = add(p0.1, &mul(&t0, &dy)?)?;
    let ex = add(p0.0, &mul(&t1, &dx)?)?;
    let ey = add(p0.1, &mul(&t1, &dy)?)?;
    Some(([sx, sy], [ex, ey], clipped))
}

/// Fits a resolved view record to `viewport`, clipping edges against `[0, 1] × [0, 1]`.
pub fn fit(resolved: &ResolvedColumns, viewport: Viewport) -> Result<FittedView, ViewRefusal> {
    fit_clipped(resolved, viewport, &ExactRect::unit())
}

/// Fits a resolved view record to `viewport`, clipping edges against `clip_rect` in normalized viewport coordinates.
pub fn fit_clipped(
    resolved: &ResolvedColumns,
    viewport: Viewport,
    clip_rect: &ExactRect,
) -> Result<FittedView, ViewRefusal> {
    let viewport = Viewport::new(viewport.width, viewport.height, viewport.padding)?;
    let encodings = encode_scale(resolved);
    let legend = ScaleLegend {
        value_column: resolved.selectors.value.clone(),
        cuts: resolved.cuts.clone(),
        ink: resolved.ink.clone(),
        size_column: resolved.selectors.size.clone(),
        radii: resolved.radii.clone(),
    };

    if resolved.rows.is_empty() {
        return Ok(FittedView {
            layout: resolved.layout,
            viewport,
            empty: true,
            bounds: FitBounds::Empty,
            legend,
            marks: Vec::new(),
            edges: Vec::new(),
            table_rows: Vec::new(),
            cap_cell_size: None,
        });
    }

    match resolved.layout {
        ViewLayout::Xy => fit_xy(resolved, viewport, clip_rect, encodings, legend),
        ViewLayout::Caps => fit_caps(resolved, viewport, clip_rect, encodings, legend),
        ViewLayout::Table => fit_table(resolved, viewport, encodings, legend),
    }
}

fn fit_xy(
    resolved: &ResolvedColumns,
    viewport: Viewport,
    clip_rect: &ExactRect,
    encodings: Vec<ScaleEncoding>,
    legend: ScaleLegend,
) -> Result<FittedView, ViewRefusal> {
    let mut min_x: Option<&ExactNumber> = None;
    let mut max_x: Option<&ExactNumber> = None;
    let mut min_y: Option<&ExactNumber> = None;
    let mut max_y: Option<&ExactNumber> = None;

    for row in &resolved.rows {
        if let (Some(x), Some(y)) = (&row.x, &row.y) {
            min_x = Some(match min_x {
                None => x,
                Some(cur) if x.exact_cmp(cur) == Ordering::Less => x,
                Some(cur) => cur,
            });
            max_x = Some(match max_x {
                None => x,
                Some(cur) if x.exact_cmp(cur) == Ordering::Greater => x,
                Some(cur) => cur,
            });
            min_y = Some(match min_y {
                None => y,
                Some(cur) if y.exact_cmp(cur) == Ordering::Less => y,
                Some(cur) => cur,
            });
            max_y = Some(match max_y {
                None => y,
                Some(cur) if y.exact_cmp(cur) == Ordering::Greater => y,
                Some(cur) => cur,
            });
        }
    }

    let (Some(min_x), Some(max_x), Some(min_y), Some(max_y)) = (min_x, max_x, min_y, max_y) else {
        // Every row had missing x or y: return empty placed state while keeping rows inspectable.
        let marks = resolved
            .rows
            .iter()
            .zip(encodings)
            .map(|(row, encoding)| PlacedMark {
                row: row.index,
                position: None,
                cap_cell: None,
                link: row.link,
                status: row.status,
                label: row.label.clone(),
                encoding,
            })
            .collect();
        return Ok(FittedView {
            layout: ViewLayout::Xy,
            viewport,
            empty: true,
            bounds: FitBounds::Empty,
            legend,
            marks,
            edges: Vec::new(),
            table_rows: Vec::new(),
            cap_cell_size: None,
        });
    };

    let zero = Value::int(0);
    let two = Value::int(2);
    let w = Value::int(i64::from(viewport.width));
    let h = Value::int(i64::from(viewport.height));
    let pad = Value::int(i64::from(viewport.padding));
    let iw = Value::int(i64::from(viewport.width - 2 * viewport.padding));
    let ih = Value::int(i64::from(viewport.height - 2 * viewport.padding));
    let half = exact_div(&Value::int(1), &two).expect("1/2");

    let dx = exact_sub(max_x.as_value(), min_x.as_value());
    let dy = exact_sub(max_y.as_value(), min_y.as_value());
    let constant_x = compare(&dx, &zero) == Some(Ordering::Equal);
    let constant_y = compare(&dy, &zero) == Some(Ordering::Equal);
    let singleton = constant_x && constant_y;

    let (scale, x_origin, y_origin) = if singleton {
        (zero.clone(), exact_div(&w, &two).unwrap(), exact_div(&h, &two).unwrap())
    } else if constant_x {
        let s = exact_div(&ih, &dy).expect("dy > 0");
        (s, exact_div(&w, &two).unwrap(), pad.clone())
    } else if constant_y {
        let s = exact_div(&iw, &dx).expect("dx > 0");
        (s, pad.clone(), exact_div(&h, &two).unwrap())
    } else {
        // Equal scale in pixels: compare iw * dy vs ih * dx exactly.
        let lhs = mul(&iw, &dy).expect("iw * dy");
        let rhs = mul(&ih, &dx).expect("ih * dx");
        if compare(&lhs, &rhs) != Some(Ordering::Greater) {
            let s = exact_div(&iw, &dx).expect("dx > 0");
            let used_h = mul(&dy, &s).expect("dy * s");
            let y0 = exact_div(&exact_sub(&h, &used_h), &two).unwrap();
            (s, pad.clone(), y0)
        } else {
            let s = exact_div(&ih, &dy).expect("dy > 0");
            let used_w = mul(&dx, &s).expect("dx * s");
            let x0 = exact_div(&exact_sub(&w, &used_w), &two).unwrap();
            (s, x0, pad.clone())
        }
    };

    let mut exact_positions: Vec<Option<[Value; 2]>> = Vec::with_capacity(resolved.rows.len());
    let mut marks = Vec::with_capacity(resolved.rows.len());

    for (row, encoding) in resolved.rows.iter().zip(encodings) {
        let (exact_pos, float_pos) = match (&row.x, &row.y) {
            (Some(x), Some(y)) => {
                let nx = if constant_x {
                    half.clone()
                } else {
                    let px = add(&x_origin, &mul(&exact_sub(x.as_value(), min_x.as_value()), &scale).unwrap()).unwrap();
                    exact_div(&px, &w).unwrap()
                };
                let ny = if constant_y {
                    half.clone()
                } else {
                    let py = add(&y_origin, &mul(&exact_sub(y.as_value(), min_y.as_value()), &scale).unwrap()).unwrap();
                    exact_div(&py, &h).unwrap()
                };
                let fx = exact_to_f32(&nx, "x")?;
                let fy = exact_to_f32(&ny, "y")?;
                (Some([nx, ny]), Some([fx, fy]))
            }
            _ => (None, None),
        };
        exact_positions.push(exact_pos);
        marks.push(PlacedMark {
            row: row.index,
            position: float_pos,
            cap_cell: None,
            link: row.link,
            status: row.status,
            label: row.label.clone(),
            encoding,
        });
    }

    let edges = clip_edges(&resolved.edges, &exact_positions, clip_rect)?;
    Ok(FittedView {
        layout: ViewLayout::Xy,
        viewport,
        empty: false,
        bounds: FitBounds::Xy {
            min_x: min_x.clone(),
            max_x: max_x.clone(),
            min_y: min_y.clone(),
            max_y: max_y.clone(),
            singleton,
            constant_x,
            constant_y,
        },
        legend,
        marks,
        edges,
        table_rows: Vec::new(),
        cap_cell_size: None,
    })
}

fn fit_caps(
    resolved: &ResolvedColumns,
    viewport: Viewport,
    clip_rect: &ExactRect,
    encodings: Vec<ScaleEncoding>,
    legend: ScaleLegend,
) -> Result<FittedView, ViewRefusal> {
    let sheet = CapSheet::shipped();
    let w = Value::int(i64::from(viewport.width));
    let h = Value::int(i64::from(viewport.height));
    let pad = Value::int(i64::from(viewport.padding));
    let iw = Value::int(i64::from(viewport.width - 2 * viewport.padding));
    let ih = Value::int(i64::from(viewport.height - 2 * viewport.padding));
    let cols = Value::int(CAP_COLS as i64);
    let rows_val = Value::int(CAP_ROWS as i64);
    let two = Value::int(2);

    // Fixed grid bounds [0, 30] x [0, 20], equal scale in pixels.
    let lhs = mul(&iw, &rows_val).unwrap();
    let rhs = mul(&ih, &cols).unwrap();
    let (scale, x_origin, y_origin) = if compare(&lhs, &rhs) != Some(Ordering::Greater) {
        let s = exact_div(&iw, &cols).unwrap();
        let used_h = mul(&rows_val, &s).unwrap();
        let y0 = exact_div(&exact_sub(&h, &used_h), &two).unwrap();
        (s, pad.clone(), y0)
    } else {
        let s = exact_div(&ih, &rows_val).unwrap();
        let used_w = mul(&cols, &s).unwrap();
        let x0 = exact_div(&exact_sub(&w, &used_w), &two).unwrap();
        (s, x0, pad.clone())
    };

    let cell_w = exact_to_f32(&exact_div(&scale, &w).unwrap(), "caps")?;
    let cell_h = exact_to_f32(&exact_div(&scale, &h).unwrap(), "caps")?;
    let half = exact_div(&Value::int(1), &two).unwrap();

    let mut exact_positions: Vec<Option<[Value; 2]>> = Vec::with_capacity(resolved.rows.len());
    let mut marks = Vec::with_capacity(resolved.rows.len());

    for (row, encoding) in resolved.rows.iter().zip(encodings) {
        let Some(ResolvedLink::Cap(cap)) = row.link else {
            return Err(ViewRefusal::new(RefusalKind::InvalidLink, "`caps` layout requires a cap link")
                .in_field("link")
                .at_row(row.index));
        };
        let Some((ring_row, ring_col)) = sheet.of(cap) else {
            return Err(ViewRefusal::new(RefusalKind::InvalidLink, format!("cap ID {cap} is outside 0..{MAX_CAPS}"))
                .in_field("link")
                .at_row(row.index));
        };
        // Cell centre: gx = col + 1/2, gy = (19 - row) + 1/2 (ring 0 at top with y upwards).
        let gx = add(&Value::int(ring_col as i64), &half).unwrap();
        let gy = add(&Value::int((CAP_ROWS - 1 - ring_row) as i64), &half).unwrap();
        let px = add(&x_origin, &mul(&gx, &scale).unwrap()).unwrap();
        let py = add(&y_origin, &mul(&gy, &scale).unwrap()).unwrap();
        let nx = exact_div(&px, &w).unwrap();
        let ny = exact_div(&py, &h).unwrap();
        let fx = exact_to_f32(&nx, "x")?;
        let fy = exact_to_f32(&ny, "y")?;
        exact_positions.push(Some([nx, ny]));
        marks.push(PlacedMark {
            row: row.index,
            position: Some([fx, fy]),
            cap_cell: Some((ring_row, ring_col)),
            link: row.link,
            status: row.status,
            label: row.label.clone(),
            encoding,
        });
    }

    let edges = clip_edges(&resolved.edges, &exact_positions, clip_rect)?;
    Ok(FittedView {
        layout: ViewLayout::Caps,
        viewport,
        empty: false,
        bounds: FitBounds::Caps { rows: CAP_ROWS, cols: CAP_COLS, present_caps: resolved.rows.len() },
        legend,
        marks,
        edges,
        table_rows: Vec::new(),
        cap_cell_size: Some([cell_w, cell_h]),
    })
}

fn fit_table(
    resolved: &ResolvedColumns,
    viewport: Viewport,
    encodings: Vec<ScaleEncoding>,
    legend: ScaleLegend,
) -> Result<FittedView, ViewRefusal> {
    let n = resolved.rows.len();
    let w = Value::int(i64::from(viewport.width));
    let h = Value::int(i64::from(viewport.height));
    let pad = Value::int(i64::from(viewport.padding));
    let ih = Value::int(i64::from(viewport.height - 2 * viewport.padding));
    let two = Value::int(2);
    let half_x = exact_div(&exact_div(&w, &two).unwrap(), &w).unwrap();
    let row_step = exact_div(&ih, &Value::int(n as i64)).unwrap();
    let half = exact_div(&Value::int(1), &two).unwrap();
    let top = exact_sub(&h, &pad);

    let mut marks = Vec::with_capacity(n);
    let mut table_rows = Vec::with_capacity(n);
    let fx = exact_to_f32(&half_x, "x")?;

    for (i, (row, encoding)) in resolved.rows.iter().zip(encodings).enumerate() {
        let offset = mul(&add(&Value::int(i as i64), &half).unwrap(), &row_step).unwrap();
        let py = exact_sub(&top, &offset);
        let ny = exact_div(&py, &h).unwrap();
        let fy = exact_to_f32(&ny, "y")?;
        let cells = row.fields.iter().map(|(k, v)| (k.clone(), v.inspection_text())).collect();
        table_rows.push(TableRow {
            row: row.index,
            link: row.link,
            status: row.status,
            cells,
            encoding: encoding.clone(),
        });
        marks.push(PlacedMark {
            row: row.index,
            position: Some([fx, fy]),
            cap_cell: None,
            link: row.link,
            status: row.status,
            label: row.label.clone(),
            encoding,
        });
    }

    Ok(FittedView {
        layout: ViewLayout::Table,
        viewport,
        empty: false,
        bounds: FitBounds::Table { row_count: n, columns: resolved.column_order.clone() },
        legend,
        marks,
        edges: Vec::new(),
        table_rows,
        cap_cell_size: None,
    })
}

fn clip_edges(
    edges: &[[usize; 2]],
    exact_positions: &[Option<[Value; 2]>],
    clip_rect: &ExactRect,
) -> Result<Vec<ClippedEdge>, ViewRefusal> {
    let mut out = Vec::new();
    for &[a, b] in edges {
        let (Some([ax, ay]), Some([bx, by])) = (&exact_positions[a], &exact_positions[b]) else {
            continue;
        };
        if let Some(([sx, sy], [ex, ey], clipped)) = clip_segment_exact((ax, ay), (bx, by), clip_rect) {
            out.push(ClippedEdge {
                from_row: a,
                to_row: b,
                start: [exact_to_f32(&sx, "edges")?, exact_to_f32(&sy, "edges")?],
                end: [exact_to_f32(&ex, "edges")?, exact_to_f32(&ey, "edges")?],
                clipped,
            });
        }
    }
    Ok(out)
}
