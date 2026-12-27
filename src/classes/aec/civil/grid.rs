//! Grid surfaces (`AECC_GRID_SURFACE`): an empty grid, a grid read from a
//! DEM file and a grid volume surface share the class.
//!
//! The record opens as a TIN surface's does (`tin::definitions_at`), with
//! the definitions block (a DEM file, kind 7, or a grid volume's
//! comparison, kind 3; an empty grid keeps the 41 bits [`EMPTY_HEAD`] in
//! place of the head and no definitions), the elevation ranges, `BL
//! options` and 2 bits. The grid follows:
//!
//! ```text
//! RL -1, BD 0, BD 0, B 0, BD origin x, BD origin y, BD spacing x,
//! BD spacing y, BD orientation (radians), BL 29, BL 37, 24 bits,
//! 3 BD as stored (an empty grid: its spacing and orientation; a DEM
//!   grid 0, 0, 0; a volume grid 1, 1, 0), the build options' elevation
//!   limits (BL flags, BD minimum, BD maximum; a DEM grid the "Create
//!   Surface from DEM" command makes: below -1000 left out; others 0, 0, 0),
//! BL columns, BL first column, BL rows, BL first row,
//! BD minimum elevation, BD maximum elevation (+inf, -inf when empty),
//! BL nodes with an elevation, BL complete cells,
//! columns x RL the column's first row,
//! columns + 1 x RL node offsets (0, then the running node count; none
//!   without columns),
//! per node RD elevation, RL flags, RL -1,
//! BL 0, BL 0, 3 bits 100, BS 0x04BE
//! ```
//!
//! A grid of a million nodes or more is kept in a file beside the drawing
//! (`<drawing name><suffix>`, the suffix `_<handle>.grs` the record's last
//! string): the record then ends after the orientation with 3 bits 000 and
//! RS 0x04BE, and the file is a zip archive of one member that holds the
//! rest little-endian:
//!
//! ```text
//! "GRS01", 40 zero bytes, RL flags, RD minimum, RD maximum (the build
//! options' elevation limits), RL columns, RL first column, RL rows,
//! RL first row, RD minimum elevation, RD maximum elevation, RL nodes with
//! an elevation, RL complete cells, columns x RL the column's first row,
//! columns + 1 x RL node offsets, per node RD elevation, RL flags, RL -1
//! ```
//!
//! Recorded 2026-12-02 on DEM grids of 300², 700², 720², 740², 900² and
//! 999 x 1001 nodes (in the drawing) and 1000², 1500² and 5485 x 4838
//! (in the file).
//!
//! Node `k` of column `c` sits at grid index `(first column + c, the
//! column's first row + k)`; its plan position is the origin plus the index
//! times the spacing, turned by the orientation about the origin. Node
//! flags: bit 0 an elevation (0x1400 a hole inside a column), 0x6 the node
//! is the lower left corner of a complete cell (0x1407). A DEM grid's
//! origin is the first cell's centre (the file's lower left corner plus
//! half a cell) and its first column and row are 0; a volume grid's origin
//! is (0, 0) and its first column and row are the indices of the overlap's
//! lower left node. Recorded 2026-12-01 on empty grids (10/10/0, 20/15/0,
//! 10/10/30°), DEM grids (15 x 12, 15 x 6, 20 x 4, 9 x 9, 30 x 3 with
//! two no-data cells, other origins, cell sizes and elevations) and grid
//! volumes (10/10/0, 20/15/0, 10/10/30°): every node, count and extent
//! matches the application's (its `GetGeneralProperties` extents and
//! elevation range, the DEM files' values).

use super::bits::Bits;
use super::tin::{self, Definitions};
use crate::types::{Vector2, Vector3};

/// The head an empty grid keeps in place of the definitions head (no
/// definitions follow).
pub(super) const EMPTY_HEAD: &str = "10000000101000000010100000001100100000001";
/// The 24 bits after `BL 29, BL 37`.
pub(super) const GRID_MARK: &str = "001100110000001100011010";
pub(super) const NODE_VALUE: i32 = 0x1401;
pub(super) const NODE_CELL: i32 = 0x1407;
pub(super) const NODE_HOLE: i32 = 0x1400;

/// One grid column: its first row and its nodes upward, `None` a hole.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GridColumn {
    pub first_row: i32,
    pub nodes: Vec<Option<f64>>,
}

/// A grid surface's grid.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GridSurface {
    pub origin: Vector2,
    pub spacing: Vector2,
    /// Radians, counter-clockwise.
    pub orientation: f64,
    /// Grid index of the first column.
    pub first_column: i32,
    /// Lowest row index and row count of the grid.
    pub first_row: i32,
    pub rows: u32,
    pub columns: Vec<GridColumn>,
    /// The three values after the grid mark, as stored (see the module header).
    pub stored: [f64; 3],
    /// The surface's build options on elevations.
    pub build_options: ElevationLimits,
}

/// Build options that leave out elevations below a minimum or above a
/// maximum (`BL flags, BD minimum, BD maximum`); the limits are kept while
/// their flag is off.
#[derive(Debug, Clone, Copy, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ElevationLimits {
    pub flags: i32,
    pub minimum: f64,
    pub maximum: f64,
}

impl ElevationLimits {
    /// Elevations below `minimum` are left out.
    pub const EXCLUDE_MINIMUM: i32 = 2;
    /// Elevations above `maximum` are left out.
    pub const EXCLUDE_MAXIMUM: i32 = 4;

    /// `true` when the limits leave elevation `z` out.
    pub fn excludes(&self, z: f64) -> bool {
        self.flags & Self::EXCLUDE_MINIMUM != 0 && z < self.minimum || self.flags & Self::EXCLUDE_MAXIMUM != 0 && z > self.maximum
    }
}

impl GridSurface {
    /// Plan position of grid index `(i, j)`.
    pub fn position(&self, i: i32, j: i32) -> Vector2 {
        let (dx, dy) = (f64::from(i) * self.spacing.x, f64::from(j) * self.spacing.y);
        let (s, c) = self.orientation.sin_cos();
        Vector2::new(self.origin.x + dx * c - dy * s, self.origin.y + dx * s + dy * c)
    }

    /// Elevation at grid index `(i, j)`, `None` outside the grid or in a hole.
    pub fn elevation(&self, i: i32, j: i32) -> Option<f64> {
        let column = self.columns.get(usize::try_from(i - self.first_column).ok()?)?;
        *column.nodes.get(usize::try_from(j - column.first_row).ok()?)?
    }

    /// Every node with an elevation.
    pub fn nodes(&self) -> impl Iterator<Item = Vector3> + '_ {
        self.columns.iter().enumerate().flat_map(move |(c, column)| {
            column.nodes.iter().enumerate().filter_map(move |(k, z)| {
                let p = self.position(self.first_column + c as i32, column.first_row + k as i32);
                z.map(|z| Vector3::new(p.x, p.y, z))
            })
        })
    }

    /// Lower left indices of the complete cells (all four nodes have an elevation).
    pub fn cells(&self) -> impl Iterator<Item = (i32, i32)> + '_ {
        self.columns.iter().enumerate().flat_map(move |(c, column)| {
            let i = self.first_column + c as i32;
            (0..column.nodes.len() as i32).map(move |k| (i, column.first_row + k)).filter(move |&(i, j)| self.is_cell(i, j))
        })
    }

    pub(super) fn is_cell(&self, i: i32, j: i32) -> bool {
        [(0, 0), (1, 0), (0, 1), (1, 1)].iter().all(|(a, b)| self.elevation(i + a, j + b).is_some())
    }

    /// The minimum and maximum node elevations, `None` without nodes.
    pub fn elevation_range(&self) -> Option<(f64, f64)> {
        self.columns.iter().flat_map(|c| c.nodes.iter().flatten()).fold(None, |r, &z| Some(r.map_or((z, z), |(a, b): (f64, f64)| (a.min(z), b.max(z)))))
    }

    /// The grid as a TIN: each complete cell split along its lower left to
    /// upper right diagonal, for drawing (borders, contours, triangles).
    pub fn to_tin(&self) -> tin::TinSurface {
        use std::collections::HashMap;
        let mut index: HashMap<(i32, i32), u32> = HashMap::new();
        let mut vertices = Vec::new();
        let mut at = |i: i32, j: i32, vertices: &mut Vec<tin::TinVertex>| -> u32 {
            *index.entry((i, j)).or_insert_with(|| {
                let p = self.position(i, j);
                vertices.push(tin::TinVertex { position: Vector3::new(p.x, p.y, self.elevation(i, j).unwrap_or(0.0)), flags: 0x80, triangle: -1 });
                (vertices.len() - 1) as u32
            })
        };
        let mut triangles: Vec<[u32; 3]> = Vec::new();
        let cells: Vec<(i32, i32)> = self.cells().collect();
        for (i, j) in cells {
            let [a, b, c, d] = [(i, j), (i + 1, j), (i + 1, j + 1), (i, j + 1)].map(|(x, y)| at(x, y, &mut vertices));
            triangles.push([a, b, c]);
            triangles.push([a, c, d]);
        }
        // Neighbours across shared edges.
        let mut edges: HashMap<(u32, u32), usize> = HashMap::new();
        for (t, tri) in triangles.iter().enumerate() {
            for e in 0..3 {
                edges.insert((tri[e], tri[(e + 1) % 3]), t);
            }
        }
        let triangles = triangles
            .iter()
            .map(|tri| tin::TinTriangle { vertices: *tri, neighbors: [0, 1, 2].map(|e| edges.get(&(tri[(e + 1) % 3], tri[e])).map_or(-1, |t| *t as i32)), flags: 0 })
            .collect();
        tin::TinSurface { vertices, triangles, corners: [0; 4] }
    }
}

/// The definitions of a grid record: the TIN layout, or an empty grid's head.
pub(super) fn definitions(bits: &mut Bits<'_>) -> Option<Definitions> {
    let at = bits.pos;
    if let Some(d) = tin::read_definitions(bits) {
        return Some(d);
    }
    bits.pos = at;
    for c in EMPTY_HEAD.bytes() {
        (bits.bit()? == (c == b'1')).then_some(())?;
    }
    let ranges = tin::elevation_ranges(bits)?;
    bits.bit_long()?;
    bits.skip(2)?;
    Some(Definitions { list: Vec::new(), auto_rebuild: false, ranges, ranges_at: None, form: tin::DefinitionsForm::Counted })
}

/// The record up to the grid's orientation: the bits there, the origin,
/// the spacing and the orientation.
fn head<'a>(data: &'a [u8], start: usize, end: usize) -> Option<(Bits<'a>, Vector2, Vector2, f64)> {
    let mut bits = Bits::new(data, tin::definitions_at(data, start, end)?, end);
    definitions(&mut bits)?;
    (bits.raw_long()? == -1).then_some(())?;
    bits.bit_double()?;
    bits.bit_double()?;
    bits.bit()?;
    let origin = Vector2::new(bits.bit_double()?, bits.bit_double()?);
    let spacing = Vector2::new(bits.bit_double()?, bits.bit_double()?);
    let orientation = bits.bit_double()?;
    Some((bits, origin, spacing, orientation))
}

/// Grids of this many nodes or more are kept in a file beside the drawing.
pub const FILE_NODES: usize = 1_000_000;

/// The member of a grid's file (zip it as the archive's one member): the
/// layout the module header gives, then 12 zero bytes.
pub fn grid_file_member(grid: &GridSurface) -> Vec<u8> {
    let mut out = Vec::new();
    out.extend_from_slice(b"GRS01");
    out.extend_from_slice(&[0; 40]);
    out.extend_from_slice(&grid.build_options.flags.to_le_bytes());
    out.extend_from_slice(&grid.build_options.minimum.to_le_bytes());
    out.extend_from_slice(&grid.build_options.maximum.to_le_bytes());
    for v in [grid.columns.len() as i32, grid.first_column, grid.rows as i32, grid.first_row] {
        out.extend_from_slice(&v.to_le_bytes());
    }
    let (lo, hi) = grid.elevation_range().unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
    out.extend_from_slice(&lo.to_le_bytes());
    out.extend_from_slice(&hi.to_le_bytes());
    out.extend_from_slice(&(grid.nodes().count() as i32).to_le_bytes());
    out.extend_from_slice(&(grid.cells().count() as i32).to_le_bytes());
    for c in &grid.columns {
        out.extend_from_slice(&c.first_row.to_le_bytes());
    }
    let mut at = 0i32;
    out.extend_from_slice(&at.to_le_bytes());
    for c in &grid.columns {
        at += c.nodes.len() as i32;
        out.extend_from_slice(&at.to_le_bytes());
    }
    for (k, c) in grid.columns.iter().enumerate() {
        let i = grid.first_column + k as i32;
        for (n, z) in c.nodes.iter().enumerate() {
            let flags = match z {
                None => NODE_HOLE,
                Some(_) if grid.is_cell(i, c.first_row + n as i32) => NODE_CELL,
                Some(_) => NODE_VALUE,
            };
            out.extend_from_slice(&z.unwrap_or(0.0).to_le_bytes());
            out.extend_from_slice(&flags.to_le_bytes());
            out.extend_from_slice(&(-1i32).to_le_bytes());
        }
    }
    out.extend_from_slice(&[0; 12]);
    out
}

/// `true` when the grid's nodes are kept in a file beside the drawing.
pub(super) fn in_file(data: &[u8], start: usize, end: usize) -> bool {
    head(data, start, end).is_some_and(|(bits, ..)| bits.remaining() < 32)
}

/// A grid kept in a file: the record's placement and the file member's
/// nodes (`grs`, the member unzipped).
pub(super) fn from_file(data: &[u8], start: usize, end: usize, grs: &[u8]) -> Option<GridSurface> {
    let (bits, origin, spacing, orientation) = head(data, start, end)?;
    (bits.remaining() < 32 && grs.get(..5)? == b"GRS01").then_some(())?;
    let mut at = 45;
    let mut long = || -> Option<i32> {
        let v = i32::from_le_bytes(grs.get(at..at + 4)?.try_into().ok()?);
        at += 4;
        Some(v)
    };
    let flags = long()?;
    let double = |at: usize| -> Option<f64> { Some(f64::from_le_bytes(grs.get(at..at + 8)?.try_into().ok()?)) };
    let build_options = ElevationLimits { flags, minimum: double(49)?, maximum: double(57)? };
    let mut at = 65;
    let mut long = || -> Option<i32> {
        let v = i32::from_le_bytes(grs.get(at..at + 4)?.try_into().ok()?);
        at += 4;
        Some(v)
    };
    let count = usize::try_from(long()?).ok()?;
    let first_column = long()?;
    let rows = u32::try_from(long()?).ok()?;
    let first_row = long()?;
    let mut at = 105;
    let table = |n: usize, at: &mut usize| -> Option<Vec<i32>> {
        let bytes = grs.get(*at..*at + n.checked_mul(4)?)?;
        *at += n * 4;
        Some(bytes.as_chunks::<4>().0.iter().map(|b| i32::from_le_bytes(*b)).collect())
    };
    let starts = table(count, &mut at)?;
    let offsets: Vec<usize> = table(count + 1, &mut at)?.into_iter().map(usize::try_from).collect::<Result<_, _>>().ok()?;
    let total = *offsets.last()?;
    (offsets.windows(2).all(|w| w[0] <= w[1]) && grs.len() >= at + total.checked_mul(16)?).then_some(())?;
    let nodes: Vec<Option<f64>> = grs[at..at + total * 16]
        .as_chunks::<16>().0.iter()
        .map(|n| {
            let z = f64::from_le_bytes(n[0..8].try_into().unwrap());
            (i32::from_le_bytes(n[8..12].try_into().unwrap()) & 1 == 1).then_some(z)
        })
        .collect();
    let columns = starts.iter().enumerate().map(|(c, &first_row)| GridColumn { first_row, nodes: nodes[offsets[c]..offsets[c + 1]].to_vec() }).collect();
    Some(GridSurface { origin, spacing, orientation, first_column, first_row, rows, columns, stored: [0.0; 3], build_options })
}

pub(super) fn find(data: &[u8], start: usize, end: usize) -> Option<GridSurface> {
    let (mut bits, origin, spacing, orientation) = head(data, start, end)?;
    (bits.bit_long()? == 29 && bits.bit_long()? == 37).then_some(())?;
    for c in GRID_MARK.bytes() {
        (bits.bit()? == (c == b'1')).then_some(())?;
    }
    let mut stored = [0.0; 3];
    for v in &mut stored {
        *v = bits.bit_double()?;
    }
    let build_options = ElevationLimits { flags: bits.bit_long()?, minimum: bits.bit_double()?, maximum: bits.bit_double()? };
    let count = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 64 <= bits.remaining())?;
    let first_column = bits.bit_long()?;
    let rows = u32::try_from(bits.bit_long()?).ok()?;
    let first_row = bits.bit_long()?;
    bits.bit_double()?;
    bits.bit_double()?;
    bits.bit_long()?;
    bits.bit_long()?;
    let starts = (0..count).map(|_| bits.raw_long()).collect::<Option<Vec<_>>>()?;
    let offsets = if count == 0 {
        vec![0]
    } else {
        (0..=count)
            .map(|_| {
                let o = bits.raw_long()?;
                usize::try_from(o).ok()
            })
            .collect::<Option<Vec<_>>>()?
    };
    let total = *offsets.last()?;
    (offsets.windows(2).all(|w| w[0] <= w[1]) && total * 128 <= bits.remaining()).then_some(())?;
    let mut nodes = Vec::with_capacity(total);
    for _ in 0..total {
        let z = bits.raw_double()?;
        let flags = bits.raw_long()?;
        bits.raw_long()?;
        nodes.push((flags & 1 == 1).then_some(z));
    }
    let columns = starts.iter().enumerate().map(|(c, &first_row)| GridColumn { first_row, nodes: nodes[offsets[c]..offsets[c + 1]].to_vec() }).collect();
    Some(GridSurface { origin, spacing, orientation, first_column, first_row, rows, columns, stored, build_options })
}
