//! The `Tolerance` helper constructors and the GDT constant tables must name
//! the letters AutoCAD's `gdt.shx` keeps the symbols under.
//!
//! A feature control frame selects its symbols with `{\Fgdt;x}`: the font
//! `gdt.shx` draws a symbol for each lowercase letter. [`GDT_SHX`] below is
//! that font's layout, stated here because the crate has no other copy of it
//! to test against. It was read off the glyphs of the font AutoCAD ships
//! ("GDT  Copyright 1996 by Autodesk, Inc."): `a` is an open angle, `b` an
//! upright on a base line, `c` a parallelogram, `d` a closed half circle,
//! `e` a circle, `f` two slanted lines, `g` a circle between two slanted
//! lines, `h` one arrow, `i` three bars, `j` a circle with a cross, `k` an
//! open half circle, `l`, `m`, `p` and `s` that letter in a circle, `n` a
//! circle struck through, `r` two concentric circles, `t` two arrows on a
//! base line and `u` one straight line.

use acadrust::entities::{gdt_shapes, gdt_symbols, Tolerance};

/// The symbols of `gdt.shx` this crate names, by the letter that draws them.
const GDT_SHX: &[(char, &str)] = &[
    ('a', "angularity"),
    ('b', "perpendicularity"),
    ('c', "flatness"),
    ('d', "profile of a surface"),
    ('e', "circularity"),
    ('f', "parallelism"),
    ('g', "cylindricity"),
    ('h', "circular runout"),
    ('i', "symmetry"),
    ('j', "position"),
    ('k', "profile of a line"),
    ('l', "least material condition"),
    ('m', "maximum material condition"),
    ('n', "diameter"),
    ('p', "projected tolerance zone"),
    ('r', "concentricity"),
    ('s', "regardless of feature size"),
    ('t', "total runout"),
    ('u', "straightness"),
];

/// The letter `gdt.shx` draws `symbol` with.
fn letter(symbol: &str) -> char {
    GDT_SHX
        .iter()
        .find(|(_, name)| *name == symbol)
        .map(|(letter, _)| *letter)
        .unwrap_or_else(|| panic!("{symbol} is not in the table"))
}

/// The symbol `gdt.shx` draws for `letter`.
fn symbol(letter: char) -> &'static str {
    GDT_SHX
        .iter()
        .find(|(l, _)| *l == letter)
        .map_or("no symbol this crate names", |(_, name)| *name)
}

/// The letter a helper's text selects from the GDT font: the `x` of the
/// `{\Fgdt;x}` it starts with.
fn helper_letter(text: &str) -> char {
    let rest = text
        .strip_prefix("{\\Fgdt;")
        .unwrap_or_else(|| panic!("{text:?} does not start with a GDT font switch"));
    let mut chars = rest.chars();
    let letter = chars.next().expect("a letter after the font switch");
    assert_eq!(
        chars.next(),
        Some('}'),
        "{text:?}: one letter in the font switch"
    );
    letter
}

/// Asserts that a helper's text draws the symbol the helper is named after.
fn assert_helper_draws(text: &str, expected: &str) {
    let got = helper_letter(text);
    assert_eq!(
        got,
        letter(expected),
        "the helper for {expected} writes `{got}`, which gdt.shx draws as {}",
        symbol(got)
    );
}

#[test]
fn position_tolerance_draws_the_position_symbol() {
    assert_helper_draws(
        &Tolerance::position_tolerance(0.5, Some("A"), None, None),
        "position",
    );
}

#[test]
fn perpendicularity_tolerance_draws_the_perpendicularity_symbol() {
    assert_helper_draws(
        &Tolerance::perpendicularity_tolerance(0.05, "A"),
        "perpendicularity",
    );
}

#[test]
fn parallelism_tolerance_draws_the_parallelism_symbol() {
    assert_helper_draws(&Tolerance::parallelism_tolerance(0.05, "A"), "parallelism");
}

#[test]
fn concentricity_tolerance_draws_the_concentricity_symbol() {
    assert_helper_draws(
        &Tolerance::concentricity_tolerance(0.05, "A"),
        "concentricity",
    );
}

#[test]
fn circular_runout_tolerance_draws_the_circular_runout_symbol() {
    assert_helper_draws(
        &Tolerance::runout_tolerance(0.1, "A", false),
        "circular runout",
    );
}

#[test]
fn cylindricity_tolerance_draws_the_cylindricity_symbol() {
    assert_helper_draws(&Tolerance::cylindricity_tolerance(0.02), "cylindricity");
}

#[test]
fn straightness_tolerance_draws_the_straightness_symbol() {
    assert_helper_draws(&Tolerance::straightness_tolerance(0.02), "straightness");
}

#[test]
fn circularity_tolerance_draws_the_circularity_symbol() {
    assert_helper_draws(&Tolerance::circularity_tolerance(0.02), "circularity");
}

/// The helpers that wrote the right letter before the others were corrected:
/// they keep it.
#[test]
fn helpers_that_were_right_keep_their_letters() {
    assert_helper_draws(&Tolerance::flatness_tolerance(0.1), "flatness");
    assert_helper_draws(&Tolerance::symmetry_tolerance(0.1, "A"), "symmetry");
    assert_helper_draws(&Tolerance::runout_tolerance(0.1, "A", true), "total runout");
    assert_helper_draws(
        &Tolerance::line_profile_tolerance(0.1, None),
        "profile of a line",
    );
    assert_helper_draws(
        &Tolerance::surface_profile_tolerance(0.1, Some("A")),
        "profile of a surface",
    );
}

/// `p`, which `position_tolerance` used to write, has a name of its own.
#[test]
fn projected_tolerance_zone_has_a_constant() {
    assert_eq!(
        gdt_symbols::PROJECTED_TOLERANCE_ZONE,
        letter("projected tolerance zone")
    );
}

#[test]
fn gdt_symbols_are_the_letters_of_gdt_shx() {
    let constants = [
        (gdt_symbols::STRAIGHTNESS, "straightness"),
        (gdt_symbols::FLATNESS, "flatness"),
        (gdt_symbols::CIRCULARITY, "circularity"),
        (gdt_symbols::CYLINDRICITY, "cylindricity"),
        (gdt_symbols::LINE_PROFILE, "profile of a line"),
        (gdt_symbols::SURFACE_PROFILE, "profile of a surface"),
        (gdt_symbols::PARALLELISM, "parallelism"),
        (gdt_symbols::PERPENDICULARITY, "perpendicularity"),
        (gdt_symbols::ANGULARITY, "angularity"),
        (gdt_symbols::POSITION, "position"),
        (gdt_symbols::CONCENTRICITY, "concentricity"),
        (gdt_symbols::SYMMETRY, "symmetry"),
        (gdt_symbols::CIRCULAR_RUNOUT, "circular runout"),
        (gdt_symbols::TOTAL_RUNOUT, "total runout"),
        (gdt_symbols::DIAMETER, "diameter"),
        (gdt_symbols::MMC, "maximum material condition"),
        (gdt_symbols::LMC, "least material condition"),
        (gdt_symbols::RFS, "regardless of feature size"),
    ];
    let wrong: Vec<String> = constants
        .iter()
        .filter(|(constant, name)| *constant != letter(name))
        .map(|(constant, name)| {
            format!(
                "{name} is `{}` in gdt.shx, the constant is `{constant}` ({})",
                letter(name),
                symbol(*constant)
            )
        })
        .collect();
    assert!(wrong.is_empty(), "gdt_symbols: {wrong:#?}");
}

#[test]
fn gdt_shapes_are_the_shape_numbers_of_the_letters() {
    // A shapes font keeps a character under its code, so the shape number
    // of a symbol is the code of its letter.
    let constants = [
        (gdt_shapes::STRAIGHTNESS, "straightness"),
        (gdt_shapes::FLATNESS, "flatness"),
        (gdt_shapes::CIRCULARITY, "circularity"),
        (gdt_shapes::CYLINDRICITY, "cylindricity"),
        (gdt_shapes::POSITION, "position"),
        (gdt_shapes::CONCENTRICITY, "concentricity"),
        (gdt_shapes::SYMMETRY, "symmetry"),
        (gdt_shapes::PARALLELISM, "parallelism"),
        (gdt_shapes::PERPENDICULARITY, "perpendicularity"),
        (gdt_shapes::ANGULARITY, "angularity"),
        (gdt_shapes::LINE_PROFILE, "profile of a line"),
        (gdt_shapes::SURFACE_PROFILE, "profile of a surface"),
        (gdt_shapes::CIRCULAR_RUNOUT, "circular runout"),
        (gdt_shapes::TOTAL_RUNOUT, "total runout"),
    ];
    let wrong: Vec<String> = constants
        .iter()
        .filter(|(constant, name)| *constant != letter(name) as i32)
        .map(|(constant, name)| {
            format!(
                "{name} is shape {} (`{}`) in gdt.shx, the constant is {constant}",
                letter(name) as i32,
                letter(name)
            )
        })
        .collect();
    assert!(wrong.is_empty(), "gdt_shapes: {wrong:#?}");
}
