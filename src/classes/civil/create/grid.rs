//! Grid surfaces (`AECC_GRID_SURFACE`: an empty grid, a DEM grid, a grid
//! volume surface) and TIN volume surfaces (`AECC_TIN_SURFACE` with a
//! comparison definition).

use super::support::*;
use super::tin::{constrain, surface_common, triangulate_in, write_definitions, write_surface, SurfaceProperties, Triangulation};
use crate::classes::civil::grid::{EMPTY_HEAD, GRID_MARK, NODE_CELL, NODE_HOLE, NODE_VALUE};
use crate::classes::civil::{ElevationLimits, GridColumn, GridSurface, TinDefinition, TinOperation, TinSurface};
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

/// Elevation of a TIN's drawn triangles at a plan point.
// ponytail: a scan of every triangle per query; a spatial index when
// volume surfaces of large surfaces are written.
fn elevation_at(tris: &[[Vector3; 3]], x: f64, y: f64) -> Option<f64> {
    const EPS: f64 = 1e-9;
    tris.iter().find_map(|[a, b, c]| {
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

fn volume_sources(doc: &CadDocument, base: Handle, comparison: Handle) -> Result<(Vec<[Vector3; 3]>, Vec<[Vector3; 3]>), DxfError> {
    if base == comparison {
        return Err(invalid("a volume surface needs two different surfaces"));
    }
    let b: Vec<_> = surface_tin(doc, base)?.visible_triangles().collect();
    let c: Vec<_> = surface_tin(doc, comparison)?.visible_triangles().collect();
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
    let extent = |t: &[[Vector3; 3]]| t.iter().flatten().fold((f64::MAX, f64::MAX, f64::MIN, f64::MIN), |r, p| (r.0.min(p.x), r.1.min(p.y), r.2.max(p.x), r.3.max(p.y)));
    let (eb, ec) = (extent(&b), extent(&c));
    let (x0, y0, x1, y1) = (eb.0.max(ec.0), eb.1.max(ec.1), eb.2.min(ec.2), eb.3.min(ec.3));
    if x0 > x1 || y0 > y1 {
        return Err(invalid("the surfaces do not overlap"));
    }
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
            if let (Some(zb), Some(zc)) = (elevation_at(&b, p.x, p.y), elevation_at(&c, p.x, p.y)) {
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

/// The distinct plan edges of a triangle set.
fn plan_edges(t: &[[Vector3; 3]]) -> Vec<(Vector2, Vector2)> {
    let mut seen = std::collections::HashSet::new();
    let mut out = Vec::new();
    for tri in t {
        for k in 0..3 {
            let (p, q) = (tri[k], tri[(k + 1) % 3]);
            let key = |v: &Vector3| (v.x.to_bits(), v.y.to_bits());
            let e = if key(&p) < key(&q) { (key(&p), key(&q)) } else { (key(&q), key(&p)) };
            if seen.insert(e) {
                out.push((Vector2::new(p.x, p.y), Vector2::new(q.x, q.y)));
            }
        }
    }
    out
}

/// Where the two edge sets meet: each crossing strictly inside an edge of
/// both sets, and each end point of one set lying inside an edge of the
/// other, as (point, edge of the first set, edge of the second set) with
/// the edge a point lies inside (`None` for the edge it ends).
fn edge_meetings(eb: &[(Vector2, Vector2)], ec: &[(Vector2, Vector2)]) -> Vec<(Vector2, Option<usize>, Option<usize>)> {
    const E: f64 = 1e-9;
    // Bucket the second set's edges in a coarse grid by their boxes.
    let size = ec.iter().map(|(p, q)| (q.x - p.x).abs().max((q.y - p.y).abs())).fold(0.0, f64::max).max(1e-9);
    let mut cells: std::collections::HashMap<(i64, i64), Vec<usize>> = std::collections::HashMap::new();
    let cell = |v: f64| (v / size).floor() as i64;
    for (k, (p, q)) in ec.iter().enumerate() {
        for i in cell(p.x.min(q.x))..=cell(p.x.max(q.x)) {
            for j in cell(p.y.min(q.y))..=cell(p.y.max(q.y)) {
                cells.entry((i, j)).or_default().push(k);
            }
        }
    }
    let mut out = Vec::new();
    let mut tested = std::collections::HashSet::new();
    for (ib, (p, q)) in eb.iter().enumerate() {
        tested.clear();
        for i in cell(p.x.min(q.x))..=cell(p.x.max(q.x)) {
            for j in cell(p.y.min(q.y))..=cell(p.y.max(q.y)) {
                for &k in cells.get(&(i, j)).into_iter().flatten() {
                    if !tested.insert(k) {
                        continue;
                    }
                    let (r, t) = ec[k];
                    let d = (q.x - p.x) * (t.y - r.y) - (q.y - p.y) * (t.x - r.x);
                    if d.abs() < 1e-12 {
                        continue;
                    }
                    let u = ((r.x - p.x) * (t.y - r.y) - (r.y - p.y) * (t.x - r.x)) / d;
                    let v = ((r.x - p.x) * (q.y - p.y) - (r.y - p.y) * (q.x - p.x)) / d;
                    let inner = |w: f64| w > E && w < 1.0 - E;
                    let end = |w: f64| w.abs() <= E || (w - 1.0).abs() <= E;
                    if inner(u) && inner(v) {
                        out.push((Vector2::new(p.x + u * (q.x - p.x), p.y + u * (q.y - p.y)), Some(ib), Some(k)));
                    } else if inner(u) && end(v) {
                        out.push((if v.abs() <= E { r } else { t }, Some(ib), None));
                    } else if end(u) && inner(v) {
                        out.push((if u.abs() <= E { *p } else { *q }, None, Some(k)));
                    }
                }
            }
        }
    }
    out
}

/// Adds a TIN volume surface: the comparison surface's elevation minus the
/// base surface's at every drawn vertex of either surface and every
/// meeting of their edges where both surfaces have one, triangulated with
/// the edges of both surfaces kept, so each triangle lies in one triangle
/// of each surface; `factors` are the cut and fill factors.
pub fn add_tin_volume_surface(doc: &mut CadDocument, props: &SurfaceProperties, base: Handle, comparison: Handle, factors: (f64, f64)) -> Result<Handle, DxfError> {
    let (b, c) = volume_sources(doc, base, comparison)?;
    let (eb, ec) = (plan_edges(&b), plan_edges(&c));
    let meetings = edge_meetings(&eb, &ec);
    let key = |p: Vector2| (p.x.to_bits(), p.y.to_bits());
    let mut index = std::collections::HashMap::new();
    let mut points = Vec::new();
    let candidates = b.iter().chain(&c).flatten().map(|p| Vector2::new(p.x, p.y)).chain(meetings.iter().map(|m| m.0));
    for p in candidates {
        if index.contains_key(&key(p)) {
            continue;
        }
        if let (Some(zb), Some(zc)) = (elevation_at(&b, p.x, p.y), elevation_at(&c, p.x, p.y)) {
            // The triangulation puts its four corners first.
            index.insert(key(p), points.len() + 4);
            points.push(Vector3::new(p.x, p.y, zc - zb));
        }
    }
    if points.len() < 3 {
        return Err(invalid("the surfaces do not overlap"));
    }
    let mut tin: Triangulation = triangulate_in(&points, &points);
    // Each source edge, split where the other surface's edges meet it.
    let mut on_edge: Vec<Vec<Vector2>> = vec![Vec::new(); eb.len() + ec.len()];
    for (p, ib, ic) in &meetings {
        if let Some(i) = ib {
            on_edge[*i].push(*p);
        }
        if let Some(i) = ic {
            on_edge[eb.len() + *i].push(*p);
        }
    }
    for ((p, q), mut inner) in eb.iter().chain(&ec).zip(on_edge) {
        let along = |w: &Vector2| (w.x - p.x) * (q.x - p.x) + (w.y - p.y) * (q.y - p.y);
        inner.sort_by(|u, w| along(u).total_cmp(&along(w)));
        let chain: Vec<usize> = std::iter::once(*p).chain(inner).chain(std::iter::once(*q)).filter_map(|w| index.get(&key(w)).copied()).collect();
        for pair in chain.windows(2) {
            if pair[0] != pair[1] {
                constrain(&mut tin, pair[0], pair[1]);
            }
        }
    }
    // Hidden: the corners' triangles and those outside either surface.
    let hidden: Vec<bool> = tin
        .triangles
        .iter()
        .map(|t| {
            let [p, q, r] = t.map(|v| tin.vertices[v]);
            let (x, y) = ((p.x + q.x + r.x) / 3.0, (p.y + q.y + r.y) / 3.0);
            t.iter().any(|v| *v < 4) || elevation_at(&b, x, y).is_none() || elevation_at(&c, x, y).is_none()
        })
        .collect();
    let op = definition(TinOperation::TinVolume { cut_factor: factors.0, fill_factor: factors.1 }, vec![String::new(); 2], vec![comparison.value(), base.value()]);
    let (common, style) = surface_common(doc, props)?;
    write_surface(doc, common, &props.name, &props.description, &[op], false, &tin, &hidden, None, style, false)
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
        let _ = std::fs::remove_file(&path);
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
        assert!(add_grid_volume_surface(&mut doc, &props("V"), base, base, Vector2::new(10.0, 10.0), 0.0, (1.0, 1.0)).is_err());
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
        assert!(add_tin_volume_surface(&mut doc, &props("V"), a, b, (1.0, 1.0)).is_err());
        assert!(add_grid_volume_surface(&mut doc, &props("G"), a, b, Vector2::new(1.0, 1.0), 0.0, (1.0, 1.0)).is_err());
        assert!(started.elapsed().as_secs_f64() < 1.0);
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
    /// other, give their volume surfaces in seconds.
    #[test]
    fn large_volume_surfaces_take_seconds() {
        let mut doc = drawing();
        let (v, t) = synthetic(225, 1.0, 0.0, (500_000.0, 7_000_000.0), |x, y| 20.0 + 0.01 * x.sin() * 30.0 + 0.2 * (y * 0.13).cos());
        let base = from_triangles(&mut doc, "B", &v, &t);
        let (v, t) = synthetic(215, 1.05, 0.3, (500_040.0, 6_999_980.0), |x, y| 20.5 + 0.3 * (x * 0.07).sin() * (y * 0.05).cos());
        let comparison = from_triangles(&mut doc, "C", &v, &t);
        let started = std::time::Instant::now();
        let h = add_tin_volume_surface(&mut doc, &props("V"), base, comparison, (1.0, 1.0)).unwrap();
        let tin_time = started.elapsed().as_secs_f64();
        assert!(arch(&doc, h).tin_surface().unwrap().visible_triangles().count() > 100_000);
        let started = std::time::Instant::now();
        add_grid_volume_surface(&mut doc, &props("G"), base, comparison, Vector2::new(1.0, 1.0), 0.0, (1.0, 1.0)).unwrap();
        let grid_time = started.elapsed().as_secs_f64();
        assert!(tin_time < LARGE_SECONDS && grid_time < LARGE_SECONDS, "TIN volume {tin_time:.1} s, grid volume {grid_time:.1} s");
    }

    /// The timing guard's limit: an unoptimised test build is several times
    /// slower than a release build.
    const LARGE_SECONDS: f64 = if cfg!(debug_assertions) { 30.0 } else { 5.0 };
}
