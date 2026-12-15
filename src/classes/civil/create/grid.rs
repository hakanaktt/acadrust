//! Grid surfaces (`AECC_GRID_SURFACE`: an empty grid, a DEM grid, a grid
//! volume surface) and TIN volume surfaces (`AECC_TIN_SURFACE` with a
//! comparison definition).

use super::support::*;
use super::tin::{surface_common, triangulation_from, with_source_geometry, write_definitions, write_surface, SurfaceProperties};
use crate::classes::civil::grid::{EMPTY_HEAD, GRID_MARK, NODE_CELL, NODE_HOLE, NODE_VALUE};
use crate::classes::civil::{ElevationLimits, GridColumn, GridSurface, TinBoundaryType, TinDefinition, TinLines, TinOperation, TinSurface};
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::{Handle, Vector2, Vector3};
use crate::CadDocument;

/// The value the DEM definition of "Create Surface from DEM" keeps.
const DEM_VALUE: u64 = 0x481D_6F28_2FBB_9316;

fn definition(operation: TinOperation, texts: Vec<String>, sources: Vec<u64>) -> TinDefinition {
    TinDefinition { operation, id: [0; 16], texts, sources }
}

/// Adds an empty grid surface with the given spacing and orientation
/// (radians), as the application's "Create Surface" writes one.
pub fn add_empty_grid_surface(doc: &mut CadDocument, props: &SurfaceProperties, spacing: Vector2, orientation: f64) -> Result<Handle, DxfError> {
    if !(spacing.x > 0.0 && spacing.y > 0.0 && orientation.is_finite()) {
        return Err(invalid("a grid needs a positive spacing"));
    }
    let grid = GridSurface {
        origin: Vector2::new(0.0, 0.0),
        spacing,
        orientation,
        first_column: 0,
        first_row: 0,
        rows: 0,
        columns: Vec::new(),
        stored: [spacing.x, spacing.y, orientation],
        build_options: ElevationLimits::default(),
    };
    write_grid(doc, props, &[], &grid)
}

/// Adds a grid surface read from a DEM file, as the application's "Create
/// Surface from DEM" writes it: `grid` holds the file's nodes (first
/// column and row 0), `path` the file, `file_time` its date (a FILETIME).
/// The grid takes the command settings' build options on elevations and
/// the nodes they leave out are dropped.
pub fn add_dem_grid_surface(doc: &mut CadDocument, props: &SurfaceProperties, path: &str, file_time: u64, grid: &GridSurface) -> Result<Handle, DxfError> {
    if grid.columns.is_empty() || grid.elevation_range().is_none() {
        return Err(invalid("the DEM holds no elevations"));
    }
    let dem = definition(TinOperation::DemFile { file_time, stored: Some(DEM_VALUE), options: 0b100 }, vec![path.to_string()], Vec::new());
    write_grid(doc, props, &[dem], &dem_grid(doc, grid))
}

/// The grid a DEM surface keeps: the nodes the command's elevation limits
/// exclude left out, the limits in its build options. A grid kept in the
/// file beside the drawing is written from this.
pub fn dem_grid(doc: &CadDocument, grid: &GridSurface) -> GridSurface {
    let limits = super::points::command_elevation_limits(doc, "AeccCreateSurfaceGridFromDEM");
    let columns = grid
        .columns
        .iter()
        .map(|c| {
            let nodes: Vec<Option<f64>> = c.nodes.iter().map(|z| z.filter(|z| !limits.excludes(*z))).collect();
            match (nodes.iter().position(Option::is_some), nodes.iter().rposition(Option::is_some)) {
                (Some(a), Some(b)) => GridColumn { first_row: c.first_row + a as i32, nodes: nodes[a..=b].to_vec() },
                _ => GridColumn { first_row: 0, nodes: Vec::new() },
            }
        })
        .collect();
    GridSurface { stored: [0.0; 3], build_options: limits, columns, ..grid.clone() }
}

/// The surface (TIN or grid) at `h` as a TIN.
fn surface_tin(doc: &CadDocument, h: Handle) -> Result<TinSurface, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(h) else { return Err(invalid("a volume source is not a surface")) };
    let ExtendedEntityData::Arch(a) = &x.data else { return Err(invalid("a volume source is not a surface")) };
    a.tin_surface().or_else(|| a.grid_surface().map(|g| g.to_tin())).filter(|t| t.visible_triangles().next().is_some()).ok_or_else(|| invalid("a volume source surface has no triangles"))
}

/// A TIN's drawn triangles in buckets of a plan grid, each triangle in
/// every cell its box touches, for the elevation at a point.
struct Located {
    tris: Vec<[Vector3; 3]>,
    origin: (f64, f64),
    size: f64,
    columns: usize,
    rows: usize,
    cells: Vec<Vec<u32>>,
}

impl Located {
    fn new(tris: Vec<[Vector3; 3]>) -> Located {
        let (mut x0, mut y0, mut x1, mut y1) = (f64::MAX, f64::MAX, f64::MIN, f64::MIN);
        let mut span = 0.0;
        for t in &tris {
            let (lo, hi) = (t.iter().fold((f64::MAX, f64::MAX), |r, p| (r.0.min(p.x), r.1.min(p.y))), t.iter().fold((f64::MIN, f64::MIN), |r, p| (r.0.max(p.x), r.1.max(p.y))));
            (x0, y0, x1, y1) = (x0.min(lo.0), y0.min(lo.1), x1.max(hi.0), y1.max(hi.1));
            span += (hi.0 - lo.0).max(hi.1 - lo.1);
        }
        // Cells about the size of a triangle, at most four per triangle.
        let mut size = (span / tris.len().max(1) as f64).max(1e-9);
        let n = |size: f64| (((x1 - x0) / size).floor() as usize + 1, ((y1 - y0) / size).floor() as usize + 1);
        while n(size).0 * n(size).1 > 4 * tris.len() + 16 {
            size *= 2.0;
        }
        let (columns, rows) = n(size);
        let mut l = Located { tris: Vec::new(), origin: (x0, y0), size, columns, rows, cells: vec![Vec::new(); columns * rows] };
        for (k, t) in tris.iter().enumerate() {
            let (i0, j0) = l.cell(t.iter().fold((f64::MAX, f64::MAX), |r, p| (r.0.min(p.x), r.1.min(p.y))));
            let (i1, j1) = l.cell(t.iter().fold((f64::MIN, f64::MIN), |r, p| (r.0.max(p.x), r.1.max(p.y))));
            for j in j0..=j1 {
                for i in i0..=i1 {
                    l.cells[j * columns + i].push(k as u32);
                }
            }
        }
        l.tris = tris;
        l
    }

    fn cell(&self, (x, y): (f64, f64)) -> (usize, usize) {
        let f = |v: f64, o: f64, n: usize| (((v - o) / self.size).floor().max(0.0) as usize).min(n - 1);
        (f(x, self.origin.0, self.columns), f(y, self.origin.1, self.rows))
    }

    /// The elevation of the drawn triangles at a plan point.
    fn elevation_at(&self, x: f64, y: f64) -> Option<f64> {
        const EPS: f64 = 1e-9;
        let e = 1e-9 * self.size.max(1.0);
        if x < self.origin.0 - e || y < self.origin.1 - e || x > self.origin.0 + self.columns as f64 * self.size + e || y > self.origin.1 + self.rows as f64 * self.size + e {
            return None;
        }
        let (i, j) = self.cell((x, y));
        self.cells[j * self.columns + i].iter().find_map(|k| {
            let [a, b, c] = &self.tris[*k as usize];
            let d = (b.y - c.y) * (a.x - c.x) + (c.x - b.x) * (a.y - c.y);
            if d.abs() < 1e-12 {
                return None;
            }
            let l1 = ((b.y - c.y) * (x - c.x) + (c.x - b.x) * (y - c.y)) / d;
            let l2 = ((c.y - a.y) * (x - c.x) + (a.x - c.x) * (y - c.y)) / d;
            let l3 = 1.0 - l1 - l2;
            (l1 >= -EPS && l2 >= -EPS && l3 >= -EPS).then(|| l1 * a.z + l2 * b.z + l3 * c.z)
        })
    }
}

/// The base's and the comparison's drawn triangles, refused unless their
/// plan extents share an area.
fn volume_sources(doc: &CadDocument, base: Handle, comparison: Handle) -> Result<(Vec<[Vector3; 3]>, Vec<[Vector3; 3]>), DxfError> {
    if base == comparison {
        return Err(invalid("a volume surface needs two different surfaces"));
    }
    let b: Vec<_> = surface_tin(doc, base)?.visible_triangles().collect();
    let c: Vec<_> = surface_tin(doc, comparison)?.visible_triangles().collect();
    let (eb, ec) = (extent(&b), extent(&c));
    if eb.0.max(ec.0) >= eb.2.min(ec.2) || eb.1.max(ec.1) >= eb.3.min(ec.3) {
        return Err(invalid("the surfaces do not overlap"));
    }
    Ok((b, c))
}

/// Adds a grid volume surface: the comparison surface's elevation minus
/// the base surface's at every node of a grid of the given spacing and
/// orientation (origin (0, 0)) where both surfaces have one; `factors`
/// are the cut and fill factors.
pub fn add_grid_volume_surface(doc: &mut CadDocument, props: &SurfaceProperties, base: Handle, comparison: Handle, spacing: Vector2, orientation: f64, factors: (f64, f64)) -> Result<Handle, DxfError> {
    if !(spacing.x > 0.0 && spacing.y > 0.0 && orientation.is_finite()) {
        return Err(invalid("a grid needs a positive spacing"));
    }
    let (b, c) = volume_sources(doc, base, comparison)?;
    // The grid spans the overlap of the two surfaces' plan extents: from
    // the floor of its lowest to the floor of its highest grid index (its
    // corners in grid coordinates), empty columns kept.
    let (eb, ec) = (extent(&b), extent(&c));
    let (x0, y0, x1, y1) = (eb.0.max(ec.0), eb.1.max(ec.1), eb.2.min(ec.2), eb.3.min(ec.3));
    let (b, c) = (Located::new(b), Located::new(c));
    let (s, co) = orientation.sin_cos();
    let local = |x: f64, y: f64| ((x * co + y * s) / spacing.x, (-x * s + y * co) / spacing.y);
    let corners = [local(x0, y0), local(x1, y0), local(x1, y1), local(x0, y1)];
    let lo = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::MAX, f64::min).floor() as i32;
    let hi = |f: fn(&(f64, f64)) -> f64| corners.iter().map(f).fold(f64::MIN, f64::max).floor() as i32;
    let (i0, i1, j0, j1) = (lo(|p| p.0), hi(|p| p.0), lo(|p| p.1), hi(|p| p.1));
    let mut grid = GridSurface { origin: Vector2::new(0.0, 0.0), spacing, orientation, first_column: i0, first_row: j0, rows: (j1 - j0 + 1) as u32, columns: Vec::new(), stored: [1.0, 1.0, 0.0], build_options: ElevationLimits::default() };
    for i in i0..=i1 {
        let mut nodes: Vec<(i32, f64)> = Vec::new();
        for j in j0..=j1 {
            let p = grid.position(i, j);
            if let (Some(zb), Some(zc)) = (b.elevation_at(p.x, p.y), c.elevation_at(p.x, p.y)) {
                nodes.push((j, zc - zb));
            }
        }
        // A column keeps its nodes from the first to the last, holes between.
        let column = match (nodes.first(), nodes.last()) {
            (Some(&(first, _)), Some(&(last, _))) => {
                let mut v = vec![None; (last - first + 1) as usize];
                for (j, z) in nodes {
                    v[(j - first) as usize] = Some(z);
                }
                GridColumn { first_row: first, nodes: v }
            }
            _ => GridColumn { first_row: 0, nodes: Vec::new() },
        };
        grid.columns.push(column);
    }
    if grid.columns.iter().all(|c| c.nodes.is_empty()) {
        return Err(invalid("the surfaces do not overlap"));
    }
    let op = TinOperation::GridVolume { cut_factor: factors.0, fill_factor: factors.1, spacing, stored: [0.0, 0.0], orientation };
    write_grid(doc, props, &[definition(op, vec![String::new(); 2], vec![comparison.value(), base.value()])], &grid)
}

/// The plan extent of a triangle set: (x0, y0, x1, y1).
fn extent(t: &[[Vector3; 3]]) -> (f64, f64, f64, f64) {
    t.iter().flatten().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |r, p| (r.0.min(p.x), r.1.min(p.y), r.2.max(p.x), r.3.max(p.y)))
}

/// Adds a TIN volume surface: the overlay of the two surfaces (cut along
/// the edges of both, as a merge cuts them), each triangle at the
/// comparison surface's elevation minus the base surface's, from the
/// triangle of each surface it lies in, so its depth is one plane; hidden
/// where either surface is missing. Refused when the surfaces share no
/// area. `factors` are the cut and fill factors.
pub fn add_tin_volume_surface(doc: &mut CadDocument, props: &SurfaceProperties, base: Handle, comparison: Handle, factors: (f64, f64)) -> Result<Handle, DxfError> {
    add_tin_volume_surface_bounded(doc, props, base, comparison, factors, &[])
}

/// A boundary limiting a TIN volume surface, in the form of
/// [`add_tin_surface_boundary`](super::tin::add_tin_surface_boundary):
/// closed lines already in the drawing (2D or 3D polylines or feature
/// lines, closed or ending where they start), of a boundary type, with the
/// mid-ordinate distance that tessellates feature-line arcs and the
/// definition's name.
#[derive(Debug, Clone, PartialEq)]
pub struct VolumeBoundary {
    /// Outer (keep only what is inside), hide (leave out what is inside)
    /// or show (bring back what is inside); not a data clip.
    pub boundary_type: TinBoundaryType,
    /// The closed lines it runs along: each one an outline of its own.
    pub lines: Vec<Handle>,
    /// Tessellates feature-line arcs (the application's default 1.0).
    pub mid_ordinate: f64,
    /// The boundary definition's name.
    pub name: String,
}

/// [`add_tin_volume_surface`] limited by `boundaries`, applied in order as
/// Civil 3D applies a surface's boundary definitions: an outer boundary
/// hides what is outside all its lines, a hide boundary what is inside any
/// of them, a show boundary shows again what is inside any of them (where
/// both surfaces are). Each line is cut into the overlay exactly, so the
/// triangles it crosses are split along it and the limited volumes stay
/// exact (TBC's earthwork report inside a boundary, one lot or stage of a
/// pair of surfaces).
///
/// Stored as Civil 3D stores it: after the volume definition, one
/// non-destructive boundary definition per entry, named, linking its
/// lines as sources (no polyline copy of its own), so the record round
/// trips and the application shows the same limited surface.
///
/// Refused when an entry has no lines, no name or a negative or infinite
/// mid-ordinate distance, is a data clip, or a line is not a polyline or
/// feature line that closes, has no area, or crosses or touches itself;
/// when the surfaces share no area; and when the boundaries leave nothing.
pub fn add_tin_volume_surface_bounded(doc: &mut CadDocument, props: &SurfaceProperties, base: Handle, comparison: Handle, factors: (f64, f64), boundaries: &[VolumeBoundary]) -> Result<Handle, DxfError> {
    let mut limits = Vec::with_capacity(boundaries.len());
    for b in boundaries {
        if b.lines.is_empty() {
            return Err(invalid("a volume boundary needs a closed polyline or feature line to run along"));
        }
        if b.name.is_empty() {
            return Err(invalid("a volume boundary needs a name"));
        }
        if !b.mid_ordinate.is_finite() || b.mid_ordinate < 0.0 {
            return Err(invalid("a volume boundary needs a finite, non-negative mid-ordinate distance"));
        }
        if b.boundary_type == TinBoundaryType::DataClip {
            return Err(invalid("a data clip limits the data a surface is built from; a volume surface takes outer, hide and show boundaries"));
        }
        let lines = TinLines { objects: b.lines.len() as u32, polylines: Vec::new(), mid_ordinate: b.mid_ordinate, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 };
        limits.push(definition(TinOperation::Boundary { boundary_type: b.boundary_type, non_destructive: true, lines }, vec![b.name.clone()], b.lines.iter().map(|h| h.value()).collect()));
    }
    let mut outlines = Vec::with_capacity(limits.len());
    for d in with_source_geometry(doc, &limits)? {
        #[expect(clippy::unreachable, reason = "`with_source_geometry` keeps each boundary a boundary")]
        let TinOperation::Boundary { boundary_type, lines, .. } = d.operation else { unreachable!("a boundary stays a boundary") };
        let mut rings = Vec::with_capacity(lines.polylines.len());
        for mut ring in lines.polylines {
            let closes = ring.len() > 3 && ring.first().map(|p| (p.x, p.y)) == ring.last().map(|p| (p.x, p.y));
            if !closes {
                return Err(invalid("a volume boundary's line does not close"));
            }
            ring.pop();
            rings.push(ring);
        }
        outlines.push((boundary_type, rings));
    }
    let (b, c) = volume_sources(doc, base, comparison)?;
    let (vertices, triangles, hidden) = super::merge::volume_overlay(&b, &c, super::merge::metres_per_unit(doc), &outlines)?;
    let (tin, hidden) = triangulation_from(&vertices, &triangles, &hidden)?;
    let mut definitions = vec![definition(TinOperation::TinVolume { cut_factor: factors.0, fill_factor: factors.1 }, vec![String::new(); 2], vec![comparison.value(), base.value()])];
    definitions.extend(limits);
    let (common, style) = surface_common(doc, props)?;
    // Written as the application records a surface it has just built: a
    // boundary with its lines linked then keeps flags 9 (with 0x04 set the
    // stored mesh opens as out of date). The volume definition has no
    // lines, so it is the same either way.
    write_surface(doc, common, &props.name, &props.description, &definitions, false, &tin, &hidden, None, style, true)
}

/// The grid record (see `grid.rs`): the TIN head with the grid class'
/// keys, the definitions (an empty grid's head without), the grid.
fn write_grid(doc: &mut CadDocument, props: &SurfaceProperties, definitions: &[TinDefinition], grid: &GridSurface) -> Result<Handle, DxfError> {
    let (common, style) = surface_common(doc, props)?;
    let mut refs = vec![soft_pointer(0), Ref(crate::io::dwg::dwg_reference_type::DwgReferenceType::HardOwnership, 0)];
    refs.extend(definitions.iter().flat_map(|d| d.sources.iter().map(|h| hard_pointer(*h))));
    refs.extend([hard_pointer(0), hard_pointer(style)]);
    let seed = common.handle.value();
    // A million nodes or more go to the file beside the drawing, which the
    // record names by its handle.
    let in_file = grid.columns.iter().map(|c| c.nodes.len()).sum::<usize>() >= super::super::grid::FILE_NODES;
    let mut strings = vec![String::new(), String::new()];
    strings.extend(definitions.iter().flat_map(|d| d.texts.iter().cloned()));
    strings.extend([props.name.clone(), props.description.clone(), if in_file { format!("_{seed:x}.grs") } else { String::new() }]);
    put_entity(
        doc,
        "AECC_GRID_SURFACE",
        common,
        |w| {
            let byte = |w: &mut crate::io::dwg::dwg_stream_writers::DwgMergedWriter, v: u8| bits(w, &format!("{v:08b}"));
            w.write_bit_long(80);
            bits(w, "11");
            for v in [0x1554_C73D, 0x087C_1120, 5, 6] {
                w.write_bit_long(v);
            }
            w.write_bit_long(0x0301_1E29);
            byte(w, 1);
            w.write_bit_long(0x0D01_1E25);
            w.write_bit_long(0);
            w.write_bit_long(0x0201_1E26);
            w.write_bit_double(f64::MAX);
            w.write_bit_long(0x0300_1093);
            byte(w, 0);
            w.write_bit_long(0x0201_1E27);
            w.write_bit_double(f64::MAX);
            w.write_bit_long(0x0101_1E28);
            w.write_bit_long(8);
            bl_byte(w, 0);
            bits(w, &"0".repeat(121));
            for v in [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0] {
                w.write_bit_double(v);
            }
            byte(w, 1);
            if definitions.is_empty() {
                bits(w, "10100");
                bits(w, EMPTY_HEAD);
                w.write_2bits(0);
                w.write_raw_long(0);
                w.write_bit_long(0xA415_0A00_u32 as i32);
                bits(w, "00");
            } else {
                bits(w, "01000");
                write_definitions(w, definitions, false, seed, false);
            }
            w.write_raw_long(-1);
            for v in [0.0, 0.0] {
                w.write_bit_double(v);
            }
            w.write_bit(false);
            for v in [grid.origin.x, grid.origin.y, grid.spacing.x, grid.spacing.y, grid.orientation] {
                w.write_bit_double(v);
            }
            if in_file {
                w.write_bit(false);
                w.write_bit_short(VERSION);
                return;
            }
            w.write_bit_long(29);
            w.write_bit_long(37);
            bits(w, GRID_MARK);
            for v in grid.stored {
                w.write_bit_double(v);
            }
            w.write_bit_long(grid.build_options.flags);
            w.write_bit_double(grid.build_options.minimum);
            w.write_bit_double(grid.build_options.maximum);
            w.write_bit_long(grid.columns.len() as i32);
            w.write_bit_long(grid.first_column);
            w.write_bit_long(grid.rows as i32);
            w.write_bit_long(grid.first_row);
            let (lo, hi) = grid.elevation_range().unwrap_or((f64::INFINITY, f64::NEG_INFINITY));
            w.write_bit_double(lo);
            w.write_bit_double(hi);
            w.write_bit_long(grid.nodes().count() as i32);
            w.write_bit_long(grid.cells().count() as i32);
            for c in &grid.columns {
                w.write_raw_long(c.first_row);
            }
            if !grid.columns.is_empty() {
                let mut at = 0;
                w.write_raw_long(0);
                for c in &grid.columns {
                    at += c.nodes.len() as i32;
                    w.write_raw_long(at);
                }
            }
            for (k, c) in grid.columns.iter().enumerate() {
                let i = grid.first_column + k as i32;
                for (n, z) in c.nodes.iter().enumerate() {
                    let j = c.first_row + n as i32;
                    let flags = match z {
                        None => NODE_HOLE,
                        Some(_) if grid.is_cell(i, j) => NODE_CELL,
                        Some(_) => NODE_VALUE,
                    };
                    w.write_raw_double(z.unwrap_or(0.0));
                    w.write_raw_long(flags);
                    w.write_raw_long(-1);
                }
            }
            w.write_bit_long(0);
            w.write_bit_long(0);
            bits(w, "100");
            w.write_bit_short(VERSION);
        },
        Body { refs, strings },
    )
}

#[cfg(test)]
mod tests {
    use super::super::tree::KEY_SURFACE_STYLES;
    use super::*;
    use crate::entities::ExtendedEntityData;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// A drawing with a stand-in surface style tree (as the TIN tests').
    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let root = ensure_civil(&mut doc).unwrap();
        let [tree, head, style] = [(); 3].map(|_| doc.allocate_handle());
        for (h, owner, key, children) in [(tree, root, 31, vec![(KEY_SURFACE_STYLES, head)]), (head, tree, KEY_SURFACE_STYLES, vec![(30, style)]), (style, head, 30, vec![])] {
            let refs = children.iter().map(|c: &(i32, Handle)| soft_owner(c.1.value())).collect();
            put_object(&mut doc, "AECC_TREE_NODE", h, owner, Vec::new(), |w| {
                w.write_bit_long(key);
                w.write_bit_long(children.len() as i32);
                for c in &children {
                    w.write_bit_long(c.0);
                }
                w.write_bit_long(0);
                bits(w, "010");
            }, Body { refs, strings: vec![String::new()] })
            .unwrap();
        }
        set_root_entry(&mut doc, 31, tree).unwrap();
        doc
    }

    fn reread(doc: &CadDocument) -> CadDocument {
        let path = std::env::temp_dir().join(format!("civil-grid-{}-{:?}.dwg", std::process::id(), std::thread::current().id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn arch(doc: &CadDocument, h: Handle) -> crate::classes::arch::ArchEntityData {
        let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!() };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!() };
        a.clone()
    }

    fn props(name: &str) -> SurfaceProperties {
        SurfaceProperties { name: name.into(), description: "D".into(), ..SurfaceProperties::default() }
    }

    /// A 3 x 2 DEM grid with a hole at the right top node (a column ends
    /// at its last value, so the hole is the shorter right column).
    fn dem() -> GridSurface {
        GridSurface {
            origin: Vector2::new(1005.0, 2005.0),
            spacing: Vector2::new(10.0, 10.0),
            orientation: 0.0,
            first_column: 0,
            first_row: 0,
            rows: 2,
            columns: vec![
                GridColumn { first_row: 0, nodes: vec![Some(1.0), Some(4.0)] },
                GridColumn { first_row: 0, nodes: vec![Some(2.0), Some(5.0)] },
                GridColumn { first_row: 0, nodes: vec![Some(3.0)] },
            ],
            stored: [0.0; 3],
            build_options: ElevationLimits::default(),
        }
    }

    #[test]
    fn grids_round_trip() {
        let mut doc = drawing();
        let empty = add_empty_grid_surface(&mut doc, &props("G"), Vector2::new(20.0, 15.0), 0.5).unwrap();
        let file = add_dem_grid_surface(&mut doc, &props("DEM"), "c:/x/a.asc", 0x01DC_0000_0000_0000, &dem()).unwrap();
        let back = reread(&doc);
        let e = arch(&back, empty);
        let g = e.grid_surface().unwrap();
        assert_eq!((g.spacing, g.orientation, g.columns.len()), (Vector2::new(20.0, 15.0), 0.5, 0));
        assert_eq!(e.surface_name().as_deref(), Some("G"));
        let d = arch(&back, file);
        let g = d.grid_surface().unwrap();
        assert_eq!(g, dem());
        assert_eq!(g.nodes().count(), 5);
        // The hole leaves one complete cell (the left one).
        assert_eq!(g.cells().collect::<Vec<_>>(), vec![(0, 0)]);
        assert_eq!(g.elevation_range(), Some((1.0, 5.0)));
        assert_eq!(g.position(2, 1), Vector2::new(1025.0, 2015.0));
        assert_eq!(d.surface_name().as_deref(), Some("DEM"));
        let (defs, _) = d.tin_definitions().unwrap();
        assert_eq!(defs[0].texts, vec!["c:/x/a.asc".to_string()]);
        assert!(matches!(defs[0].operation, TinOperation::DemFile { file_time: 0x01DC_0000_0000_0000, stored: Some(DEM_VALUE), options: 0b100 }));
        assert_eq!(g.to_tin().visible_triangles().count(), 2);
    }

    #[test]
    fn less_detail_is_kept() {
        let mut doc = drawing();
        let h = add_dem_grid_surface(&mut doc, &props("DEM"), "c:/x/a.asc", 0, &dem()).unwrap();
        let Some(EntityType::Extended(x)) = doc.get_entity_mut(h) else { panic!() };
        let ExtendedEntityData::Arch(a) = &mut x.data else { panic!() };
        assert_eq!(a.surface_less_detail(), Some(false));
        assert!(a.set_surface_less_detail(true));
        let back = reread(&doc);
        let e = arch(&back, h);
        assert_eq!(e.surface_less_detail(), Some(true));
        assert_eq!(e.grid_surface().unwrap(), dem());
    }

    #[test]
    fn volumes_take_the_difference() {
        let mut doc = drawing();
        let square = |z: f64| [(0.0, 0.0), (40.0, 0.0), (40.0, 40.0), (0.0, 40.0), (20.0, 20.0)].map(|(x, y)| Vector3::new(x, y, z + x / 10.0));
        let base = super::super::tin::add_tin_surface(&mut doc, "B", &square(0.0), None).unwrap();
        let comparison = super::super::tin::add_tin_surface(&mut doc, "C", &square(5.0), None).unwrap();
        add_grid_volume_surface(&mut doc, &props("V"), base, base, Vector2::new(10.0, 10.0), 0.0, (1.0, 1.0)).unwrap_err();
        let grid = add_grid_volume_surface(&mut doc, &props("GV"), base, comparison, Vector2::new(10.0, 10.0), 0.0, (1.2, 0.9)).unwrap();
        let tin = add_tin_volume_surface(&mut doc, &props("TV"), base, comparison, (1.0, 1.0)).unwrap();
        let back = reread(&doc);
        let g = arch(&back, grid).grid_surface().unwrap();
        // A 5 x 5 node grid over the 40 x 40 square, each node 5 above.
        assert_eq!((g.first_column, g.first_row, g.columns.len(), g.rows), (0, 0, 5, 5));
        assert_eq!(g.nodes().count(), 25);
        assert!(g.nodes().all(|p| (p.z - 5.0).abs() < 1e-9));
        let (defs, _) = arch(&back, grid).tin_definitions().unwrap();
        assert_eq!(defs[0].sources, vec![comparison.value(), base.value()]);
        assert!(matches!(defs[0].operation, TinOperation::GridVolume { cut_factor: 1.2, fill_factor: 0.9, .. }));
        let t = arch(&back, tin);
        assert_eq!(t.surface_name().as_deref(), Some("TV"));
        let tin = t.tin_surface().unwrap();
        assert_eq!(tin.visible_triangles().count(), 4);
        assert!(tin.visible_triangles().flatten().all(|p| (p.z - 5.0).abs() < 1e-9));
    }

    /// A surface of the given counter-clockwise triangles, all drawn.
    fn from_triangles(doc: &mut CadDocument, name: &str, v: &[Vector3], t: &[[usize; 3]]) -> Handle {
        super::super::tin::add_tin_surface_from_triangles(doc, name, v, t, &vec![false; t.len()], None).unwrap()
    }

    /// Cut and fill (both positive) of a volume surface's drawn triangles,
    /// as Open CAD Studio sums them: each triangle a prism of its depths,
    /// split along its zero line where they change sign.
    fn cut_fill(triangles: impl Iterator<Item = [Vector3; 3]>) -> (f64, f64) {
        let (mut cut, mut fill) = (0.0, 0.0);
        for [p, q, r] in triangles {
            let area = ((q.x - p.x) * (r.y - p.y) - (r.x - p.x) * (q.y - p.y)).abs() / 2.0;
            let d = [p.z, q.z, r.z];
            let total = area * (d[0] + d[1] + d[2]) / 3.0;
            let corner = |i: usize| {
                let (a, b, c) = (d[i], d[(i + 1) % 3], d[(i + 2) % 3]);
                area * a.powi(3) / (3.0 * (a - b) * (a - c))
            };
            let above = match d.iter().filter(|z| **z > 0.0).count() {
                0 => 0.0,
                1 => corner(d.iter().position(|z| *z > 0.0).unwrap()),
                2 => total - corner(d.iter().position(|z| *z <= 0.0).unwrap()),
                _ => total,
            };
            fill += above;
            cut += above - total;
        }
        (cut, fill)
    }

    /// An L-shaped base (20 x 10 with 10 x 10 on top of its left half) and
    /// a square comparison from (-5, -5) to (15, 15) overlap in an L of
    /// 200 m²: 150 below y = 10 and 50 above. Both slope with y alike, and
    /// the comparison is x - 5 above the base, so the depth is x - 5 and
    /// the cut and fill are exact: below y = 10, 10 x 12.5 cut (x < 5) and
    /// 10 x 50 fill; above it, 5 x 12.5 of each.
    #[test]
    fn an_l_shaped_overlap_cuts_and_fills_exactly() {
        let mut doc = drawing();
        let lb = |x: f64, y: f64| Vector3::new(x, y, 100.0 + 0.1 * y);
        let l = [(0.0, 0.0), (10.0, 0.0), (20.0, 0.0), (20.0, 10.0), (10.0, 10.0), (10.0, 20.0), (0.0, 20.0), (0.0, 10.0)].map(|(x, y)| lb(x, y));
        let base = from_triangles(&mut doc, "L", &l, &[[0, 1, 4], [0, 4, 7], [1, 2, 3], [1, 3, 4], [7, 4, 5], [7, 5, 6]]);
        let sq = |x: f64, y: f64| Vector3::new(x, y, 100.0 + 0.1 * y + x - 5.0);
        let s = [(-5.0, -5.0), (15.0, -5.0), (15.0, 15.0), (-5.0, 15.0), (3.0, 7.0)].map(|(x, y)| sq(x, y));
        let comparison = from_triangles(&mut doc, "S", &s, &[[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]]);
        let h = add_tin_volume_surface(&mut doc, &props("V"), base, comparison, (1.0, 1.0)).unwrap();
        let tin = arch(&reread(&doc), h).tin_surface().unwrap();
        let drawn: Vec<_> = tin.visible_triangles().collect();
        let area: f64 = drawn.iter().map(|[a, b, c]| ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)) / 2.0).sum();
        assert!((area - 200.0).abs() < 1e-6, "overlap area {area}");
        assert!(drawn.iter().flatten().all(|p| (p.z - (p.x - 5.0)).abs() < 1e-6), "a depth is not comparison - base");
        let (cut, fill) = cut_fill(drawn.into_iter());
        assert!((cut - 187.5).abs() < 1e-6, "cut {cut}");
        assert!((fill - 562.5).abs() < 1e-6, "fill {fill}");
    }

    /// Surfaces that only touch along an edge do not overlap: refused, for
    /// both kinds of volume surface.
    #[test]
    fn surfaces_touching_along_an_edge_do_not_overlap() {
        let mut doc = drawing();
        let sq = |x0: f64| [(x0, 0.0), (x0 + 10.0, 0.0), (x0 + 10.0, 10.0), (x0, 10.0)].map(|(x, y)| Vector3::new(x, y, 1.0));
        let a = from_triangles(&mut doc, "A", &sq(0.0), &[[0, 1, 2], [0, 2, 3]]);
        let b = from_triangles(&mut doc, "B", &sq(10.0), &[[0, 1, 2], [0, 2, 3]]);
        let started = std::time::Instant::now();
        add_tin_volume_surface(&mut doc, &props("V"), a, b, (1.0, 1.0)).unwrap_err();
        add_grid_volume_surface(&mut doc, &props("G"), a, b, Vector2::new(1.0, 1.0), 0.0, (1.0, 1.0)).unwrap_err();
        assert!(started.elapsed().as_secs_f64() < 1.0);
    }

    /// Where the boundary tests run: near the origin, and at survey
    /// coordinates (easting 500,000 m, northing 6,000,000 m).
    const PLACES: [(f64, f64); 2] = [(0.0, 0.0), (500_000.0, 6_000_000.0)];

    /// A base plane at 100 m over the square (0, 0)-(100, 100) and a
    /// comparison over (-20, -20)-(80, 120) whose depth over the base is
    /// (x - 50) / 10, both local to `at`, so the overlap is x 0..80 and
    /// y 0..100. Over a rectangle the cut is the area left of x = 50 times
    /// the mean depth there, and the fill the same right of it.
    fn planes(doc: &mut CadDocument, at: (f64, f64)) -> (Handle, Handle) {
        let p = |x: f64, y: f64, z: f64| Vector3::new(at.0 + x, at.1 + y, z);
        let base = [(0.0, 0.0), (100.0, 0.0), (100.0, 100.0), (0.0, 100.0)].map(|(x, y)| p(x, y, 100.0));
        let base = from_triangles(doc, "B", &base, &[[0, 1, 2], [0, 2, 3]]);
        let d = |x: f64| 100.0 + (x - 50.0) / 10.0;
        let comparison = [(-20.0, -20.0), (80.0, -20.0), (80.0, 120.0), (-20.0, 120.0), (30.0, 37.0)].map(|(x, y)| p(x, y, d(x)));
        let comparison = from_triangles(doc, "C", &comparison, &[[0, 1, 4], [1, 2, 4], [2, 3, 4], [3, 0, 4]]);
        (base, comparison)
    }

    /// A closed polyline through the local points `corners`, in their
    /// order (either way round).
    fn outline(doc: &mut CadDocument, at: (f64, f64), corners: &[(f64, f64)]) -> Handle {
        let mut line = crate::entities::LwPolyline::new();
        line.is_closed = true;
        for (x, y) in corners {
            line.vertices.push(crate::entities::LwVertex::from_coords(at.0 + x, at.1 + y));
        }
        doc.add_entity(EntityType::LwPolyline(line)).unwrap()
    }

    fn rectangle(doc: &mut CadDocument, at: (f64, f64), (x0, y0): (f64, f64), (x1, y1): (f64, f64)) -> Handle {
        outline(doc, at, &[(x0, y0), (x1, y0), (x1, y1), (x0, y1)])
    }

    fn boundary(boundary_type: TinBoundaryType, lines: &[Handle], name: &str) -> VolumeBoundary {
        VolumeBoundary { boundary_type, lines: lines.to_vec(), mid_ordinate: 1.0, name: name.into() }
    }

    /// The drawn area, cut and fill of a volume surface read back from DWG,
    /// its depths checked against (x - 50) / 10 (local to `at`).
    fn measured(doc: &CadDocument, h: Handle, at: (f64, f64)) -> (f64, f64, f64) {
        let tin = arch(&reread(doc), h).tin_surface().unwrap();
        let drawn: Vec<_> = tin.visible_triangles().collect();
        let area: f64 = drawn.iter().map(|[a, b, c]| ((b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)) / 2.0).sum();
        assert!(drawn.iter().flatten().all(|p| (p.z - (p.x - at.0 - 50.0) / 10.0).abs() < 1e-6), "a depth is not comparison - base at {at:?}");
        let (cut, fill) = cut_fill(drawn.into_iter());
        (area, cut, fill)
    }

    fn close(what: &str, got: f64, want: f64, at: (f64, f64)) {
        assert!((got - want).abs() < 1e-5, "{what} {got}, expected {want}, at {at:?}");
    }

    /// A rectangle x 20..70, y 20..60 inside the overlap: 2,000 m², cut
    /// 30 x 40 x 1.5 = 1,800 m³ left of x = 50 and fill 20 x 40 x 1 =
    /// 800 m³ right of it. Drawn clockwise: the direction does not matter.
    #[test]
    fn a_boundary_inside_the_overlap_limits_the_volume() {
        for at in PLACES {
            let mut doc = drawing();
            let (base, comparison) = planes(&mut doc, at);
            let lot = outline(&mut doc, at, &[(20.0, 20.0), (20.0, 60.0), (70.0, 60.0), (70.0, 20.0)]);
            let h = add_tin_volume_surface_bounded(&mut doc, &props("V"), base, comparison, (1.0, 1.0), &[boundary(TinBoundaryType::Outer, &[lot], "Lot 1")]).unwrap();
            let (area, cut, fill) = measured(&doc, h, at);
            close("area", area, 2000.0, at);
            close("cut", cut, 1800.0, at);
            close("fill", fill, 800.0, at);
        }
    }

    /// A rectangle x 40..120, y -10..50 crosses the overlap's edges (the
    /// comparison ends at x = 80, the base at y = 0): only the common part
    /// x 40..80, y 0..50 counts, 2,000 m², cut 10 x 50 x 0.5 = 250 m³ and
    /// fill 30 x 50 x 1.5 = 2,250 m³.
    #[test]
    fn a_boundary_across_the_overlap_edge_keeps_the_common_part() {
        for at in PLACES {
            let mut doc = drawing();
            let (base, comparison) = planes(&mut doc, at);
            let lot = rectangle(&mut doc, at, (40.0, -10.0), (120.0, 50.0));
            let h = add_tin_volume_surface_bounded(&mut doc, &props("V"), base, comparison, (1.0, 1.0), &[boundary(TinBoundaryType::Outer, &[lot], "Lot 1")]).unwrap();
            let (area, cut, fill) = measured(&doc, h, at);
            close("area", area, 2000.0, at);
            close("cut", cut, 250.0, at);
            close("fill", fill, 2250.0, at);
        }
    }

    /// An outline x 10..70, y 10..90 with a hole x 55..65, y 40..60: the
    /// outline's 4,800 m² has cut 40 x 80 x 2 = 6,400 m³ and fill
    /// 20 x 80 x 1 = 1,600 m³; the hole takes 200 m² and 10 x 20 x 1 =
    /// 200 m³ of fill out.
    #[test]
    fn a_hole_in_the_boundary_is_left_out() {
        for at in PLACES {
            let mut doc = drawing();
            let (base, comparison) = planes(&mut doc, at);
            let lot = rectangle(&mut doc, at, (10.0, 10.0), (70.0, 90.0));
            let pit = rectangle(&mut doc, at, (55.0, 40.0), (65.0, 60.0));
            let limits = [boundary(TinBoundaryType::Outer, &[lot], "Lot 1"), boundary(TinBoundaryType::Hide, &[pit], "Pit")];
            let h = add_tin_volume_surface_bounded(&mut doc, &props("V"), base, comparison, (1.0, 1.0), &limits).unwrap();
            let (area, cut, fill) = measured(&doc, h, at);
            close("area", area, 4600.0, at);
            close("cut", cut, 6400.0, at);
            close("fill", fill, 1400.0, at);
        }
    }

    /// Applied in order, as Civil 3D applies them: a show boundary inside
    /// the hole (x 58..62, y 45..55) brings that part back, 40 m² and
    /// 4 x 10 x 1 = 40 m³ of fill.
    #[test]
    fn a_show_boundary_brings_part_of_a_hole_back() {
        for at in PLACES {
            let mut doc = drawing();
            let (base, comparison) = planes(&mut doc, at);
            let lot = rectangle(&mut doc, at, (10.0, 10.0), (70.0, 90.0));
            let pit = rectangle(&mut doc, at, (55.0, 40.0), (65.0, 60.0));
            let ramp = rectangle(&mut doc, at, (58.0, 45.0), (62.0, 55.0));
            let limits = [boundary(TinBoundaryType::Outer, &[lot], "Lot 1"), boundary(TinBoundaryType::Hide, &[pit], "Pit"), boundary(TinBoundaryType::Show, &[ramp], "Ramp")];
            let h = add_tin_volume_surface_bounded(&mut doc, &props("V"), base, comparison, (1.0, 1.0), &limits).unwrap();
            let (area, cut, fill) = measured(&doc, h, at);
            close("area", area, 4640.0, at);
            close("cut", cut, 6400.0, at);
            close("fill", fill, 1440.0, at);
        }
    }

    /// The boundaries are stored as Civil 3D stores them: after the volume
    /// definition, one boundary definition each, non-destructive (cut
    /// along the line), linking its polylines; they read back from DWG.
    #[test]
    fn volume_boundaries_round_trip() {
        for at in PLACES {
            let mut doc = drawing();
            let (base, comparison) = planes(&mut doc, at);
            let lot = rectangle(&mut doc, at, (10.0, 10.0), (70.0, 90.0));
            let pit = rectangle(&mut doc, at, (55.0, 40.0), (65.0, 60.0));
            let limits = [boundary(TinBoundaryType::Outer, &[lot], "Lot 1"), boundary(TinBoundaryType::Hide, &[pit], "Pit")];
            let h = add_tin_volume_surface_bounded(&mut doc, &props("V"), base, comparison, (1.2, 0.9), &limits).unwrap();
            let a = arch(&reread(&doc), h);
            assert_eq!(a.surface_name().as_deref(), Some("V"));
            let (defs, _) = a.tin_definitions().unwrap();
            assert_eq!(defs.len(), 3);
            assert!(matches!(defs[0].operation, TinOperation::TinVolume { cut_factor: 1.2, fill_factor: 0.9 }));
            assert_eq!(defs[0].sources, vec![comparison.value(), base.value()]);
            let held = |boundary_type| TinOperation::Boundary { boundary_type, non_destructive: true, lines: TinLines { objects: 1, polylines: vec![], mid_ordinate: 1.0, maximum_distance: 0.0, weeding_distance: 0.0, weeding_angle: 0.0 } };
            assert_eq!(defs[1].operation, held(TinBoundaryType::Outer));
            assert_eq!((defs[1].texts.clone(), defs[1].sources.clone()), (vec!["Lot 1".to_string()], vec![lot.value()]));
            assert_eq!(defs[2].operation, held(TinBoundaryType::Hide));
            assert_eq!((defs[2].texts.clone(), defs[2].sources.clone()), (vec!["Pit".to_string()], vec![pit.value()]));
        }
    }

    /// Two lots in one outer boundary both count; without a boundary the
    /// whole overlap does.
    #[test]
    fn two_outlines_in_one_boundary_both_count() {
        for at in PLACES {
            let mut doc = drawing();
            let (base, comparison) = planes(&mut doc, at);
            let west = rectangle(&mut doc, at, (10.0, 10.0), (30.0, 30.0));
            let east = rectangle(&mut doc, at, (60.0, 10.0), (70.0, 30.0));
            let h = add_tin_volume_surface_bounded(&mut doc, &props("V"), base, comparison, (1.0, 1.0), &[boundary(TinBoundaryType::Outer, &[west, east], "Lots")]).unwrap();
            let (area, cut, fill) = measured(&doc, h, at);
            // West: 20 x 20 x 3 cut; east: 10 x 20 x 1.5 fill.
            close("area", area, 600.0, at);
            close("cut", cut, 1200.0, at);
            close("fill", fill, 300.0, at);
            let all = add_tin_volume_surface_bounded(&mut doc, &props("A"), base, comparison, (1.0, 1.0), &[]).unwrap();
            let (area, cut, fill) = measured(&doc, all, at);
            // The overlap x 0..80, y 0..100: 50 x 100 x 2.5 cut, 30 x 100 x 1.5 fill.
            close("area", area, 8000.0, at);
            close("cut", cut, 12500.0, at);
            close("fill", fill, 4500.0, at);
        }
    }

    /// Refused: an open polyline, a polyline crossing itself, a data clip,
    /// a boundary that leaves nothing of the overlap, a boundary without
    /// lines.
    #[test]
    fn unusable_volume_boundaries_are_refused() {
        for at in PLACES {
            let mut doc = drawing();
            let (base, comparison) = planes(&mut doc, at);
            let mut open = crate::entities::LwPolyline::new();
            for (x, y) in [(10.0, 10.0), (50.0, 10.0), (50.0, 50.0)] {
                open.vertices.push(crate::entities::LwVertex::from_coords(at.0 + x, at.1 + y));
            }
            let open = doc.add_entity(EntityType::LwPolyline(open)).unwrap();
            let bow = outline(&mut doc, at, &[(10.0, 10.0), (50.0, 50.0), (50.0, 10.0), (10.0, 50.0)]);
            let away = rectangle(&mut doc, at, (200.0, 200.0), (250.0, 250.0));
            let lot = rectangle(&mut doc, at, (10.0, 10.0), (50.0, 50.0));
            for (limit, why) in [
                (boundary(TinBoundaryType::Outer, &[open], "Open"), "does not close"),
                (boundary(TinBoundaryType::Outer, &[bow], "Bow"), "crosses itself"),
                (boundary(TinBoundaryType::DataClip, &[lot], "Clip"), "data clip"),
                (boundary(TinBoundaryType::Outer, &[away], "Away"), "leave nothing"),
                (boundary(TinBoundaryType::Outer, &[], "None"), "needs a closed"),
            ] {
                let name = limit.name.clone();
                let refused = add_tin_volume_surface_bounded(&mut doc, &props("V"), base, comparison, (1.0, 1.0), &[limit]).map(|_| ()).unwrap_err().to_string();
                assert!(refused.contains(why), "{name} at {at:?}: {refused}");
            }
        }
    }

    /// A grid of `n` x `n` points `step` apart, turned by `angle` about
    /// `at`, as two triangles per cell.
    fn synthetic(n: usize, step: f64, angle: f64, at: (f64, f64), z: impl Fn(f64, f64) -> f64) -> (Vec<Vector3>, Vec<[usize; 3]>) {
        let (s, c) = angle.sin_cos();
        let mut v = Vec::with_capacity(n * n);
        for j in 0..n {
            for i in 0..n {
                let (u, w) = (i as f64 * step, j as f64 * step);
                let (x, y) = (at.0 + u * c - w * s, at.1 + u * s + w * c);
                v.push(Vector3::new(x, y, z(x, y)));
            }
        }
        let mut t = Vec::with_capacity(2 * (n - 1) * (n - 1));
        for j in 0..n - 1 {
            for i in 0..n - 1 {
                let k = j * n + i;
                t.push([k, k + 1, k + n + 1]);
                t.push([k, k + n + 1, k + n]);
            }
        }
        (v, t)
    }

    /// Two surfaces of about 100,000 triangles each, one turned against the
    /// other, give their volume surfaces in seconds. An unoptimised test
    /// build is many times slower, so there the surfaces have a quarter of
    /// the triangles, and a looser limit.
    #[test]
    fn large_volume_surfaces_take_seconds() {
        let (n, limit) = if cfg!(debug_assertions) { (113, 15.0) } else { (225, 5.0) };
        let mut doc = drawing();
        let (v, t) = synthetic(n, 1.0, 0.0, (500_000.0, 7_000_000.0), |x, y| 20.0 + 0.01 * x.sin() * 30.0 + 0.2 * (y * 0.13).cos());
        let base = from_triangles(&mut doc, "B", &v, &t);
        let (v, t) = synthetic(n * 215 / 225, 1.05, 0.3, (500_000.0 + n as f64 * 0.18, 6_999_980.0), |x, y| 20.5 + 0.3 * (x * 0.07).sin() * (y * 0.05).cos());
        let comparison = from_triangles(&mut doc, "C", &v, &t);
        let started = std::time::Instant::now();
        let h = add_tin_volume_surface(&mut doc, &props("V"), base, comparison, (1.0, 1.0)).unwrap();
        let tin_time = started.elapsed().as_secs_f64();
        assert!(arch(&doc, h).tin_surface().unwrap().visible_triangles().count() > n * n * 2);
        let started = std::time::Instant::now();
        add_grid_volume_surface(&mut doc, &props("G"), base, comparison, Vector2::new(1.0, 1.0), 0.0, (1.0, 1.0)).unwrap();
        let grid_time = started.elapsed().as_secs_f64();
        assert!(tin_time < limit && grid_time < limit, "TIN volume {tin_time:.1} s, grid volume {grid_time:.1} s");
    }
}
