//! A layout plots the frame of a raster image only when the drawing's image
//! frame setting is "plotted" (RASTERVARIABLES, IMAGEFRAME = 1). Model space
//! shows the frame for 1 and 2. The image file of these tests does not
//! exist: such an image also shows its file name inside the frame, so the
//! frame is told from the text by its corners.
#![cfg(feature = "render")]

use acadrust::entities::{EntityType, RasterImage};
use acadrust::objects::{ObjectType, RasterVariables};
use acadrust::render::{compile, CompileOptions, DisplaySpace};
use acadrust::types::Vector3;
use acadrust::CadDocument;

/// The strokes drawn for an image whose frame setting is `mode`, placed on the
/// sheet or in model space.
fn frame_strokes(mode: i16, on_sheet: bool) -> usize {
    let mut doc = CadDocument::new();
    let mut settings = RasterVariables::new();
    settings.handle = doc.allocate_handle();
    settings.display_image_frame = mode;
    doc.objects
        .insert(settings.handle, ObjectType::RasterVariables(settings));
    let image = EntityType::RasterImage(Box::new(RasterImage::new("photo.png", Vector3::ZERO, 64.0, 32.0)));
    let mut options = CompileOptions::default();
    if on_sheet {
        doc.add_entity_to_layout(image, "Layout1").unwrap();
        options.space = DisplaySpace::Layout("Layout1".to_string());
    } else {
        doc.add_entity(image).unwrap();
    }
    // The frame: a stroke through the far corner of the 64 x 32 image.
    compile(&doc, &options)
        .strokes
        .iter()
        .filter(|stroke| {
            stroke
                .points
                .iter()
                .any(|point| (point.x - 64.0).abs() < 1e-9 && (point.y - 32.0).abs() < 1e-9)
        })
        .count()
}

#[test]
fn a_hidden_frame_is_not_plotted() {
    assert_eq!(frame_strokes(0, true), 0);
}

#[test]
fn a_display_only_frame_is_not_plotted() {
    assert_eq!(frame_strokes(2, true), 0);
}

#[test]
fn a_plotted_frame_is_plotted() {
    assert_eq!(frame_strokes(1, true), 1);
}

#[test]
fn model_space_shows_a_display_only_frame() {
    assert_eq!(frame_strokes(2, false), 1);
}
