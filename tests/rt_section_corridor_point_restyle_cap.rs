//! The application's corridor point label group restyle — the labelcap1
//! capture (round 14) — reproduced by the crate's update writer.
//!
//! The capture: on `SCL_0.dwg` (Earthworks-1 baseline) the application
//! created the corridor point label group `0x2693`
//! (`SectionCorridorPointLabelGroup.Create`), added label style "LCAP36"
//! (`0x2696`, the section corridor point class's collection), and set
//! the group's `StyleId` `0x268F` → `0x2696` — the UPDATE pair of
//! LABEL_CRUD rows 36 and 59. The guarded stages (this file pins their
//! md5s; they also sit in the stages' own `MANIFEST.md5`):
//!
//! - `scl_u_restyle.dwg` — before the restyle (the group at `0x268F`,
//!   the style `0x2696` already in the drawing);
//! - `scl_u_restyle2.dwg` — after the restyle (the group at `0x2696`).
//!
//! The decode facts (lane labelwr1, `decode_out.txt`): both stages carry
//! the group record 529 bytes; the reference lists differ in the style
//! slot alone (`(0x268F, hard)` → `(0x2696, hard)`, the fourth of the
//! base five); the raw records differ in exactly one 2-byte run at
//! 524..526 — the handle stream's style entry; both records decode
//! losslessly through the shared grammar and re-encode bit for bit.
//!
//! The writer: `set_section_corridor_point_group_style`. The proof: the
//! writer replayed on the before-stage produces the application's
//! after-stage record byte for byte, and writing the old style over the
//! application's after-stage reproduces the before form — the fixed
//! point in both directions the capture allows. Refusals are proven.
//!
//! Runs only when `LWR1_CAP_DIR` is set (the stages folder holding the
//! labelcap1 captures; `probes/C-Temp-scratch/labelcap1`).
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetEntity;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::types::Handle;
use acadrust::{classes::aec::civil::set_section_corridor_point_group_style, CadDocument};

/// The stages, with their md5s as the stages' `MANIFEST.md5` records
/// them.
const STAGES: [(&str, &str); 2] = [
    ("scl_u_restyle.dwg", "4540548293db1a043072863c6c4c82fc"),
    ("scl_u_restyle2.dwg", "1b77bb8a3ad7ae715f3a10b67d812f79"),
];

/// The capture's handles: the group, the style it leaves, the style it
/// takes.
const GROUP: u64 = 0x2693;
const OLD_STYLE: u64 = 0x268F;
const NEW_STYLE: u64 = 0x2696;

/// MD5 (RFC 1321), inline: the crate carries no md5 dependency and this
/// file adds none. Verified against `md5sum`'s digests at first use
/// (the `rt_alignment_label_group_update_cap` precedent) — the house's
/// verified inline implementation (`rt_section_labels_app_saved_cap.rs`).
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

/// The stages folder, `None` when the gate is unset (the tests skip).
fn cap_dir() -> Option<std::path::PathBuf> {
    let dir = std::env::var_os("LWR1_CAP_DIR")?;
    let dir = std::path::PathBuf::from(dir);
    for (name, want) in STAGES {
        let p = dir.join(name);
        assert!(p.exists(), "the capture stage {name} is missing under {}", dir.display());
        let bytes = std::fs::read(&p).expect("the stage reads");
        assert_eq!(md5_hex(&bytes), want, "the stage {name}'s md5");
    }
    Some(dir)
}

fn stage(dir: &std::path::Path, name: &str) -> CadDocument {
    DwgReader::from_file(dir.join(name))
        .expect("the stage opens")
        .read()
        .expect("the stage reads")
}

/// The one corridor point label group of `doc`, with its raw record
/// bytes and its reference list.
fn the_group(doc: &CadDocument) -> (ToolsetEntity, Vec<u8>, Vec<(u64, u8)>) {
    let mut found = None;
    for e in doc.entities() {
        if let EntityType::Extended(x) = e {
            if let ExtendedEntityData::Civil(a) = &x.data {
                if a.dxf_name == "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP" {
                    assert!(found.is_none(), "one corridor point group per stage");
                    found = Some((a.clone(), a.raw_dwg_data.clone().expect("raw"), a.typed_handles()));
                }
            }
        }
    }
    found.expect("the stage's corridor point group")
}

#[test]
fn the_decode_facts_pin_the_style_slot() {
    let Some(dir) = cap_dir() else { return };
    let (gb, rawb, refsb) = the_group(&stage(&dir, "scl_u_restyle.dwg"));
    let (ga, rawa, refsa) = the_group(&stage(&dir, "scl_u_restyle2.dwg"));
    // The capture's handles.
    assert_eq!(gb.dxf_name, "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP");
    // The records: one length, exactly one 2-byte differing run at
    // 524..526 (the handle stream's style entry), the style slot the
    // only reference change.
    assert_eq!(rawb.len(), rawa.len());
    let mut runs = Vec::new();
    for i in 0..rawb.len() {
        if rawb[i] != rawa[i] {
            match runs.last_mut() {
                Some((_, e)) if *e == i => *e = i + 1,
                _ => runs.push((i, i + 1)),
            }
        }
    }
    assert_eq!(runs, vec![(524, 526)], "the raw records differ in one 2-byte run");
    assert_eq!(rawb[524], 0x47);
    assert_eq!(rawb[525], 0xA1);
    assert_eq!(rawa[524], 0x4B);
    assert_eq!(rawa[525], 0x21);
    // The references: the style slot (3) alone moves, a hard pointer
    // both sides.
    assert_eq!(refsb.len(), refsa.len());
    for (i, (b, a)) in refsb.iter().zip(&refsa).enumerate() {
        if i == 3 {
            assert_eq!((b.0, b.1, a.0, a.1), (OLD_STYLE, 5, NEW_STYLE, 5), "the style slot");
        } else {
            assert_eq!(b, a, "reference slot {i} carries");
        }
    }
    // Both records re-encode bit for bit (the writer's qualification).
    for (g, raw) in [(&gb, &rawb), (&ga, &rawa)] {
        let (record, start, end) = g.label_group_record_at().expect("the record decodes");
        let out = record.encoded();
        let nbits = end - start;
        assert!(out.len() * 8 >= nbits, "the re-encode covers the record");
        assert!(
            (0..nbits).all(|i| (out[i / 8] >> (7 - i % 8)) & 1
                == (raw[(start + i) / 8] >> (7 - (start + i) % 8)) & 1),
            "the record re-encodes bit for bit"
        );
    }
}

#[test]
fn the_restyle_writes_the_style_slot_and_carries_the_record() {
    let Some(dir) = cap_dir() else { return };
    let before = stage(&dir, "scl_u_restyle.dwg");
    let (_, rawa, refsa) = the_group(&stage(&dir, "scl_u_restyle2.dwg"));
    // The writer on the before-stage, to the application's new style.
    let mut work = before;
    set_section_corridor_point_group_style(&mut work, Handle::new(GROUP), Handle::new(NEW_STYLE))
        .expect("the restyle writes");
    let (_, raww, refsw) = the_group(&work);
    assert_eq!(refsw, refsa, "the written references are the application's");
    assert_eq!(raww, rawa, "the written record is the application's, byte for byte");
    // It survives a file round trip and reads back restyled.
    let path = std::env::temp_dir().join(format!("rt_lwr1_fwd_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &work).unwrap();
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    std::fs::remove_file(&path).unwrap();
    let (_, rawt, reft) = the_group(&back);
    assert_eq!(reft, refsa, "the round-tripped references");
    assert_eq!(rawt, rawa, "the round-tripped record is the application's, byte for byte");
    // The inverse direction: the old style over the application's
    // after-stage reproduces the before form.
    let after = stage(&dir, "scl_u_restyle2.dwg");
    let (_, rawb, refsb) = the_group(&stage(&dir, "scl_u_restyle.dwg"));
    let mut inv = after;
    set_section_corridor_point_group_style(&mut inv, Handle::new(GROUP), Handle::new(OLD_STYLE))
        .expect("the inverse restyle writes");
    let (_, rawi, refsi) = the_group(&inv);
    assert_eq!(refsi, refsb, "the inverse references are the before form");
    assert_eq!(rawi, rawb, "the inverse record is the before form, byte for byte");
}

#[test]
fn the_restyle_refuses_by_name() {
    let Some(dir) = cap_dir() else { return };
    let mut work = stage(&dir, "scl_u_restyle.dwg");
    // A handle that names no entity.
    let err = set_section_corridor_point_group_style(&mut work, Handle::new(0xDEAD), Handle::new(NEW_STYLE))
        .expect_err("an unknown group is refused");
    assert!(err.to_string().contains("not found"), "the refusal names it: {err}");
    // A style handle that names no arch object (the null slot 0 of the
    // record's own soft references is no label style).
    let err = set_section_corridor_point_group_style(&mut work, Handle::new(GROUP), Handle::new(0))
        .expect_err("a non-arch style is refused");
    assert!(err.to_string().contains("no label style object"), "the refusal names it: {err}");
    // A record of another class (the grade-break group 0x14BD of the
    // same stage) — only the corridor point class's restyle is proven.
    let gradebreak = work
        .entities()
        .find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a)
                    if a.dxf_name == "AECC_SECTION_GRADEBREAK_LABEL_GROUP" =>
                {
                    Some(x.common.handle)
                }
                _ => None,
            },
            _ => None,
        })
        .expect("the stage's grade-break group");
    let err = set_section_corridor_point_group_style(&mut work, gradebreak, Handle::new(NEW_STYLE))
        .expect_err("another class is refused");
    assert!(
        err.to_string().contains("not a section corridor point label group"),
        "the refusal names it: {err}"
    );
    // The refused calls changed nothing.
    let (_, raw, refs) = the_group(&work);
    let (_, raw0, refs0) = the_group(&stage(&dir, "scl_u_restyle.dwg"));
    assert_eq!(raw, raw0, "the refusals left the record");
    assert_eq!(refs, refs0, "the refusals left the references");
}

/// Stages the application leg's deliverable: the crate-restyled drawing
/// (the before-stage with the group at the application's new style),
/// written into `LWR1_STAGED_DIR` as `LWR1_cprestyle_crate.dwg`. The
/// leg opens this file in Civil 3D 2027 through the bridge and reads
/// the group's `StyleId` — the census must equal the application's own
/// after-census and the typed read must show `0x2696` "LCAP36".
#[test]
fn the_staged_restyle_file_is_written() {
    let Some(out) = std::env::var_os("LWR1_STAGED_DIR") else { return };
    let out = std::path::PathBuf::from(out);
    std::fs::create_dir_all(&out).expect("the staged dir is made");
    let Some(dir) = cap_dir() else { return };
    let mut work = stage(&dir, "scl_u_restyle.dwg");
    set_section_corridor_point_group_style(&mut work, Handle::new(GROUP), Handle::new(NEW_STYLE))
        .expect("the restyle writes");
    let path = out.join("LWR1_cprestyle_crate.dwg");
    DwgWriter::write_to_file(&path, &work).expect("the staged file writes");
    let bytes = std::fs::read(&path).expect("the staged file reads");
    println!("STAGED {} md5 {}", path.display(), md5_hex(&bytes));
    // It reads back restyled.
    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
    let (_, raw, refs) = the_group(&back);
    assert_eq!(refs[3], (NEW_STYLE, 5), "the staged group's style slot");
    assert_eq!(raw, raw_of(&stage(&dir, "scl_u_restyle2.dwg")), "the staged record is the application's");
}

fn raw_of(doc: &CadDocument) -> Vec<u8> {
    the_group(doc).1
}
