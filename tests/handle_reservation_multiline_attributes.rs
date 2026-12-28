#![expect(
    clippy::field_reassign_with_default,
    reason = "each regression changes one public carrier"
)]
use acadrust::{
    entities::{AttributeDefinition, AttributeEntity, EntityType, Insert, MText, MTextFlag},
    types::{Handle, Vector3},
    CadDocument, HandleReservationError,
};

fn text() -> Box<MText> {
    let mut value = MText::default();
    value.value = "First\\Psecond".into();
    Box::new(value)
}
fn definition() -> AttributeDefinition {
    let mut value = AttributeDefinition::default();
    value.is_multiline = true;
    value.mtext_flag = MTextFlag::MultiLine;
    value.embedded_mtext = Some(text());
    value
}
fn attribute() -> AttributeEntity {
    let mut value = AttributeEntity::default();
    value.is_multiline = true;
    value.mtext_flag = MTextFlag::MultiLine;
    value.embedded_mtext = Some(text());
    value
}
fn assert_refused_without_mutation(mut document: CadDocument) {
    let before = format!("{document:?}");
    let counters = (document.next_handle(), document.header.handle_seed);
    assert!(matches!(
        document.try_reserve_handles(1),
        Err(HandleReservationError::UninspectableData { .. })
    ));
    assert_eq!(
        (document.next_handle(), document.header.handle_seed),
        counters
    );
    assert_eq!(format!("{document:?}"), before);
}

#[test]
fn multiline_definition_protects_embedded_handles_without_changing_content() {
    let mut document = CadDocument::new();
    let mut value = definition();
    let high = (1_u64 << 53) + 71;
    value
        .embedded_mtext
        .as_mut()
        .unwrap()
        .common
        .extras_mut().reactors.push(Handle::new(high));
    let handle = document
        .add_entity(EntityType::AttributeDefinition(Box::new(value)))
        .unwrap();
    let before = document.get_entity(handle).unwrap().clone();
    assert!(
        document
            .try_reserve_handles(1)
            .unwrap()
            .get(0)
            .unwrap()
            .value()
            > high
    );
    assert_eq!(document.get_entity(handle).unwrap(), &before);
}

#[test]
fn standalone_and_inline_multiline_attributes_protect_their_embedded_carriers() {
    for inline in [false, true] {
        let mut document = CadDocument::new();
        let mut value = attribute();
        let high = (1_u64 << 53) + 101;
        value.common.handle = document.allocate_handle();
        value
            .embedded_mtext
            .as_mut()
            .unwrap()
            .common
            .extras_mut().xdictionary_handle = Some(Handle::new(high));
        if inline {
            let mut insert = Insert::new("B", Vector3::ZERO);
            insert.attributes.push(value);
            document.add_entity(EntityType::Insert(Box::new(insert))).unwrap();
        } else {
            document
                .add_entity(EntityType::AttributeEntity(Box::new(value)))
                .unwrap();
        }
        assert!(
            document
                .try_reserve_handles(1)
                .unwrap()
                .get(0)
                .unwrap()
                .value()
                > high
        );
    }
}

#[test]
fn raw_or_field_backings_inside_multiline_text_still_refuse_atomically() {
    for case in 0..4 {
        let mut document = CadDocument::new();
        let mut value = definition();
        match case {
            0 => value.embedded_mtext.as_mut().unwrap().common.extras_mut().graphic_data = Some(vec![]),
            1 => value.embedded_mtext.as_mut().unwrap().value = "%<field>".into(),
            2 => value.single_line_value = Some("%<field>".into()),
            3 => value.default_value = "%<field>".into(),
            _ => panic!("the regression constructs only four carrier cases"),
        }
        document
            .add_entity(EntityType::AttributeDefinition(Box::new(value)))
            .unwrap();
        assert_refused_without_mutation(document);
    }
}

#[test]
fn embedded_numeric_identity_is_protected_without_becoming_a_separate_record() {
    let mut document = CadDocument::new();
    let mut value = definition();
    let high = (1_u64 << 53) + 211;
    value.mtext_flag = MTextFlag::ConstantMultiLine;
    value.embedded_mtext.as_mut().unwrap().common.handle = Handle::new(high);
    document
        .add_entity(EntityType::AttributeDefinition(Box::new(value)))
        .unwrap();
    assert!(
        document
            .try_reserve_handles(1)
            .unwrap()
            .get(0)
            .unwrap()
            .value()
            > high
    );
}
