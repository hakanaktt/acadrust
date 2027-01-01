use acadrust::tables::Layer;
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

fn check_order(version: DxfVersion, move_zero: bool) {
    let mut doc = CadDocument::with_version(version);
    let first = doc.allocate_handle();
    let second = doc.allocate_handle();
    if move_zero {
        let last = doc.allocate_handle();
        doc.layers.get_mut("0").unwrap().handle = last;
    }
    for (name, handle) in [("Z", second), ("A", first)] {
        let mut layer = Layer::new(name);
        layer.handle = handle;
        doc.layers.add(layer).unwrap();
    }
    let order = |d: &CadDocument| {
        d.layers
            .iter()
            .map(|l| (l.name.clone(), l.handle))
            .collect::<Vec<_>>()
    };
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(order(&back), order(&doc));
}

#[test]
fn layer_zero_can_have_the_largest_handle() {
    check_order(DxfVersion::AC1015, true);
}

#[test]
fn nonzero_layers_retain_control_order() {
    check_order(DxfVersion::AC1032, false);
}
