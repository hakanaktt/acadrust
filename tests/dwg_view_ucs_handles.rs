//! A VIEW with a UCS of its own ends, in a DWG, with two references: the named UCS (DXF 345), then the UCS its
//! orthographic one is based on (346), as the VPORT has them. An R2000 file is not compressed, so they can be looked
//! up in it, bit by bit.

use acadrust::tables::{Ucs, View};
use acadrust::types::{DxfVersion, Handle};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

/// A drawing whose view V has the UCS "own" as its named one and "base" as the other.
fn drawing() -> (CadDocument, Handle, Handle) {
    let mut document = CadDocument::with_version(DxfVersion::AC1015);
    let [own, base] = ["own", "base"].map(|name| {
        let mut ucs = Ucs::new(name);
        ucs.handle = document.allocate_handle();
        let handle = ucs.handle;
        document.ucss.add(ucs).unwrap();
        handle
    });
    let mut view = View::new("V");
    view.handle = document.allocate_handle();
    view.ucs_associated = true;
    view.named_ucs_handle = own;
    view.base_ucs_handle = base;
    document.views.add(view).unwrap();
    (document, own, base)
}

fn bits(bytes: &[u8]) -> Vec<bool> {
    let bits = |byte: &u8| {
        (0..8)
            .rev()
            .map(|i| (byte >> i) & 1 == 1)
            .collect::<Vec<_>>()
    };
    bytes.iter().flat_map(bits).collect()
}

/// Hard pointers to the two objects, one after the other.
fn references(first: Handle, second: Handle) -> Vec<bool> {
    let reference = |handle: Handle| {
        let value = handle.value().to_be_bytes();
        let mut bytes: Vec<u8> = value.into_iter().skip_while(|byte| *byte == 0).collect();
        bytes.insert(0, 0x50 | bytes.len() as u8);
        bytes
    };
    bits(&[reference(first), reference(second)].concat())
}

fn find(file: &[bool], wanted: &[bool]) -> Option<usize> {
    file.windows(wanted.len()).position(|part| part == wanted)
}

#[test]
fn the_named_ucs_is_written_before_the_base() {
    let (document, own, base) = drawing();
    let file = bits(&DwgWriter::write_to_vec(&document).unwrap());
    assert!(find(&file, &references(own, base)).is_some());
    assert!(find(&file, &references(base, own)).is_none());
}

#[test]
fn the_named_ucs_is_read_before_the_base() {
    let (document, own, base) = drawing();
    let mut file = bits(&DwgWriter::write_to_vec(&document).unwrap());
    // Whichever way they were written, the named one first.
    let wanted = references(own, base);
    let place = find(&file, &references(base, own)).or_else(|| find(&file, &wanted));
    let place = place.expect("the two references of the view");
    file.splice(place..place + wanted.len(), wanted);
    let byte = |bits: &[bool]| {
        bits.iter()
            .fold(0, |byte, bit| (byte << 1) | u8::from(*bit))
    };
    let bytes: Vec<u8> = file.chunks(8).map(byte).collect();

    let read = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let view = read.views.get("V").expect("the view");
    assert_eq!((view.named_ucs_handle, view.base_ucs_handle), (own, base));
}
