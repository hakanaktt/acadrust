//! The application's own saved section label groups — the s3fix14
//! lane's guarded stages — read and rebuilt by their fields.
//!
//! The appcheck3 P1/P2 stage drawings save `AECC_SECTION_OFFSET_LABEL_GROUP`
//! and `AECC_SECTION_GRADEBREAK_LABEL_GROUP` records that the
//! capture-form readers refused (the lane brief's S3 gap, the matrix's
//! LABEL_CRUD rows 32-C and 34-C): the offset groups store 13 labels
//! whose first and last carry a byte in the elevation's or grade's slot
//! key in the offset key's place, and the grade-break records store
//! five labels where the corpus's records store none. This file pins
//! the md5 of every stage it opens (the digests also sit in the
//! stages' own `MANIFEST.md5` files), asserts the typed reads, and
//! rebuilds the P1 offset group through the crate's writer: the
//! written record's class body equals the application's own, field for
//! field.
//!
//! Runs only when `S3FIX14_CAP_DIR` is set (the stages folder holding
//! `appcheck3/` and `sectionedit/`).
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetEntity;
use acadrust::classes::aec::civil::{
    add_alignment, add_sample_line, add_sample_line_group, add_section_offset_label_group, add_section_view,
    add_sections, add_tin_surface, ensure_civil, SectionGradeBreakGroup, SectionOffsetLabelGroup, SectionOffsetPosition,
};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::{DxfVersion, Handle, Vector2, Vector3};

/// The tests' surface engine (see `support/surface_engine.rs` and the
/// `civil_roundtrip_align` precedent): building the rebuild test's
/// section view needs one.
mod engine_support {
    pub use acadrust::classes::aec::civil::{GridNodes, MergeKeep, Overlay, SurfaceEngine, TinBoundaryType, TinCrossingElevation, TinDefinition, TinOperation, Triangulation};
    pub use acadrust::types::{Vector2, Vector3};
    pub mod engine {
        use super::*;
        include!("support/surface_engine.rs");
    }
}

/// The stages, with their md5s as the stages' `MANIFEST.md5` files
/// record them (`appcheck3/MANIFEST.md5`, `sectionedit/MANIFEST.md5`).
const STAGES: [(&str, &str); 3] = [
    ("appcheck3/P1_seclabels_1.dwg", "ee1d40dd9ee903b9ef606f3a6591cb25"),
    ("appcheck3/P2_seclabels_2.dwg", "630f7324b294ab9604a7fdb30f5eabb9"),
    ("sectionedit/SE_BASE.dwg", "d7aafe184b9a1bcec49256e4d340931e"),
];

/// MD5 (RFC 1321), inline: the crate carries no md5 dependency and this
/// file adds none. Verified against `md5sum`'s digests at first use
/// (the `rt_alignment_label_group_update_cap` precedent).
fn md5(bytes: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [
        7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5,
        9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10,
        15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21,
    ];
    const K: [u32; 64] = [
        0xd76a_a478,
        0xe8c7_b756,
        0x2420_70db,
        0xc1bd_ceee,
        0xf57c_0faf,
        0x4787_c62a,
        0xa830_4613,
        0xfd46_9501,
        0x6980_98d8,
        0x8b44_f7af,
        0xffff_5bb1,
        0x895c_d7be,
        0x6b90_1122,
        0xfd98_7193,
        0xa679_438e,
        0x49b4_0821,
        0xf61e_2562,
        0xc040_b340,
        0x265e_5a51,
        0xe9b6_c7aa,
        0xd62f_105d,
        0x0244_1453,
        0xd8a1_e681,
        0xe7d3_fbc8,
        0x21e1_cde6,
        0xc337_07d6,
        0xf4d5_0d87,
        0x455a_14ed,
        0xa9e3_e905,
        0xfcef_a3f8,
        0x676f_02d9,
        0x8d2a_4c8a,
        0xfffa_3942,
        0x8771_f681,
        0x6d9d_6122,
        0xfde5_380c,
        0xa4be_ea44,
        0x4bde_cfa9,
        0xf6bb_4b60,
        0xbebf_bc70,
        0x289b_7ec6,
        0xeaa1_27fa,
        0xd4ef_3085,
        0x0488_1d05,
        0xd9d4_d039,
        0xe6db_99e5,
        0x1fa2_7cf8,
        0xc4ac_5665,
        0xf429_2244,
        0x432a_ff97,
        0xab94_23a7,
        0xfc93_a039,
        0x655b_59c3,
        0x8f0c_cc92,
        0xffef_f47d,
        0x8584_5dd1,
        0x6fa8_7e4f,
        0xfe2c_e6e0,
        0xa301_4314,
        0x4e08_11a1,
        0xf753_7e82,
        0xbd3a_f235,
        0x2ad7_d2bb,
        0xeb86_d391,
    ];
    let bit_len = (bytes.len() as u64).wrapping_mul(8);
    let mut msg = Vec::with_capacity(bytes.len() + 72);
    msg.extend_from_slice(bytes);
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&bit_len.to_le_bytes());
    let (mut a0, mut b0, mut c0, mut d0) = (0x6745_2301u32, 0xefcd_ab89, 0x98ba_dcfe, 0x1032_5476);
    for chunk in msg.as_chunks::<64>().0 {
        let mut m = [0u32; 16];
        for (i, w) in m.iter_mut().enumerate() {
            *w = u32::from_le_bytes([
                chunk[4 * i],
                chunk[4 * i + 1],
                chunk[4 * i + 2],
                chunk[4 * i + 3],
            ]);
        }
        let (mut a, mut b, mut c, mut d) = (a0, b0, c0, d0);
        for i in 0..64 {
            let (f, g): (u32, usize) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let f = f.wrapping_add(a).wrapping_add(K[i]).wrapping_add(m[g]);
            a = d;
            d = c;
            c = b;
            b = b.wrapping_add(f.rotate_left(S[i]));
        }
        a0 = a0.wrapping_add(a);
        b0 = b0.wrapping_add(b);
        c0 = c0.wrapping_add(c);
        d0 = d0.wrapping_add(d);
    }
    let mut out = [0u8; 16];
    out[0..4].copy_from_slice(&a0.to_le_bytes());
    out[4..8].copy_from_slice(&b0.to_le_bytes());
    out[8..12].copy_from_slice(&c0.to_le_bytes());
    out[12..16].copy_from_slice(&d0.to_le_bytes());
    out
}

/// The digest as the recorded stages spell it (lowercase hex).
fn md5_hex(bytes: &[u8]) -> String {
    md5(bytes).iter().map(|b| format!("{b:02x}")).collect()
}

/// The stage under `S3FIX14_CAP_DIR`, opened after its md5 matched the
/// recorded digest; `None` without the gate.
fn stage(rel: &str) -> Option<acadrust::CadDocument> {
    let dir = std::env::var_os("S3FIX14_CAP_DIR").map(std::path::PathBuf::from)?;
    let path = dir.join(rel);
    let bytes = std::fs::read(&path).unwrap_or_else(|e| panic!("{rel}: {e}"));
    let want = STAGES
        .iter()
        .find(|(r, _)| *r == rel)
        .map(|(_, d)| *d)
        .unwrap_or_else(|| panic!("{rel}: not one of the recorded stages"));
    assert_eq!(
        md5_hex(&bytes),
        want,
        "{rel}: the stage's md5 differs from the recorded digest — the stage is the oracle"
    );
    Some(DwgReader::from_file(&path).unwrap().read().unwrap())
}

/// The arch entities of `doc` of one dxf name.
fn aec_of<'a>(doc: &'a acadrust::CadDocument, dxf: &str) -> Vec<&'a ToolsetEntity> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == dxf => Some(a),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

/// The one arch entity of `doc` of one dxf name.
fn the_one(doc: &acadrust::CadDocument, dxf: &str) -> ToolsetEntity {
    let mut v = aec_of(doc, dxf);
    assert_eq!(v.len(), 1, "{dxf}: one record in the stage");
    v.swap_remove(0).clone()
}

/// A drawing with one section view of one sampled line: the
/// alignment, the group, the line, the surface, the section, the view
/// — and their handles.
fn with_view(tag: &str) -> (acadrust::CadDocument, Handle, Handle) {
    acadrust::classes::aec::civil::set_surface_engine(&engine_support::engine::TEST_ENGINE);
    let v = Vector2::new;
    let mut doc = acadrust::CadDocument::new();
    doc.version = DxfVersion::AC1032;
    ensure_civil(&mut doc).unwrap();
    let al = add_alignment(&mut doc, &format!("AL-{tag}"), &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
    let g = add_sample_line_group(&mut doc, al, &format!("SLG-{tag}"), None).unwrap();
    let line = add_sample_line(&mut doc, g, &format!("SL-{tag}"), 20.0, 10.0, 10.0, None).unwrap();
    let p = |x: f64, y: f64| Vector3::new(x, y, 10.0);
    let surface =
        add_tin_surface(&mut doc, &format!("S-{tag}"), &[p(-10.0, -40.0), p(110.0, -40.0), p(110.0, 40.0)], None)
            .unwrap();
    let sections = add_sections(&mut doc, g, surface).unwrap();
    let view = add_section_view(&mut doc, line, &format!("SV-{tag}"), v(500.0, 0.0), None).unwrap();
    (doc, sections[0], view)
}

/// Every stage opens and its md5 matches the recorded digest (the
/// digest check rides every `stage` open; this test pins all three).
/// Without the gate the run returns early, ok.
#[test]
fn the_stages_md5s_match_the_recorded_digests() {
    for (rel, _) in STAGES {
        if stage(rel).is_none() {
            return;
        }
    }
}

/// The application's own saved offset label groups read with their
/// slot labels: the first label rides the elevation's slot (a byte) in
/// the offset key's place, the last rides the grade's slot, the eleven
/// between store the offset key (the offsets -125 to 125 in steps of
/// 25), and every label carries the byte key 0 and the second double
/// key 25. These are the records the capture-form reader returned
/// `None` on (the lane brief's S3 gap, row 32-C).
#[test]
fn the_app_saved_offset_groups_read_with_their_slot_labels() {
    for rel in ["appcheck3/P1_seclabels_1.dwg", "appcheck3/P2_seclabels_2.dwg"] {
        let Some(doc) = stage(rel) else { return };
        let a = the_one(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP");
        let g = a.section_offset_label_group().unwrap_or_else(|| panic!("{rel}: the app-saved record decodes"));
        assert_eq!(g.settings.style_key, 0x0F00_B44F, "{rel}");
        assert_eq!(g.settings.words, (69, 1), "{rel}");
        assert_eq!(g.settings.doubles, [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0], "{rel}");
        assert_eq!(g.settings.stagger, 0, "{rel}");
        assert_eq!(g.guid, [0; 16], "{rel}");
        assert_eq!(g.run.len(), 16, "{rel}");
        assert_eq!(g.run_bits, 127, "{rel}");
        assert_eq!(g.labels.len(), 13, "{rel}");
        assert_eq!(g.labels[0].position, SectionOffsetPosition::Elevation(1), "{rel}'s first label");
        assert_eq!(g.labels[12].position, SectionOffsetPosition::Grade(1), "{rel}'s last label");
        let mut offsets: Vec<f64> = Vec::new();
        for (n, l) in g.labels.iter().enumerate() {
            match l.position {
                SectionOffsetPosition::Offset(d) => offsets.push(d),
                SectionOffsetPosition::Elevation(b) | SectionOffsetPosition::Grade(b) => {
                    assert_eq!(b, 1, "{rel} label {n}'s slot byte");
                    assert!(n == 0 || n == 12, "{rel} label {n} carries no slot key");
                }
            }
            assert_eq!(l.unknown_byte, 0, "{rel} label {n}'s byte key");
            assert_eq!(l.unknown_double, 25.0, "{rel} label {n}'s second double key");
            assert_eq!(l.ids, [0x0202_C012, 0x0302_C108, 0x0302_C109, 0x1A02_C10F], "{rel} label {n}'s id list");
        }
        offsets.sort_by(|a, b| a.partial_cmp(b).unwrap());
        assert_eq!(
            offsets,
            [-125.0, -100.0, -75.0, -50.0, -25.0, 0.0, 25.0, 50.0, 75.0, 100.0, 125.0],
            "{rel}'s stored offsets"
        );
    }
}

/// The application's own saved grade-break records read with their
/// stored labels: beside the 53 corpus-form records (no stored labels,
/// the settings' weeding double 5.0), each stage holds the one
/// app-saved record — five labels of the one form (longs 5, 9, 10, 5,
/// 0; byte 0), the weeding double 100.0, the corpus's 61-bit class
/// run. The app-saved records are the ones the reader refused (the
/// lane brief's S3 gap, row 34-C).
#[test]
fn the_app_saved_grade_break_groups_read_with_their_stored_labels() {
    for rel in ["appcheck3/P1_seclabels_1.dwg", "appcheck3/P2_seclabels_2.dwg"] {
        let Some(doc) = stage(rel) else { return };
        let mut saved: Vec<SectionGradeBreakGroup> = Vec::new();
        let mut corpus = 0;
        for a in aec_of(&doc, "AECC_SECTION_GRADEBREAK_LABEL_GROUP") {
            let g = a
                .section_grade_break_group()
                .unwrap_or_else(|| panic!("{rel}: every grade-break record of the stage decodes"));
            if g.labels.is_empty() {
                corpus += 1;
            } else {
                saved.push(g);
            }
        }
        assert_eq!(corpus, 53, "{rel}'s corpus-form records");
        assert_eq!(saved.len(), 1, "{rel}'s one app-saved record");
        let g = &saved[0];
        assert_eq!(g.style_key, 0x0F00_B451, "{rel}");
        assert_eq!(g.words, (69, 1), "{rel}");
        assert_eq!(g.doubles, [0.0, 100.0, 1.0 / 12.0, 1.0 / 6.0], "{rel}");
        assert_eq!(g.stagger, 0, "{rel}");
        assert_eq!(g.guid, [0; 16], "{rel}");
        assert_eq!(g.run.len(), 8, "{rel}");
        assert_eq!(g.run_bits, 61, "{rel}");
        let longs: Vec<i32> = g.labels.iter().map(|l| l.unknown_long).collect();
        assert_eq!(longs, [5, 9, 10, 5, 0], "{rel}'s stored labels");
        assert!(
            g.labels.iter().all(|l| l.unknown_byte == 0),
            "{rel}'s stored labels' byte keys"
        );
    }
}

/// The control stage still reads as it did: SE_BASE's offset groups —
/// one with five stored offsets (the capture form, no slot labels) and
/// one with none — and the offset class does not read as a grade-break
/// group (the routing).
#[test]
fn the_control_stage_offset_group_still_reads() {
    let Some(doc) = stage("sectionedit/SE_BASE.dwg") else { return };
    let mut groups: Vec<SectionOffsetLabelGroup> = Vec::new();
    for a in aec_of(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP") {
        groups.push(a.section_offset_label_group().expect("the control stage's record decodes"));
    }
    assert_eq!(groups.len(), 2, "SE_BASE's offset groups");
    let filled = groups.iter().find(|g| g.labels.len() == 5).expect("the five-label control group");
    assert_eq!(filled.settings.style_key, 0x0F00_B44F);
    assert_eq!(filled.settings.doubles, [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
    assert!(filled.labels.iter().all(|l| matches!(l.position, SectionOffsetPosition::Offset(_))));
    let mut offsets: Vec<f64> = filled
        .labels
        .iter()
        .map(|l| match &l.position {
            SectionOffsetPosition::Offset(d) => *d,
            other => panic!("the control's labels all store the offset key: {other:?}"),
        })
        .collect();
    offsets.sort_by(|a, b| a.partial_cmp(b).unwrap());
    assert_eq!(offsets, [-113.5258327403292, -100.0, 0.0, 100.0, 130.1200426095031]);
    for l in &filled.labels {
        assert_eq!(l.unknown_double, 100.0, "the control's second double key");
    }
    assert_eq!(groups.iter().find(|g| g.labels.is_empty()).map(|g| g.settings.doubles[0]), Some(0.125), "the empty control group reads too");
    for a in aec_of(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP") {
        assert_eq!(a.section_grade_break_group(), None, "the offset class does not read as a grade-break group");
    }
}

/// The application's own P1 offset group rebuilds through the crate's
/// writer: the written record's class body — header, the 13 labels
/// with their slot keys, the settings, the residual run — equals the
/// application's own field for field (the references, which hold this
/// drawing's handles instead of the stage's, are not part of the class
/// body). This is row 32-C's create, proved on the app-saved stage.
#[test]
fn the_app_saved_offset_group_rebuilds_field_for_field() {
    let Some(doc) = stage("appcheck3/P1_seclabels_1.dwg") else { return };
    let source = the_one(&doc, "AECC_SECTION_OFFSET_LABEL_GROUP");
    let group = source.section_offset_label_group().expect("the app-saved group decodes");
    let (source_record, _, _) = source.label_group_record_at().expect("the source record decodes");
    let (mut work, section, view) = with_view("APP32");
    let style = Handle::new(0x1999);
    let h = add_section_offset_label_group(&mut work, view, section, style, None, &group)
        .unwrap_or_else(|e| panic!("the app-saved group writes: {e}"));
    assert_eq!(group.labels.len(), 13, "the written record's label count");
    // The references: the leading five, then a (section hard, view
    // soft) pair per stored label.
    let refs: Vec<(u64, u8)> = {
        match work.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.typed_handles().iter().map(|r| (r.0, r.1)).collect(),
                _ => panic!("not arch"),
            },
            _ => panic!("the written entity is missing"),
        }
    };
    let mut expected = vec![(0, 4), (0, 4), (section.value(), 4), (style.value(), 5), (view.value(), 4)];
    for _ in 0..group.labels.len() {
        expected.push((section.value(), 5));
        expected.push((view.value(), 4));
    }
    assert_eq!(refs, expected, "the written record's reference slots");
    // It survives a file round trip and reads back by its fields.
    let path = std::env::temp_dir().join(format!("rt_s3fix14_app32_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &work).unwrap();
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    std::fs::remove_file(&path).unwrap();
    let written = match back.get_entity(h) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.clone(),
            _ => panic!("not arch"),
        },
        _ => panic!("the written entity is missing"),
    };
    assert_eq!(written.section_offset_label_group().unwrap(), group, "the written group reads back");
    // And the written class body equals the application's own.
    let (written_record, _, _) = written.label_group_record_at().expect("the written record decodes");
    assert_eq!(written_record, source_record, "the written class body equals the application's own");
}
