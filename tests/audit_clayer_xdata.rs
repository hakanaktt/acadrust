//! `CadDocument::audit_header_and_xdata`: an unresolved `$CLAYER` and
//! malformed XDATA lists (#1576).

use acadrust::AuditIssueCode;
use acadrust::entities::{EntityType, Line};
use acadrust::types::{Handle, Vector3};
use acadrust::xdata::{ExtendedDataRecord, XDataValue};
use acadrust::CadDocument;

fn line_with(records: &[(&str, &[&str])]) -> EntityType {
    let mut line = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(1.0, 0.0, 0.0));
    for (app, tokens) in records {
        let mut record = ExtendedDataRecord::new(*app);
        for token in *tokens {
            record.add_value(match *token {
                "{" | "}" | "[" => XDataValue::ControlString(token.to_string()),
                other => XDataValue::String(other.to_string()),
            });
        }
        line.common.extras_mut().extended_data.add_record(record);
    }
    EntityType::Line(line)
}

fn count(doc: &CadDocument, code: AuditIssueCode) -> usize {
    doc.audit_header_and_xdata().count(code)
}

#[test]
fn a_current_layer_named_by_neither_name_nor_handle_is_reported_once() {
    let mut doc = CadDocument::new();
    doc.header.current_layer_name = "MISSING".into();
    doc.header.current_layer_handle = Handle::NULL;
    let report = doc.audit_header_and_xdata();
    assert_eq!(report.count(AuditIssueCode::UnresolvedCurrentLayer), 1);
    assert!(report.issues[0].message.contains("MISSING"));
}

#[test]
fn a_current_layer_resolved_by_name_or_by_handle_is_clean() {
    let mut doc = CadDocument::new();
    doc.header.current_layer_name = "0".into();
    doc.header.current_layer_handle = Handle::NULL;
    assert_eq!(count(&doc, AuditIssueCode::UnresolvedCurrentLayer), 0);
    // ASCII case differs.
    let layer0 = doc.layers.get("0").unwrap().handle;
    doc.layers.add(acadrust::Layer::new("Walls")).unwrap();
    doc.header.current_layer_name = "WALLS".into();
    assert_eq!(count(&doc, AuditIssueCode::UnresolvedCurrentLayer), 0);
    // A valid handle on its own.
    doc.header.current_layer_name = "MISSING".into();
    doc.header.current_layer_handle = layer0;
    assert_eq!(count(&doc, AuditIssueCode::UnresolvedCurrentLayer), 0);
}

#[test]
fn an_unmatched_close_is_reported_with_app_and_index() {
    let mut doc = CadDocument::new();
    doc.add_entity(line_with(&[("APP", &["}"])])).unwrap();
    let report = doc.audit_header_and_xdata();
    assert_eq!(report.count(AuditIssueCode::MalformedXDataList), 1);
    let message = &report.issues[0].message;
    assert!(message.contains("\"APP\"") && message.contains("value 0"), "{message}");
}

#[test]
fn nested_lists_and_braces_in_strings_are_clean() {
    let mut doc = CadDocument::new();
    doc.add_entity(line_with(&[("APP", &["{", "a", "{", "}", "}", "x}{"])])).unwrap();
    assert_eq!(count(&doc, AuditIssueCode::MalformedXDataList), 0);
}

#[test]
fn a_list_split_across_apps_and_a_bad_token_are_reported() {
    let mut doc = CadDocument::new();
    doc.add_entity(line_with(&[("A", &["{"]), ("B", &["}"]), ("C", &["["])])).unwrap();
    let before = doc.clone();
    let report = doc.audit_header_and_xdata();
    // A: never closed, B: closes nothing, C: invalid token.
    assert_eq!(report.count(AuditIssueCode::MalformedXDataList), 3);
    assert_eq!(doc.audit_header_and_xdata(), report);
    assert_eq!(doc.entities().count(), before.entities().count());
}
