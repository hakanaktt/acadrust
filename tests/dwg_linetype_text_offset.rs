//! The text of a complex linetype comes back from a DWG write and read as it went in, in every version that stores it as UTF-16.

use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::tables::{LineType, LineTypeComplexContent, LineTypeComplexData, LineTypeElement};
use acadrust::types::DxfVersion;
use acadrust::CadDocument;

const VERSIONS: [DxfVersion; 3] = [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032];

fn round_trip(doc: &CadDocument) -> CadDocument {
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap()
}

fn text_linetype() -> LineType {
    let mut lt = LineType::new("FENCE_TEST");
    lt.add_element(LineTypeElement::dash(10.0));
    for (length, text) in [(-2.0, "/"), (-2.0, "F")] {
        let data = LineTypeComplexData {
            content: LineTypeComplexContent::Text { text: text.into() },
            ..LineTypeComplexData::default()
        };
        lt.add_element(LineTypeElement { length, complex: Some(data) });
    }
    lt
}

#[test]
fn linetype_text_survives_a_write_and_read() {
    for version in VERSIONS {
        let mut doc = CadDocument::with_version(version);
        let mut lt = text_linetype();
        lt.handle = doc.allocate_handle();
        doc.line_types.add(lt).unwrap();
        let back = round_trip(&doc);
        let lt = back.line_types.get("FENCE_TEST").unwrap();
        let texts: Vec<_> = lt.elements.iter().filter_map(|e| e.complex.as_ref().and_then(|c| c.text()).map(str::to_string)).collect();
        assert_eq!(texts, ["/", "F"], "{version:?}");
    }
}
