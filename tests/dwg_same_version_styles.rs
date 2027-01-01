use acadrust::entities::{EntityType, MultiLeader};
use acadrust::objects::ObjectType;
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn check_style(version: DxfVersion, key: &str) {
    let mut doc = CadDocument::with_version(version);
    doc.dwg_source_version = Some(version);
    let root = doc.header.named_objects_dict_handle;
    let child = |h, name: &str| match &doc.objects[&h] {
        ObjectType::Dictionary(d) => {
            d.entries
                .iter()
                .find(|(k, _)| k.eq_ignore_ascii_case(name))
                .unwrap()
                .1
        }
        _ => panic!("expected dictionary"),
    };
    let dict = child(root, key);
    let style = child(dict, "Standard");
    if key == "ACAD_MLEADERSTYLE" {
        let mut leader = MultiLeader::with_text(
            "Leader",
            Vector3::new(3.0, 3.0, 0.0),
            vec![Vector3::ZERO, Vector3::new(2.0, 2.0, 0.0)],
        );
        leader.style_handle = Some(style);
        doc.add_entity(EntityType::MultiLeader(Box::new(leader)))
            .unwrap();
    }
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(back.version, version);
    assert!(
        matches!(back.objects.get(&root), Some(ObjectType::Dictionary(d)) if d.entries.iter().any(|(k,h)| k == key && *h == dict))
    );
    assert!(
        matches!(back.objects.get(&dict), Some(ObjectType::Dictionary(d)) if d.entries.iter().any(|(_,h)| *h == style))
    );
    if key == "ACAD_MLEADERSTYLE" {
        assert!(matches!(
            back.objects.get(&style),
            Some(ObjectType::MultiLeaderStyle(_))
        ));
        assert!(back
            .entities()
            .any(|e| matches!(e, EntityType::MultiLeader(m) if m.style_handle == Some(style))));
    } else {
        assert!(matches!(
            back.objects.get(&style),
            Some(ObjectType::TableStyle(_))
        ));
    }
}

#[test]
fn existing_r2000_leader_keeps_its_style() {
    check_style(DxfVersion::AC1015, "ACAD_MLEADERSTYLE");
}

#[test]
fn existing_r14_table_style_stays_in_its_dictionary() {
    check_style(DxfVersion::AC1014, "ACAD_TABLESTYLE");
}
