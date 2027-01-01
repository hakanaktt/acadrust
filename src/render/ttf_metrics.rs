//! TrueType metrics shared by the compiler and the glyph atlas.

/// Cap height of `font` as a part of its em: the height of `H`.
///
/// AutoCAD sizes TrueType text by its capitals, as it does SHX text: a TEXT
/// of height 1 draws an `H` 1 high. [`GlyphRun::height`](super::GlyphRun::height)
/// is that height, so the em a run is drawn at is `height / cap_ratio`.
/// A font without an `H` uses 0.7.
pub(crate) fn cap_ratio(font: &fontdue::Font) -> f64 {
    if font.lookup_glyph_index('H') == 0 {
        return 0.7;
    }
    let height = font.metrics('H', 1000.0).height as f64 / 1000.0;
    if height > 0.05 {
        height
    } else {
        0.7
    }
}
