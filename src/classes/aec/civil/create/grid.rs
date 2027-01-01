//! Grid surfaces (`AECC_GRID_SURFACE`: an empty grid, a DEM grid, a grid
//! volume surface) and TIN volume surfaces (`AECC_TIN_SURFACE` with a
//! comparison definition).

use super::support::*;
use super::tin::{surface_common, triangulation_from, with_source_geometry, write_definitions, write_surface, SurfaceProperties};
use crate::classes::aec::civil::grid::{EMPTY_HEAD, GRID_MARK, NODE_CELL, NODE_HOLE, NODE_VALUE};
use crate::classes::aec::civil::{ElevationLimits, GridColumn, GridSurface, TinBoundaryType, TinDefinition, TinLines, TinOperation, TinSurface};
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
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("a volume source is not a surface")) };
    a.tin_surface().or_else(|| a.grid_surface().map(|g| g.to_tin())).filter(|t| t.visible_triangles().next().is_some()).ok_or_else(|| invalid("a volume source surface has no triangles"))
}

/// A surface's drawn triangles.
type Triangles = Vec<[Vector3; 3]>;

/// The base's and the comparison's drawn triangles, refused unless their
/// plan extents share an area.
fn volume_sources(doc: &CadDocument, base: Handle, comparison: Handle) -> Result<(Triangles, Triangles), DxfError> {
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
    let nodes = super::engine::engine()?.grid_volume(b, c, spacing, orientation).map_err(|e| invalid(&e))?;
    let grid = GridSurface { origin: Vector2::new(0.0, 0.0), spacing, orientation, first_column: nodes.first_column, first_row: nodes.first_row, rows: nodes.rows, columns: nodes.columns, stored: [1.0, 1.0, 0.0], build_options: ElevationLimits::default() };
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
    let (vertices, triangles, hidden) = super::engine::engine()?.volume_overlay(&b, &c, super::merge::metres_per_unit(doc), &outlines).map_err(|e| invalid(&e))?;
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

    fn arch(doc: &CadDocument, h: Handle) -> crate::classes::ToolsetEntity {
        let Some(EntityType::Extended(x)) = doc.get_entity(h) else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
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
        let ExtendedEntityData::Civil(a) = &mut x.data else { panic!() };
        assert_eq!(a.surface_less_detail(), Some(false));
        assert!(a.set_surface_less_detail(true));
        let back = reread(&doc);
        let e = arch(&back, h);
        assert_eq!(e.surface_less_detail(), Some(true));
        assert_eq!(e.grid_surface().unwrap(), dem());
    }

    /// A surface of the given counter-clockwise triangles, all drawn.
    fn from_triangles(doc: &mut CadDocument, name: &str, v: &[Vector3], t: &[[usize; 3]]) -> Handle {
        super::super::tin::add_tin_surface_from_triangles(doc, name, v, t, &vec![false; t.len()], None).unwrap()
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









}
