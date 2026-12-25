//! The vendor sweep of the surface contour label groups: every
//! `AECC_SURFACE_CONTOUR_LABEL_GROUP` record of the AutoCAD 2026 sample
//! drawings decodes through the shared label grammar (the plain
//! `0b010` header form throughout — no vendor record carries the
//! capture set's form byte) and re-encodes bit for bit.
//!
//! Oracle: `DE_DGM 2026.DWG` (7 records), `CH-DE-Beispielzeichnung_DGM_2026.dwg`
//! (3), `CH Beispielprojekt 2017.dwg` (1) — 11 records, four of them
//! carrying no labels at all. Runs when `ACADRUST_CONTOUR_VENDOR_DIR`
//! is set (the vendor `samples/` folder; the drawings are never
//! committed).
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{cpp_class_name, CivilKind, KeyValue};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

#[test]
fn vendor_contour_surface_labels_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_CONTOUR_VENDOR_DIR") else {
        println!("ACADRUST_CONTOUR_VENDOR_DIR not set — nothing to sweep");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("vendor directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "DWG" || x == "dwg"))
        .collect();
    files.sort();
    assert_eq!(files.len(), 3, "the three vendor drawings must be present");
    let mut per_file: Vec<(String, usize)> = Vec::new();
    let mut total = 0usize;
    let mut empty = 0usize;
    for path in &files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else {
            continue;
        };
        let mut reader = DwgReader::from_file(path).expect("vendor drawing opens");
        let doc = reader.read().expect("vendor drawing parses");
        let mut count = 0usize;
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else {
                continue;
            };
            if a.dxf_name != "AECC_SURFACE_CONTOUR_LABEL_GROUP" {
                continue;
            }
            assert_eq!(
                a.civil_kind(),
                Some(CivilKind::Label),
                "{name}: registered Label class"
            );
            assert_eq!(
                cpp_class_name(&a.dxf_name),
                Some("AeccDbSurfaceContourLabeling"),
                "{name}: wrong C++ class name"
            );
            let Some((record, start, end)) = a.label_group_record_at() else {
                panic!(
                    "{name} {:#x}: record does not decode",
                    x.common.handle.value()
                );
            };
            // The vendor records all carry the plain header form.
            assert_eq!(record.bits, 0b010, "{name}: plain header form");
            assert_eq!(record.tag, 0b010010, "{name}: the shared class tag");
            assert_eq!(record.class_word, 0x1002_5F04, "{name}: the class word");
            assert_eq!(record.word, 0x00FF_FFFF, "{name}: the header long");
            assert_eq!(
                record.form_byte, None,
                "{name}: no form byte in the plain form"
            );
            assert!(!record.close, "{name}: the close bit is false");
            // The re-encode must match the class body bit for bit.
            let out = record.encoded();
            let raw = a.raw_dwg_data.as_deref().expect("raw class body");
            for i in 0..(end - start) {
                let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                let at = start + i;
                let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
                assert_eq!(
                    got,
                    want,
                    "{name} handle {:#x}: re-encode differs at body bit {i}",
                    x.common.handle.value()
                );
            }
            // Every record carries the one settings key and the
            // writers' settings words/doubles.
            assert_eq!(record.settings.keys, vec![(0x0F00_B42E, KeyValue::None)]);
            assert_eq!(record.settings.words, (68, 1));
            assert_eq!(record.settings.doubles, [0.0, 0.0, 0.025, 0.05]);
            if record.labels.is_empty() {
                empty += 1;
            }
            count += 1;
        }
        per_file.push((name.to_string(), count));
        total += count;
    }
    assert_eq!(total, 11, "11 surface contour label group records expected");
    assert_eq!(
        empty, 4,
        "four zero-label records expected (all in DE_DGM 2026.DWG)"
    );
    for (name, count) in &per_file {
        let want = match name.as_str() {
            "DE_DGM 2026.DWG" => 7,
            "CH-DE-Beispielzeichnung_DGM_2026.dwg" => 3,
            "CH Beispielprojekt 2017.dwg" => 1,
            other => panic!("unexpected vendor drawing {other}"),
        };
        assert_eq!(*count, want, "{name}: record count");
    }
    println!("swept: {total} records, {empty} zero-label, all re-encoded bit for bit");
}
