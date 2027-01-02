//! TrueType metrics shared by the compiler and the glyph atlas.

/// Cap height of `font` as a part of its em: the top of its `A`.
///
/// AutoCAD sizes TrueType text by its capitals, as it does SHX text, and of
/// them by the `A`: a TEXT of height 1 draws an `A` 1 high. In most fonts the
/// `H` is as high; in Times New Roman it is 0.978 of that.
/// [`GlyphRun::height`](super::GlyphRun::height) is that height, so the em a
/// run is drawn at is `height / cap_ratio`. A font without an `A` goes by its
/// `H`, and one without either uses 0.7.
pub(crate) fn cap_ratio(font: &fontdue::Font) -> f64 {
    ['A', 'H']
        .into_iter()
        .filter(|&letter| font.lookup_glyph_index(letter) != 0)
        .map(|letter| font.metrics(letter, 1000.0).bounds)
        .map(|bounds| f64::from(bounds.ymin + bounds.height) / 1000.0)
        .find(|&height| height > 0.05)
        .unwrap_or(0.7)
}
