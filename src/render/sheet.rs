//! Paper space, viewport windows, and sheet lineweights.

use crate::document::CadDocument;
use crate::entities::Viewport;
use crate::objects::ObjectType;
use crate::types::{Matrix3, Matrix4, Transform, Vector2, Vector3};

/// Drawing units per millimetre of displayed lineweight.
///
/// `MEASUREMENT` 0 is English, so a millimetre of lineweight is `1/25.4`
/// drawing units. Any other value is metric, where one unit is one millimetre.
pub(crate) fn units_per_mm(measurement: i16) -> f64 {
    if measurement == 0 {
        1.0 / 25.4
    } else {
        1.0
    }
}

/// Drawing units of a layout per millimetre of lineweight.
///
/// A layout is drawn in the paper units of its plot settings, at its plot
/// scale ([`layout_paper`](super::paper::layout_paper) places the sheet by
/// the same rule): one unit is an inch or a millimetre of paper, times the
/// custom scale. A lineweight is millimetres of that paper, so a layout
/// plotted 1 mm = 2 units shows it two units wide per millimetre, unless the
/// page setup scales lineweights with the plot ("Scale lineweights"), which
/// makes it as wide as at 1:1. A layout without a usable paper size has no
/// such units and falls back on `MEASUREMENT` ([`units_per_mm`]).
pub(crate) fn lineweight_units_per_mm(layout: &crate::objects::Layout, measurement: i16) -> f64 {
    if super::paper::layout_paper(layout).is_none() {
        return units_per_mm(measurement);
    }
    let usable = |value: f64| value.is_finite() && value > 1e-9;
    let paper_unit = if layout.plot_paper_units == 0 {
        25.4
    } else {
        1.0
    };
    let scale = if !layout.plot_flags.scale_lineweights
        && usable(layout.plot_scale_numerator)
        && usable(layout.plot_scale_denominator)
    {
        layout.plot_scale_denominator / layout.plot_scale_numerator
    } else {
        1.0
    };
    scale / paper_unit
}

pub(crate) fn is_sheet_block(name: &str) -> bool {
    !name.eq_ignore_ascii_case("*Model_Space")
}

/// Block record that owns a layout tab. `"Model"` is model space.
pub(crate) fn layout_block_name(doc: &CadDocument, name: &str) -> Option<String> {
    if name.eq_ignore_ascii_case("model") {
        return Some("*Model_Space".to_string());
    }
    let block_handle = doc.objects.values().find_map(|object| match object {
        ObjectType::Layout(layout) if layout.name.eq_ignore_ascii_case(name) => {
            Some(layout.block_record)
        }
        _ => None,
    })?;
    doc.block_records
        .iter()
        .find(|record| record.handle == block_handle)
        .map(|record| record.name.clone())
}

/// The layout's "plot paper space last" box: viewports plot under the paper's
/// own objects, whatever the draw order says.
pub(crate) fn draws_viewports_first(doc: &CadDocument, name: &str) -> bool {
    doc.objects.values().any(|object| {
        matches!(object, ObjectType::Layout(layout)
            if layout.name.eq_ignore_ascii_case(name) && layout.plot_flags.draw_viewports_first)
    })
}

/// Paper units per model unit. `view_height` wins. `custom_scale` is the fallback.
pub(crate) fn viewport_scale(viewport: &Viewport) -> f64 {
    if viewport.view_height.abs() > 1e-10 {
        let scale = viewport.height / viewport.view_height;
        if scale.abs() > 1e-12 {
            return scale;
        }
    }
    if viewport.custom_scale.abs() > 1e-12 {
        viewport.custom_scale
    } else {
        1.0
    }
}

/// Model windows are on, have a size, and are not the paperspace viewport (`id` 1).
pub(crate) fn viewport_shows_model(viewport: &Viewport) -> bool {
    if viewport.id == 1 || viewport.off_screen || viewport.status.is_off || !viewport.status.is_on {
        return false;
    }
    if matches!(viewport.dxf_status, Some(status) if status <= 0) {
        return false;
    }
    viewport.width.abs() > 1e-9
        && viewport.height.abs() > 1e-9
        && viewport_scale(viewport).abs() > 1e-12
}

pub(crate) fn viewport_rectangle(viewport: &Viewport) -> Vec<Vector2> {
    let half_width = viewport.width.abs() * 0.5;
    let half_height = viewport.height.abs() * 0.5;
    super::clip::rectangle(
        Vector2::new(
            viewport.center.x - half_width,
            viewport.center.y - half_height,
        ),
        Vector2::new(
            viewport.center.x + half_width,
            viewport.center.y + half_height,
        ),
    )
}

/// Map a paper-space polygon through `transform` and keep it counter-clockwise.
pub(crate) fn map_polygon(transform: &Transform, polygon: &[Vector2]) -> Vec<Vector2> {
    let mut mapped: Vec<Vector2> = polygon
        .iter()
        .map(|point| {
            let world = transform.apply(Vector3::new(point.x, point.y, 0.0));
            Vector2::new(world.x, world.y)
        })
        .collect();
    if signed_area(&mapped) < 0.0 {
        mapped.reverse();
    }
    mapped
}

fn signed_area(polygon: &[Vector2]) -> f64 {
    let mut area = 0.0;
    for index in 0..polygon.len() {
        let start = polygon[index];
        let end = polygon[(index + 1) % polygon.len()];
        area += start.x * end.y - end.x * start.y;
    }
    area
}

/// Margin of a view fitted to the model extents, as a factor on the view
/// height: what AutoCAD leaves around the extents it zooms to. Taken from the
/// default viewports it writes, which show the 12 by 9 limits in a viewport
/// of 8.4 by 6.4 with a view height of 9.254129 (12 * 6.4 / 8.4 = 9.142857).
pub(crate) const FIT_MARGIN: f64 = 9.254_129_106_571_316 / (12.0 * 6.4 / 8.4);

/// The model rectangle `(min, max)` a viewport frames, when its view may be
/// the one of a layout that was never opened after the model was drawn.
///
/// AutoCAD creates the viewport of a new layout looking at the drawing
/// limits, straight down with the target at the origin, and fits it to the
/// model extents the first time the layout is activated. A file saved before
/// that keeps the view of the limits, which usually frames nothing.
///
/// Only such a view qualifies: a plan view without twist or perspective
/// whose target is the origin and whose centre is not (a target is set by
/// aiming the view on purpose; target and centre both zero is a placeholder
/// some programs write, not a view of the limits), in a viewport that is not
/// locked, and whose frame is centred on the model-space limits and holds
/// them: `limits`, the drawing's `LIMMIN`/`LIMMAX`, or without them the
/// limits of AutoCAD's templates, 12 by 9 and 420 by 297 from the origin. A
/// view panned anywhere else, also to an empty place, is the user's own.
/// Whether the frame is empty is for the caller to find out.
pub(crate) fn default_view_frame(
    viewport: &Viewport,
    limits: Option<(Vector2, Vector2)>,
) -> Option<(Vector2, Vector2)> {
    let direction = viewport.view_direction;
    let plan = direction.z > 0.0
        && direction.x.abs() <= 1e-9 * direction.z
        && direction.y.abs() <= 1e-9 * direction.z;
    let usable = |value: f64| value.is_finite() && value > 1e-9;
    let center = viewport.view_center;
    if viewport.status.locked
        || viewport.status.perspective
        || !plan
        || viewport.twist_angle.abs() > 1e-9
        || viewport.view_target.length() > 1e-9
        || !(center.x.is_finite() && center.y.is_finite())
        || (center.x.abs() <= 1e-9 && center.y.abs() <= 1e-9)
        || !usable(viewport.view_height)
        || !usable(viewport.width.abs())
        || !usable(viewport.height.abs())
    {
        return None;
    }
    let half_height = viewport.view_height / 2.0;
    let half_width = half_height * viewport.width.abs() / viewport.height.abs();
    let origin = Vector2::new(0.0, 0.0);
    let templates = [
        (origin, Vector2::new(12.0, 9.0)),
        (origin, Vector2::new(420.0, 297.0)),
    ];
    let candidates = match limits {
        Some(limits) => vec![limits],
        None => templates.to_vec(),
    };
    let shows_limits = candidates.iter().any(|(min, max)| {
        let (width, height) = (max.x - min.x, max.y - min.y);
        let slack = 1e-6 * width.max(height);
        width > 0.0
            && height > 0.0
            && (center.x - (min.x + max.x) / 2.0).abs() <= slack
            && (center.y - (min.y + max.y) / 2.0).abs() <= slack
            && half_width >= width / 2.0 - slack
            && half_height >= height / 2.0 - slack
    });
    if !shows_limits {
        return None;
    }
    Some((
        Vector2::new(center.x - half_width, center.y - half_height),
        Vector2::new(center.x + half_width, center.y + half_height),
    ))
}

/// `viewport` with its plan view fitted to the model rectangle from `min` to
/// `max`, with [`FIT_MARGIN`] around it. `None` for a rectangle without a
/// size.
pub(crate) fn fitted_to(viewport: &Viewport, min: Vector2, max: Vector2) -> Option<Viewport> {
    let (width, height) = (max.x - min.x, max.y - min.y);
    let aspect = viewport.width.abs() / viewport.height.abs();
    let view_height = height.max(width / aspect) * FIT_MARGIN;
    if !(view_height.is_finite() && view_height > 1e-9 && aspect.is_finite() && aspect > 0.0) {
        return None;
    }
    let mut fitted = viewport.clone();
    fitted.view_center = Vector3::new((min.x + max.x) / 2.0, (min.y + max.y) / 2.0, 0.0);
    fitted.view_height = view_height;
    Some(fitted)
}

/// How much larger a perspective viewport draws the plane through its target
/// than [`model_to_paper`] does, which sizes the picture by `view_height`.
///
/// AutoCAD's lens length is that of a 35 mm camera whose picture has a
/// diagonal of 42 mm: at the camera distance `d` (the length of the view
/// direction) the diagonal of the viewport shows `42 * d / lens` drawing
/// units. The perspective viewports of Autodesk's sample drawings store a
/// view height that agrees with it to all digits (lens 21.584312, distance
/// 445.223704, a viewport of 8.4 by 6.4 and a view height of 525.040681), so
/// the factor is 1 there; a file whose two values disagree is drawn by its
/// lens. 1 without a lens or a camera distance.
pub(crate) fn perspective_magnification(viewport: &Viewport) -> f64 {
    let distance = viewport.view_direction.length();
    let (width, height) = (viewport.width.abs(), viewport.height.abs());
    let usable = |value: f64| value.is_finite() && value > 1e-9;
    if !(usable(viewport.lens_length)
        && usable(distance)
        && usable(width)
        && usable(height)
        && usable(viewport.view_height.abs()))
    {
        return 1.0;
    }
    let diagonal = 42.0 * distance / viewport.lens_length;
    let field_height = diagonal / (1.0 + (width / height).powi(2)).sqrt();
    viewport.view_height.abs() / field_height
}

/// Model space onto the sheet.
///
/// `view_direction` points from the target toward the camera. Positive twist
/// rotates the picture counterclockwise about that direction: a viewport
/// twisted by `-a` shows a model text written at angle `a` horizontally. `view_center` is the
/// display-coordinate point that lands on the viewport center. The projection
/// is parallel; a perspective viewport projects this picture again from its
/// camera ([`Camera`](super::space_clip::Camera)).
pub(crate) fn model_to_paper(viewport: &Viewport) -> Transform {
    let scale = viewport_scale(viewport);
    let direction = if viewport.view_direction.length_squared() > 1e-18 {
        viewport.view_direction
    } else {
        Vector3::UNIT_Z
    };
    let to_view = Matrix4::from_matrix3(Matrix3::arbitrary_axis(direction).transpose());
    Transform::from_translation(-viewport.view_target)
        .then(&Transform::from_matrix(to_view))
        .then(&Transform::from_matrix(Matrix4::rotation_z(
            viewport.twist_angle,
        )))
        .then(&Transform::from_translation(Vector3::new(
            -viewport.view_center.x,
            -viewport.view_center.y,
            0.0,
        )))
        .then(&Transform::from_scaling(Vector3::new(scale, scale, scale)))
        .then(&Transform::from_translation(viewport.center))
}
