//! The satellite or road map a georeferenced drawing keeps as a picture
//! (`GEOMAPIMAGE`, what a captured area of an online map becomes).
//!
//! The entity is a raster image without a file: its pixels are in the record.
//! A DWG read gives it as a [`RasterImage`] placed where the map lies and cut
//! to the captured area, whose [`ImageStoredClass::online_map`] holds the
//! rest, and a DWG save writes it back as it was read.

use std::sync::Arc;

use super::{ClipBoundary, ClipMode, ClipType, EntityCommon, ImageDisplayFlags, ImageStoredClass, RasterImage};
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
use crate::types::{Color, DxfVersion, Handle, Vector2, Vector3};

/// DXF class name of an online map captured as a picture.
pub const ONLINE_MAP: &str = "GEOMAPIMAGE";

/// What an online map captured as a picture stores beside its image.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct OnlineMap {
    /// The class's own image body, which lies at the origin, one unit a
    /// pixel, whatever the map covers: insertion point, both pixel vectors
    /// and the size.
    pub image_body: [Vector3; 3],
    pub image_size: Vector2,
    /// That body's brightness, contrast and fade; the map draws with the
    /// image's own.
    pub image_adjust: [u8; 3],
    /// Where the provider's mark stands in the picture.
    pub mark: Vector3,
    /// Zoom level of the tiles the picture was made of.
    pub level_of_detail: u8,
    /// How many zoom levels finer than `level_of_detail` they were taken.
    pub resolution: i8,
    /// 1 for the aerial map.
    pub map_type: u8,
    /// Red, green, blue and alpha of every pixel, the top row first.
    #[cfg_attr(feature = "serde", serde(with = "shared_bytes"))]
    pub pixels: Arc<Vec<u8>>,
    /// Three numbers after the pixels, 4, 8 and 8 in every known record.
    pub reserved: [i32; 3],
    /// The corners of the captured area.
    pub corners: [Vector3; 4],
    /// The copyright lines of the map's providers.
    pub copyrights: Vec<String>,
    pub text_color: Color,
    pub text_height: f64,
    pub reserved_handle: Handle,
    /// The map's definition object.
    pub definition: Handle,
    /// The image as it was read, to tell whether it was moved or cut since.
    placement: Placement,
}

/// The boundary's type: a polygon, though the area is a rectangle.
const POLYGON: i32 = 2;

type Placement = ([Vector3; 3], Vec<Vector2>);

#[cfg(feature = "serde")]
mod shared_bytes {
    use std::sync::Arc;

    pub fn serialize<S: serde::Serializer>(bytes: &Arc<Vec<u8>>, serializer: S) -> Result<S::Ok, S::Error> {
        serde::Serialize::serialize(&**bytes, serializer)
    }
    pub fn deserialize<'de, D: serde::Deserializer<'de>>(deserializer: D) -> Result<Arc<Vec<u8>>, D::Error> {
        serde::Deserialize::deserialize(deserializer).map(Arc::new)
    }
}

fn placement(image: &RasterImage) -> Placement {
    ([image.insertion_point, image.u_vector, image.v_vector], image.clip_boundary.vertices.clone())
}

/// The drawing point of a pixel of `image`, counted from its top left corner.
fn pixel_place([origin, u, v]: [Vector3; 3], rows: f64, pixel: Vector2) -> Vector3 {
    origin + u * (pixel.x + 0.5) + v * (rows - pixel.y - 0.5)
}

/// Reads the class body of an online map. `None` for a record that does not
/// read to its end as one.
pub(crate) fn read(reader: &mut DwgMergedReader, common: &EntityCommon, cpp_class_name: String, type_code: i16) -> Option<RasterImage> {
    let class_version = reader.read_bit_long();
    let image_body = [reader.read_3bit_double(), reader.read_3bit_double(), reader.read_3bit_double()];
    let image_size = reader.read_2raw_double();
    let flags = reader.read_bit_short();
    let clipping_enabled = reader.read_bit();
    let image_adjust = [reader.read_byte(), reader.read_byte(), reader.read_byte()];
    let clip_inside = reader.dxf_version() >= DxfVersion::AC1024 && reader.read_bit();
    // The image body has no clip boundary of its own.
    let base_clip = (reader.read_bit_short(), reader.read_bit_long());
    let origin = reader.read_3bit_double();
    let mark = reader.read_3bit_double();
    let _size = (reader.read_bit_double(), reader.read_bit_double());
    let level_of_detail = reader.read_byte();
    let resolution = reader.read_byte() as i8;
    let map_type = reader.read_byte();
    let u_vector = reader.read_3bit_double();
    let v_vector = reader.read_3bit_double();
    let adjust = [reader.read_byte(), reader.read_byte(), reader.read_byte()];
    // Set in no known record; what follows then is not known either.
    let without_pixels = reader.read_bit();
    let columns = usize::try_from(reader.read_bit_long()).ok()?;
    let rows = usize::try_from(reader.read_bit_long()).ok()?;
    let count = columns.checked_mul(rows)?.checked_mul(4)?;
    if clip_inside
        || clipping_enabled
        || without_pixels
        || base_clip != (0, 0)
        || i64::try_from(count).ok()?.checked_mul(8)? > reader.main_remaining_bits()
    {
        return None;
    }
    let pixels = Arc::new(reader.read_bytes(count));
    let reserved = [reader.read_bit_long(), reader.read_bit_long(), reader.read_bit_long()];
    let corners = [reader.read_3bit_double(), reader.read_3bit_double(), reader.read_3bit_double(), reader.read_3bit_double()];
    let lines = usize::try_from(reader.read_bit_long()).ok()?;
    let mut copyrights = Vec::new();
    for _ in 0..lines {
        copyrights.push(reader.try_read_variable_text()?);
    }
    let text_color = reader.read_cm_color();
    let text_height = reader.read_bit_double();
    let boundary_type = reader.read_bit_long();
    let points = usize::try_from(reader.read_bit_long()).ok()?;
    if boundary_type != POLYGON || points != 4 {
        return None;
    }
    let boundary = (0..points).map(|_| reader.read_2raw_double()).collect();
    let mut handle = || Handle::from(reader.read_handle());
    let [image_definition, reactor, reserved_handle, definition] = [handle(), handle(), handle(), handle()];
    reader.check_error().ok()?;
    if reader.main_remaining_bits() != 0 {
        return None;
    }
    let mut image = RasterImage::new("", origin, columns as f64, rows as f64);
    image.common = common.clone();
    image.class_version = class_version;
    image.u_vector = u_vector;
    image.v_vector = v_vector;
    image.flags = ImageDisplayFlags::from_bits_truncate(flags);
    image.clipping_enabled = true;
    [image.brightness, image.contrast, image.fade] = adjust;
    image.clip_boundary = ClipBoundary { clip_type: ClipType::Polygonal, clip_mode: ClipMode::Outside, vertices: boundary };
    image.definition_handle = Some(image_definition).filter(|h| !h.is_null());
    image.definition_reactor_handle = Some(reactor).filter(|h| !h.is_null());
    let placement = placement(&image);
    image.stored_class = Some(Box::new(ImageStoredClass {
        dxf_name: ONLINE_MAP.to_string(),
        cpp_class_name,
        type_code,
        reference_forms: [None, None],
        tail: Vec::new(),
        online_map: Some(Box::new(OnlineMap {
            image_body,
            image_size,
            image_adjust,
            mark,
            level_of_detail,
            resolution,
            map_type,
            pixels,
            reserved,
            corners,
            copyrights,
            text_color,
            text_height,
            reserved_handle,
            definition,
            placement,
        })),
    }));
    Some(image)
}

/// Writes `image` as the class body `map` was read from, the map where the
/// image now lies.
pub(crate) fn write(writer: &mut DwgMergedWriter, r2010_plus: bool, image: &RasterImage, map: &OnlineMap) {
    let place = [image.insertion_point, image.u_vector, image.v_vector];
    let rows = image.size.y;
    let mut boundary = image.clip_boundary.vertices.clone();
    let (mut mark, mut corners) = (map.mark, map.corners);
    if map.placement != placement(image) {
        // The captured area is a rectangle of the picture.
        let (mut low, mut high) = (Vector2::new(f64::MAX, f64::MAX), Vector2::new(f64::MIN, f64::MIN));
        for p in &boundary {
            low = Vector2::new(low.x.min(p.x), low.y.min(p.y));
            high = Vector2::new(high.x.max(p.x), high.y.max(p.y));
        }
        if boundary.is_empty() {
            (low, high) = (Vector2::new(-0.5, -0.5), Vector2::new(image.size.x - 0.5, rows - 0.5));
        }
        boundary = vec![Vector2::new(low.x, high.y), high, Vector2::new(high.x, low.y), low];
        corners = [0, 1, 2, 3].map(|k| pixel_place(place, rows, boundary[k]));
        // The mark keeps its place in the picture.
        let ([origin, u, v], from) = (map.placement.0, map.mark);
        let along = |axis: Vector3| (from - origin).dot(&axis) / axis.dot(&axis).max(f64::MIN_POSITIVE);
        mark = place[0] + place[1] * along(u) + place[2] * along(v);
    }
    writer.write_bit_long(image.class_version);
    for p in map.image_body {
        writer.write_3bit_double(p);
    }
    writer.write_2raw_double(map.image_size);
    writer.write_bit_short(image.flags.bits());
    writer.write_bit(false);
    for b in map.image_adjust {
        writer.write_byte(b);
    }
    if r2010_plus {
        writer.write_bit(false);
    }
    writer.write_bit_short(0);
    writer.write_bit_long(0);
    writer.write_3bit_double(place[0]);
    writer.write_3bit_double(mark);
    writer.write_bit_double(image.u_vector.length() * image.size.x);
    writer.write_bit_double(image.v_vector.length() * rows);
    for b in [map.level_of_detail, map.resolution as u8, map.map_type] {
        writer.write_byte(b);
    }
    writer.write_3bit_double(place[1]);
    writer.write_3bit_double(place[2]);
    for b in [image.brightness, image.contrast, image.fade] {
        writer.write_byte(b);
    }
    writer.write_bit(false);
    writer.write_bit_long(image.size.x as i32);
    writer.write_bit_long(rows as i32);
    writer.write_bytes(&map.pixels);
    for n in map.reserved {
        writer.write_bit_long(n);
    }
    for corner in corners {
        writer.write_3bit_double(corner);
    }
    writer.write_bit_long(map.copyrights.len() as i32);
    for line in &map.copyrights {
        writer.write_variable_text(line);
    }
    writer.write_cm_color(&map.text_color);
    writer.write_bit_double(map.text_height);
    writer.write_bit_long(POLYGON);
    writer.write_bit_long(boundary.len() as i32);
    for p in boundary {
        writer.write_2raw_double(p);
    }
    let handle = |h: Option<Handle>| h.unwrap_or(Handle::NULL).value();
    writer.write_handle(DwgReferenceType::HardPointer, handle(image.definition_handle));
    writer.write_handle(DwgReferenceType::HardOwnership, handle(image.definition_reactor_handle));
    writer.write_handle(DwgReferenceType::SoftPointer, map.reserved_handle.value());
    writer.write_handle(DwgReferenceType::HardOwnership, map.definition.value());
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::{DxfClass, ProxyFlags};
    use crate::entities::EntityType;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::CadDocument;

    fn drawing(version: DxfVersion) -> CadDocument {
        let mut doc = CadDocument::with_version(version);
        doc.classes.add_or_update(DxfClass {
            dxf_name: ONLINE_MAP.into(),
            cpp_class_name: "AcDbGeomapImage".into(),
            application_name: "ObjectDBX Classes".into(),
            proxy_flags: ProxyFlags::NONE,
            instance_count: 1,
            was_zombie: false,
            is_an_entity: true,
            class_number: 500,
            item_class_id: 498,
            dwg_version: 0,
            maintenance_version: 0,
            unknown1: 0,
            unknown2: 0,
        });
        let type_code = doc.classes.get_by_name(ONLINE_MAP).unwrap().class_number;
        let mut image = RasterImage::new("", Vector3::new(100.0, 50.0, 0.0), 4.0, 3.0);
        (image.u_vector, image.v_vector) = (Vector3::new(2.0, 0.0, 0.0), Vector3::new(0.0, 2.0, 0.0));
        image.clipping_enabled = true;
        image.clip_boundary = ClipBoundary {
            clip_type: ClipType::Polygonal,
            clip_mode: ClipMode::Outside,
            vertices: [(-0.5, 2.5), (3.5, 2.5), (3.5, -0.5), (-0.5, -0.5)].map(|(x, y)| Vector2::new(x, y)).to_vec(),
        };
        let place = [image.insertion_point, image.u_vector, image.v_vector];
        let map = OnlineMap {
            image_body: [Vector3::ZERO, Vector3::UNIT_X, Vector3::UNIT_Y],
            image_size: image.size,
            image_adjust: [50, 50, 0],
            mark: Vector3::new(102.0, 52.0, 0.0),
            level_of_detail: 17,
            resolution: -1,
            map_type: 1,
            pixels: Arc::new((0..48).collect()),
            reserved: [4, 8, 8],
            corners: [0, 1, 2, 3].map(|k| pixel_place(place, 3.0, image.clip_boundary.vertices[k])),
            copyrights: vec!["© Provider".into(), "Second line".into()],
            text_color: Color::Index(7),
            text_height: 2.5,
            reserved_handle: Handle::NULL,
            definition: Handle::NULL,
            placement: placement(&image),
        };
        image.stored_class = Some(Box::new(ImageStoredClass {
            dxf_name: ONLINE_MAP.into(),
            cpp_class_name: "AcDbGeomapImage".into(),
            type_code,
            reference_forms: [None, None],
            tail: Vec::new(),
            online_map: Some(Box::new(map)),
        }));
        doc.add_entity(EntityType::RasterImage(Box::new(image))).unwrap();
        doc
    }

    fn image(doc: &mut CadDocument) -> &mut RasterImage {
        doc.entities_mut().find_map(|e| if let EntityType::RasterImage(i) = e { Some(i) } else { None }).expect("the map")
    }

    fn map(image: &RasterImage) -> OnlineMap {
        *image.stored_class.as_ref().and_then(|c| c.online_map.clone()).expect("the map's own data")
    }

    fn saved(doc: &CadDocument) -> CadDocument {
        DwgReader::from_stream(std::io::Cursor::new(DwgWriter::write_to_vec(doc).unwrap())).read().unwrap()
    }

    /// The map comes back as it was, and one moved since takes its corners
    /// and its mark along.
    #[test]
    fn a_map_is_read_back_from_every_version() {
        for version in [DxfVersion::AC1018, DxfVersion::AC1021, DxfVersion::AC1024, DxfVersion::AC1032] {
            let mut doc = drawing(version);
            let was = map(image(&mut doc));
            let mut back = saved(&doc);
            assert_eq!(map(image(&mut back)), was, "{version:?}");

            let by = Vector3::new(10.0, -5.0, 0.0);
            image(&mut back).insertion_point = image(&mut back).insertion_point + by;
            let moved = map(image(&mut saved(&back)));
            assert_eq!(moved.corners, was.corners.map(|c| c + by), "{version:?}");
            assert_eq!(moved.mark, was.mark + by, "{version:?}");
        }
    }
}
