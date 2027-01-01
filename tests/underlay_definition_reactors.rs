//! An underlay definition (PDF, DWF, DGN) lists the underlays that use it as
//! its reactors. The DWG writer writes them in the definition's common object
//! data; reading the DWG must give them back. A DXF written from the read
//! document lists them under `{ACAD_REACTORS` as well (a guard).

use std::io::Cursor;

use acadrust::entities::underlay::{Underlay, UnderlayType};
use acadrust::entities::EntityType;
use acadrust::objects::{ObjectType, UnderlayDefinition};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfWriter};

/// A document with one definition of `kind` and two underlays using it.
/// Returns the document, the definition's handle and the underlays' handles.
fn document(version: DxfVersion, kind: UnderlayType) -> (CadDocument, Handle, Vec<Handle>) {
    let mut doc = CadDocument::with_version(version);
    let mut def = UnderlayDefinition::new(kind);
    def.handle = doc.allocate_handle();
    def.owner_handle = doc.header.named_objects_dict_handle;
    def.file_path = "plan.pdf".to_string();
    def.page_name = "1".to_string();
    let definition = def.handle;

    let mut underlays = Vec::new();
    for _ in 0..2 {
        let mut underlay = Underlay::new(kind);
        underlay.definition_handle = definition;
        underlays.push(doc.add_entity(EntityType::Underlay(Box::new(underlay))).unwrap());
    }
    def.reactors = underlays.clone();
    doc.objects
        .insert(definition, ObjectType::UnderlayDefinition(def));
    (doc, definition, underlays)
}

fn read_dwg(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).expect("DWG write");
    DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("DWG read")
}

fn definition(doc: &CadDocument, handle: Handle) -> &UnderlayDefinition {
    match doc.objects.get(&handle) {
        Some(ObjectType::UnderlayDefinition(def)) => def,
        other => panic!("no underlay definition at {handle:?}: {other:?}"),
    }
}

#[test]
fn underlay_definition_reactors_survive_dwg() {
    for version in [DxfVersion::AC1018, DxfVersion::AC1024, DxfVersion::AC1032] {
        for kind in [UnderlayType::Pdf, UnderlayType::Dwf, UnderlayType::Dgn] {
            let (doc, handle, underlays) = document(version, kind);
            let read = read_dwg(&doc);
            let mut reactors = definition(&read, handle).reactors.clone();
            reactors.sort();
            let mut expected = underlays.clone();
            expected.sort();
            assert_eq!(reactors, expected, "{version:?} {kind:?}");
        }
    }
}

/// The group pairs of a DXF text file, codes and values trimmed.
fn pairs(dxf: &[u8]) -> Vec<(i32, String)> {
    let text = String::from_utf8_lossy(dxf);
    let lines: Vec<&str> = text.lines().collect();
    lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            (
                pair[0].trim().parse().expect("group code"),
                pair[1].trim().to_string(),
            )
        })
        .collect()
}

#[test]
fn dxf_of_a_dwg_read_lists_underlay_definition_reactors() {
    let (doc, handle, underlays) = document(DxfVersion::AC1032, UnderlayType::Pdf);
    let read = read_dwg(&doc);
    let dxf = DxfWriter::new(&read).write_to_vec().expect("DXF write");
    let pairs = pairs(&dxf);
    let id = format!("{:X}", handle.value());
    let start = pairs
        .windows(2)
        .position(|w| w[0] == (0, "PDFDEFINITION".to_string()) && w[1] == (5, id.clone()))
        .expect("the definition's record");
    let record: Vec<&(i32, String)> = pairs[start + 1..]
        .iter()
        .take_while(|(code, _)| *code != 0)
        .collect();
    let open = record
        .iter()
        .position(|(code, value)| *code == 102 && value == "{ACAD_REACTORS")
        .unwrap_or_else(|| panic!("no {{ACAD_REACTORS in {record:?}"));
    let listed: Vec<&str> = record[open + 1..]
        .iter()
        .take_while(|(code, _)| *code == 330)
        .map(|(_, value)| value.as_str())
        .collect();
    for underlay in underlays {
        let underlay = format!("{:X}", underlay.value());
        assert!(
            listed.contains(&underlay.as_str()),
            "{underlay} in {listed:?}"
        );
    }
}
