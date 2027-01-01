//! Hatches kept from R14 days, rebuilt as HATCH entities on read.
//!
//! An R14 hatch never became a HATCH object: it is an INSERT of an
//! anonymous block (`*X…`, or `*U…` with the block-repetition tag) whose
//! `ACAD` XDATA holds the whole hatch definition after an `R14_HATCH_DATA`
//! marker, in the block's coordinates. AutoCAD opens it as a HATCH with the
//! INSERT's handle, owner, layer and colour, its geometry put through the
//! INSERT's transform, and drops the block.
//!
//! The definition after the marker, in XDATA groups:
//!
//! - optional strings (an id), then three points (the INSERT's axis ends);
//! - `1040` elevation, `1010` normal, `1000` pattern name;
//! - `1070` solid, `1070` associative, `1071` loop count;
//! - per loop `1071` flags; a polyline loop (bit 2) has `1070` has-bulge,
//!   `1070` closed, `1071` vertex count, then x y (bulge) per vertex; an edge
//!   loop has `1071` edge count, then per edge `1070` type and its values
//!   (line x1 y1 x2 y2; arc cx cy r start end `1070` ccw; ellipse cx cy
//!   major-x major-y ratio start end `1070` ccw); then `1071` source object
//!   count and that many handles;
//! - `1070` style, `1070` pattern type; unless solid, `1040` angle, `1040`
//!   scale, `1070` double, `1070` pattern line count, and per line angle,
//!   base x y, offset x y, `1070` dash count and the dashes;
//! - `1040` pixel size when a loop is derived (bit 4);
//! - `1071` seed count and x y z per seed.
//!
//! A definition this does not read whole (a spline edge, say) leaves the
//! INSERT as stored.

use std::collections::HashMap;
use std::sync::Arc;

use crate::document::CadDocument;
use crate::entities::hatch::{
    BoundaryEdge, BoundaryPath, BoundaryPathFlags, CircularArcEdge, EllipticArcEdge,
    HatchPattern, HatchPatternLine, HatchPatternType, HatchStyleType, LineEdge, PolylineEdge,
};
use crate::entities::{Entity, EntityType, Hatch, Insert};
use crate::types::{Handle, Transform, Vector2, Vector3};
use crate::xdata::XDataValue;

const MARKER: &str = "R14_HATCH_DATA";
/// XDATA of the INSERT that does not go on the HATCH.
const DROPPED_APPS: [&str; 2] = ["ACAD", "AcDbBlockRepETag"];

/// Rebuild every model- or paper-space INSERT that carries an R14 hatch.
pub(crate) fn convert_r14_hatches(document: &mut CadDocument) {
    let candidates: Vec<Handle> = document
        .entities()
        .filter_map(|entity| match entity {
            EntityType::Insert(insert)
                if insert.block_name.starts_with('*')
                    && insert.common.extended_data.get_record("ACAD").is_some_and(|record| {
                        record
                            .values
                            .iter()
                            .any(|value| matches!(value, XDataValue::String(s) if s == MARKER))
                    }) =>
            {
                Some(insert.common.handle)
            }
            _ => None,
        })
        .collect();
    if candidates.is_empty() {
        return;
    }
    let mut references: HashMap<String, usize> = HashMap::new();
    for entity in document.entities() {
        if let EntityType::Insert(insert) = entity {
            *references.entry(insert.block_name.to_ascii_uppercase()).or_default() += 1;
        }
    }
    // The hatch definition, and the insert's tag of the block it drew.
    let dropped_apps: Vec<u64> = DROPPED_APPS
        .iter()
        .filter_map(|name| document.app_ids.get(name).map(|app| app.handle.value()))
        .collect();
    for handle in candidates {
        let Some(EntityType::Insert(insert)) = document.get_entity(handle) else {
            continue;
        };
        let Some(hatch) = hatch_of(document, insert, &dropped_apps) else {
            continue;
        };
        let block_name = insert.block_name.clone();
        connect_promoted_hatch(document, &hatch);
        document.replace_entity_arc(handle, Arc::new(EntityType::Hatch(Box::new(hatch))));
        // The block goes once nothing else draws it.
        let key = block_name.to_ascii_uppercase();
        let left = references.get_mut(&key).map(|count| {
            *count -= 1;
            *count
        });
        if left == Some(0) {
            if let Some(record) = document.block_records.get(&block_name) {
                let members = record.entity_handles.clone();
                document.remove_entities(members);
            }
            document.block_records.remove(&block_name);
        }
    }
}

/// A legacy INSERT did not need HATCH reactors. Its native replacement does,
/// even if a boundary handle points to a child folded into a POLYLINE on read.
fn connect_promoted_hatch(document: &mut CadDocument, hatch: &Hatch) {
    use crate::io::dwg::dwg_stream_writers::object_writer::common::{OBJ_SEQEND, OBJ_VERTEX_2D};

    if !hatch.is_associative {
        return;
    }
    let id = hatch.common.handle;
    for &handle in hatch.paths.iter().flat_map(|p| &p.boundary_handles) {
        if handle.is_null() || handle == id {
            continue;
        }
        if let Some(boundary) = document.get_entity_mut(handle) {
            let common = boundary.common_mut();
            if !common.reactors.contains(&id) {
                common.reactors.push(id);
                common.raw_record = None;
            }
            continue;
        }
        let Some((owner_handle, kind)) = document
            .folded_records
            .get(&handle)
            .map(|r| (r.owner, r.kind))
        else {
            continue;
        };
        let Some(EntityType::Polyline2D(owner)) = document.get_entity_mut(owner_handle) else {
            continue;
        };
        let slot = match kind {
            OBJ_SEQEND if owner.seqend_handle == Some(handle) => Some(&mut owner.seqend_data),
            OBJ_VERTEX_2D => owner
                .vertices
                .iter_mut()
                .find(|v| v.handle == handle)
                .map(|v| &mut v.subentity),
            _ => None,
        };
        if let Some(sub) = slot {
            let data = sub.get_or_insert_with(Default::default);
            if !data.reactors.contains(&id) {
                data.reactors.push(id);
                owner.common.raw_record = None;
            }
        }
    }
}

/// The HATCH an R14 hatch INSERT stands for, in world placement.
fn hatch_of(document: &CadDocument, insert: &Insert, dropped_apps: &[u64]) -> Option<Hatch> {
    let record = insert.common.extended_data.get_record("ACAD")?;
    let start = record
        .values
        .iter()
        .position(|value| matches!(value, XDataValue::String(s) if s == MARKER))?;
    let mut hatch = read_definition(&mut Reader {
        values: &record.values[start + 1..],
    })?;

    let base = document
        .block_records
        .get(&insert.block_name)
        .map(|record| match document.get_entity(record.block_entity_handle) {
            Some(EntityType::Block(block)) => block.base_point,
            _ => record.base_point,
        })
        .unwrap_or(Vector3::ZERO);
    let to_world = Transform::from_matrix(
        insert.get_transform().matrix * Transform::from_translation(base * -1.0).matrix,
    );
    hatch.apply_transform(&to_world);

    hatch.common = insert.common.clone();
    hatch.common.raw_record = None;
    for name in DROPPED_APPS {
        hatch.common.extended_data.remove_record(name);
    }
    hatch
        .common
        .extended_data
        .raw_dwg_eed
        .retain(|(app, _)| !dropped_apps.contains(app));
    Some(hatch)
}

struct Reader<'a> {
    values: &'a [XDataValue],
}

impl Reader<'_> {
    fn next(&mut self) -> Option<&XDataValue> {
        let (first, rest) = self.values.split_first()?;
        self.values = rest;
        Some(first)
    }

    fn real(&mut self) -> Option<f64> {
        match self.next()? {
            XDataValue::Real(v) | XDataValue::Distance(v) | XDataValue::ScaleFactor(v) => Some(*v),
            _ => None,
        }
    }

    fn short(&mut self) -> Option<i16> {
        match self.next()? {
            XDataValue::Integer16(v) => Some(*v),
            _ => None,
        }
    }

    fn long(&mut self) -> Option<i32> {
        match self.next()? {
            XDataValue::Integer32(v) => Some(*v),
            _ => None,
        }
    }

    fn count(&mut self) -> Option<usize> {
        usize::try_from(self.long()?).ok()
    }

    fn point(&mut self) -> Option<Vector3> {
        match self.next()? {
            XDataValue::Point3D(p)
            | XDataValue::Position3D(p)
            | XDataValue::Displacement3D(p)
            | XDataValue::Direction3D(p) => Some(*p),
            _ => None,
        }
    }

    fn xy(&mut self) -> Option<Vector2> {
        Some(Vector2::new(self.real()?, self.real()?))
    }
}

fn read_definition(r: &mut Reader<'_>) -> Option<Hatch> {
    // An id string may lead; the INSERT's axis ends follow.
    while matches!(r.values.first(), Some(XDataValue::String(_))) {
        r.next();
    }
    for _ in 0..3 {
        r.point()?;
    }
    let mut hatch = Hatch::new();
    hatch.elevation = r.real()?;
    hatch.normal = r.point()?;
    let XDataValue::String(name) = r.next()? else {
        return None;
    };
    hatch.pattern = HatchPattern::new(name.clone());
    hatch.is_solid = r.short()? != 0;
    hatch.is_associative = r.short()? != 0;
    let mut derived = false;
    let mut saw_null_source = false;
    for _ in 0..r.count()? {
        let flags = r.count()? as u32;
        derived |= flags & 4 != 0;
        let mut path = BoundaryPath::with_flags(BoundaryPathFlags::from_bits(flags));
        if flags & 2 != 0 {
            let has_bulge = r.short()? != 0;
            let closed = r.short()? != 0;
            let mut polyline = PolylineEdge::new(Vec::new(), closed);
            for _ in 0..r.count()? {
                let point = r.xy()?;
                let bulge = if has_bulge { r.real()? } else { 0.0 };
                polyline.add_vertex(point, bulge);
            }
            path.edges.push(BoundaryEdge::Polyline(polyline));
        } else {
            for _ in 0..r.count()? {
                let edge = match r.short()? {
                    1 => BoundaryEdge::Line(LineEdge {
                        start: r.xy()?,
                        end: r.xy()?,
                    }),
                    2 => BoundaryEdge::CircularArc(CircularArcEdge {
                        center: r.xy()?,
                        radius: r.real()?,
                        start_angle: r.real()?,
                        end_angle: r.real()?,
                        counter_clockwise: r.short()? != 0,
                    }),
                    3 => BoundaryEdge::EllipticArc(EllipticArcEdge {
                        center: r.xy()?,
                        major_axis_endpoint: r.xy()?,
                        minor_axis_ratio: r.real()?,
                        start_angle: r.real()?,
                        end_angle: r.real()?,
                        counter_clockwise: r.short()? != 0,
                    }),
                    // A spline edge's layout is not known here.
                    _ => return None,
                };
                path.edges.push(edge);
            }
        }
        for _ in 0..r.count()? {
            let XDataValue::Handle(source) = r.next()? else {
                return None;
            };
            if source.is_null() {
                saw_null_source = true;
            } else {
                path.add_boundary_handle(*source);
            }
        }
        hatch.paths.push(path);
    }
    // Explicit null placeholders do not constitute an associative boundary.
    if saw_null_source && hatch.paths.iter().all(|p| p.boundary_handles.is_empty()) {
        hatch.is_associative = false;
    }
    hatch.style = match r.short()? {
        1 => HatchStyleType::Outer,
        2 => HatchStyleType::Ignore,
        _ => HatchStyleType::Normal,
    };
    hatch.pattern_type = match r.short()? {
        0 => HatchPatternType::UserDefined,
        2 => HatchPatternType::Custom,
        _ => HatchPatternType::Predefined,
    };
    if !hatch.is_solid {
        hatch.pattern_angle = r.real()?;
        hatch.pattern_scale = r.real()?;
        hatch.is_double = r.short()? != 0;
        for _ in 0..r.short()? {
            let angle = r.real()?;
            let base_point = r.xy()?;
            let offset = r.xy()?;
            let mut dash_lengths = Vec::new();
            for _ in 0..r.short()? {
                dash_lengths.push(r.real()?);
            }
            hatch.pattern.lines.push(HatchPatternLine {
                angle,
                base_point,
                offset,
                dash_lengths,
            });
        }
    }
    if derived {
        hatch.pixel_size = r.real()?;
    }
    for _ in 0..r.count()? {
        let seed = r.xy()?;
        r.real()?;
        hatch.seed_points.push(seed);
    }
    Some(hatch)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::xdata::ExtendedDataRecord;

    /// The ANSI31 rectangle of hakanaktt/acadrust#1589 (handle 19EEC7).
    #[test]
    fn an_r14_hatch_insert_becomes_a_hatch_in_world_placement() {
        let mut document = CadDocument::new();
        let mut record = crate::tables::BlockRecord::new("*X309");
        record.handle = document.allocate_handle();
        document.block_records.add(record).expect("block record");

        let point = Vector3::new(991.2512890070793, 49251.60487607002, -0.00000005798880010843277);
        let mut insert = Insert::new("*X309", point);
        insert.set_scale_unchecked(0.6048, 0.6048, 0.6048);
        insert.common.layer = "1-MT-DETAYLAR".into();
        let (x0, x1, y0, y1) = (66266.98535141864, 66766.25280759856, -74684.77162116698, -74184.0);
        let mut acad = ExtendedDataRecord::new("ACAD");
        let s = |v: &str| XDataValue::String(v.into());
        let i = XDataValue::Integer16;
        let l = XDataValue::Integer32;
        let r = XDataValue::Real;
        acad.values = vec![
            s("HATCH"),
            XDataValue::ControlString("{".into()),
            i(19),
            s("ANSI31"),
            r(78.87620192287501),
            r(0.0),
            s(MARKER),
            s("117408"),
            XDataValue::Position3D(point),
            XDataValue::Position3D(point),
            XDataValue::Position3D(point),
            r(0.0000000958860207),
            XDataValue::Point3D(Vector3::UNIT_Z),
            s("ANSI31"),
            i(0),
            i(0),
            l(1),
            l(1),
            l(4),
            i(1), r(x0), r(y0), r(x1), r(y0),
            i(1), r(x1), r(y0), r(x1), r(y1),
            i(1), r(x1), r(y1), r(x0), r(y1),
            i(1), r(x0), r(y1), r(x0), r(y0),
            l(0),
            i(0),
            i(1),
            r(0.0),
            r(78.87620192287501),
            i(0),
            i(1),
            r(0.7853981633974482),
            r(58124.34613441753),
            r(-81410.89736483253),
            r(-6.9717371567380395),
            r(6.971737156738032),
            i(0),
            l(1),
            r(58124.34613441753),
            r(-81410.89736483253),
            r(0.0000000958860207),
            XDataValue::ControlString("}".into()),
        ];
        insert.common.extended_data.add_record(acad);
        // A mirrored one also tags the block it drew.
        let mut tag = ExtendedDataRecord::new("AcDbBlockRepETag");
        tag.values = vec![XDataValue::Integer16(1), XDataValue::Integer32(324)];
        insert.common.extended_data.add_record(tag);
        let handle = document.add_entity(EntityType::Insert(Box::new(insert))).expect("insert");

        convert_r14_hatches(&mut document);

        let Some(EntityType::Hatch(hatch)) = document.get_entity(handle) else {
            panic!("the INSERT is a HATCH now");
        };
        let close = |a: f64, b: f64| (a - b).abs() < 1e-6;
        assert_eq!(hatch.common.layer, "1-MT-DETAYLAR");
        assert_eq!(hatch.pattern.name, "ANSI31");
        assert!(close(hatch.pattern_scale, 47.70432692295481));
        let BoundaryEdge::Line(first) = &hatch.paths[0].edges[0] else {
            panic!("a line edge");
        };
        assert!(close(first.start.x, 41069.52402954507) && close(first.start.y, 4082.254999588237));
        assert!(close(first.end.x, 41371.48098704269));
        let line = &hatch.pattern.lines[0];
        assert!(close(line.base_point.x, 36144.85583110281) && close(line.base_point.y, 14.29414981930313));
        assert!(close(line.offset.x, -4.216506632395166) && close(line.offset.y, 4.216506632395162));
        assert!(close(hatch.seed_points[0].x, 36144.85583110281));
        assert!(hatch.common.extended_data.get_record("ACAD").is_none());
        assert!(hatch.common.extended_data.get_record("AcDbBlockRepETag").is_none());
        assert!(document.block_records.get("*X309").is_none(), "the block goes");
    }

    #[test]
    fn promoted_hatch_installs_boundary_and_folded_child_reactors_once() {
        use crate::document::FoldedRecord;
        use crate::entities::{Polyline2D, Vertex2D};
        use crate::io::dwg::dwg_stream_writers::object_writer::common::{OBJ_SEQEND, OBJ_VERTEX_2D};
        use XDataValue::{Handle as Ref, Integer16 as I, Integer32 as L, Point3D, Real as R};

        let mut doc = CadDocument::new();
        let end = doc.allocate_handle();
        let vtx = doc.allocate_handle();
        let mut poly = Polyline2D::new();
        let mut vertex = Vertex2D::new(Vector3::ZERO);
        vertex.handle = vtx;
        poly.vertices.push(vertex);
        poly.seqend_handle = Some(end);
        let owner = doc.add_entity(EntityType::Polyline2D(Box::new(poly))).unwrap();
        for (h, kind) in [(end, OBJ_SEQEND), (vtx, OBJ_VERTEX_2D)] {
            doc.folded_records.insert(
                h,
                FoldedRecord {
                    owner,
                    kind,
                    color: None,
                    invisible: None,
                    linetype_scale: None,
                    line_weight: None,
                    linetype: None,
                },
            );
        }
        let mut insert = Insert::new("*X1", Vector3::ZERO);
        let mut data = ExtendedDataRecord::new("ACAD");
        data.values = vec![
            XDataValue::String(MARKER.into()),
            Point3D(Vector3::ZERO),
            Point3D(Vector3::UNIT_X),
            Point3D(Vector3::UNIT_Y),
            R(0.0),
            Point3D(Vector3::UNIT_Z),
            XDataValue::String("SOLID".into()),
            I(1),
            I(1),
            L(1),
            L(2),
            I(0),
            I(1),
            L(3),
            R(0.0),
            R(0.0),
            R(1.0),
            R(0.0),
            R(0.0),
            R(1.0),
            L(4),
            Ref(owner),
            Ref(end),
            Ref(end),
            Ref(vtx),
            I(0),
            I(1),
            L(0),
        ];
        insert.common.extended_data.add_record(data);
        let id = doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
        convert_r14_hatches(&mut doc);
        assert!(matches!(doc.get_entity(id), Some(EntityType::Hatch(_))));
        let Some(EntityType::Polyline2D(poly)) = doc.get_entity(owner) else {
            panic!("owner remains a Polyline2D");
        };
        assert_eq!(poly.common.reactors, [id]);
        assert_eq!(poly.seqend_data.as_deref().unwrap().reactors, [id]);
        assert_eq!(poly.vertices[0].subentity.as_deref().unwrap().reactors, [id]);
    }
}
