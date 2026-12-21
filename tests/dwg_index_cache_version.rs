//! Index caches read from a DWG of another version. ACAD rebuilds SPATIAL_INDEX
//! and LAYER_INDEX, and the writers leave them out, so their records must not
//! stop a save as another version.

use std::io::Cursor;

use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfVersion};

#[test]
fn an_index_cache_of_another_version_does_not_stop_the_save() {
    for type_name in ["SPATIAL_INDEX", "LAYER_INDEX"] {
        let mut document = CadDocument::with_version(DxfVersion::AC1032);
        let handle = document.allocate_handle();
        let owner = document.header.named_objects_dict_handle;
        document.objects.insert(
            handle,
            ObjectType::Unknown {
                type_name: type_name.to_string(),
                handle,
                owner,
                raw_dxf_codes: None,
                raw_dwg_data: Some(vec![0; 8]),
                raw_dwg_handle_bits: 0,
                raw_dwg_version: Some(DxfVersion::AC1021),
            },
        );

        let bytes = DwgWriter::write_to_vec(&document).unwrap_or_else(|e| panic!("{type_name}: {e}"));
        let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
        assert!(read.objects.get(&handle).is_none(), "{type_name} is left out");
    }
}
