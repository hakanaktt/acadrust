//! A LIGHT record without the photometric tail, in a drawing whose
//! LIGHTINGUNITS is 2 (photometric). Some writers leave the tail out of the
//! record entirely; the public R14 drawing `3d.dwg` from kurema/BookViewerApp3
//! (res/Explorer/history) has such a light at handle 0x34F, and its record ends
//! right after the shadow map softness byte.

use std::io::Cursor;

use acadrust::entities::Light;
use acadrust::types::Vector3;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion, EntityType};

const VERSIONS: [DxfVersion; 5] = [
    DxfVersion::AC1014,
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1024,
    DxfVersion::AC1032,
];

fn light_doc(version: DxfVersion, light: Light) -> (CadDocument, acadrust::Handle) {
    let mut doc = CadDocument::with_version(version);
    assert!(doc.set_drawing_variable("LIGHTINGUNITS", "2"));
    let handle = doc.add_entity(EntityType::Light(Box::new(light))).unwrap();
    (doc, handle)
}

fn point_light() -> Light {
    let mut light = Light::new();
    light.name = "Pointlight1".into();
    light.intensity = 5.0;
    light.position = Vector3::new(20.0, -50.0, 50.0);
    light.target = Vector3::new(20.0, -50.0, 40.0);
    light.cast_shadows = true;
    light.shadow_map_size = 256;
    light.shadow_map_softness = 1;
    light
}

fn reload(doc: &CadDocument) -> acadrust::Result<CadDocument> {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(Cursor::new(bytes)).read()
}

#[test]
fn light_without_photometric_tail_reads_in_strict_mode() {
    for version in VERSIONS {
        let (doc, handle) = light_doc(version, point_light());
        let loaded =
            reload(&doc).unwrap_or_else(|e| panic!("{version:?}: strict read failed: {e}"));
        let Some(EntityType::Light(light)) = loaded.get_entity(handle) else {
            panic!("{version:?}: light missing after read");
        };
        assert_eq!(light.name, "Pointlight1", "{version:?}");
        assert_eq!(
            light.position,
            Vector3::new(20.0, -50.0, 50.0),
            "{version:?}"
        );
        assert_eq!(light.target, Vector3::new(20.0, -50.0, 40.0), "{version:?}");
        assert_eq!(light.shadow_map_size, 256, "{version:?}");
        assert_eq!(light.shadow_map_softness, 1, "{version:?}");
        assert!(light.photometric_data.is_none(), "{version:?}");
        // No tail was read, so a save writes none back.
        assert!(!light.photometric_mode, "{version:?}");
    }
}

#[test]
fn light_without_photometric_tail_does_not_hide_the_rest_of_the_drawing() {
    for version in VERSIONS {
        let (mut doc, _) = light_doc(version, point_light());
        let line = doc
            .add_entity(EntityType::Line(acadrust::entities::Line::from_points(
                Vector3::new(0.0, 0.0, 0.0),
                Vector3::new(10.0, 0.0, 0.0),
            )))
            .unwrap();
        let loaded =
            reload(&doc).unwrap_or_else(|e| panic!("{version:?}: strict read failed: {e}"));
        assert!(
            matches!(loaded.get_entity(line), Some(EntityType::Line(_))),
            "{version:?}"
        );
    }
}

#[test]
fn light_with_photometric_presence_bit_still_reads_it() {
    for version in VERSIONS {
        let mut light = point_light();
        light.photometric_mode = true;
        light.photometric_data = None;
        let (doc, handle) = light_doc(version, light);
        let loaded =
            reload(&doc).unwrap_or_else(|e| panic!("{version:?}: strict read failed: {e}"));
        let Some(EntityType::Light(light)) = loaded.get_entity(handle) else {
            panic!("{version:?}: light missing after read");
        };
        assert!(light.photometric_mode, "{version:?}");
        assert!(light.photometric_data.is_none(), "{version:?}");
    }
}
