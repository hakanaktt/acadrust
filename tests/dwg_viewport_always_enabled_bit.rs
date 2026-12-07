//! A paper-space VIEWPORT whose DWG status flags (group 90) leave bit 0x8000
//! clear is on; only 0x20000 turns it off.
//!
//! The DXF reference names 0x8000 "currently always enabled" and 0x20000
//! "turns the viewport off". Some writers leave 0x8000 clear (ezdxf writes
//! 0x4000 for a locked viewport, and AutoCAD keeps that value when it saves
//! the drawing as DWG); AutoCAD displays and plots such a viewport. The DXF
//! reader already takes group 68 as the on/off state for that reason; the DWG
//! reader took the missing 0x8000 as "off", so every such viewport came back
//! hidden and its model view was neither drawn nor plotted.
//!
//! `fixtures/viewport-status-flags/viewport-status-flags.dwg` holds one
//! viewport per value (see its README).

use acadrust::entities::{EntityType, Viewport};
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter};
use std::io::Cursor;

const FIXTURE: &[u8] = include_bytes!("fixtures/viewport-status-flags/viewport-status-flags.dwg");

fn fixture_viewport(handle: u64) -> Viewport {
    let doc = DwgReader::from_stream(Cursor::new(FIXTURE.to_vec()))
        .read()
        .expect("read fixture");
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Viewport(vp)) => (**vp).clone(),
        other => panic!("viewport {handle:X} missing: {other:?}"),
    }
}

#[test]
fn locked_viewport_without_always_enabled_bit_is_on() {
    // Group 90 = 0x4000.
    let vp = fixture_viewport(0x32);
    assert!(vp.status.locked, "lock lost");
    assert!(!vp.status.is_off, "off bit invented");
    assert!(vp.is_on(), "viewport stored without 0x8000 read as off");
}

#[test]
fn viewport_with_always_enabled_bit_is_on() {
    // Control, group 90 = 0xC000: the usual AutoCAD value.
    let vp = fixture_viewport(0x33);
    assert!(vp.status.locked);
    assert!(vp.is_on());
}

#[test]
fn viewport_with_off_bit_is_off() {
    // Control, group 90 = 0x24000.
    let vp = fixture_viewport(0x34);
    assert!(vp.status.is_off);
    assert!(!vp.is_on());
}

/// A viewport that is off in memory stays off through DWG, whether it was
/// turned off (`is_off`) or only cleared `is_on` (as group 68 = 0 does).
#[test]
fn off_viewports_stay_off_through_dwg() {
    for version in [DxfVersion::AC1015, DxfVersion::AC1018, DxfVersion::AC1032] {
        let mut doc = CadDocument::with_version(version);
        let mut handles = Vec::new();
        for turned_off in [true, false] {
            let mut vp = Viewport::new();
            vp.center = Vector3::new(150.0, 100.0, 0.0);
            vp.width = 100.0;
            vp.height = 80.0;
            vp.id = 2 + i16::from(turned_off);
            if turned_off {
                vp.turn_off();
            } else {
                vp.status.is_on = false;
            }
            handles.push(
                doc.add_entity_to_layout(EntityType::Viewport(Box::new(vp)), "Layout1")
                    .expect("viewport"),
            );
        }
        let bytes = DwgWriter::write_to_vec(&doc).expect("write dwg");
        let back = DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .expect("read dwg");
        for handle in handles {
            let Some(EntityType::Viewport(vp)) = back.get_entity(handle) else {
                panic!("viewport lost");
            };
            assert!(
                !vp.is_on(),
                "{version:?}: off viewport {handle:?} read as on"
            );
        }
    }
}
