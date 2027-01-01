//! A field put into a table cell takes the format of what the cell held: text
//! height, colour, text style, rotation and the format of its value.

use acadrust::entities::{CellContent, EntityType, Table, TableCellContentType};
use acadrust::fields::NewField;
use acadrust::types::{Color, Vector3};
use acadrust::{CadDocument, Handle};

/// A 1 x 1 table whose cell has a text with a format of its own.
fn document() -> (CadDocument, Handle, CellContent) {
    let mut doc = CadDocument::new();
    let mut table = Table::new(Vector3::ZERO, 1, 1);
    let mut content = CellContent::text("before");
    content.text_height = 5.0;
    content.color = Color::Index(1);
    content.text_style_handle = Some(doc.allocate_handle());
    content.text_style_name = "Notes".into();
    content.rotation = 0.5;
    content.scale = 2.0;
    content.alignment = 5;
    content.value_format = "%lu2%pr3".into();
    content.format_override_flags = 0x1ff;
    content.format_property_flags = 0x1ff;
    content.format_value_data_type = 2;
    content.format_value_unit_type = 1;
    table.rows[0].cells[0].contents = vec![content.clone()];
    let handle = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    (doc, handle, content)
}

fn put_field(doc: &mut CadDocument, table: Handle) -> Handle {
    doc.set_table_cell_field(
        table,
        0,
        0,
        "%<\\_FldIdx 0>%",
        vec![NewField::new("\\AcExpr (2+3)", "5")],
    )
    .expect("the field is put in")
}

fn content(doc: &CadDocument, table: Handle) -> CellContent {
    let Some(EntityType::Table(table)) = doc.get_entity(table) else {
        panic!("the table");
    };
    let contents = &table.rows[0].cells[0].contents;
    assert_eq!(contents.len(), 1);
    contents[0].clone()
}

fn assert_format(got: &CellContent, wanted: &CellContent) {
    assert_eq!(got.text_height, wanted.text_height);
    assert_eq!(got.color, wanted.color);
    assert_eq!(got.text_style_handle, wanted.text_style_handle);
    assert_eq!(got.text_style_name, wanted.text_style_name);
    assert_eq!(got.rotation, wanted.rotation);
    assert_eq!(got.scale, wanted.scale);
    assert_eq!(got.alignment, wanted.alignment);
    assert_eq!(got.value_format, wanted.value_format);
    assert_eq!(got.format_override_flags, wanted.format_override_flags);
    assert_eq!(got.format_property_flags, wanted.format_property_flags);
    assert_eq!(got.format_value_data_type, wanted.format_value_data_type);
    assert_eq!(got.format_value_unit_type, wanted.format_value_unit_type);
}

#[test]
fn a_field_keeps_the_format_of_the_cells_text() {
    let (mut doc, table, before) = document();
    let field = put_field(&mut doc, table);
    let got = content(&doc, table);
    assert_eq!(got.content_type, TableCellContentType::Field);
    assert_eq!(got.field_handle, Some(field));
    assert_eq!(got.value.text, "5");
    assert_format(&got, &before);
}

#[test]
fn a_field_put_over_a_field_keeps_the_format() {
    let (mut doc, table, before) = document();
    put_field(&mut doc, table);
    let field = put_field(&mut doc, table);
    let got = content(&doc, table);
    assert_eq!(got.field_handle, Some(field));
    assert_format(&got, &before);
}

/// An empty cell has no format to give.
#[test]
fn a_field_in_an_empty_cell_has_the_default_format() {
    let (mut doc, table, _) = document();
    let Some(EntityType::Table(entity)) = doc.get_entity_mut(table) else {
        panic!("the table");
    };
    entity.rows[0].cells[0].contents.clear();
    put_field(&mut doc, table);
    assert_format(&content(&doc, table), &CellContent::text("5"));
}
