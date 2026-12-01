//! `Fill::analytic` holds a `CurvedSurface`; callers outside the crate must be
//! able to name it to read the surface parameters.
#![cfg(feature = "render")]

use acadrust::render::{
    CurvedSurface, DrawPath, EntityRef, Fill, LightingModel, Style,
};
use acadrust::types::{Handle, Vector3};

fn fill_with(surface: CurvedSurface) -> Fill {
    Fill {
        triangles: vec![],
        style: Style {
            layer: "0".into(),
            aci7: false,
            rgb: [0, 0, 0],
            opacity: 1.0,
            lineweight_mm: 0.0,
            cosmetic: false,
            sheet: false,
        }.into(),
        source: EntityRef { handle: Handle::new(1), insert_path: Vec::new().into() },
        path: DrawPath::Dedicated,
        background: false,
        vertex_rgb: vec![],
        normals: vec![],
        lighting: LightingModel::None,
        analytic: Some(surface),
        order: 0,
    }
}

#[test]
fn curved_surface_is_nameable_and_matchable() {
    let sphere = fill_with(CurvedSurface::Sphere { center: Vector3::new(1.0, 2.0, 3.0), radius: 4.0, flip: true });
    match sphere.analytic {
        Some(CurvedSurface::Sphere { center, radius, flip }) => {
            assert_eq!((center.x, radius, flip), (1.0, 4.0, true));
        }
        other => panic!("{other:?}"),
    }
    let torus = fill_with(CurvedSurface::Torus {
        center: Vector3::ZERO,
        axis: Vector3::UNIT_Z,
        east: Vector3::UNIT_X,
        north: Vector3::UNIT_Y,
        major: 5.0,
        minor: 1.0,
        flip: false,
    });
    assert!(matches!(torus.analytic, Some(CurvedSurface::Torus { major, minor, .. }) if major == 5.0 && minor == 1.0));
}
