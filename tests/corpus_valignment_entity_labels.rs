//! The corpus sweep of the profile line and PVI label groups: every
//! `AECC_VALIGNMENT_LINE_LABEL_GROUP` and `AECC_VALIGNMENT_PVI_LABEL_GROUP`
//! record across the D013 Civil Tutorials drawings decodes through the
//! shared label grammar and rebuilds through the entity writer from its
//! decoded typed values bit for bit; the PVI bodies also decode through
//! the typed PVI reader and rebuild from the decode bit for bit (the 9
//! records' 4 distinct bodies); the other VALIGNMENT families' counts
//! must not drift. Runs when `ACADRUST_CIVIL_TUTORIALS_DIR` is set.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{ClassRun, EntityLabelGroup, EntityLabelKind, LabelGroupRecord, PviLabelGroup};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

#[test]
fn corpus_entity_label_groups_rebuild_bit_exact_through_the_writer() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
        println!("ACADRUST_CIVIL_TUTORIALS_DIR not set — nothing to sweep");
        return;
    };
    let mut files: Vec<_> = std::fs::read_dir(&dir)
        .expect("corpus directory")
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| p.extension().is_some_and(|x| x == "dwg"))
        .collect();
    files.sort();
    let mut lines = 0usize;
    let mut pvis = 0usize;
    let mut sag = 0usize;
    let mut crest = 0usize;
    let mut failures = 0usize;
    let mut distinct_records: Vec<LabelGroupRecord> = Vec::new();
    let mut distinct_decoded: Vec<PviLabelGroup> = Vec::new();
    for path in &files {
        let name = path.file_name().and_then(|n| n.to_str()).unwrap_or("?").to_string();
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
            let Some((record, start, end)) = a.label_group_record_at() else {
                continue;
            };
            let kind = match a.dxf_name.as_str() {
                "AECC_VALIGNMENT_LINE_LABEL_GROUP" => EntityLabelKind::Line,
                "AECC_VALIGNMENT_PVI_LABEL_GROUP" => EntityLabelKind::Pvi,
                "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP" => {
                    sag += 1;
                    continue;
                }
                "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP" => {
                    crest += 1;
                    continue;
                }
                _ => continue,
            };
            let group = EntityLabelGroup {
                kind,
                tag: record.tag,
                tag_bits: record.tag_bits,
                guid: record.guid,
                word: record.word,
                bits: record.bits,
                class_word: record.class_word,
                labels: record.labels.clone(),
                keys: record.settings.keys.clone(),
                words: record.settings.words,
                doubles: record.settings.doubles,
                stagger: record.settings.stagger,
                class_run: ClassRun { bytes: record.residual.clone(), bits: record.residual_bits },
            };
            let out = group.encoded();
            let nbits = end - start;
            let raw = a.raw_dwg_data.as_deref().expect("raw record");
            for i in 0..nbits {
                let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                let want = (raw[(start + i) / 8] >> (7 - ((start + i) % 8))) & 1;
                assert_eq!(got, want, "bit {i} of {name} {} {:#x}", a.dxf_name, x.common.handle.value());
            }
            if kind == EntityLabelKind::Pvi {
                // The typed reader: the body decodes through the typed
                // PVI reader and rebuilds through the entity writer fed
                // from the decode — the writer's header fields carried
                // from the record (a recorded group keeps its own tag,
                // guid and word; the created form's header differs),
                // the body from the decode.
                let g = a.pvi_label_group().expect("the typed reader decodes the PVI group");
                let from_typed = EntityLabelGroup {
                    kind,
                    tag: record.tag,
                    tag_bits: record.tag_bits,
                    guid: record.guid,
                    word: record.word,
                    bits: record.bits,
                    class_word: record.class_word,
                    labels: g.labels.clone(),
                    keys: g.keys.clone(),
                    words: g.words,
                    doubles: g.doubles,
                    stagger: g.stagger,
                    class_run: g.class_run.clone(),
                };
                let out_typed = from_typed.encoded();
                for i in 0..nbits {
                    let got = (out_typed[i / 8] >> (7 - (i % 8))) & 1;
                    let want = (raw[(start + i) / 8] >> (7 - ((start + i) % 8))) & 1;
                    assert_eq!(
                        got, want,
                        "typed reader bit {i} of {name} {} {:#x}",
                        a.dxf_name,
                        x.common.handle.value()
                    );
                }
                if !distinct_records.contains(&record) {
                    distinct_records.push(record.clone());
                }
                if !distinct_decoded.contains(&g) {
                    distinct_decoded.push(g);
                }
            }
            if kind == EntityLabelKind::Line {
                lines += 1;
            } else {
                pvis += 1;
            }
        }
    }
    assert_eq!(lines, 10, "10 line label groups expected");
    assert_eq!(pvis, 9, "9 PVI label groups expected");
    assert_eq!(distinct_records.len(), 4, "4 distinct PVI record bodies expected");
    assert_eq!(distinct_decoded.len(), 4, "4 distinct PVI decoded bodies expected");
    assert_eq!(sag, 118, "the sag family must not drift");
    assert_eq!(crest, 118, "the crest family must not drift");
    assert_eq!(failures, 0, "every corpus file must open and parse");
    println!(
        "swept: line {lines}, PVI {pvis}, distinct {r}/{d}, sag {sag}, crest {crest}, failures {failures}",
        r = distinct_records.len(),
        d = distinct_decoded.len()
    );
}
