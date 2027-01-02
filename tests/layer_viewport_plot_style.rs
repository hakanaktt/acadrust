//! A layer's plot style in a single viewport is a viewport override like its
//! colour, linetype, lineweight and transparency.

use std::io::Cursor;

use acadrust::objects::{KnownXRecordKind, XRecordValue};
use acadrust::tables::Layer;
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter};

const KEY: &str = "ADSK_XREC_LAYER_PLOTSTYLE_OVR";
const KIND: KnownXRecordKind = KnownXRecordKind::LayerViewportPlotStyleOverride;

fn document() -> (CadDocument, Handle, Handle, Handle) {
    let mut document = CadDocument::with_version(DxfVersion::AC1032);
    let mut layer = Layer::new("Walls");
    layer.handle = document.allocate_handle();
    let layer_handle = layer.handle;
    document.layers.add(layer).expect("add layer");
    // The viewport and the style are named by handle alone.
    let viewport = document.allocate_handle();
    let style = document.header.named_objects_dict_handle;
    assert!(document.set_layer_viewport_override(
        layer_handle,
        KIND,
        viewport,
        XRecordValue::Handle(style),
    ));
    (document, layer_handle, viewport, style)
}

fn assert_override(document: &CadDocument, layer: Handle, viewport: Handle, style: Handle) {
    assert_eq!(
        document.layer_viewport_overrides(layer, KIND),
        [(viewport, XRecordValue::Handle(style))]
    );
}

#[test]
fn the_record_is_known_by_its_name() {
    assert_eq!(KnownXRecordKind::from_name(KEY), KIND);
}

#[test]
fn the_override_is_set_and_read() {
    let (document, layer, viewport, style) = document();
    assert_override(&document, layer, viewport, style);
    let record = document.xrecord(layer, KEY).expect("the record");
    assert!(record.entries.iter().any(|entry| entry.code == 344));
}

#[test]
fn a_value_that_is_no_handle_is_refused() {
    let (mut document, layer, viewport, _) = document();
    assert!(!document.set_layer_viewport_override(layer, KIND, viewport, XRecordValue::Int32(1)));
}

#[test]
fn the_override_survives_a_dwg_and_a_dxf() {
    let (document, layer, viewport, style) = document();
    let dwg = DwgWriter::write_to_vec(&document).expect("write DWG");
    let dwg = DwgReader::from_stream(Cursor::new(dwg))
        .read()
        .expect("read DWG");
    assert_override(&dwg, layer, viewport, style);
    let dxf = DxfWriter::new(&document)
        .write_to_vec()
        .expect("write DXF");
    let dxf = DxfReader::from_reader(Cursor::new(dxf))
        .expect("open DXF")
        .read()
        .expect("read DXF");
    assert_override(&dxf, layer, viewport, style);
}
