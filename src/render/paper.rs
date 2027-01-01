//! The sheet of a layout: where its paper lies, and how it is drawn.
//!
//! # Where the paper lies
//!
//! A LAYOUT object embeds the plot settings of its page setup. AutoCAD
//! derives the sheet it shows behind a layout from them, and so does
//! [`layout_paper`]:
//!
//! * `paper_width` and `paper_height` (groups 44, 45) are the size of the
//!   medium and the four margins (40 to 43: left, bottom, right, top) its
//!   unprintable border, always in millimetres and for the medium as the
//!   device feeds it, before the plot rotation.
//! * The origin of the layout is the lower-left corner of the printable
//!   area ("plot offset relative to the printable area"), moved by the plot
//!   origin (46, 47), which is also in millimetres.
//! * The plot rotation (73: 0, 1, 2, 3 for 0, 90, 180 and 270 degrees) turns
//!   the medium under the drawing. A quarter turn swaps the width and the
//!   height of the sheet and moves each margin to the next edge: at 90
//!   degrees the top margin of the medium is at the left of the layout and
//!   its left margin at the bottom. Each further quarter turn repeats that
//!   step.
//! * One drawing unit of the layout is one paper unit of the plot scale: an
//!   inch when `plot_paper_units` (72) is 0, a millimetre otherwise, times
//!   the custom scale `numerator : denominator` (142, 143: paper units per
//!   drawing unit).
//!
//! The rule for the rotation was checked against the paper-space limits
//! AutoCAD writes when a page setup is applied (it sets `LIMMIN`/`LIMMAX` of
//! the layout to the corners of the paper): a landscape Letter layout in
//! inches with margins left 5.79375, bottom 17.79375, right 5.793747 and top
//! 17.793762 mm stores the limits (-0.700542, -0.228100)..(10.299458,
//! 8.271899), which is `-top / 25.4`, `-left / 25.4` and an 11 by 8.5 sheet,
//! and a 297 by 3000 mm roll at 90 degrees stores (-3.006104, -3.005)..
//! (2996.993896, 293.995) for the margins left 3.005, top 3.006104. The plot
//! origin was zero in every drawing looked at, so its sign is taken from the
//! page setup dialog (a positive offset moves the plot up and to the right
//! on the paper, hence the paper down and to the left in layout coordinates)
//! and is not verified on a file. What is plotted (`plot_type`: the layout,
//! the extents, a window) does not move the sheet AutoCAD shows.

use std::sync::Arc;

use crate::document::CadDocument;
use crate::objects::{Layout, ObjectType};
use crate::types::{Handle, Vector2, Vector3};

use super::scene::{DrawPath, EntityRef, Fill, Scene, Stroke, Style};
use super::visual_style::LightingModel;

/// The sheet of a layout, in the layout's coordinates (drawing units).
///
/// [`Scene::paper`] holds it for a compiled layout whose plot settings give a
/// paper size; see [`View::zoom_paper`](super::View::zoom_paper) to frame it
/// and [`CompileOptions::paper`](super::CompileOptions::paper) to have it
/// drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Paper {
    /// Lower-left corner of the paper.
    pub min: Vector2,
    /// Upper-right corner of the paper.
    pub max: Vector2,
    /// Lower-left corner of the printable area: the paper without the
    /// margins of the plot device. The layout's origin, unless the page
    /// setup moves the plot.
    pub printable_min: Vector2,
    /// Upper-right corner of the printable area.
    pub printable_max: Vector2,
}

/// How [`compile`](super::compile) draws the paper of a layout
/// ([`CompileOptions::paper`](super::CompileOptions::paper)).
///
/// The paper is a [`Fill`] of the paper rectangle, the first of
/// [`Scene::fills`], and the outline of the printable area a row of dashes at
/// the start of [`Scene::strokes`]. They have the rank
/// ([`Fill::order`]) 0, below every entity, a null source handle, and lie
/// just below the lowest z of the scene, so that a renderer that tests depth
/// draws them under everything too. They are part of
/// [`Scene::bounds_min_max`].
///
/// With a paper style the colours of the sheet are settled by the compiler:
/// ACI 7 ([`Style::aci7`]) is resolved to black on a light paper and to
/// white on a dark one, and fills that paint the background (wipeouts, the
/// faces of a hidden-line view) paint the paper colour. Both are left to the
/// renderer otherwise, which decides against its clear colour: the desk
/// around the paper, when the paper is drawn.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct PaperStyle {
    /// Colour of the paper. White by default.
    pub rgb: [u8; 3],
    /// Colour of the dashed outline of the printable area. `None`, the
    /// default, leaves the outline out.
    pub margin_rgb: Option<[u8; 3]>,
}

impl Default for PaperStyle {
    fn default() -> Self {
        Self {
            rgb: [255, 255, 255],
            margin_rgb: None,
        }
    }
}

/// The LAYOUT object of the tab `name`.
pub(crate) fn find_layout<'a>(doc: &'a CadDocument, name: &str) -> Option<&'a Layout> {
    doc.objects.values().find_map(|object| match object {
        ObjectType::Layout(layout) if layout.name.eq_ignore_ascii_case(name) => Some(&**layout),
        _ => None,
    })
}

/// The margins `(left, bottom, right, top)` of the medium as they lie on the
/// layout after `quarter_turns` of plot rotation.
fn turned_margins(
    (left, bottom, right, top): (f64, f64, f64, f64),
    quarter_turns: i16,
) -> (f64, f64, f64, f64) {
    match quarter_turns.rem_euclid(4) {
        1 => (top, left, bottom, right),
        2 => (right, top, left, bottom),
        3 => (bottom, right, top, left),
        _ => (left, bottom, right, top),
    }
}

/// Where the sheet of `layout` lies; `None` when its plot settings hold no
/// usable paper size. The module documentation derives the rules.
pub(crate) fn layout_paper(layout: &Layout) -> Option<Paper> {
    let usable = |value: f64| value.is_finite() && value > 1e-9;
    if !usable(layout.paper_width) || !usable(layout.paper_height) {
        return None;
    }
    // Drawing units per millimetre of paper.
    let paper_unit = if layout.plot_paper_units == 0 {
        25.4
    } else {
        1.0
    };
    let scale = if usable(layout.plot_scale_numerator) && usable(layout.plot_scale_denominator) {
        layout.plot_scale_denominator / layout.plot_scale_numerator
    } else {
        1.0
    };
    let units = scale / paper_unit;
    let margin = |value: f64| {
        if value.is_finite() {
            value.max(0.0)
        } else {
            0.0
        }
    };
    let (left, bottom, right, top) = turned_margins(
        (
            margin(layout.plot_margin_left),
            margin(layout.plot_margin_bottom),
            margin(layout.plot_margin_right),
            margin(layout.plot_margin_top),
        ),
        layout.plot_rotation,
    );
    let (width, height) = if layout.plot_rotation.rem_euclid(2) == 1 {
        (layout.paper_height, layout.paper_width)
    } else {
        (layout.paper_width, layout.paper_height)
    };
    if left + right >= width || bottom + top >= height {
        return None;
    }
    let offset = |value: f64| if value.is_finite() { value } else { 0.0 };
    let printable_min = Vector2::new(
        -offset(layout.plot_origin_x) * units,
        -offset(layout.plot_origin_y) * units,
    );
    let min = Vector2::new(
        printable_min.x - left * units,
        printable_min.y - bottom * units,
    );
    let max = Vector2::new(min.x + width * units, min.y + height * units);
    Some(Paper {
        min,
        max,
        printable_min,
        printable_max: Vector2::new(max.x - right * units, max.y - top * units),
    })
}

/// Whether `layout` was never opened: AutoCAD gives a layout its page setup,
/// its paper-space viewport and a viewport on the model the first time its
/// tab is activated. Before that its plot settings hold no paper size and
/// its block no entity (a paper-space viewport, `id` 1, is let pass).
///
/// A layout without a paper size that does hold entities was drawn by a
/// program that keeps no page setup; it is not taken for an unopened one.
pub(crate) fn is_unopened(doc: &CadDocument, layout: &Layout) -> bool {
    let usable = |value: f64| value.is_finite() && value > 1e-9;
    if usable(layout.paper_width) && usable(layout.paper_height) {
        return false;
    }
    let Some(record) = doc
        .block_records
        .iter()
        .find(|record| record.handle == layout.block_record)
    else {
        return false;
    };
    if !super::sheet::is_sheet_block(&record.name) {
        return false;
    }
    doc.entities_in_block(&record.name).all(|entity| {
        matches!(entity, crate::entities::EntityType::Viewport(viewport) if viewport.id == 1)
    })
}

/// The sheet AutoCAD's default page setup (no plot device) gives a layout
/// when it is first opened: Letter, 11 by 8.5 inches, in inches, for an
/// imperial drawing (`MEASUREMENT` 0), and ISO A4, 297 by 210 mm, in
/// millimetres, for a metric one, both landscape. The printable area is the
/// paper less a quarter inch on every side for Letter and a sixth of an inch
/// for A4, and its lower-left corner the origin.
///
/// The sizes are those of the layouts AutoCAD initialised in the drawings
/// looked at: a printable area of 10.5 by 8 on a Letter sheet, and of
/// 11.36 by 7.9333 inches on an A4 one.
pub(crate) fn default_paper(measurement: i16) -> Paper {
    let (width, height, margin) = if measurement == 0 {
        (11.0, 8.5, 0.25)
    } else {
        (297.0, 210.0, 25.4 / 6.0)
    };
    Paper {
        min: Vector2::new(-margin, -margin),
        max: Vector2::new(width - margin, height - margin),
        printable_min: Vector2::new(0.0, 0.0),
        printable_max: Vector2::new(width - 2.0 * margin, height - 2.0 * margin),
    }
}

/// The sheet of `layout`: the one of its plot settings, else, with
/// `unopened_default`, the default one of a layout that was never opened
/// ([`is_unopened`], [`default_paper`]).
pub(crate) fn sheet_of(doc: &CadDocument, layout: &Layout, unopened_default: bool) -> Option<Paper> {
    layout_paper(layout).or_else(|| {
        (unopened_default && is_unopened(doc, layout))
            .then(|| default_paper(doc.header.measurement))
    })
}

/// The ink ACI 7 stands for on a background of colour `rgb`: black on a
/// light one, white on a dark one.
fn contrast(rgb: [u8; 3]) -> [u8; 3] {
    let luminance =
        0.2126 * f64::from(rgb[0]) + 0.7152 * f64::from(rgb[1]) + 0.0722 * f64::from(rgb[2]);
    if luminance > 127.5 {
        [0, 0, 0]
    } else {
        [255, 255, 255]
    }
}

/// Makes `paper` part of `scene` in `style`: the colours that depend on the
/// background are settled against the paper, then the paper and the outline
/// of its printable area go in below everything else.
pub(crate) fn draw(scene: &mut Scene, paper: &Paper, style: &PaperStyle) {
    settle_colours(scene, style.rgb);
    let (low, high) = scene
        .bounds_min_max()
        .map_or((0.0, 0.0), |(min, max)| (min.z.min(0.0), max.z.max(0.0)));
    let size = (paper.max.x - paper.min.x).hypot(paper.max.y - paper.min.y);
    let z = low - ((high - low) * 0.01).max(size * 1e-3);
    let source = EntityRef {
        handle: Handle::NULL,
        insert_path: Arc::from([]),
    };
    let flat = |rgb: [u8; 3]| {
        Arc::new(Style {
            layer: String::new(),
            aci7: false,
            rgb,
            opacity: 1.0,
            lineweight_mm: 0.0,
            cosmetic: true,
            sheet: false,
        })
    };
    let corner = |x: f64, y: f64| Vector3::new(x, y, z);
    let (a, b, c, d) = (
        corner(paper.min.x, paper.min.y),
        corner(paper.max.x, paper.min.y),
        corner(paper.max.x, paper.max.y),
        corner(paper.min.x, paper.max.y),
    );
    scene.fills.insert(
        0,
        Fill {
            triangles: vec![a, b, c, a, c, d],
            style: flat(style.rgb),
            source: source.clone(),
            path: DrawPath::Dedicated,
            background: false,
            vertex_rgb: Vec::new(),
            normals: Vec::new(),
            lighting: LightingModel::None,
            analytic: None,
            order: 0,
        },
    );
    let Some(rgb) = style.margin_rgb else {
        return;
    };
    let margin = flat(rgb);
    let dashes: Vec<Stroke> = outline_dashes(paper)
        .into_iter()
        .map(|(start, end)| Stroke {
            points: vec![corner(start.x, start.y), corner(end.x, end.y)],
            closed: false,
            dot: false,
            style: Arc::clone(&margin),
            source: source.clone(),
            path: DrawPath::Dedicated,
            curves: Vec::new(),
            pattern: None,
            order: 0,
        })
        .collect();
    scene.strokes.splice(0..0, dashes);
}

/// The dashes of the outline of the printable area: each side starts and ends
/// with a whole dash, so the corners are closed. A dash is about a hundredth
/// of the shorter side of the paper, and the gaps as long.
fn outline_dashes(paper: &Paper) -> Vec<(Vector2, Vector2)> {
    let (min, max) = (paper.printable_min, paper.printable_max);
    let shorter = (paper.max.x - paper.min.x).min(paper.max.y - paper.min.y);
    let dash = shorter / 100.0;
    let corners = [
        min,
        Vector2::new(max.x, min.y),
        max,
        Vector2::new(min.x, max.y),
    ];
    let mut dashes = Vec::new();
    for (index, &start) in corners.iter().enumerate() {
        let end = corners[(index + 1) % corners.len()];
        let length = (end.x - start.x).hypot(end.y - start.y);
        if length <= 0.0 || dash <= 0.0 {
            continue;
        }
        // An odd number of equal parts: dash, gap, ..., dash. Capped, for a
        // roll many metres long.
        let parts = (((length / dash).round() as usize) | 1).clamp(1, 2001);
        let step = 1.0 / parts as f64;
        for part in (0..parts).step_by(2) {
            let at = |t: f64| {
                Vector2::new(
                    start.x + (end.x - start.x) * t,
                    start.y + (end.y - start.y) * t,
                )
            };
            dashes.push((at(part as f64 * step), at((part + 1) as f64 * step)));
        }
    }
    dashes
}

/// Resolves what the renderer would decide against its clear colour against
/// the paper colour instead: ACI 7 becomes the ink that contrasts with the
/// paper, and a fill that paints the background paints the paper.
fn settle_colours(scene: &mut Scene, paper: [u8; 3]) {
    let ink = contrast(paper);
    // Styles are shared: each distinct one is replaced once.
    let mut inked: Vec<(Arc<Style>, Arc<Style>)> = Vec::new();
    let mut papered: Vec<(Arc<Style>, Arc<Style>)> = Vec::new();
    let replace =
        |cache: &mut Vec<(Arc<Style>, Arc<Style>)>, style: &Arc<Style>, rgb: [u8; 3]| {
            if let Some((_, new)) = cache.iter().find(|(old, _)| Arc::ptr_eq(old, style)) {
                return Arc::clone(new);
            }
            let new = Arc::new(Style {
                aci7: false,
                rgb,
                ..(**style).clone()
            });
            cache.push((Arc::clone(style), Arc::clone(&new)));
            new
        };
    for stroke in &mut scene.strokes {
        if stroke.style.aci7 {
            stroke.style = replace(&mut inked, &stroke.style, ink);
        }
    }
    for fill in &mut scene.fills {
        if fill.background {
            fill.background = false;
            let style = replace(&mut papered, &fill.style, paper);
            // A background fill is opaque whatever its entity's transparency.
            fill.style = if style.opacity >= 1.0 {
                style
            } else {
                Arc::new(Style {
                    opacity: 1.0,
                    ..(*style).clone()
                })
            };
            fill.vertex_rgb.clear();
        } else if fill.style.aci7 {
            fill.style = replace(&mut inked, &fill.style, ink);
        }
    }
    for glyph in &mut scene.glyphs {
        if glyph.aci7 {
            glyph.aci7 = false;
            glyph.rgb = ink;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn sheet(width: f64, height: f64, margins: (f64, f64, f64, f64), rotation: i16) -> Layout {
        let mut layout = Layout::new("Sheet");
        layout.paper_width = width;
        layout.paper_height = height;
        layout.plot_margin_left = margins.0;
        layout.plot_margin_bottom = margins.1;
        layout.plot_margin_right = margins.2;
        layout.plot_margin_top = margins.3;
        layout.plot_rotation = rotation;
        layout.plot_paper_units = 1;
        layout.plot_scale_numerator = 1.0;
        layout.plot_scale_denominator = 1.0;
        layout
    }

    fn assert_paper(paper: Paper, min: (f64, f64), max: (f64, f64)) {
        let close = |a: f64, b: f64| (a - b).abs() < 1e-5;
        assert!(
            close(paper.min.x, min.0)
                && close(paper.min.y, min.1)
                && close(paper.max.x, max.0)
                && close(paper.max.y, max.1),
            "{paper:?}, expected {min:?}..{max:?}"
        );
    }

    #[test]
    fn unrotated_sheet_puts_the_printable_corner_at_the_origin() {
        let paper = layout_paper(&sheet(841.0, 594.0, (5.0, 17.0, 6.0, 18.0), 0)).unwrap();
        assert_paper(paper, (-5.0, -17.0), (836.0, 577.0));
        assert_eq!(paper.printable_min, Vector2::new(0.0, 0.0));
        assert_eq!(paper.printable_max, Vector2::new(830.0, 559.0));
    }

    /// The limits AutoCAD wrote for a landscape Letter layout in inches.
    #[test]
    fn quarter_turn_in_inches_matches_the_limits_autocad_stores() {
        let mut layout = sheet(
            215.899_993_896_484_38,
            279.399_993_896_484_4,
            (
                5.793_749_809_265_137,
                17.793_750_762_939_453,
                5.793_746_948_242_187_5,
                17.793_762_207_031_25,
            ),
            1,
        );
        layout.plot_paper_units = 0;
        let paper = layout_paper(&layout).unwrap();
        assert_paper(
            paper,
            (-0.700_541_819_174_458_7, -0.228_100_386_191_540_83),
            (10.299_457_940_529_651, 8.271_899_373_512_57),
        );
        // Right margin of the layout: the bottom one of the medium.
        assert!((paper.max.x - paper.printable_max.x - 17.793_750_762_939_453 / 25.4).abs() < 1e-9);
    }

    /// The limits AutoCAD wrote for a 297 mm roll plotted along its length.
    #[test]
    fn quarter_turn_of_a_roll_matches_the_limits_autocad_stores() {
        let layout = sheet(
            297.0,
            3000.0,
            (
                3.005_000_114_440_918,
                3.005_000_114_440_918,
                2.963_989_257_812_5,
                3.006_103_515_625,
            ),
            1,
        );
        let paper = layout_paper(&layout).unwrap();
        assert_paper(
            paper,
            (-3.006_103_515_625, -3.005_000_114_440_918),
            (2_996.993_896_484_375, 293.994_999_885_559_1),
        );
    }

    #[test]
    fn every_quarter_turn_moves_each_margin_to_the_next_edge() {
        let margins = (1.0, 2.0, 3.0, 4.0);
        assert_eq!(turned_margins(margins, 0), (1.0, 2.0, 3.0, 4.0));
        assert_eq!(turned_margins(margins, 1), (4.0, 1.0, 2.0, 3.0));
        assert_eq!(turned_margins(margins, 2), (3.0, 4.0, 1.0, 2.0));
        assert_eq!(turned_margins(margins, 3), (2.0, 3.0, 4.0, 1.0));
        let half = layout_paper(&sheet(210.0, 297.0, margins, 2)).unwrap();
        assert_paper(half, (-3.0, -4.0), (207.0, 293.0));
        let three = layout_paper(&sheet(210.0, 297.0, margins, 3)).unwrap();
        assert_paper(three, (-2.0, -3.0), (295.0, 207.0));
    }

    #[test]
    fn plot_scale_and_origin_place_the_paper_in_drawing_units() {
        // 1 mm of paper is 2 drawing units; the plot is moved 10 mm right
        // and 5 mm up on the paper.
        let mut layout = sheet(210.0, 297.0, (5.0, 5.0, 5.0, 5.0), 0);
        layout.plot_scale_numerator = 1.0;
        layout.plot_scale_denominator = 2.0;
        layout.plot_origin_x = 10.0;
        layout.plot_origin_y = 5.0;
        let paper = layout_paper(&layout).unwrap();
        assert_paper(paper, (-30.0, -20.0), (390.0, 574.0));
        assert_eq!(paper.printable_min, Vector2::new(-20.0, -10.0));
    }

    #[test]
    fn a_layout_without_a_paper_size_has_no_paper() {
        assert!(layout_paper(&sheet(0.0, 297.0, (0.0, 0.0, 0.0, 0.0), 0)).is_none());
        assert!(layout_paper(&sheet(210.0, f64::NAN, (0.0, 0.0, 0.0, 0.0), 0)).is_none());
        // Margins that leave nothing to print are inconsistent.
        assert!(layout_paper(&sheet(210.0, 297.0, (150.0, 0.0, 150.0, 0.0), 0)).is_none());
    }

    #[test]
    fn outline_sides_start_and_end_with_a_dash() {
        let paper = layout_paper(&sheet(210.0, 297.0, (5.0, 5.0, 5.0, 5.0), 0)).unwrap();
        let dashes = outline_dashes(&paper);
        let first = dashes.first().unwrap();
        assert_eq!(first.0, paper.printable_min);
        assert!(dashes
            .iter()
            .any(|dash| dash.1 == Vector2::new(paper.printable_max.x, paper.printable_min.y)));
        assert!(dashes.iter().any(|dash| dash.1 == paper.printable_max));
    }

    #[test]
    fn ink_contrasts_with_the_paper() {
        assert_eq!(contrast([255, 255, 255]), [0, 0, 0]);
        assert_eq!(contrast([250, 250, 235]), [0, 0, 0]);
        assert_eq!(contrast([33, 40, 48]), [255, 255, 255]);
    }
}
