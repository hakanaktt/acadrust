//! AutoCAD rebuilds the spatial and layer index caches: a DXF one is
//! discarded and a DWG spatial index without its acceleration data crashes it
//! (INDEXCTL=3), so neither writer writes them.
use acadrust::objects::{
    ClassObject, ClassObjectData, DataObject, DataObjectData, LayerIndex, ObjectType, SpatialIndex,
};
use acadrust::types::DxfVersion;
use acadrust::xdata::{ExtendedData, ExtendedDataRecord};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter};
use std::io::Cursor;

fn caches(doc: &CadDocument) -> usize {
    doc.objects
        .values()
        .filter(|o| {
            matches!(
                o,
                ObjectType::ClassObject(ClassObject {
                    data: ClassObjectData::SpatialIndex(_),
                    ..
                }) | ObjectType::DataObject(DataObject {
                    data: DataObjectData::LayerIndex(_),
                    ..
                })
            )
        })
        .count()
}

/// A drawing holding a spatial index and a layer index; the layer index has
/// extended data of an application.
fn document_with_caches() -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let model = doc.block_records.get("*Model_Space").unwrap().handle;
    let spatial = doc.allocate_handle();
    let layer = doc.allocate_handle();
    doc.objects.insert(
        spatial,
        ObjectType::ClassObject(ClassObject {
            handle: spatial,
            owner: model,
            data: ClassObjectData::SpatialIndex(SpatialIndex::default()),
            ..Default::default()
        }),
    );
    doc.objects.insert(
        layer,
        ObjectType::DataObject(DataObject {
            handle: layer,
            owner: model,
            data: DataObjectData::LayerIndex(LayerIndex::default()),
            ..Default::default()
        }),
    );
    let mut xdata = ExtendedData::new();
    xdata.add_record(ExtendedDataRecord::new("INDEX_CACHE_APP"));
    doc.object_xdata.insert(layer, xdata);
    assert_eq!(caches(&doc), 2);
    doc
}

#[test]
fn dxf_does_not_write_the_index_caches() {
    let doc = document_with_caches();
    let dxf = DxfWriter::new(&doc).write_to_vec().unwrap();
    let read = DxfReader::from_reader(Cursor::new(dxf))
        .unwrap()
        .read()
        .unwrap();
    assert_eq!(caches(&read), 0);
}

#[test]
fn dxf_extended_data_of_an_unwritten_cache_is_not_written() {
    let doc = document_with_caches();
    let dxf = String::from_utf8_lossy(&DxfWriter::new(&doc).write_to_vec().unwrap()).to_string();
    assert!(
        !dxf.contains("INDEX_CACHE_APP"),
        "the cache's extended data landed on another object"
    );
}

#[test]
fn dwg_does_not_write_the_index_caches() {
    let doc = document_with_caches();
    let dwg = DwgWriter::write_to_vec(&doc).unwrap();
    let read = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    assert_eq!(caches(&read), 0);
}
