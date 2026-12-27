//! The writer proof of the alignment tangent and curve labels: every
//! application-saved corpus record, rebuilt through the create writer
//! from its own typed values (kind, element id, anchor ratio, the
//! carried overrides, 16 header bytes and class run, layer, style and
//! alignment references), re-read from the written file, equals its
//! source record's class body bit for bit.
//!
//! Oracle: the Civil Tutorials Drawings corpus (D013) — every
//! `AECC_ALIGNMENT_TANGENT_LABEL` and `AECC_ALIGNMENT_CURVE_LABEL`
//! record across its drawings (103 records). Runs when
//! `ACADRUST_CIVIL_TUTORIALS_DIR` is set.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{
    add_alignment_element_label, AlignmentElementLabelCarried, AlignmentElementLabelGroup,
    AlignmentElementLabelKind,
};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::types::Handle;
use acadrust::{DwgReader, DwgWriter};

#[test]
fn element_labels_rebuild_the_corpus_records_bit_exact() {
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
    let (mut rebuilt, mut refused) = (0usize, 0usize);
    for path in &files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let mut reader = match DwgReader::from_file(path) {
            Ok(r) => r,
            Err(_) => continue,
        };
        let Ok(mut doc) = reader.read() else { continue };
        // The sources first: every record's typed values and its class
        // body's bits, copied before anything is written.
        let mut sources: Vec<(Handle, Handle, AlignmentElementLabelGroup, String, Vec<u8>)> = Vec::new();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            let kind = match a.dxf_name.as_str() {
                "AECC_ALIGNMENT_TANGENT_LABEL" => AlignmentElementLabelKind::Tangent,
                "AECC_ALIGNMENT_CURVE_LABEL" => AlignmentElementLabelKind::Curve,
                _ => continue,
            };
            let at = |what: &str| -> ! { panic!("{name} {} {:#x}: {what}", a.dxf_name, x.common.handle.value()) };
            let Some((record, start, end)) = a.label_group_record_at() else {
                at("does not decode");
            };
            // The record's typed values: one label, one element, one ratio.
            let labels = a.label_element_labels();
            if labels.len() != 1 {
                at("is not a one-element label");
            }
            // The record's references: the alignment (third), the style
            // (fourth).
            let refs = a.typed_handles();
            if refs.len() < 5 {
                at("does not carry the form's references");
            }
            let alignment = Handle::new(refs[2].0);
            let style = Handle::new(refs[3].0);
            let raw = a.raw_dwg_data.clone().expect("raw class body");
            let mut bits = Vec::new();
            for i in 0..end - start {
                let at = start + i;
                bits.push((raw[at / 8] >> (7 - (at % 8))) & 1);
            }
            let group = AlignmentElementLabelGroup {
                kind,
                index: labels[0].index,
                ratio: labels[0].ratio,
                overrides: record.labels[0].overrides.clone(),
                carried: AlignmentElementLabelCarried {
                    bytes: record.guid,
                    run: acadrust::classes::aec::civil::create::ClassRun {
                        bytes: record.residual.clone(),
                        bits: record.residual_bits,
                    },
                },
            };
            sources.push((alignment, style, group, x.common.layer.clone(), bits));
        }
        if sources.is_empty() {
            continue;
        }
        // Rebuild every record through the create writer, on the same
        // drawing (its alignments, styles and layers are the sources').
        let mut created: Vec<(u64, Vec<u8>)> = Vec::new();
        for (alignment, style, group, layer, bits) in &sources {
            match add_alignment_element_label(&mut doc, *alignment, *style, Some(layer), group) {
                Ok(handle) => created.push((handle.value(), bits.clone())),
                Err(e) => {
                    refused += 1;
                    eprintln!("REFUSAL {name} {:?} element {}: {e}", group.kind, group.index);
                }
            }
        }
        // Write the drawing, read it back, and compare each created
        // record's class body with its source's bits.
        let out = std::env::temp_dir().join(format!("rt_altan_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&out, &doc).expect("write");
        let back = DwgReader::from_file(&out).expect("re-open").read().expect("re-read");
        std::fs::remove_file(&out).expect("remove the temp file");
        for (handle_value, source_bits) in &created {
            let record = back
                .entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == *handle_value => match &x.data {
                        ExtendedEntityData::Civil(a) => a.label_group_record().map(|r| r.encoded()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap_or_else(|| panic!("{name}: the created label {handle_value:#x} did not re-read"));
            let nbits = source_bits.len();
            assert!(record.len() * 8 >= nbits, "{name} {handle_value:#x}: re-encode too short");
            for (i, want) in source_bits.iter().enumerate() {
                let got = (record[i / 8] >> (7 - (i % 8))) & 1;
                assert_eq!(got, *want, "{name} {handle_value:#x}: bit {i} of the rebuilt record");
            }
            rebuilt += 1;
        }
    }
    assert_eq!(rebuilt + refused, 103, "every corpus record must be seen");
    assert_eq!(refused, 0, "every corpus record must rebuild");
    println!("rebuilt {rebuilt} corpus records bit for bit, {refused} refusals");
}
