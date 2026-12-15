//! MTEXT paragraph codes place the text: the first-line indent and left
//! margin move a line's start, the right margin narrows the wrap width, and a
//! tab goes to the next stop. Values written after `\px` are in text heights,
//! and so are those of the later codes in the same MTEXT.

use acadrust::entities::{EntityType, MText};

/// The start of each line of `value` (text height 2, wrap width `width`).
fn starts(value: &str, width: f64) -> Vec<(f64, f64, String)> {
    let mut mtext = MText::new();
    mtext.value = value.to_string();
    mtext.height = 2.0;
    mtext.rectangle_width = width;
    EntityType::MText(Box::new(mtext))
        .explode()
        .into_iter()
        .filter_map(|part| match part {
            EntityType::Text(text) => Some((text.insertion_point.x, text.insertion_point.y, text.value)),
            _ => None,
        })
        .collect()
}

#[test]
fn a_left_margin_moves_the_text_in_drawing_units_or_heights() {
    assert_eq!(starts("E", 0.0)[0].0, 0.0);
    assert_eq!(starts("\\pxl3;E", 0.0)[0].0, 6.0);
    assert_eq!(starts("\\pl6;E", 0.0)[0].0, 6.0);
}

#[test]
fn a_hanging_indent_tabs_to_the_margin_and_wraps_to_it() {
    let lines = starts("\\pxi-3,l3;1.\tone two three four five six", 30.0);
    assert_eq!(lines[0].0, 0.0, "{lines:?}");
    assert_eq!(lines[0].2, "1.");
    // The text after the tab starts at the margin, as does the wrapped line.
    assert_eq!(lines[1].0, 6.0, "{lines:?}");
    let wrapped = lines.iter().find(|line| line.1 < lines[0].1).expect("a second line");
    assert_eq!(wrapped.0, 6.0, "{lines:?}");
}

#[test]
fn heights_carry_on_to_later_paragraph_codes() {
    let lines = starts("\\pxl3;A\\P\\pl3;B", 0.0);
    assert_eq!(lines[0].0, 6.0, "{lines:?}");
    assert_eq!(lines[1].0, 6.0, "{lines:?}");
}

#[test]
fn a_tab_goes_to_the_next_stop() {
    let lines = starts("\\pt10,20;A\tB\tC", 0.0);
    let xs: Vec<f64> = lines.iter().map(|line| line.0).collect();
    assert_eq!(xs, [0.0, 10.0, 20.0], "{lines:?}");
}

#[test]
fn the_x_survives_a_round_trip() {
    let document = acadrust::entities::mtext_format::parse_mtext("\\pxi-3,l3;1.\tText", false);
    assert!(document.paragraphs[0].properties.in_text_heights);
    let written = document.to_mtext_string();
    assert!(written.contains("\\px"), "{written}");
    let again = acadrust::entities::mtext_format::parse_mtext(&written, false);
    assert_eq!(again.paragraphs[0].properties, document.paragraphs[0].properties);
}
