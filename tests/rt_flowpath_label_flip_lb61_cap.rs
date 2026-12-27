//! The captured from-untouched flip (the labelcap1 capture's guarded
//! LB61_update stages, `LB61_update_1.dwg` → `LB61_update_2.dwg`, the
//! application's flip of the Annotate command's own untouched flow path
//! label `0x2031`): opening stage 1 and flipping `0x2031` through
//! [`flip_flow_path_label`](acadrust::classes::aec::civil::create::flip_flow_path_label)
//! writes the label's MAPPED parity equal to the application's stage-2
//! label BIT FOR BIT — the whole record (the label's first override
//! block born with words `(0, 0)`, no preview bits, RC 8, the flip
//! property alone `{id 6, set C0 0C, byte 1}`) and the reference stream
//! (the carried slots plus the block's two appended null slots, soft 0
//! then hard 0 — the same pair the fpud20 capture's block was born with
//! at its own creating stage, the P0 → P1 drag). The flip moves nothing
//! else in the model: every other architecture record carries stage 1's
//! bytes, and the AECC census is stage 2's.
//!
//! THE RESIDUE, named: the application's flip also re-anchors the
//! label — the stage pair rewrites the unmapped coordinate doubles of
//! the label's own raw (bytes 24..38, the two leading doubles, and
//! bytes 216..330, the anchor triples; same structure, low-mantissa
//! byte values only) — zones no reader of this crate maps and this
//! writer does not write; the crate carries stage 1's bytes there. The
//! rewrite rides the flip itself, not the application's save: the
//! corpus's void save pair (`LB34c3_create_1` → `_2`) preserves an
//! untouched label group's raw byte for byte. So the raw differs from
//! the application's exactly inside those two spans, and the record's
//! bytes (from byte 330 to the end) are identical. Closing the residue
//! means mapping the label's anchor zone first.
//!
//! THE NOISE FLOOR, named: between any two application saves of this
//! ladder exactly one object churns (`0xF90`, the application's own
//! save noise — the stage pairs prove it), so against stage 2 the
//! written model differs in that one record alone beyond the edited
//! label; the crate carries stage 1's bytes for it, as any crate write
//! must.
//!
//! The stage files' md5s are verified against the capture's
//! `MANIFEST.md5` before anything is compared, so the test fails
//! against an empty folder. Skipped without `LB61_CAP_DIR`; with
//! `LB61_CAP_OUT` the crate file is staged write-once as
//! `LB61_update_crate_flip.dwg` and re-read.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::flip_flow_path_label;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::security::md5;
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::collections::BTreeSet;
use std::path::PathBuf;

/// The flipped label and the save-noise object, the capture's own
/// handles.
const LABEL: u64 = 0x2031;
const NOISE: u64 = 0xF90;
const STAGE1: &str = "LB61_update_1.dwg";
const STAGE2: &str = "LB61_update_2.dwg";

fn md5_hex(b: &[u8]) -> String {
    md5(b).iter().map(|x| format!("{x:02x}")).collect()
}

fn aec_raw(doc: &CadDocument, handle: u64) -> Option<Vec<u8>> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone(),
            _ => None,
        },
        _ => None,
    }
}

/// The label's decoded record and reference stream.
fn decoded_of(doc: &CadDocument, handle: u64) -> (acadrust::classes::aec::civil::LabelGroupRecord, Vec<(u64, u8)>) {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => {
                let (record, _, _) = a.label_group_record_at().expect("the label decodes");
                (record, a.typed_handles())
            }
            _ => panic!("label {handle:X}: not an architecture record"),
        },
        _ => panic!("label {handle:X}: missing"),
    }
}

/// The whole-file AECC census lines ("CLASS HANDLE"), as the
/// application's census files carry them.
fn census_lines(doc: &CadDocument) -> BTreeSet<String> {
    doc.model_space_entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => Some(format!("{} {:X}", a.dxf_name, x.common.handle.value())),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

#[test]
fn the_captured_from_untouched_flip_rebuilds_the_application_s_label() {
    let Some(cap) = std::env::var_os("LB61_CAP_DIR").map(PathBuf::from) else {
        eprintln!("LB61_CAP_DIR unset: the captured from-untouched flip proof is skipped");
        return;
    };

    // The capture's stages, verified against the manifest before
    // anything is compared (an empty folder fails here).
    let manifest = std::fs::read_to_string(cap.join("MANIFEST.md5")).expect("the capture's manifest reads");
    for name in [STAGE1, STAGE2] {
        let got = md5_hex(&std::fs::read(cap.join(name)).expect("the stage reads"));
        assert!(
            manifest.lines().any(|l| l.ends_with(name) && l.starts_with(&got)),
            "{name}: md5 {got} is not the manifest's"
        );
    }

    let stage1 = DwgReader::from_file(cap.join(STAGE1)).unwrap().read().unwrap();
    let stage2 = DwgReader::from_file(cap.join(STAGE2)).unwrap().read().unwrap();

    // Stage 1's label is the untouched one; stage 2's is the flipped
    // one (one override, one RC-8 block, the flip property alone).
    let (before_record, _) = decoded_of(&stage1, LABEL);
    assert!(before_record.labels[0].overrides.is_empty(), "stage 1's label is untouched");
    let (after_record, after_refs) = decoded_of(&stage2, LABEL);
    assert_eq!(after_record.labels[0].overrides.len(), 1, "stage 2's label carries one override");
    let block = &after_record.labels[0].overrides[0].blocks[0];
    assert_eq!((block.words, block.bits, block.rc), ((0, 0), 0b00, 8), "the born block's words, bits and RC");
    assert_eq!(block.properties.len(), 1, "the born block carries one property");

    // The application's own edit through the writer.
    let mut doc = stage1.clone();
    flip_flow_path_label(&mut doc, Handle::new(LABEL), true).expect("the writer flips the untouched label");

    // THE TARGET: the written label's mapped parity equals the
    // application's stage-2 label bit for bit — the decoded record and
    // the reference stream.
    let (mine_record, mine_refs) = decoded_of(&doc, LABEL);
    assert_eq!(mine_record, after_record, "the written record");
    assert_eq!(mine_refs, after_refs, "the written reference stream");

    // THE RESIDUE, pinned to its bytes: the written raw differs from
    // the application's exactly inside the two unmapped anchor spans —
    // the flip's re-anchoring (see the module doc) — and is byte for
    // byte the application's everywhere else, record included.
    let mine_raw = aec_raw(&doc, LABEL).expect("the written label is in the model");
    let app_raw = aec_raw(&stage2, LABEL).expect("the flipped label is in stage 2");
    assert_eq!(mine_raw.len(), app_raw.len(), "the raws are of one length");
    assert_eq!(&mine_raw[0..16], &app_raw[0..16], "the header carries");
    assert_eq!(&mine_raw[41..216], &app_raw[41..216], "the zone between the anchors and the record carries");
    assert_eq!(&mine_raw[330..], &app_raw[330..], "the record's bytes to the end are the application's");
    assert_ne!(&mine_raw[16..41], &app_raw[16..41], "the leading anchor doubles are the flip's own rewrite");
    assert_ne!(&mine_raw[216..330], &app_raw[216..330], "the anchor triples are the flip's own rewrite");

    // The flip moved nothing else: every other architecture record
    // carries stage 1's bytes (crate-vs-crate), and the census is
    // stage 2's (the flip moves no census line).
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            let h = x.common.handle.value();
            if h == LABEL {
                continue;
            }
            let before = aec_raw(&stage1, h).unwrap_or_else(|| panic!("entity {h:X} vanished"));
            let mine = match &x.data {
                ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone(),
                _ => panic!("entity {h:X}: not an architecture record"),
            };
            assert_eq!(
                mine.unwrap_or_else(|| panic!("entity {h:X}: no stored record")),
                before,
                "entity {h:X}: the flip moved a record it must not"
            );
        }
    }
    assert_eq!(census_lines(&doc), census_lines(&stage2), "the census is stage 2's");

    // THE NOISE FLOOR: against stage 2 the written model differs in
    // exactly the application's one save-noise OBJECT beyond the
    // edited label — the arch entity records are all the
    // application's; the churn rides the arch objects (`0xF90`, 3224
    // bytes, the application's own save noise — the stage pairs prove
    // it), which the crate carries at stage 1's bytes, as any crate
    // write must.
    let mut aec_raws = |doc: &CadDocument| -> std::collections::BTreeMap<u64, Option<Vec<u8>>> {
        let mut m: std::collections::BTreeMap<u64, Option<Vec<u8>>> = doc
            .entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) => Some((x.common.handle.value(), a.raw_dwg_data.clone())),
                    _ => None,
                },
                _ => None,
            })
            .collect();
        for (h, o) in {
            let mut entries: Vec<_> = doc.objects.iter().collect();
            entries.sort_by_key(|(h, _)| h.value());
            entries
        } {
            if let acadrust::objects::ObjectType::Civil(a) = o {
                m.insert(h.value(), a.raw_dwg_data.clone());
            }
        }
        m
    };
    let mine_raws = aec_raws(&doc);
    let theirs_raws = aec_raws(&stage2);
    let mut differing = mine_raws
        .iter()
        .filter(|(h, v)| **h != LABEL && theirs_raws.get(h) != Some(*v))
        .map(|(h, _)| *h)
        .collect::<BTreeSet<u64>>();
    differing.extend(
        theirs_raws
            .iter()
            .filter(|(h, _)| **h != LABEL && !mine_raws.contains_key(h))
            .map(|(h, _)| *h),
    );
    assert_eq!(
        differing.into_iter().collect::<Vec<_>>(),
        vec![NOISE],
        "the only record the application's own save churns is 0x{NOISE:X}"
    );

    // The staged output: the crate file, write-once, re-read.
    if let Some(out) = std::env::var_os("LB61_CAP_OUT").map(PathBuf::from) {
        std::fs::create_dir_all(&out).expect("the staging folder is made");
        let path = out.join("LB61_update_crate_flip.dwg");
        assert!(!path.exists(), "the staged output exists — the staging is write-once");
        DwgWriter::write_to_file(&path, &doc).expect("the crate file is written");
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let staged_raw = aec_raw(&back, LABEL).expect("the staged file carries the label");
        assert_eq!(staged_raw.len(), app_raw.len(), "the staged raw is of one length");
        assert_eq!(&staged_raw[41..216], &app_raw[41..216], "the staged zone between the anchors and the record");
        assert_eq!(&staged_raw[330..], &app_raw[330..], "the staged record's bytes to the end are the application's");
        assert_ne!(&staged_raw[16..41], &app_raw[16..41], "the staged leading anchor doubles are the residue");
        assert_ne!(&staged_raw[216..330], &app_raw[216..330], "the staged anchor triples are the residue");
    }
}
