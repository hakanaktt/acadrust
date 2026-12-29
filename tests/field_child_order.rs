//! `%<\_FldIdx N>%` in a field's code is the Nth field of the list of children
//! the FIELD object keeps. The handles say nothing about it: they run with the
//! list when the fields are made one after the other, and any way in a drawing
//! that was edited or merged since.

use std::io::Cursor;

use acadrust::entities::{AttributeDefinition, AttributeEntity, Insert, Text};
use acadrust::fields::{self, FieldContext, NewField};
use acadrust::objects::ObjectType;
use acadrust::tables::BlockRecord;
use acadrust::types::{Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, EntityType};

const TEMPLATE: &str = "%<\\_FldIdx 0>% / DRAWN: %<\\_FldIdx 1>%";
const SHOWN: &str = "31-01-2026 / DRAWN: JD";

struct Context;

impl FieldContext for Context {
    fn now_julian(&self) -> f64 {
        2460000.0
    }
}

/// A field that shows `text`; `cached` is what it was saved showing.
fn shows(text: &str, cached: &str) -> NewField {
    NewField::new(format!("\\AcDiesel {text}"), cached)
}

/// Move the children of the field `parent` to each other's handles, so that
/// the handles run against the list; the list still has them in order.
fn turn_handles(doc: &mut CadDocument, parent: Handle) {
    let field = |doc: &CadDocument, handle: Handle| match doc.objects.get(&handle) {
        Some(ObjectType::Field(field)) => (**field).clone(),
        other => panic!("{handle:?} is a FIELD, not {other:?}"),
    };
    let mut list = field(doc, parent).child_fields;
    let children: Vec<_> = list.iter().map(|child| field(doc, *child)).collect();
    list.reverse();
    for (mut child, &handle) in children.into_iter().zip(&list) {
        assert!(child.child_fields.is_empty(), "only for fields without children");
        child.handle = handle;
        let index = doc.fields.get_mut(&handle).unwrap();
        index.evaluator.clone_from(&child.evaluator_id);
        index.code.clone_from(&child.code);
        index.objects.clone_from(&child.referenced_objects);
        doc.objects.insert(handle, ObjectType::Field(Box::new(child)));
    }
    let Some(ObjectType::Field(parent)) = doc.objects.get_mut(&parent) else {
        panic!("a FIELD");
    };
    assert!(list.windows(2).all(|pair| pair[0].value() > pair[1].value()));
    parent.child_fields = list;
}

/// A text with two fields whose handles run against their order.
fn text_with_turned_handles(cached: [&str; 2]) -> (CadDocument, Handle) {
    let mut doc = CadDocument::new();
    let host = doc
        .add_entity(EntityType::Text(Box::new(Text::with_value("", Vector3::ZERO))))
        .unwrap();
    let container = doc
        .set_text_field(
            host,
            TEMPLATE,
            vec![shows("31-01-2026", cached[0]), shows("JD", cached[1])],
        )
        .unwrap();
    turn_handles(&mut doc, container);
    (doc, host)
}

fn text(doc: &CadDocument, host: Handle) -> &str {
    match doc.get_entity(host) {
        Some(EntityType::Text(text)) => &text.value,
        other => panic!("a TEXT, not {other:?}"),
    }
}

#[test]
fn a_text_shows_its_fields_in_the_order_of_their_list() {
    let (doc, host) = text_with_turned_handles(["31-01-2026", "JD"]);
    let dwg = DwgWriter::write_to_vec(&doc).unwrap();
    let dxf = DxfWriter::new(&doc).write_to_vec().unwrap();
    let dwg = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    let dxf = DxfReader::from_reader(Cursor::new(dxf)).unwrap().read().unwrap();
    for (what, doc) in [("as made", &doc), ("from DWG", &dwg), ("from DXF", &dxf)] {
        assert_eq!(fields::resolve(doc, host, &Context).as_deref(), Some(SHOWN), "{what}");
    }
}

#[test]
fn an_update_writes_them_in_that_order() {
    let (mut doc, host) = text_with_turned_handles(["#", "#"]);
    let (changed, found) = doc.update_fields(&Context, 1, None);
    assert_eq!((changed, found), (vec![host], 2));
    assert_eq!(text(&doc, host), SHOWN);
}

#[test]
fn the_place_of_each_field_in_the_text_follows_that_order() {
    let (doc, host) = text_with_turned_handles(["31-01-2026", "JD"]);
    assert_eq!(
        fields::field_spans(&doc, host, text(&doc, host)),
        Some(vec![0..10, 20..22])
    );
}

#[test]
fn a_formula_takes_its_operands_in_the_order_of_their_list() {
    let code = "\\AcExpr (%<\\AcDiesel 10>%-%<\\AcDiesel 4>%) \\f \"%lu2%pr1\"";
    let mut doc = CadDocument::new();
    let host = doc
        .add_entity(EntityType::Text(Box::new(Text::with_value("", Vector3::ZERO))))
        .unwrap();
    let container = doc
        .set_text_field(host, "%<\\_FldIdx 0>%", vec![NewField::new(code, "6.0")])
        .unwrap();
    let Some(ObjectType::Field(field)) = doc.objects.get(&container) else {
        panic!("a FIELD");
    };
    let formula = field.child_fields[0];
    turn_handles(&mut doc, formula);
    assert_eq!(fields::resolve(&doc, host, &Context).as_deref(), Some("6.0"));
    assert_eq!(
        fields::inline_code(&doc, formula).map(|(code, _)| code).as_deref(),
        Some(code)
    );
}

/// The list says the order, not whose child a field is: a damaged one that
/// names the field itself, or a field of another one, has no value.
#[test]
fn a_list_that_names_no_child_of_the_field_makes_no_loop() {
    let (mut doc, host) = text_with_turned_handles(["31-01-2026", "JD"]);
    let container = doc.fields.values().find(|field| field.evaluator == "_text").unwrap().handle;
    let Some(ObjectType::Field(field)) = doc.objects.get_mut(&container) else {
        panic!("a FIELD");
    };
    field.child_fields[1] = container;
    assert_eq!(fields::resolve(&doc, host, &Context), None);
}

#[test]
fn a_new_attribute_gets_the_fields_of_its_definition_in_order() {
    let mut doc = CadDocument::new();
    let mut block = BlockRecord::new("TITLE");
    block.handle = doc.allocate_handle();
    let owner = block.handle;
    doc.block_records.add(block).unwrap();
    let mut definition = AttributeDefinition::new("BY".into(), "By".into(), String::new());
    definition.common.owner_handle = owner;
    let definition = doc
        .add_entity(EntityType::AttributeDefinition(Box::new(definition)))
        .unwrap();
    let container = doc
        .set_text_field(
            definition,
            TEMPLATE,
            vec![shows("31-01-2026", "31-01-2026"), shows("JD", "JD")],
        )
        .unwrap();
    turn_handles(&mut doc, container);

    let mut title = Insert::new("TITLE", Vector3::ZERO);
    title
        .attributes
        .push(AttributeEntity::new("BY".into(), String::new()));
    let title = doc.add_entity(EntityType::Insert(Box::new(title))).unwrap();
    doc.attach_attribute_fields(title, &Context);
    let Some(EntityType::Insert(title)) = doc.get_entity(title) else {
        panic!("the block reference stays");
    };
    assert_eq!(title.attributes[0].get_value(), SHOWN);
}
