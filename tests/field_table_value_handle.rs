//! Table formulas resolve operand cells whose field container lives on
//! `TableCell::value_handle` (as DWG tables store it when `content.field_handle`
//! is unset or `contents` is empty).

use acadrust::entities::table::{CellContent, CellType, CellValue, CellValueType, Table};
use acadrust::fields::{self, FieldContext, NewField};
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, EntityType};

struct Ctx;

impl FieldContext for Ctx {
    fn now_julian(&self) -> f64 {
        2460000.0
    }
}

fn attach_formula(
    doc: &mut CadDocument,
    table: Handle,
    row: usize,
    col: usize,
    code: &str,
    cached: &str,
) -> Handle {
    let field = doc
        .build_table_block(
            table,
            vec![(
                row,
                col,
                "%<\\_FldIdx 0>%".into(),
                vec![NewField::new(code, cached)],
            )],
        )
        .unwrap()[0]
        .unwrap();
    // Simulate the R2007+ DWG read layout: the field handle sits on
    // `cell.value_handle` while `content.field_handle` is empty.
    let Some(EntityType::Table(t)) = doc.get_entity_mut(table) else {
        panic!("expected table");
    };
    let cell = &mut t.rows[row].cells[col];
    cell.cell_type = CellType::Text;
    cell.value_handle = Some(field);
    if let Some(content) = cell.contents.first_mut() {
        content.field_handle = None;
        content.value = CellValue::new();
        content.value.value_type = CellValueType::General;
    }
    field
}

#[test]
fn sum_reads_operand_formulas_from_cell_value_handle() {
    let mut doc = CadDocument::new();
    let mut table = Table::new(Vector3::ZERO, 3, 3);
    table.set_cell_text(0, 0, "2");
    table.set_cell_text(0, 1, "189.00");
    table.set_cell_text(1, 0, "7");
    table.set_cell_text(1, 1, "189.00");
    let table_h = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    attach_formula(
        &mut doc,
        table_h,
        0,
        2,
        "\\AcExpr (A1*B1) \\f \"%lu2%ps[$,]\"",
        "$378.00",
    );
    attach_formula(
        &mut doc,
        table_h,
        1,
        2,
        "\\AcExpr (A2*B2) \\f \"%lu2%ps[$,]\"",
        "$1323.00",
    );
    // Row 1 has no `CellContent` at all, only `cell.value_handle`.
    if let Some(EntityType::Table(t)) = doc.get_entity_mut(table_h) {
        t.rows[1].cells[2].contents.clear();
    }

    assert_eq!(
        fields::evaluate_code(
            &doc,
            "\\AcExpr (Sum(C1:C2)) \\f \"%lu2%pr2%ps[$,]\"",
            &[],
            Some(table_h),
            &Ctx,
        )
        .as_deref(),
        Some("$1701.00")
    );
}

#[test]
fn sum_ignores_empty_and_whitespace_cells_and_replaces_stale_cache() {
    let mut doc = CadDocument::new();
    let mut table = Table::new(Vector3::ZERO, 2, 4);
    table.set_cell_text(0, 0, "10");
    table.set_cell_text(0, 1, "");
    table.set_cell_text(0, 2, "   ");
    table.set_cell_text(0, 3, "25");
    let table_h = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();
    let field = doc
        .build_table_block(
            table_h,
            vec![(
                1,
                0,
                "%<\\_FldIdx 0>%".into(),
                vec![NewField::new("\\AcExpr (Sum(A1:D1))", "999")],
            )],
        )
        .unwrap()[0]
        .unwrap();

    assert_eq!(
        fields::resolve_handle(&doc, field, table_h, &Ctx).as_deref(),
        Some("35")
    );
}

#[test]
fn missing_cell_value_handle_field_preserves_cache_instead_of_zero() {
    let mut doc = CadDocument::new();
    let mut table = Table::new(Vector3::ZERO, 1, 2);
    table.set_cell_text(0, 0, "10");
    let cell = &mut table.rows[0].cells[1];
    cell.cell_type = CellType::Text;
    cell.value_handle = Some(Handle::new(0xDEAD_BEEF));
    cell.contents = vec![CellContent::new()];
    let table_h = doc.add_entity(EntityType::Table(Box::new(table))).unwrap();

    assert_eq!(
        fields::evaluate_code(&doc, "\\AcExpr (Sum(A1:B1))", &[], Some(table_h), &Ctx),
        None
    );
}
