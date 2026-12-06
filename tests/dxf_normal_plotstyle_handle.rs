//! The layer plot style (390) of R2000+ files is the Normal record of the
//! named object dictionary's ACAD_PLOTSTYLENAME dictionary. Files written by
//! other programs may also carry a second dictionary with default holding its
//! own Normal record (a stray ACDBDICTIONARYWDFLT entry in the NOD). A
//! document like that made the writer emit a different 390 from run to run,
//! because the dictionary was found by scanning the object map, which follows
//! HashMap order.

use acadrust::objects::{DictionaryWithDefault, ObjectType, PlaceHolder};
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

const VERSIONS: [DxfVersion; 6] = [
    DxfVersion::AC1015,
    DxfVersion::AC1018,
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

/// The Normal record of ACAD_PLOTSTYLENAME in a new document.
fn canonical_normal(doc: &CadDocument) -> Handle {
    match doc.objects.get(&doc.header.acad_plotstylename_dict_handle) {
        Some(ObjectType::DictionaryWithDefault(dict)) => dict.default_handle,
        other => panic!("new document: {other:?}"),
    }
}

/// A document like the report's file: the ACAD_PLOTSTYLENAME dictionary with
/// default a new document always has, plus (with `with_stray`) a second
/// dictionary with default under a stray NOD entry, holding its own Normal
/// record. Returns the two candidate records: ACAD_PLOTSTYLENAME's Normal and
/// the stray's.
fn doc_with_stray_default_dict(
    version: DxfVersion,
    with_stray: bool,
) -> (CadDocument, Handle, Handle) {
    let mut doc = CadDocument::with_version(version);
    let nod_handle = doc.header.named_objects_dict_handle;
    let normal = canonical_normal(&doc);
    let mut stray_normal = Handle::NULL;

    if with_stray {
        let mut stray = DictionaryWithDefault::new();
        stray.handle = doc.allocate_handle();
        stray.owner = nod_handle;
        let mut record = PlaceHolder::new();
        record.handle = doc.allocate_handle();
        record.owner = stray.handle;
        stray.default_handle = record.handle;
        stray.entries.push(("Normal".to_string(), record.handle));
        stray_normal = record.handle;
        let stray_handle = stray.handle;
        doc.objects
            .insert(stray.handle, ObjectType::DictionaryWithDefault(stray));
        doc.objects
            .insert(record.handle, ObjectType::PlaceHolder(record));
        match doc.objects.get_mut(&nod_handle) {
            Some(ObjectType::Dictionary(nod)) => {
                nod.add_entry("ACDBDICTIONARYWDFLT", stray_handle);
            }
            other => panic!("new document: {other:?}"),
        }
    }
    (doc, normal, stray_normal)
}

/// The 390 the writer gave layer "0" (its own plot style handle is null, so
/// the writer substitutes the Normal plot style), read back from the file.
/// A fresh document per call: the object map is a new HashMap every time, so
/// a run-to-run dependent choice shows up as two different handles.
fn written_layer_plot_style(
    version: DxfVersion,
    with_stray: bool,
) -> (Handle, Handle, Handle) {
    let (doc, normal, stray) = doc_with_stray_default_dict(version, with_stray);
    let dxf = DxfWriter::new(&doc).write_to_vec().expect("write dxf");
    let back = DxfReader::from_reader(Cursor::new(dxf))
        .expect("open written dxf")
        .read()
        .expect("read written dxf");
    let layer = back
        .layers
        .iter()
        .find(|layer| layer.name == "0")
        .expect("layer 0");
    (layer.plotstyle_handle, normal, stray)
}

#[test]
fn layer_plot_style_is_the_normal_of_acad_plotstylename() {
    for version in VERSIONS {
        for _ in 0..16 {
            let (handle, normal, stray) = written_layer_plot_style(version, true);
            assert_ne!(normal, stray, "{version:?}: test setup");
            assert_eq!(
                handle, normal,
                "{version:?}: 390 must be ACAD_PLOTSTYLENAME's Normal record in every run"
            );
        }
    }
}

#[test]
fn without_a_stray_the_normal_is_written_as_before() {
    for version in VERSIONS {
        let (handle, normal, _) = written_layer_plot_style(version, false);
        assert_eq!(handle, normal, "{version:?}");
    }
}
