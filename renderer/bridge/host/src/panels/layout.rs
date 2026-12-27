//! Exact 2D layout and scale encoding for script-drawn views (V1-05): exact arithmetic for bounds, scaling,
//! Liang-Barsky clipping, and anchored incomplete end marks (Rule 4); binary32 floats only for final drawing.

#![forbid(unsafe_code)]

use std::cmp::Ordering;
use std::collections::BTreeMap;
use std::sync::OnceLock;

use c600_run::value::{add, compare, mul, q5_of, q5_parts, to_approx, Value};

use super::record::{
    ExactNumber, MarkKind, RefusalKind, ResolvedColumns, ResolvedLink, RowStatus, SubjectBounds, ViewLayout,
    ViewRefusal, MAX_CAPS,
};

pub const CAP_ROWS: usize = 20;
pub const CAP_COLS: usize = 30;
pub const CAP_COUNT: usize = CAP_ROWS * CAP_COLS;
pub const DEFAULT_RADIUS_UNIT: u8 = 1;

/// The shipped 20×30 Hopf ring sheet (`tools/looklab/data/samples/jumble/cap-layout.json`).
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

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct CapSheet {
    grid: [[u32; CAP_COLS]; CAP_ROWS],
    place: [(usize, usize); CAP_COUNT],
}

impl CapSheet {
    pub fn shipped() -> &'static CapSheet {
        static SHEET: OnceLock<CapSheet> = OnceLock::new();
        SHEET.get_or_init(|| CapSheet::from_rows(&CAP_RING_SHEET).expect("shipped cap sheet is a valid bijection"))
    }

    pub fn from_rows(rows: &[[u16; CAP_COLS]; CAP_ROWS]) -> Result<CapSheet, ViewRefusal> {
        let (mut grid, mut place, mut seen) = ([[0u32; CAP_COLS]; CAP_ROWS], [(0, 0); CAP_COUNT], [false; CAP_COUNT]);
        for (r, row) in rows.iter().enumerate() {
            for (c, &cap) in row.iter().enumerate() {
                let id = usize::from(cap);
                if id >= CAP_COUNT || seen[id] {
                    return Err(ViewRefusal::new(
                        RefusalKind::InvalidLink,
                        format!("cap sheet not bijective at ({r},{c}): {cap}"),
                    ));
                }
                seen[id] = true;
                grid[r][c] = u32::from(cap);
                place[id] = (r, c);
            }
        }
        Ok(CapSheet { grid, place })
    }

    pub fn at(&self, row: usize, column: isize) -> Option<u32> {
        (row < CAP_ROWS).then(|| self.grid[row][column.rem_euclid(CAP_COLS as isize) as usize])
    }
    pub fn of(&self, cap: u32) -> Option<(usize, usize)> {
        (cap < MAX_CAPS).then(|| self.place[cap as usize])
    }
}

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
        if u64::from(padding) * 2 >= u64::from(width) || u64::from(padding) * 2 >= u64::from(height) {
            return Err(ViewRefusal::new(
                RefusalKind::InvalidViewport,
                "viewport padding leaves no inner drawable area",
            ));
        }
        Ok(Viewport { width, height, padding })
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ExactRect {
    min_x: ExactNumber,
    max_x: ExactNumber,
    min_y: ExactNumber,
    max_y: ExactNumber,
}

impl ExactRect {
    pub fn new(
        min_x: ExactNumber,
        max_x: ExactNumber,
        min_y: ExactNumber,
        max_y: ExactNumber,
    ) -> Result<ExactRect, ViewRefusal> {
        if min_x.exact_cmp(&max_x) == Ordering::Greater {
            return Err(ViewRefusal::new(RefusalKind::InvalidClipRect, "clip rect requires min_x <= max_x")
                .in_field("clip_rect"));
        }
        if min_y.exact_cmp(&max_y) == Ordering::Greater {
            return Err(ViewRefusal::new(RefusalKind::InvalidClipRect, "clip rect requires min_y <= max_y")
                .in_field("clip_rect"));
        }
        Ok(ExactRect { min_x, max_x, min_y, max_y })
    }
    pub fn unit() -> ExactRect {
        ExactRect {
            min_x: ExactNumber::from_i64(0),
            max_x: ExactNumber::from_i64(1),
            min_y: ExactNumber::from_i64(0),
            max_y: ExactNumber::from_i64(1),
        }
    }
    pub fn min_x(&self) -> &ExactNumber {
        &self.min_x
    }
    pub fn max_x(&self) -> &ExactNumber {
        &self.max_x
    }
    pub fn min_y(&self) -> &ExactNumber {
        &self.min_y
    }
    pub fn max_y(&self) -> &ExactNumber {
        &self.max_y
    }
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EncodedInk {
    Bucket { index: usize, token: String },
    Default { token: Option<String> },
    Missing,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum EncodedRadius {
    Units(u8),
    Missing,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaleEncoding {
    pub ink: EncodedInk,
    pub radius: EncodedRadius,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct ScaleLegend {
    pub value_column: String,
    pub cuts: Vec<ExactNumber>,
    pub ink: Vec<String>,
    pub size_column: String,
    pub radii: Vec<ExactNumber>,
}

pub fn bucket_index(value: &ExactNumber, thresholds: &[ExactNumber]) -> usize {
    thresholds.iter().take_while(|t| t.exact_cmp(value) != Ordering::Greater).count()
}

pub fn encode_scale(resolved: &ResolvedColumns) -> Result<Vec<ScaleEncoding>, ViewRefusal> {
    let (has_val, has_sz, default_tok) =
        (!resolved.selectors.value.is_empty(), !resolved.selectors.size.is_empty(), resolved.ink.first().cloned());
    resolved
        .rows
        .iter()
        .map(|row| {
            let ink = if !has_val {
                EncodedInk::Default { token: default_tok.clone() }
            } else if let Some(v) = &row.value {
                let index = bucket_index(v, &resolved.cuts);
                let token = resolved.ink.get(index).cloned().ok_or_else(|| {
                    ViewRefusal::new(RefusalKind::ScaleLengthMismatch, format!("bucket {index} exceeds ink length"))
                        .in_field("ink")
                        .at_row(row.index)
                })?;
                EncodedInk::Bucket { index, token }
            } else {
                EncodedInk::Missing
            };
            let radius = if !has_sz {
                EncodedRadius::Units(DEFAULT_RADIUS_UNIT)
            } else if let Some(s) = &row.size {
                let units = u8::try_from(bucket_index(s, &resolved.radii) + 1).map_err(|_| {
                    ViewRefusal::new(RefusalKind::ScaleLengthMismatch, "radius overflows u8")
                        .in_field("radii")
                        .at_row(row.index)
                })?;
                EncodedRadius::Units(units)
            } else {
                EncodedRadius::Missing
            };
            Ok(ScaleEncoding { ink, radius })
        })
        .collect()
}

#[derive(Clone, Debug, PartialEq)]
pub struct PlacedMark {
    pub row: usize,
    pub position: Option<[f32; 2]>,
    /// For an incomplete row that stands as an end mark: the last complete row before it, whose position it has taken
    /// (Rule 4).
    pub anchor: Option<usize>,
    pub cap_cell: Option<(usize, usize)>,
    pub link: Option<ResolvedLink>,
    pub status: Option<RowStatus>,
    pub mark: Option<MarkKind>,
    pub label: Option<String>,
    pub encoding: ScaleEncoding,
}

#[derive(Clone, Debug, PartialEq)]
pub struct ClippedEdge {
    pub from_row: usize,
    pub to_row: usize,
    pub start: [f32; 2],
    pub end: [f32; 2],
    pub clipped: bool,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub struct TableRow {
    pub row: usize,
    pub link: Option<ResolvedLink>,
    pub status: Option<RowStatus>,
    pub cells: Vec<(String, Option<String>)>,
    pub encoding: ScaleEncoding,
}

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

#[derive(Clone, Debug)]
pub(crate) struct ExactCapGrid {
    pub(crate) x_origin: Value,
    pub(crate) y_origin: Value,
    pub(crate) scale: Value,
}

#[derive(Clone, Debug)]
pub struct FittedView {
    pub(crate) record_digest: String,
    pub(crate) token_table_digest: String,
    pub(crate) subject_bounds: SubjectBounds,
    pub(crate) clip_rect: ExactRect,
    pub(crate) layout: ViewLayout,
    pub(crate) viewport: Viewport,
    pub(crate) empty: bool,
    pub(crate) bounds: FitBounds,
    pub(crate) legend: ScaleLegend,
    pub(crate) marks: Vec<PlacedMark>,
    pub(crate) edges: Vec<ClippedEdge>,
    /// The edges with an end that has no position, and every edge of a table.
    pub(crate) edges_unplaced: Vec<[usize; 2]>,
    pub(crate) edges_outside: usize,
    pub(crate) table_rows: Vec<TableRow>,
    pub(crate) cap_cell_size: Option<[f32; 2]>,
    pub(crate) exact_marks: Vec<Option<[Value; 2]>>,
    pub(crate) exact_cap_grid: Option<ExactCapGrid>,
    pub(crate) exact_table_step: Option<Value>,
}

impl FittedView {
    pub fn record_digest(&self) -> &str {
        &self.record_digest
    }
    pub fn token_table_digest(&self) -> &str {
        &self.token_table_digest
    }
    pub fn subject_bounds(&self) -> SubjectBounds {
        self.subject_bounds
    }
    pub fn clip_rect(&self) -> &ExactRect {
        &self.clip_rect
    }
    pub fn layout(&self) -> ViewLayout {
        self.layout
    }
    pub fn viewport(&self) -> Viewport {
        self.viewport
    }
    pub fn is_empty(&self) -> bool {
        self.empty
    }
    pub fn bounds(&self) -> &FitBounds {
        &self.bounds
    }
    pub fn legend(&self) -> &ScaleLegend {
        &self.legend
    }
    pub fn marks(&self) -> &[PlacedMark] {
        &self.marks
    }
    pub fn edges(&self) -> &[ClippedEdge] {
        &self.edges
    }
    pub fn table_rows(&self) -> &[TableRow] {
        &self.table_rows
    }
    pub fn cap_cell_size(&self) -> Option<[f32; 2]> {
        self.cap_cell_size
    }
    /// Whether clipping has shortened an edge or left one out of [`FittedView::edges`].
    pub fn has_clipped_edges(&self) -> bool {
        self.edges_outside > 0 || self.edges.iter().any(|e| e.clipped)
    }
}

pub(crate) fn exact_neg(v: &Value) -> Option<Value> {
    mul(v, &Value::int(-1))
}
pub(crate) fn exact_sub(a: &Value, b: &Value) -> Option<Value> {
    add(a, &exact_neg(b)?)
}
pub(crate) fn exact_div(a: &Value, b: &Value) -> Option<Value> {
    if compare(b, &Value::int(0))? == Ordering::Equal {
        return None;
    }
    let Value::Record(parts) = q5_parts(b)? else { return None };
    let (pa, pb, pd) = (parts.get("a")?, parts.get("b")?, parts.get("d")?);
    let norm = exact_sub(&mul(pa, pa)?, &mul(&Value::int(5), &mul(pb, pb)?)?)?;
    mul(a, &q5_of(&mul(pd, pa)?, &exact_neg(&mul(pd, pb)?)?, &norm)?)
}

fn arith<T>(opt: Option<T>, field: &str) -> Result<T, ViewRefusal> {
    opt.ok_or_else(|| {
        ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "exact coordinate arithmetic failed").in_field(field)
    })
}

pub fn exact_to_f32(value: &Value, field: &str) -> Result<f32, ViewRefusal> {
    let approx = to_approx(value, 53).ok_or_else(|| {
        ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "cannot convert non-exact value").in_field(field)
    })?;
    if approx.is_zero() {
        return Ok(0.0);
    }
    let top_exp = approx.exponent + (128 - approx.mantissa.leading_zeros()) as i128 - 1;
    if top_exp < -150 {
        return Ok(0.0);
    }
    if top_exp > 127 {
        return Err(
            ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "coordinate overflows finite binary32").in_field(field)
        );
    }
    let bits = approx.f64_bits().ok_or_else(|| {
        ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "coordinate outside binary64 range").in_field(field)
    })?;
    let v = f64::from_bits(bits) as f32;
    v.is_finite()
        .then_some(v)
        .ok_or_else(|| ViewRefusal::new(RefusalKind::NonFiniteCoordinate, "coordinate is not finite").in_field(field))
}

pub fn clip_segment_exact(
    p0: (&ExactNumber, &ExactNumber),
    p1: (&ExactNumber, &ExactNumber),
    rect: &ExactRect,
) -> Option<([Value; 2], [Value; 2], bool)> {
    clip_segment_values((p0.0.as_value(), p0.1.as_value()), (p1.0.as_value(), p1.1.as_value()), rect)
}

fn clip_segment_values(
    p0: (&Value, &Value),
    p1: (&Value, &Value),
    rect: &ExactRect,
) -> Option<([Value; 2], [Value; 2], bool)> {
    let (dx, dy, zero, one) = (exact_sub(p1.0, p0.0)?, exact_sub(p1.1, p0.1)?, Value::int(0), Value::int(1));
    let (mut t0, mut t1) = (zero.clone(), one.clone());
    for (p, q) in [
        (exact_neg(&dx)?, exact_sub(p0.0, rect.min_x.as_value())?),
        (dx.clone(), exact_sub(rect.max_x.as_value(), p0.0)?),
        (exact_neg(&dy)?, exact_sub(p0.1, rect.min_y.as_value())?),
        (dy.clone(), exact_sub(rect.max_y.as_value(), p0.1)?),
    ] {
        match compare(&p, &zero)? {
            Ordering::Equal => {
                if compare(&q, &zero)? == Ordering::Less {
                    return None;
                }
            }
            Ordering::Less => {
                let r = exact_div(&q, &p)?;
                if compare(&r, &t1)? == Ordering::Greater {
                    return None;
                }
                if compare(&r, &t0)? == Ordering::Greater {
                    t0 = r;
                }
            }
            Ordering::Greater => {
                let r = exact_div(&q, &p)?;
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
    Some((
        [add(p0.0, &mul(&t0, &dx)?)?, add(p0.1, &mul(&t0, &dy)?)?],
        [add(p0.0, &mul(&t1, &dx)?)?, add(p0.1, &mul(&t1, &dy)?)?],
        clipped,
    ))
}

struct VpExact {
    w: Value,
    h: Value,
    pad: Value,
    iw: Value,
    ih: Value,
    two: Value,
    half: Value,
}

impl VpExact {
    fn of(vp: Viewport, f: &str) -> Result<VpExact, ViewRefusal> {
        let two = Value::int(2);
        Ok(VpExact {
            w: Value::int(i64::from(vp.width)),
            h: Value::int(i64::from(vp.height)),
            pad: Value::int(i64::from(vp.padding)),
            iw: Value::int(i64::from(vp.width - 2 * vp.padding)),
            ih: Value::int(i64::from(vp.height - 2 * vp.padding)),
            half: arith(exact_div(&Value::int(1), &two), f)?,
            two,
        })
    }

    fn equal_scale(&self, dx: &Value, dy: &Value, f: &str) -> Result<(Value, Value, Value), ViewRefusal> {
        let (lhs, rhs) = (arith(mul(&self.iw, dy), f)?, arith(mul(&self.ih, dx), f)?);
        if compare(&lhs, &rhs) != Some(Ordering::Greater) {
            let s = arith(exact_div(&self.iw, dx), f)?;
            let y0 = arith(exact_div(&arith(exact_sub(&self.h, &arith(mul(dy, &s), f)?), f)?, &self.two), f)?;
            Ok((s, self.pad.clone(), y0))
        } else {
            let s = arith(exact_div(&self.ih, dy), f)?;
            let x0 = arith(exact_div(&arith(exact_sub(&self.w, &arith(mul(dx, &s), f)?), f)?, &self.two), f)?;
            Ok((s, x0, self.pad.clone()))
        }
    }
}

pub fn fit(resolved: &ResolvedColumns, viewport: Viewport) -> Result<FittedView, ViewRefusal> {
    fit_clipped(resolved, viewport, &ExactRect::unit())
}

pub fn fit_clipped(
    resolved: &ResolvedColumns,
    viewport: Viewport,
    clip_rect: &ExactRect,
) -> Result<FittedView, ViewRefusal> {
    let viewport = Viewport::new(viewport.width, viewport.height, viewport.padding)?;
    let encodings = encode_scale(resolved)?;
    let legend = ScaleLegend {
        value_column: resolved.selectors.value.clone(),
        cuts: resolved.cuts.clone(),
        ink: resolved.ink.clone(),
        size_column: resolved.selectors.size.clone(),
        radii: resolved.radii.clone(),
    };
    if resolved.rows.is_empty() {
        return Ok(empty_fitted(resolved, viewport, clip_rect, legend, Vec::new()));
    }
    match resolved.layout {
        ViewLayout::Xy => fit_xy(resolved, viewport, clip_rect, encodings, legend),
        ViewLayout::Caps => fit_caps(resolved, viewport, clip_rect, encodings, legend),
        ViewLayout::Table | ViewLayout::Puzzle => fit_table(resolved, viewport, clip_rect, encodings, legend),
    }
}

fn empty_fitted(
    resolved: &ResolvedColumns,
    viewport: Viewport,
    clip_rect: &ExactRect,
    legend: ScaleLegend,
    marks: Vec<PlacedMark>,
) -> FittedView {
    let exact_marks = vec![None; marks.len()];
    FittedView {
        record_digest: resolved.record_digest.clone(),
        token_table_digest: resolved.token_table_digest.clone(),
        subject_bounds: resolved.bounds,
        clip_rect: clip_rect.clone(),
        layout: resolved.layout,
        viewport,
        empty: true,
        bounds: FitBounds::Empty,
        legend,
        marks,
        edges: Vec::new(),
        edges_unplaced: resolved.edges.clone(),
        edges_outside: 0,
        table_rows: Vec::new(),
        cap_cell_size: None,
        exact_marks,
        exact_cap_grid: None,
        exact_table_step: None,
    }
}

fn fit_xy(
    resolved: &ResolvedColumns,
    viewport: Viewport,
    clip_rect: &ExactRect,
    encodings: Vec<ScaleEncoding>,
    legend: ScaleLegend,
) -> Result<FittedView, ViewRefusal> {
    let mut minmax: Option<(&ExactNumber, &ExactNumber, &ExactNumber, &ExactNumber)> = None;
    for row in &resolved.rows {
        if let (Some(x), Some(y)) = (&row.x, &row.y) {
            minmax = Some(match minmax {
                None => (x, x, y, y),
                Some((min_x, max_x, min_y, max_y)) => (
                    if x < min_x { x } else { min_x },
                    if x > max_x { x } else { max_x },
                    if y < min_y { y } else { min_y },
                    if y > max_y { y } else { max_y },
                ),
            });
        }
    }
    let Some((min_x, max_x, min_y, max_y)) = minmax else {
        let marks = resolved
            .rows
            .iter()
            .zip(encodings)
            .map(|(r, encoding)| PlacedMark {
                row: r.index,
                position: None,
                anchor: None,
                cap_cell: None,
                link: r.link,
                status: r.status,
                mark: r.mark,
                label: r.label.clone(),
                encoding,
            })
            .collect();
        return Ok(empty_fitted(resolved, viewport, clip_rect, legend, marks));
    };

    let vp = VpExact::of(viewport, "viewport")?;
    let zero = Value::int(0);
    let (center_x, center_y) =
        (arith(exact_div(&vp.w, &vp.two), "viewport")?, arith(exact_div(&vp.h, &vp.two), "viewport")?);
    let (dx, dy) = (
        arith(exact_sub(max_x.as_value(), min_x.as_value()), "x")?,
        arith(exact_sub(max_y.as_value(), min_y.as_value()), "y")?,
    );
    let (constant_x, constant_y) =
        (compare(&dx, &zero) == Some(Ordering::Equal), compare(&dy, &zero) == Some(Ordering::Equal));
    let singleton = constant_x && constant_y;
    let (scale, x_origin, y_origin) = if singleton {
        (zero.clone(), center_x.clone(), center_y.clone())
    } else if constant_x {
        (arith(exact_div(&vp.ih, &dy), "y")?, center_x.clone(), vp.pad.clone())
    } else if constant_y {
        (arith(exact_div(&vp.iw, &dx), "x")?, vp.pad.clone(), center_y.clone())
    } else {
        vp.equal_scale(&dx, &dy, "x")?
    };

    let (mut exact_norm, mut exact_marks, mut marks) = (
        Vec::with_capacity(resolved.rows.len()),
        Vec::with_capacity(resolved.rows.len()),
        Vec::with_capacity(resolved.rows.len()),
    );
    for (row, encoding) in resolved.rows.iter().zip(encodings) {
        let (norm_pos, px_pos, float_pos) = match (&row.x, &row.y) {
            (Some(x), Some(y)) => {
                let (px, nx) = if constant_x {
                    (center_x.clone(), vp.half.clone())
                } else {
                    let px = arith(
                        add(
                            &x_origin,
                            &arith(mul(&arith(exact_sub(x.as_value(), min_x.as_value()), "x")?, &scale), "x")?,
                        ),
                        "x",
                    )?;
                    (px.clone(), arith(exact_div(&px, &vp.w), "x")?)
                };
                let (py, ny) = if constant_y {
                    (center_y.clone(), vp.half.clone())
                } else {
                    let py = arith(
                        add(
                            &y_origin,
                            &arith(mul(&arith(exact_sub(y.as_value(), min_y.as_value()), "y")?, &scale), "y")?,
                        ),
                        "y",
                    )?;
                    (py.clone(), arith(exact_div(&py, &vp.h), "y")?)
                };
                (
                    Some([nx.clone(), ny.clone()]),
                    Some([px, py]),
                    Some([exact_to_f32(&nx, "x")?, exact_to_f32(&ny, "y")?]),
                )
            }
            _ => (None, None, None),
        };
        exact_norm.push(norm_pos);
        exact_marks.push(px_pos);
        marks.push(PlacedMark {
            row: row.index,
            position: float_pos,
            anchor: None,
            cap_cell: None,
            link: row.link,
            status: row.status,
            mark: row.mark,
            label: row.label.clone(),
            encoding,
        });
    }

    // Rule 4 (V1C-03): an incomplete row stands as an end mark, visible and pickable, on the last complete row before
    // it: the one from which the fewest edges lead to it through incomplete rows, and the lowest of several. The rows
    // are reached edge by edge from the complete ones, so the order of the edges makes no difference.
    let mut incomplete_after = vec![Vec::new(); marks.len()];
    for &[a, b] in &resolved.edges {
        if resolved.rows[b].status == Some(RowStatus::Incomplete) {
            incomplete_after[a].push(b);
        }
    }
    let mut reached: Vec<usize> = (0..marks.len()).filter(|&row| marks[row].position.is_some()).collect();
    while !reached.is_empty() {
        let mut next: BTreeMap<usize, usize> = BTreeMap::new();
        for &a in &reached {
            let complete = marks[a].anchor.unwrap_or(a);
            for &b in incomplete_after[a].iter().filter(|&&b| marks[b].position.is_none()) {
                next.entry(b).and_modify(|least| *least = complete.min(*least)).or_insert(complete);
            }
        }
        for (&b, &complete) in &next {
            exact_norm[b] = exact_norm[complete].clone();
            exact_marks[b] = exact_marks[complete].clone();
            marks[b].position = marks[complete].position;
            marks[b].anchor = Some(complete);
        }
        reached = next.into_keys().collect();
    }

    let (edges, edges_unplaced, edges_outside) = clip_edges(&resolved.edges, &exact_norm, clip_rect)?;
    Ok(FittedView {
        record_digest: resolved.record_digest.clone(),
        token_table_digest: resolved.token_table_digest.clone(),
        subject_bounds: resolved.bounds,
        clip_rect: clip_rect.clone(),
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
        edges_unplaced,
        edges_outside,
        table_rows: Vec::new(),
        cap_cell_size: None,
        exact_marks,
        exact_cap_grid: None,
        exact_table_step: None,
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
    let vp = VpExact::of(viewport, "caps")?;
    let (scale, x_origin, y_origin) =
        vp.equal_scale(&Value::int(CAP_COLS as i64), &Value::int(CAP_ROWS as i64), "caps")?;
    let cell_w = exact_to_f32(&arith(exact_div(&scale, &vp.w), "caps")?, "caps")?;
    let cell_h = exact_to_f32(&arith(exact_div(&scale, &vp.h), "caps")?, "caps")?;
    let (mut exact_norm, mut exact_marks, mut marks) = (
        Vec::with_capacity(resolved.rows.len()),
        Vec::with_capacity(resolved.rows.len()),
        Vec::with_capacity(resolved.rows.len()),
    );

    for (row, encoding) in resolved.rows.iter().zip(encodings) {
        let Some(ResolvedLink::Cap(cap)) = row.link else {
            return Err(ViewRefusal::new(RefusalKind::InvalidLink, "`caps` layout requires a cap link")
                .in_field("link")
                .at_row(row.index));
        };
        let Some((rr, rc)) = sheet.of(cap) else {
            return Err(ViewRefusal::new(RefusalKind::InvalidLink, format!("cap {cap} outside 0..{MAX_CAPS}"))
                .in_field("link")
                .at_row(row.index));
        };
        let px = arith(
            add(&x_origin, &arith(mul(&arith(add(&Value::int(rc as i64), &vp.half), "caps")?, &scale), "caps")?),
            "caps",
        )?;
        let py = arith(
            add(
                &y_origin,
                &arith(mul(&arith(add(&Value::int((CAP_ROWS - 1 - rr) as i64), &vp.half), "caps")?, &scale), "caps")?,
            ),
            "caps",
        )?;
        let (nx, ny) = (arith(exact_div(&px, &vp.w), "x")?, arith(exact_div(&py, &vp.h), "y")?);
        marks.push(PlacedMark {
            row: row.index,
            position: Some([exact_to_f32(&nx, "x")?, exact_to_f32(&ny, "y")?]),
            anchor: None,
            cap_cell: Some((rr, rc)),
            link: row.link,
            status: row.status,
            mark: row.mark,
            label: row.label.clone(),
            encoding,
        });
        exact_norm.push(Some([nx, ny]));
        exact_marks.push(Some([px, py]));
    }
    let (edges, edges_unplaced, edges_outside) = clip_edges(&resolved.edges, &exact_norm, clip_rect)?;
    Ok(FittedView {
        record_digest: resolved.record_digest.clone(),
        token_table_digest: resolved.token_table_digest.clone(),
        subject_bounds: resolved.bounds,
        clip_rect: clip_rect.clone(),
        layout: ViewLayout::Caps,
        viewport,
        empty: false,
        bounds: FitBounds::Caps { rows: CAP_ROWS, cols: CAP_COLS, present_caps: resolved.rows.len() },
        legend,
        marks,
        edges,
        edges_unplaced,
        edges_outside,
        table_rows: Vec::new(),
        cap_cell_size: Some([cell_w, cell_h]),
        exact_marks,
        exact_cap_grid: Some(ExactCapGrid { x_origin, y_origin, scale }),
        exact_table_step: None,
    })
}

fn fit_table(
    resolved: &ResolvedColumns,
    viewport: Viewport,
    clip_rect: &ExactRect,
    encodings: Vec<ScaleEncoding>,
    legend: ScaleLegend,
) -> Result<FittedView, ViewRefusal> {
    let n = resolved.rows.len();
    let vp = VpExact::of(viewport, "table")?;
    let center_x = arith(exact_div(&vp.w, &vp.two), "table")?;
    let fx = exact_to_f32(&arith(exact_div(&center_x, &vp.w), "table")?, "x")?;
    let row_step = arith(exact_div(&vp.ih, &Value::int(n as i64)), "table")?;
    let top = arith(exact_sub(&vp.h, &vp.pad), "table")?;
    let (mut marks, mut exact_marks, mut exact_norm, mut table_rows) =
        (Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n), Vec::with_capacity(n));

    for (i, (row, encoding)) in resolved.rows.iter().zip(encodings).enumerate() {
        let py = arith(
            exact_sub(&top, &arith(mul(&arith(add(&Value::int(i as i64), &vp.half), "table")?, &row_step), "table")?),
            "table",
        )?;
        let ny = arith(exact_div(&py, &vp.h), "y")?;
        let fy = exact_to_f32(&ny, "y")?;
        let cells = row.fields.iter().map(|(k, v)| (k.clone(), v.inspection_text())).collect();
        table_rows.push(TableRow {
            row: row.index,
            link: row.link,
            status: row.status,
            cells,
            encoding: encoding.clone(),
        });
        exact_norm.push(Some([vp.half.clone(), ny]));
        exact_marks.push(Some([center_x.clone(), py]));
        marks.push(PlacedMark {
            row: row.index,
            position: Some([fx, fy]),
            anchor: None,
            cap_cell: None,
            link: row.link,
            status: row.status,
            mark: row.mark,
            label: row.label.clone(),
            encoding,
        });
    }
    let (edges, edges_unplaced, edges_outside) = if resolved.layout == ViewLayout::Puzzle {
        clip_edges(&resolved.edges, &exact_norm, clip_rect)?
    } else {
        (Vec::new(), resolved.edges.clone(), 0)
    };
    Ok(FittedView {
        record_digest: resolved.record_digest.clone(),
        token_table_digest: resolved.token_table_digest.clone(),
        subject_bounds: resolved.bounds,
        clip_rect: clip_rect.clone(),
        layout: resolved.layout,
        viewport,
        empty: false,
        bounds: FitBounds::Table { row_count: n, columns: resolved.column_order.clone() },
        legend,
        marks,
        edges,
        edges_unplaced,
        edges_outside,
        table_rows,
        cap_cell_size: None,
        exact_marks,
        exact_cap_grid: None,
        exact_table_step: Some(row_step),
    })
}

/// The edges between placed rows inside `clip_rect`, the edges with an end that has no position, and how many edges
/// between placed rows lie wholly outside `clip_rect`. The edge from a row to an end mark that stands on it has no length.
fn clip_edges(
    edges: &[[usize; 2]],
    exact_positions: &[Option<[Value; 2]>],
    clip_rect: &ExactRect,
) -> Result<(Vec<ClippedEdge>, Vec<[usize; 2]>, usize), ViewRefusal> {
    let (mut out, mut unplaced, mut outside) = (Vec::new(), Vec::new(), 0);
    for (idx, &[a, b]) in edges.iter().enumerate() {
        let pa = exact_positions.get(a).ok_or_else(|| {
            ViewRefusal::new(RefusalKind::InvalidEdge, format!("edge [{a},{b}] start out of range"))
                .in_field("edges")
                .at_row(idx)
        })?;
        let pb = exact_positions.get(b).ok_or_else(|| {
            ViewRefusal::new(RefusalKind::InvalidEdge, format!("edge [{a},{b}] end out of range"))
                .in_field("edges")
                .at_row(idx)
        })?;
        let (Some([ax, ay]), Some([bx, by])) = (pa, pb) else {
            unplaced.push([a, b]);
            continue;
        };
        let Some(([sx, sy], [ex, ey], clipped)) = clip_segment_values((ax, ay), (bx, by), clip_rect) else {
            outside += 1;
            continue;
        };
        out.push(ClippedEdge {
            from_row: a,
            to_row: b,
            start: [exact_to_f32(&sx, "edges")?, exact_to_f32(&sy, "edges")?],
            end: [exact_to_f32(&ex, "edges")?, exact_to_f32(&ey, "edges")?],
            clipped,
        });
    }
    Ok((out, unplaced, outside))
}
