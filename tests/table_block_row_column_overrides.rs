//! The picture block of a table takes a cell's text height, alignment and
//! margins from the row and column overrides too, not only from the cell and the table
//! style. A table scaled as a whole states the text height on each row.
//! What is stated for the whole table, in its base style or in the record of a
//! table older than R2010, comes before the table style too.

use acadrust::entities::table::{CellStyle, CellStylePropertyFlags as P, LegacyTableStyleOverride};
use acadrust::entities::{MText, Table};
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, EntityType};

fn texts(doc: &CadDocument, table: Handle) -> Vec<MText> {
    let EntityType::Table(table) = doc.get_entity(table).unwrap() else {
        panic!("expected table");
    };
    doc.block_records
        .get(&table.block_name)
        .unwrap()
        .entity_handles
        .iter()
        .filter_map(|handle| match doc.get_entity(*handle) {
            Some(EntityType::MText(text)) => Some((**text).clone()),
            _ => None,
        })
        .collect()
}

fn overriding(flags: P) -> CellStyle {
    CellStyle {
        override_flags: flags.bits() as i32,
        ..CellStyle::new()
    }
}

fn table() -> Table {
    let mut table = Table::new(Vector3::ZERO, 2, 2);
    for (row, name) in [(0, ["A1", "B1"]), (1, ["A2", "B2"])] {
        table.rows[row].height = 10.0;
        for (col, text) in name.into_iter().enumerate() {
            table.set_cell_text(row, col, text);
        }
    }
    for column in &mut table.columns {
        column.width = 20.0;
    }
    table
}

#[test]
fn row_and_column_text_height_overrides_reach_the_picture() {
    let mut doc = CadDocument::new();
    let mut table = table();
    // Row 2 states a height; column B states another, which wins where they cross.
    let mut row = overriding(P::TEXT_HEIGHT);
    row.text_height = 2.0;
    table.rows[1].style = Some(row);
    let mut column = overriding(P::TEXT_HEIGHT);
    column.text_height = 3.0;
    table.columns[1].style = Some(column);
    // A cell's own content height still wins over both.
    let own = &mut table.rows[1].cells[1].contents[0];
    own.format_override_flags |= P::TEXT_HEIGHT.bits() as i32;
    own.text_height = 1.25;
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    assert!(doc.refresh_table_block(handle));
    let texts = texts(&doc, handle);
    let height = |name: &str| texts.iter().find(|t| t.value == name).unwrap().height;
    let plain = height("A1");
    assert!(plain > 0.0 && plain != 2.0 && plain != 3.0);
    assert_eq!(height("B1"), 3.0);
    assert_eq!(height("A2"), 2.0);
    assert_eq!(height("B2"), 1.25);
}

#[test]
fn margin_overrides_place_the_text_and_set_its_width() {
    let mut doc = CadDocument::new();
    let mut table = table();
    // Cell A1 states its own margins; row 2 states them for its cells.
    let margins = P::MARGIN_LEFT | P::MARGIN_TOP | P::MARGIN_RIGHT | P::MARGIN_BOTTOM;
    let mut own = overriding(margins | P::ALIGNMENT);
    own.alignment = 1;
    (
        own.margin_left,
        own.margin_top,
        own.margin_right,
        own.margin_bottom,
    ) = (1.0, 2.0, 3.0, 4.0);
    table.rows[0].cells[0].style = Some(own);
    let mut row = overriding(margins);
    (
        row.margin_left,
        row.margin_top,
        row.margin_right,
        row.margin_bottom,
    ) = (0.5, 0.75, 0.5, 0.75);
    table.rows[1].style = Some(row);
    let mut right_bottom = overriding(P::ALIGNMENT);
    right_bottom.alignment = 9;
    table.rows[1].cells[1].style = Some(right_bottom);
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    assert!(doc.refresh_table_block(handle));
    let texts = texts(&doc, handle);
    let text = |name: &str| texts.iter().find(|t| t.value == name).unwrap();
    let near = |a: f64, b: f64| (a - b).abs() < 1e-9;

    let a1 = text("A1");
    assert!(near(a1.insertion_point.x, 1.0), "{}", a1.insertion_point.x);
    assert!(near(a1.insertion_point.y, -2.0), "{}", a1.insertion_point.y);
    assert!(
        near(a1.rectangle_width, 20.0 - 1.0 - 3.0),
        "{}",
        a1.rectangle_width
    );

    let b2 = text("B2");
    assert!(
        near(b2.insertion_point.x, 40.0 - 0.5),
        "{}",
        b2.insertion_point.x
    );
    assert!(
        near(b2.insertion_point.y, -(20.0 - 0.75)),
        "{}",
        b2.insertion_point.y
    );
    assert!(
        near(b2.rectangle_width, 20.0 - 0.5 - 0.5),
        "{}",
        b2.rectangle_width
    );

    // Without an override the table style's margins stay in use.
    let b1 = text("B1");
    assert!(b1.rectangle_width > 20.0 - 1.0, "{}", b1.rectangle_width);
}

#[test]
fn row_and_column_alignment_overrides_reach_the_picture() {
    use acadrust::entities::AttachmentPoint;
    let mut doc = CadDocument::new();
    let mut table = table();
    // Row 2 is bottom left; column B is middle right, which wins where they cross.
    let mut row = overriding(P::ALIGNMENT);
    row.alignment = 7;
    table.rows[1].style = Some(row);
    let mut column = overriding(P::ALIGNMENT);
    column.alignment = 6;
    table.columns[1].style = Some(column);
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    assert!(doc.refresh_table_block(handle));
    let texts = texts(&doc, handle);
    let attachment = |name: &str| {
        texts
            .iter()
            .find(|t| t.value == name)
            .unwrap()
            .attachment_point
    };
    assert_eq!(attachment("A2"), AttachmentPoint::BottomLeft);
    assert_eq!(attachment("B1"), AttachmentPoint::MiddleRight);
    assert_eq!(attachment("B2"), AttachmentPoint::MiddleRight);
    assert_ne!(attachment("A1"), AttachmentPoint::BottomLeft);
    assert_ne!(attachment("A1"), AttachmentPoint::MiddleRight);
}

/// A title, a header and two data rows, with what the older record states.
fn older_texts(record: LegacyTableStyleOverride) -> Vec<MText> {
    let mut doc = CadDocument::new();
    let mut table = Table::new(Vector3::ZERO, 4, 1);
    table.columns[0].width = 20.0;
    for (row, text) in ["TITLE", "HEADER", "A", "B"].into_iter().enumerate() {
        table.rows[row].height = 10.0;
        table.set_cell_text(row, 0, text);
    }
    table.legacy_style_override = Some(record);
    let mut top = overriding(P::ALIGNMENT);
    top.alignment = 1;
    table.rows[2].style = Some(top);
    // A cell's own height still wins.
    let own = &mut table.rows[3].cells[0].contents[0];
    own.format_override_flags |= P::TEXT_HEIGHT.bits() as i32;
    own.text_height = 1.25;
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    assert!(doc.refresh_table_block(handle));
    texts(&doc, handle)
}

fn height(texts: &[MText], name: &str) -> f64 {
    texts.iter().find(|t| t.value == name).unwrap().height
}

#[test]
fn text_heights_of_the_older_record_reach_the_picture() {
    let plain = older_texts(LegacyTableStyleOverride::default());
    let all = older_texts(LegacyTableStyleOverride {
        flags: 0x70_0000,
        row_heights: vec![3.0, 2.5, 2.0],
        ..Default::default()
    });
    let stated = ["TITLE", "HEADER", "A", "B"].map(|name| height(&all, name));
    assert_eq!(stated, [3.0, 2.5, 2.0, 1.25]);
    // The record holds only the heights its flags name: here the data rows'.
    let data = older_texts(LegacyTableStyleOverride {
        flags: 0x40_0000,
        row_heights: vec![2.0],
        ..Default::default()
    });
    assert_eq!(height(&data, "A"), 2.0);
    assert_eq!(height(&data, "HEADER"), height(&plain, "HEADER"));
    assert_eq!(height(&data, "TITLE"), height(&plain, "TITLE"));
}

#[test]
fn margins_of_the_older_record_reach_the_picture() {
    let texts = older_texts(LegacyTableStyleOverride {
        flags: 0x18,
        horizontal_cell_margin: Some(1.0),
        vertical_cell_margin: Some(2.0),
        ..Default::default()
    });
    let a = texts.iter().find(|t| t.value == "A").unwrap();
    let placed = (a.insertion_point.x, a.insertion_point.y, a.rectangle_width);
    assert_eq!(placed, (1.0, -22.0, 18.0));
}

#[test]
fn margins_of_the_whole_table_reach_the_picture() {
    let mut doc = CadDocument::new();
    let mut table = table();
    let margins = P::MARGIN_LEFT | P::MARGIN_TOP | P::MARGIN_RIGHT | P::MARGIN_BOTTOM;
    let mut base = overriding(margins);
    (
        base.margin_left,
        base.margin_top,
        base.margin_right,
        base.margin_bottom,
    ) = (1.0, 2.0, 3.0, 4.0);
    table.base_style = Some(base);
    let mut top_left = overriding(P::ALIGNMENT);
    top_left.alignment = 1;
    table.rows[0].style = Some(top_left);
    // A row's own margin still wins over the whole table's.
    let mut row = overriding(P::MARGIN_LEFT | P::ALIGNMENT);
    (row.margin_left, row.alignment) = (0.5, 7);
    table.rows[1].style = Some(row);
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    assert!(doc.refresh_table_block(handle));
    let texts = texts(&doc, handle);
    let placed = |name: &str| {
        let t = texts.iter().find(|t| t.value == name).unwrap();
        (t.insertion_point.x, t.insertion_point.y, t.rectangle_width)
    };
    assert_eq!(placed("A1"), (1.0, -2.0, 16.0));
    assert_eq!(placed("A2"), (0.5, -16.0, 16.5));
}

fn fixed_text_style(doc: &mut CadDocument, name: &str, height: f64) -> Handle {
    let mut style = acadrust::tables::TextStyle::new(name);
    (style.handle, style.height) = (doc.allocate_handle(), height);
    let handle = style.handle;
    doc.text_styles.add(style).unwrap();
    handle
}

/// The table style with its rows in the text style `name`, and its named cell
/// styles in `named`.
fn table_style(doc: &mut CadDocument, name: &str, rows: Handle, named: Handle) -> Handle {
    let style = doc.objects.iter_mut().find_map(|(handle, object)| {
        let acadrust::objects::ObjectType::TableStyle(style) = object else {
            return None;
        };
        style.set_all_text_styles(name, Some(rows));
        style.ensure_cell_styles(|_| named);
        for (_, cell) in &mut style.modern_overrides {
            cell.cell_style.content_format.text_style = named;
        }
        Some(*handle)
    });
    style.unwrap()
}

/// Where no height is stated, the table style's text style gives its own if that
/// is fixed, before the table style's height. The cell's own text style gives
/// none (both measured in BricsCAD).
#[test]
fn a_fixed_text_style_height_comes_before_the_table_styles() {
    let mut doc = CadDocument::new();
    let notes = fixed_text_style(&mut doc, "NOTES", 2.0);
    let marks = fixed_text_style(&mut doc, "MARKS", 3.0);
    let style = table_style(&mut doc, "NOTES", notes, notes);
    let mut table = table();
    table.table_style_handle = Some(style);
    // Row 2 states a height, cell B1 a text style, and cell B2 both.
    let mut row = overriding(P::TEXT_HEIGHT);
    row.text_height = 1.5;
    table.rows[1].style = Some(row);
    for (row, flags) in [(0, P::TEXT_STYLE), (1, P::TEXT_STYLE | P::TEXT_HEIGHT)] {
        let own = &mut table.rows[row].cells[1].contents[0];
        own.format_override_flags |= flags.bits() as i32;
        own.text_style_handle = Some(marks);
        own.text_height = 1.25;
    }
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    assert!(doc.refresh_table_block(handle));
    let texts = texts(&doc, handle);
    let drawn = ["A1", "B1", "A2", "B2"].map(|name| height(&texts, name));
    assert_eq!(drawn, [2.0, 2.0, 1.5, 1.25]);
}

/// The heights of A1, B1, A2 and B2 where the whole table states `base`, row 2
/// a height and cell B2 another.
fn heights_under(mut doc: CadDocument, base: CellStyle) -> [f64; 4] {
    let mut table = table();
    table.base_style = Some(base);
    let mut row = overriding(P::TEXT_HEIGHT);
    row.text_height = 1.5;
    table.rows[1].style = Some(row);
    let own = &mut table.rows[1].cells[1].contents[0];
    own.format_override_flags |= P::TEXT_HEIGHT.bits() as i32;
    own.text_height = 1.25;
    // The text style of column B and of row 1 has a fixed height.
    let mut marks = overriding(P::TEXT_STYLE);
    marks.text_style_handle = Some(fixed_text_style(&mut doc, "MARKS", 3.0));
    table.columns[1].style = Some(marks.clone());
    table.rows[0].style = Some(marks);
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    assert!(doc.refresh_table_block(handle));
    let texts = texts(&doc, handle);
    ["A1", "B1", "A2", "B2"].map(|name| height(&texts, name))
}

#[test]
fn text_height_of_the_whole_table_reaches_the_picture() {
    let mut base = overriding(P::TEXT_HEIGHT);
    base.text_height = 2.0;
    assert_eq!(
        heights_under(CadDocument::new(), base),
        [2.0, 2.0, 1.5, 1.25]
    );
}

#[test]
fn only_the_table_styles_text_style_gives_a_height() {
    let mut doc = CadDocument::new();
    let mut base = overriding(P::TEXT_STYLE);
    base.text_style_handle = Some(fixed_text_style(&mut doc, "NOTES", 2.0));
    assert_eq!(heights_under(doc, base), [0.18, 0.18, 1.5, 1.25]);
}

/// The words of `table()` after `change`.
fn drawn(change: impl FnOnce(&mut CadDocument, &mut Table)) -> Vec<MText> {
    let mut doc = CadDocument::new();
    let mut table = table();
    change(&mut doc, &mut table);
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    assert!(doc.refresh_table_block(handle));
    texts(&doc, handle)
}

#[test]
fn a_margin_of_the_older_record_counts_only_with_its_flag() {
    let texts = drawn(|_, table| {
        table.legacy_style_override = Some(LegacyTableStyleOverride {
            flags: 0x10,
            horizontal_cell_margin: Some(1.0),
            vertical_cell_margin: Some(2.0),
            ..Default::default()
        });
    });
    assert_eq!(texts[0].rectangle_width, 20.0 - 0.06 - 0.06);
}

#[test]
fn a_named_cell_styles_missing_text_style_leaves_it_to_the_rows() {
    let texts = drawn(|doc, table| {
        let notes = fixed_text_style(doc, "NOTES", 2.0);
        let style = table_style(doc, "", notes, Handle::new(0xFFFF_FF00));
        table.table_style_handle = Some(style);
    });
    assert_eq!(height(&texts, "A1"), 2.0);
}

#[test]
fn a_null_handle_names_no_text_style() {
    let texts = drawn(|doc, table| {
        fixed_text_style(doc, "NOTES", 2.0);
        fixed_text_style(doc, "UNPLACED", 5.0);
        doc.text_styles.get_mut("UNPLACED").unwrap().handle = Handle::NULL;
        let style = table_style(doc, "NOTES", Handle::NULL, Handle::NULL);
        table.table_style_handle = Some(style);
    });
    assert_eq!(height(&texts, "A1"), 2.0);
}

#[test]
fn a_margin_that_cannot_be_leaves_it_to_the_next() {
    let texts = drawn(|_, table| {
        let stating = |margin: f64| {
            let mut style = overriding(P::MARGIN_LEFT);
            style.margin_left = margin;
            Some(style)
        };
        table.base_style = stating(2.0);
        table.columns[0].style = stating(-1.0);
        table.rows[0].style = stating(3.0);
    });
    let width = |name: &str| {
        let text = texts.iter().find(|t| t.value == name).unwrap();
        text.rectangle_width
    };
    assert_eq!(
        (width("A1"), width("A2")),
        (20.0 - 3.0 - 0.06, 20.0 - 2.0 - 0.06)
    );
}

#[test]
fn a_table_without_rows_or_columns_is_redrawn() {
    assert!(drawn(|_, table| table.rows.clear()).is_empty());
    assert!(drawn(|_, table| {
        table.columns.clear();
        table.rows.iter_mut().for_each(|row| row.cells.clear());
    })
    .is_empty());
}

#[test]
fn heights_and_margins_are_finite() {
    let texts = drawn(|doc, table| {
        let endless = fixed_text_style(doc, "ENDLESS", f64::INFINITY);
        table.table_style_handle = Some(table_style(doc, "", endless, endless));
        let mut base = overriding(P::TEXT_HEIGHT | P::MARGIN_LEFT);
        (base.text_height, base.margin_left) = (f64::INFINITY, f64::INFINITY);
        table.base_style = Some(base);
        table.legacy_style_override = Some(LegacyTableStyleOverride {
            flags: 0x70_0008,
            horizontal_cell_margin: Some(f64::INFINITY),
            row_heights: vec![f64::INFINITY; 3],
            ..Default::default()
        });
    });
    // The table style's height of a title.
    assert_eq!(texts[0].height, 0.25);
    assert_eq!(texts[0].rectangle_width, 20.0 - 0.06 - 0.06);
}

#[test]
fn alignment_of_the_whole_table_reaches_the_picture() {
    use acadrust::entities::AttachmentPoint;
    let texts = drawn(|_, table| {
        let aligned = |alignment: i32| {
            let mut style = overriding(P::ALIGNMENT);
            style.alignment = alignment;
            Some(style)
        };
        table.base_style = aligned(1);
        table.rows[1].style = aligned(9);
    });
    let placed = |name: &str| {
        let text = texts.iter().find(|t| t.value == name).unwrap();
        text.attachment_point
    };
    assert_eq!(placed("A1"), AttachmentPoint::TopLeft);
    assert_eq!(placed("A2"), AttachmentPoint::BottomRight);
}

/// From R2010 on a table style keeps its margins on the cell style of each kind
/// of row, and may have none for the whole table.
#[test]
fn margins_of_the_rows_cell_style_reach_the_picture() {
    let mut doc = CadDocument::new();
    let notes = fixed_text_style(&mut doc, "NOTES", 2.0);
    let style = table_style(&mut doc, "NOTES", notes, notes);
    let Some(acadrust::objects::ObjectType::TableStyle(s)) = doc.objects.get_mut(&style) else {
        panic!("expected table style");
    };
    s.set_margins(0.0);
    for (_, named) in &mut s.modern_overrides {
        named.cell_style.set_margins(1.5, 0.5);
        named.cell_style.right_margin = 2.5;
    }
    let mut table = table();
    table.table_style_handle = Some(style);
    // Column B states its own, which comes first.
    let mut column = overriding(P::MARGIN_LEFT);
    column.margin_left = 4.0;
    table.columns[1].style = Some(column);
    for row in &mut table.rows {
        row.cells[1].style = Some(CellStyle {
            alignment: 1,
            ..overriding(P::ALIGNMENT)
        });
    }
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    assert!(doc.refresh_table_block(handle));
    let texts = texts(&doc, handle);
    let of = |name: &str| texts.iter().find(|t| t.value == name).unwrap();
    assert_eq!(of("A1").rectangle_width, 16.0);
    assert_eq!(of("B1").rectangle_width, 13.5);
    assert_eq!(of("B1").insertion_point, Vector3::new(24.0, -0.5, 0.0));

    // What a table older than R2010 states for itself still comes before them.
    let Some(EntityType::Table(table)) = doc.get_entity_mut(handle) else {
        panic!("expected table");
    };
    table.legacy_style_override = Some(LegacyTableStyleOverride {
        flags: 0x0008,
        horizontal_cell_margin: Some(3.0),
        ..Default::default()
    });
    assert!(doc.refresh_table_block(handle));
    let texts = self::texts(&doc, handle);
    let a1 = texts.iter().find(|t| t.value == "A1").unwrap();
    assert_eq!(a1.rectangle_width, 14.0);
}

/// Words are drawn in the text style the cell names, its column, its row or the
/// whole table, and else in the one their table style gives the row.
#[test]
fn words_are_drawn_in_the_text_style_of_the_table_style() {
    let mut doc = CadDocument::new();
    let notes = fixed_text_style(&mut doc, "NOTES", 0.0);
    let marks = fixed_text_style(&mut doc, "MARKS", 0.0);
    let style = table_style(&mut doc, "NOTES", notes, notes);
    let mut table = table();
    table.table_style_handle = Some(style);
    let own = &mut table.rows[0].cells[1].contents[0];
    own.format_override_flags |= P::TEXT_STYLE.bits() as i32;
    own.text_style_handle = Some(marks);
    let mut row = overriding(P::TEXT_STYLE);
    row.text_style_handle = Some(marks);
    table.rows[1].style = Some(row);
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    assert!(doc.refresh_table_block(handle));
    let texts = texts(&doc, handle);
    let drawn = ["A1", "B1", "A2", "B2"]
        .map(|name| texts.iter().find(|t| t.value == name).unwrap().style.clone());
    assert_eq!(drawn, ["NOTES", "MARKS", "MARKS", "MARKS"]);
}

/// Words are drawn in the colour stated for the cell, its column, its row or the
/// whole table, then in the one the record of a table older than R2010 has for
/// the kind of row, and else in the one their table style gives it.
#[test]
fn words_are_drawn_in_the_colour_of_the_table_style() {
    use acadrust::types::Color;
    let mut doc = CadDocument::new();
    let notes = fixed_text_style(&mut doc, "NOTES", 0.0);
    let style = table_style(&mut doc, "NOTES", notes, notes);
    let Some(acadrust::objects::ObjectType::TableStyle(s)) = doc.objects.get_mut(&style) else {
        panic!("expected table style");
    };
    s.title_row_style.text_color = Color::Index(5);
    s.header_row_style.text_color = Color::Index(6);
    for (_, named) in &mut s.modern_overrides {
        let title = named.name.eq_ignore_ascii_case("_TITLE");
        named.cell_style.content_format.content_color = Color::Index(if title { 1 } else { 2 });
    }
    let mut table = table();
    table.table_style_handle = Some(style);
    let own = &mut table.rows[0].cells[1].contents[0];
    own.format_override_flags |= P::CONTENT_COLOR.bits() as i32;
    own.color = Color::Index(3);
    let mut column = overriding(P::CONTENT_COLOR);
    column.content_color = Color::Index(4);
    table.columns[1].style = Some(column);
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    let colours = |doc: &CadDocument| {
        let texts = texts(doc, handle);
        ["A1", "B1", "A2", "B2"].map(|name| texts.iter().find(|t| t.value == name).unwrap().common.color)
    };

    assert!(doc.refresh_table_block(handle));
    assert_eq!(colours(&doc), [1, 3, 2, 4].map(Color::Index));

    // The older record: the title's flag is off, so its only colour is the header's.
    let Some(EntityType::Table(table)) = doc.get_entity_mut(handle) else {
        panic!("expected table");
    };
    table.legacy_style_override = Some(LegacyTableStyleOverride {
        flags: 0x0040,
        row_colors: vec![Color::Index(7)],
        ..Default::default()
    });
    assert!(doc.refresh_table_block(handle));
    assert_eq!(colours(&doc), [1, 3, 7, 4].map(Color::Index));
}

mod borders {
    //! The lines and the fills of a table, as BricsCAD V27 draws them.
    use super::*;
    use acadrust::entities::table::{
        BorderPropertyFlags as B, CellEdgeFlags as E, CellRange, LegacyBorderOverrides,
    };
    use acadrust::entities::{Line, Solid};
    use acadrust::types::{Color, LineWeight};

    /// Three columns of 40; a title, a header and three data rows of 12. Every
    /// edge of its table style has a colour of its own: the title 11 to 16, the
    /// header 21 to 26 and the data 31 to 36, each top, inside horizontal,
    /// bottom, left, inside vertical, right.
    fn coloured(change: impl FnOnce(&mut CadDocument, Handle, &mut Table)) -> (CadDocument, Handle) {
        let mut doc = CadDocument::new();
        let notes = fixed_text_style(&mut doc, "NOTES", 0.0);
        let style = table_style(&mut doc, "NOTES", notes, notes);
        let Some(acadrust::objects::ObjectType::TableStyle(s)) = doc.objects.get_mut(&style) else {
            panic!("expected table style");
        };
        for (_, named) in &mut s.modern_overrides {
            let Some(ten) = ["_TITLE", "_HEADER", "_DATA"]
                .iter()
                .position(|n| named.name.eq_ignore_ascii_case(n))
            else {
                continue;
            };
            for (i, edge) in [1, 2, 4, 8, 16, 32].into_iter().enumerate() {
                named.cell_style.grid_mut(edge).border.color =
                    Color::Index((ten as u8 + 1) * 10 + i as u8 + 1);
            }
        }
        let mut table = Table::new(Vector3::ZERO, 5, 3);
        table.common.layer = "TABLES".to_string();
        table.table_style_handle = Some(style);
        table.rows.iter_mut().for_each(|row| row.height = 12.0);
        table.columns.iter_mut().for_each(|column| column.width = 40.0);
        table.merge_cells(CellRange::new(0, 0, 0, 2));
        change(&mut doc, style, &mut table);
        let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
        assert!(doc.refresh_table_block(handle));
        (doc, handle)
    }

    fn entities(doc: &CadDocument, table: Handle) -> Vec<&EntityType> {
        let Some(EntityType::Table(table)) = doc.get_entity(table) else {
            panic!("expected table");
        };
        let block = doc.block_records.get(&table.block_name).unwrap();
        block.entity_handles.iter().filter_map(|h| doc.get_entity(*h)).collect()
    }

    fn lines(doc: &CadDocument, table: Handle) -> Vec<Line> {
        let line = |e: &EntityType| match e {
            EntityType::Line(l) if !l.common.invisible => Some(l.clone()),
            _ => None,
        };
        entities(doc, table).into_iter().filter_map(line).collect()
    }

    /// The horizontal lines: how far down, from, to and colour.
    fn across(lines: &[Line]) -> Vec<(f64, f64, f64, Color)> {
        let level = lines.iter().filter(|l| l.start.y == l.end.y);
        level.map(|l| (-l.start.y, l.start.x, l.end.x, l.common.color)).collect()
    }

    /// The vertical lines: how far along, from, to and colour.
    fn down(lines: &[Line]) -> Vec<(f64, f64, f64, Color)> {
        let upright = lines.iter().filter(|l| l.start.x == l.end.x);
        upright.map(|l| (l.start.x, -l.start.y, -l.end.y, l.common.color)).collect()
    }

    fn whole(y: f64, color: u8) -> (f64, f64, f64, Color) {
        (y, 0.0, 120.0, Color::Index(color))
    }

    fn style_of(doc: &mut CadDocument, style: Handle) -> &mut acadrust::objects::TableStyle {
        match doc.objects.get_mut(&style) {
            Some(acadrust::objects::ObjectType::TableStyle(s)) => s,
            _ => panic!("expected table style"),
        }
    }

    #[test]
    fn the_row_below_decides_an_edge_of_the_table_style() {
        let (doc, table) = coloured(|_, _, _| {});
        let lines = lines(&doc, table);
        assert_eq!(
            across(&lines),
            [(0.0, 11), (12.0, 21), (24.0, 31), (36.0, 32), (48.0, 32), (60.0, 33)].map(|(y, c)| whole(y, c))
        );
        let edge = |x: f64, from: f64, to: f64, c: u8| (x, from, to, Color::Index(c));
        assert_eq!(
            down(&lines),
            [
                edge(0.0, 0.0, 12.0, 14),
                edge(0.0, 12.0, 24.0, 24),
                edge(0.0, 24.0, 60.0, 34),
                edge(40.0, 12.0, 24.0, 25),
                edge(40.0, 24.0, 60.0, 35),
                edge(80.0, 12.0, 24.0, 25),
                edge(80.0, 24.0, 60.0, 35),
                edge(120.0, 0.0, 12.0, 16),
                edge(120.0, 12.0, 24.0, 26),
                edge(120.0, 24.0, 60.0, 36),
            ]
        );
        assert!(lines.iter().all(|l| l.common.layer == "TABLES" && l.common.line_weight == LineWeight::ByBlock));
    }

    /// A hidden edge is written on Defpoints. The edge that decides is the same.
    #[test]
    fn a_hidden_edge_of_the_table_style_is_drawn_on_defpoints() {
        let (doc, table) = coloured(|doc, style, _| {
            let style = style_of(doc, style);
            style.cell_style_mut("_HEADER").unwrap().cell_style.set_edge_hidden(4, true);
            let data = &mut style.cell_style_mut("_DATA").unwrap().cell_style;
            data.set_edge_hidden(2, true);
            data.grid_mut(1).border.line_weight = LineWeight::Value(50);
        });
        let lines = lines(&doc, table);
        let at = |y: f64| {
            let line = lines.iter().find(|l| l.start.y == -y && l.end.y == -y).unwrap();
            (line.common.layer.as_str(), line.common.color, line.common.line_weight)
        };
        assert_eq!(at(24.0), ("TABLES", Color::Index(31), LineWeight::Value(50)));
        assert_eq!(at(36.0), ("Defpoints", Color::Index(8), LineWeight::from_value(0)));
        assert_eq!(at(60.0), ("TABLES", Color::Index(33), LineWeight::ByBlock));
    }

    /// Lines that look the same are one, but for the left edge of a cell merged
    /// down, which ends at its bottom.
    #[test]
    fn a_line_is_one_piece_while_it_looks_the_same() {
        let plain = |doc: &mut CadDocument, style: Handle| {
            for (_, named) in &mut style_of(doc, style).modern_overrides {
                named.cell_style.borders.iter_mut().for_each(|g| g.border.color = Color::Index(1));
            }
        };
        let red = |x: f64, from: f64, to: f64| (x, from, to, Color::Index(1));
        let (doc, table) = coloured(|doc, style, _| plain(doc, style));
        assert_eq!(
            down(&lines(&doc, table)),
            [red(0.0, 0.0, 60.0), red(40.0, 12.0, 60.0), red(80.0, 12.0, 60.0), red(120.0, 0.0, 60.0)]
        );
        let (doc, table) = coloured(|doc, style, table| {
            plain(doc, style);
            table.merge_cells(CellRange::new(2, 1, 3, 1));
        });
        assert_eq!(
            down(&lines(&doc, table)),
            [
                red(0.0, 0.0, 60.0),
                red(40.0, 12.0, 48.0),
                red(40.0, 48.0, 60.0),
                red(80.0, 12.0, 60.0),
                red(120.0, 0.0, 60.0)
            ]
        );
    }

    fn own(edge: E, color: u8) -> CellStyle {
        let mut style = CellStyle::new();
        let border = match edge {
            E::TOP => &mut style.top_border,
            E::BOTTOM => &mut style.bottom_border,
            _ => &mut style.left_border,
        };
        border.color = Color::Index(color);
        border.override_flags = B::COLOR;
        style.applied_border_edges = edge;
        style
    }

    /// A cell's own edge comes before the table style from either side; where
    /// both cells have one, the lower's.
    #[test]
    fn a_cells_own_edge_comes_first_from_either_side() {
        let (doc, table) = coloured(|_, _, table| {
            table.rows[1].cells[0].style = Some(own(E::BOTTOM, 200));
            table.rows[1].cells[1].style = Some(own(E::BOTTOM, 200));
            table.rows[2].cells[1].style = Some(own(E::TOP, 201));
        });
        let at_24: Vec<_> = across(&lines(&doc, table)).into_iter().filter(|l| l.0 == 24.0).collect();
        assert_eq!(
            at_24,
            [(0.0, 40.0, 200), (40.0, 80.0, 201), (80.0, 120.0, 31)]
                .map(|(from, to, c)| (24.0, from, to, Color::Index(c)))
        );
    }

    /// What a table older than R2010 states for the edges of its rows comes
    /// before the table style; a bit for each, six for each kind of row.
    #[test]
    fn edges_of_the_older_record_come_before_the_table_style() {
        let (doc, table) = coloured(|_, _, table| {
            table.legacy_border_colors = Some(LegacyBorderOverrides {
                flags: 1 << 2 | 1 << 12 | 1 << 13,
                values: [90, 91, 92].map(Color::Index).to_vec(),
            });
            table.legacy_border_visibility =
                Some(LegacyBorderOverrides { flags: 1 << 14, values: vec![true] });
        });
        let lines = across(&lines(&doc, table));
        assert_eq!(
            lines,
            [(0.0, 11), (12.0, 21), (24.0, 91), (36.0, 92), (48.0, 92), (60.0, 8)].map(|(y, c)| whole(y, c))
        );
    }

    /// The fill of a kind of row in the table style, unless the cell says it has none.
    #[test]
    fn cells_are_filled_as_the_table_style_has_it() {
        let (doc, table) = coloured(|doc, style, table| {
            let style = style_of(doc, style);
            style.cell_style_mut("_TITLE").unwrap().cell_style.background_color = Color::Index(1);
            style.cell_style_mut("_DATA").unwrap().cell_style.background_color = Color::Index(3);
            let mut none = overriding(P::BACKGROUND_COLOR);
            none.fill_enabled = false;
            table.rows[4].cells[2].style = Some(none);
        });
        let solid = |e: &EntityType| match e {
            EntityType::Solid(s) => Some((**s).clone()),
            _ => None,
        };
        let fills: Vec<Solid> = entities(&doc, table).into_iter().filter_map(solid).collect();
        assert_eq!(fills.len(), 9);
        assert!(fills.iter().all(|f| f.common.layer == "TABLES"));
        let title = &fills[0];
        assert_eq!((title.common.color, title.first_corner), (Color::Index(1), Vector3::ZERO));
        assert_eq!(title.fourth_corner, Vector3::new(120.0, -12.0, 0.0));
        assert!(fills[1..].iter().all(|f| f.common.color == Color::Index(3)));
    }

    /// A change of colour alone is enough for the picture to be drawn again.
    #[test]
    fn a_new_border_colour_alone_redraws_the_picture() {
        let (mut doc, table) = coloured(|_, _, _| {});
        assert!(!doc.refresh_table_block(table));
        let Some(EntityType::Table(t)) = doc.get_entity(table) else {
            panic!("expected table");
        };
        let style = t.table_style_handle.unwrap();
        let data = &mut style_of(&mut doc, style).cell_style_mut("_DATA").unwrap().cell_style;
        data.grid_mut(4).border.color = Color::Index(99);
        assert!(doc.refresh_table_block(table));
        assert_eq!(across(&lines(&doc, table)).last(), Some(&whole(60.0, 99)));
    }

    /// A border that names no linetype is drawn ByLayer, as BricsCAD draws it,
    /// and lines that differ in that alone are not joined.
    #[test]
    fn a_border_is_drawn_in_its_linetype() {
        let (doc, table) = coloured(|doc, style, _| {
            let by_block = doc.line_types.iter().find(|l| l.name.eq_ignore_ascii_case("ByBlock")).unwrap().handle;
            for (_, named) in &mut style_of(doc, style).modern_overrides {
                let data = named.name.eq_ignore_ascii_case("_DATA");
                for grid in &mut named.cell_style.borders {
                    grid.border.color = Color::Index(1);
                    grid.line_type = if data { by_block } else { Handle::NULL };
                }
            }
        });
        let lines = lines(&doc, table);
        let left: Vec<_> = lines
            .iter()
            .filter(|l| l.start.x == 0.0 && l.end.x == 0.0)
            .map(|l| (-l.start.y, -l.end.y, l.common.linetype.to_ascii_lowercase()))
            .collect();
        assert_eq!(left, [(0.0, 24.0, "bylayer".to_string()), (24.0, 60.0, "byblock".to_string())]);
    }

    /// Merged cells keep an edge each: one set on the first colours its own width.
    #[test]
    fn an_edge_of_a_merged_cell_is_as_wide_as_the_cell_that_states_it() {
        let (doc, table) = coloured(|_, _, table| {
            table.rows[0].cells[0].style = Some(own(E::BOTTOM, 200));
        });
        let at_12: Vec<_> = across(&lines(&doc, table)).into_iter().filter(|l| l.0 == 12.0).collect();
        assert_eq!(at_12, [(12.0, 0.0, 40.0, Color::Index(200)), (12.0, 40.0, 120.0, Color::Index(21))]);
    }

    /// What is set on the data rows of a table is on each row: the lines between
    /// them take its inside horizontal edge, and not its top.
    #[test]
    fn lines_between_rows_of_a_kind_take_the_inside_edge_of_the_row() {
        let (doc, table) = coloured(|_, _, table| {
            for row in &mut table.rows[2..] {
                row.style = Some(own(E::TOP, 211));
            }
        });
        let between = |lines: &[(f64, f64, f64, Color)]| {
            lines.iter().filter(|l| l.0 == 36.0 || l.0 == 48.0).copied().collect::<Vec<_>>()
        };
        assert_eq!(between(&across(&lines(&doc, table))), [whole(36.0, 32), whole(48.0, 32)]);
        let (doc, table) = coloured(|_, _, table| {
            for row in &mut table.rows[2..] {
                let border = acadrust::entities::table::CellBorder {
                    invisible: true,
                    override_flags: B::INVISIBILITY,
                    ..Default::default()
                };
                row.style = Some(CellStyle {
                    additional_borders: vec![(E::INSIDE_HORIZONTAL.grid_line_type(), border)],
                    ..CellStyle::new()
                });
            }
        });
        assert_eq!(between(&across(&lines(&doc, table))), [whole(36.0, 8), whole(48.0, 8)]);
    }

    /// Older than R2010, BricsCAD writes edge colours on every cell that it does
    /// not draw; what it draws is in the second copy of the cells, for newer
    /// programs. The margins are the table style's own there.
    #[test]
    fn an_older_table_takes_its_edges_from_its_second_copy() {
        use acadrust::objects::{ObjectType, XRecordEntry};
        use acadrust::types::DxfVersion;
        let (mut doc, table) = coloured(|doc, style, table| {
            doc.version = DxfVersion::AC1021;
            let style = style_of(doc, style);
            style.set_margins(2.0);
            for (_, named) in &mut style.modern_overrides {
                named.cell_style.set_margins(1.0, 3.0);
            }
            table.set_cell_text(3, 1, "P");
            for cell in table.rows.iter_mut().flat_map(|row| &mut row.cells) {
                let mut wrong = own(E::TOP, 250);
                wrong.legacy_override_bits = true;
                wrong.override_flags = 0x40;
                cell.style = Some(wrong);
            }
        });
        let text = entities(&doc, table).into_iter().find_map(|e| match e {
            EntityType::MText(m) => Some(m.rectangle_width),
            _ => None,
        });
        assert_eq!(text, Some(36.0));
        // Without a second copy the cells are all there is.
        assert!(across(&lines(&doc, table)).contains(&whole(36.0, 250)));

        let Some(EntityType::Table(t)) = doc.get_entity(table) else {
            panic!("expected table");
        };
        let mut second = (**t).clone();
        for cell in second.rows.iter_mut().flat_map(|row| &mut row.cells) {
            cell.style = None;
        }
        second.rows[4].cells[1].style = Some(own(E::TOP, 201));
        second.common.handle = doc.allocate_handle();
        let content = second.common.handle;
        doc.objects.insert(content, ObjectType::TableContent(Box::new(second)));
        let record = doc.ensure_xrecord(table, "ACAD_XREC_ROUNDTRIP");
        let Some(ObjectType::XRecord(record)) = doc.objects.get_mut(&record) else {
            panic!("expected record");
        };
        record.add_entry(XRecordEntry::string(102, "ACAD_ROUNDTRIP_2008_TABLE_ENTITY"));
        record.add_entry(XRecordEntry::handle(360, content));
        assert!(doc.refresh_table_block(table));
        let across = across(&lines(&doc, table));
        assert!(across.contains(&whole(36.0, 32)), "{across:?}");
        assert!(across.contains(&(48.0, 40.0, 80.0, Color::Index(201))), "{across:?}");
    }
}
