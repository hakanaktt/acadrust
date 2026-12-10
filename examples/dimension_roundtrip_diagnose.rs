//! Diagnose which Dimension subtype loses data on a DWG round-trip.
//!
//! Reads a DWG, writes it back (DWG) and re-reads it, then matches dimensions
//! by handle (NOT position, so reordering is not a false positive) and reports,
//! per subtype, how many dimensions lose `definition_point` / `insertion_point`
//! and whether the subtype-level definition point and the base-level one agree.
//!
//! Usage:
//!   cargo run --example dimension_roundtrip_diagnose -- <path/to/file.dwg>

use std::collections::BTreeMap;
use std::io::Cursor;

use acadrust::entities::{Dimension, EntityType};
use acadrust::types::Vector3;
use acadrust::{DwgReader, DwgWriter, Entity};

fn variant_name(d: &Dimension) -> &'static str {
    match d {
        Dimension::Linear(_) => "Linear",
        Dimension::Aligned(_) => "Aligned",
        Dimension::Radius(_) => "Radius",
        Dimension::Diameter(_) => "Diameter",
        Dimension::Angular2Ln(_) => "Angular2Ln",
        Dimension::Angular3Pt(_) => "Angular3Pt",
        Dimension::Ordinate(_) => "Ordinate",
        Dimension::Arc(_) => "Arc",
        Dimension::LargeRadial(_) => "LargeRadial",
    }
}

#[derive(Clone, Copy)]
struct DimSnapshot {
    variant_defpt: Vector3,
    base_defpt: Vector3,
    insertion: Vector3,
    text_middle: Vector3,
}

fn collect(doc: &acadrust::CadDocument) -> BTreeMap<u64, (&'static str, DimSnapshot)> {
    let mut out = BTreeMap::new();
    for e in doc.entities() {
        if let EntityType::Dimension(d) = e {
            let handle = d.common().handle.value();
            let snap = DimSnapshot {
                variant_defpt: d.definition_point(),
                base_defpt: d.base().definition_point,
                insertion: d.base().insertion_point,
                text_middle: d.base().text_middle_point,
            };
            out.insert(handle, (variant_name(d), snap));
        }
    }
    out
}

fn approx(a: Vector3, b: Vector3, eps: f64) -> bool {
    (a.x - b.x).abs() > eps || (a.y - b.y).abs() > eps || (a.z - b.z).abs() > eps
}

fn main() {
    let path = std::env::args()
        .nth(1)
        .expect("usage: dimension_roundtrip_diagnose <file.dwg>");

    let mut reader = DwgReader::from_file(&path).expect("open");
    let orig = reader.read().expect("read");

    let bytes = DwgWriter::write_to_vec(&orig).expect("write");
    let mut r2 = DwgReader::from_stream(Cursor::new(bytes));
    let rt = r2.read().expect("re-read");

    let a = collect(&orig);
    let b = collect(&rt);

    let mut per_variant: BTreeMap<&'static str, (usize, usize, usize, usize)> = BTreeMap::new();
    // (total, lost variant_defpt, lost base_defpt, lost insertion)
    let mut lost_handles: Vec<(u64, &'static str)> = Vec::new();

    for (handle, (vname, s)) in &a {
        let entry = per_variant.entry(vname).or_insert((0, 0, 0, 0));
        entry.0 += 1;
        match b.get(handle) {
            None => {
                lost_handles.push((*handle, vname));
                entry.1 += 1;
                entry.2 += 1;
            }
            Some((_, t)) => {
                if approx(s.variant_defpt, t.variant_defpt, 1e-9) {
                    entry.1 += 1;
                }
                if approx(s.base_defpt, t.base_defpt, 1e-9) {
                    entry.2 += 1;
                }
                if approx(s.insertion, t.insertion, 1e-9) {
                    entry.3 += 1;
                }
            }
        }
    }

    println!("=== Dimension DWG round-trip, matched by handle ===");
    println!("file: {}", path);
    println!("total dimensions: original {}  roundtripped {}", a.len(), b.len());
    println!();
    println!("{:<12} {:>8} {:>12} {:>12} {:>12}", "subtype", "total", "lost_vdefpt", "lost_bdefpt", "lost_inspt");
    for (vname, (total, lv, lb, li)) in &per_variant {
        println!("{:<12} {:>8} {:>12} {:>12} {:>12}", vname, total, lv, lb, li);
    }
    println!();
    println!("dimensions missing after round-trip: {}", lost_handles.len());
    for (h, v) in lost_handles.iter().take(30) {
        println!("  handle {:#X}  {}", h, v);
    }
    // Detail dump for the missing ones.
    for e in orig.entities() {
        if let EntityType::Dimension(d) = e {
            let handle = d.common().handle.value();
            if lost_handles.iter().any(|(h, _)| *h == handle) {
                let b = d.base();
                let dp = d.definition_point();
                println!(
                    "DETAIL {:#X} layer={:?} style={:?} block={:?} defpt=({:.4},{:.4},{:.4}) normal=({:.4},{:.4},{:.4})",
                    handle,
                    b.common.layer,
                    b.style_name,
                    b.block_name,
                    dp.x, dp.y, dp.z,
                    b.normal.x, b.normal.y, b.normal.z,
                );
            }
        }
    }
}
