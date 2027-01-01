//! The corpus sweep of the surface contour label groups: every
//! `AECC_SURFACE_CONTOUR_LABEL_GROUP` record of the capture decodes
//! through the shared label grammar plus the class's `0b001` header
//! form's 8-bit field (see `LabelGroupRecord::form_byte`) and
//! re-encodes bit for bit; the Create-made group and its restyled copy
//! pin the typed fields (and show the restyle living outside them).
//!
//! Oracle: the MCP capture of the contour labeling tutorial run — 9
//! drawings, 208 records (10+50+50+49+10+10+10+9+10). Runs when
//! `ACADRUST_CONTOUR_CAP_DIR` is set.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{cpp_class_name, CivilKind, KeyValue, LabelGroupRecord};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

#[test]
fn corpus_contour_surface_labels_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_CONTOUR_CAP_DIR") else {
        println!("ACADRUST_CONTOUR_CAP_DIR not set — nothing to sweep");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("capture directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "dwg"))
        .collect();
    files.sort();
    let mut total = 0usize;
    let mut plain = 0usize;
    let mut formed = 0usize;
    let mut failures = 0usize;
    let mut p1_create: Option<LabelGroupRecord> = None;
    let mut p2_restyled: Option<LabelGroupRecord> = None;
    for path in &files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let mut reader = match DwgReader::from_file(path) {
            Ok(r) => r,
            Err(e) => {
                eprintln!("FAIL {name}: open: {e}");
                failures += 1;
                continue;
            }
        };
        let doc = match reader.read() {
            Ok(d) => d,
            Err(e) => {
                eprintln!("FAIL {name}: parse: {e}");
                failures += 1;
                continue;
            }
        };
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name != "AECC_SURFACE_CONTOUR_LABEL_GROUP" {
                continue;
            }
            let at = |what: &str| {
                panic!("{name} {} {:#x}: {what}", a.dxf_name, x.common.handle.value());
            };
            if a.civil_kind() != Some(CivilKind::Label) {
                at("not a registered Label class");
            }
            assert_eq!(
                cpp_class_name(&a.dxf_name),
                Some("AeccDbSurfaceContourLabeling"),
                "{name}: wrong C++ class name"
            );
            let Some((record, start, end)) = a.label_group_record_at() else {
                panic!("{name} {} {:#x}: record does not decode", a.dxf_name, x.common.handle.value());
            };
            // The re-encode must match the class body bit for bit.
            let out = record.encoded();
            let Some(raw) = a.raw_dwg_data.as_deref() else {
                panic!("{name} {} {:#x}: no raw data", a.dxf_name, x.common.handle.value());
            };
            for i in 0..(end - start) {
                let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                let at_bit = start + i;
                let want = (raw[at_bit / 8] >> (7 - (at_bit % 8))) & 1;
                assert_eq!(got, want, "{name} handle {:#x}: re-encode differs at body bit {i}", x.common.handle.value());
            }
            if record.bits == 0b010 {
                assert_eq!(record.form_byte, None, "{name}: plain form carries no form byte");
                plain += 1;
            } else {
                assert_eq!(record.bits, 0b001, "{name}: unknown header form");
                assert_eq!(record.form_byte, Some(1), "{name}: the 0b001 form's byte");
                formed += 1;
            }
            if name == "P1_contour_1.dwg" && record.labels.len() == 14 {
                p1_create = Some(record.clone());
            }
            if name == "P2_contour_2.dwg" && record.labels.len() == 14 {
                p2_restyled = Some(record.clone());
            }
            total += 1;
        }
    }
    assert_eq!(failures, 0, "every capture file must open and parse");
    assert_eq!(total, 208, "208 surface contour label group records expected");
    assert_eq!(plain, 190, "190 plain-form records expected");
    assert_eq!(formed, 18, "18 form-byte records expected (one 0b001-form pair per drawing)");
    let p1 = p1_create.expect("P1's Create-made 14-label group");
    // The Create defaults: the one settings key, the writers' words, the
    // weeding and stagger heights, and one label per major contour from
    // 2.0 up in the surface's 2.0 interval, each carrying the byte key
    // and the 2D point key's ids.
    assert_eq!(p1.settings.keys, vec![(0x0F00_B42E, KeyValue::None)], "the settings key");
    assert_eq!(p1.settings.words, (68, 1), "the settings words");
    assert_eq!(p1.settings.doubles, [0.0, 0.0, 0.025, 0.05], "the settings doubles");
    assert_eq!(p1.settings.stagger, 0, "the settings stagger");
    for (i, label) in p1.labels.iter().enumerate() {
        let doubles = label
            .node
            .keys
            .iter()
            .filter_map(|(_, v)| match v {
                KeyValue::Double(d) => Some(*d),
                _ => None,
            })
            .collect::<Vec<_>>();
        assert_eq!(doubles, vec![2.0 * (i as f64 + 1.0); 2], "label {i}'s two equal elevation doubles");
        assert_eq!(label.node.ids, vec![0x0301_4604, 0x0600_102B], "label {i}'s key ids");
        assert!(label.overrides.is_empty(), "label {i}: a created label has no overrides");
    }
    // The restyle (the major style swap and the hidden minor labels)
    // changed nothing in the record: not the labels' keys, values,
    // heads or ids (the keys compare sorted — the two saves serialize
    // the per-label keys in alternating order), not the settings, and
    // not the residual — the style references and the visibility live
    // outside the class body entirely. The raw records still differ,
    // in the keys' sequence only.
    let p2 = p2_restyled.expect("P2's restyled 14-label group");
    assert_eq!(p2.labels.len(), p1.labels.len(), "the restyle changes no label count");
    for (i, (a, b)) in p1.labels.iter().zip(&p2.labels).enumerate() {
        let mut ka = a.node.keys.clone();
        ka.sort_by_key(|(k, _)| *k);
        let mut kb = b.node.keys.clone();
        kb.sort_by_key(|(k, _)| *k);
        assert_eq!(ka, kb, "label {i}: the restyle changes no key");
        assert_eq!(a.node.head, b.node.head, "label {i}: the restyle changes no head");
        assert_eq!(a.node.ids, b.node.ids, "label {i}: the restyle changes no ids");
    }
    assert!(
        p1.labels.iter().zip(&p2.labels).any(|(a, b)| a.node.keys != b.node.keys),
        "the saves alternate the per-label keys' order"
    );
    assert_eq!(p2.settings, p1.settings, "the restyle changes no setting");
    assert_eq!(p2.residual, p1.residual, "the restyle changes no residual");
    println!("swept: {total} records, {plain} plain form, {formed} form byte, failures {failures}");
}
