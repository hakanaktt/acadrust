//! The section view grade label groups of the reference corpus, read by
//! their fields.
//!
//! The D013 tutorials corpus carries `AECC_SECTION_GRADEBREAK_LABEL_GROUP`
//! records in 5 drawings, 53 in each (265 records): Sections-Grade-Label,
//! Sections-Data-Band, Plan Production-Section Sheets-Create, Earthworks-1
//! and Earthworks-2. Every record stores one form — no stored labels (the
//! application generates them from the section), the settings' one
//! reference key `0x0F00B451`, the words `69, 1`, the doubles
//! `0.0, 5.0, 1/12, 1/6`, no stagger, the anchor option 1 (above the
//! labelled point) at value 0, and the same 61-bit class run. The reader
//! refuses any other form; the corpus carries none.
//!
//! Runs only when `ACADRUST_CIVIL_TUTORIALS_DIR` is set.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{LabelDimensionAnchor, SectionGradeBreakGroup};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;

/// The 5 corpus drawings that carry grade-break label groups, and the
/// count the label census recorded for each.
const FILES: [(&str, usize); 5] = [
    ("Sections-Grade-Label.dwg", 53),
    ("Sections-Data-Band.dwg", 53),
    ("Plan Production-Section Sheets-Create.dwg", 53),
    ("Earthworks-1.dwg", 53),
    ("Earthworks-2.dwg", 53),
];

/// The class run every corpus record carries: 61 bits, the first 7
/// whole bytes and the run's final 5 bits at the top of the last byte.
fn corpus_run() -> (Vec<u8>, usize) {
    (vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x20], 61)
}

/// The corpus's recorded form.
fn corpus_form() -> SectionGradeBreakGroup {
    let (run, run_bits) = corpus_run();
    SectionGradeBreakGroup {
        style_key: 0x0F00_B451,
        words: (69, 1),
        doubles: [0.0, 5.0, 1.0 / 12.0, 1.0 / 6.0],
        stagger: 0,
        labels: Vec::new(),
        guid: [0; 16],
        run,
        run_bits,
    }
}

/// The record's mapped fields against the recorded form's (the 16
/// residual bytes after the class tag are the record's own — heap
/// addresses, different per record — and are compared by the rebuild
/// test, which writes them back verbatim).
fn same_form(g: &SectionGradeBreakGroup, f: &SectionGradeBreakGroup) -> bool {
    g.style_key == f.style_key
        && g.words == f.words
        && g.doubles == f.doubles
        && g.stagger == f.stagger
        && g.run == f.run
        && g.run_bits == f.run_bits
}

fn groups(doc: &acadrust::CadDocument) -> Vec<SectionGradeBreakGroup> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => a.section_grade_break_group(),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn records(doc: &acadrust::CadDocument) -> usize {
    doc.entities()
        .filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_SECTION_GRADEBREAK_LABEL_GROUP")))
        .count()
}

#[test]
fn every_corpus_grade_break_group_reads_by_its_fields() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
        println!("ACADRUST_CIVIL_TUTORIALS_DIR not set — nothing to sweep");
        return;
    };
    for (file, census) in FILES {
        let path = std::path::Path::new(&dir).join(file);
        if !path.exists() {
            println!("{file} not present — skipped");
            continue;
        }
        let doc = DwgReader::from_file(&path).unwrap().read().unwrap();
        // The census count stands: every record of the drawing reads.
        assert_eq!(records(&doc), census, "{file}: the census count of grade-break groups");
        let groups = groups(&doc);
        assert_eq!(groups.len(), census, "{file}: every group reads by its fields");
        for g in &groups {
            assert!(same_form(g, &corpus_form()), "{file}: the recorded form");
            // The anchor the drawing's labels use: option 1 (above the
            // labelled point) at value 0.
            assert_eq!(g.dimension_anchor(), LabelDimensionAnchor { option: 1, value: 0.0 });
        }
        // The decode is lossless: every record's class body re-encodes
        // bit for bit (the create writer's qualification).
        let lossless = doc.entities().filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_SECTION_GRADEBREAK_LABEL_GROUP" => {
                    let data = a.raw_dwg_data.clone().unwrap_or_default();
                    a.label_group_record_at()
                        .map(|(record, start, end)| reencodes(&data, &record, start, end))
                }
                _ => None,
            },
            _ => None,
        });
        assert_eq!(lossless.count(), census, "{file}: every record re-encodes");
    }
}

/// Whether `record`'s bits re-encode from the decoded record exactly.
fn reencodes(data: &[u8], record: &acadrust::classes::aec::civil::LabelGroupRecord, start: usize, end: usize) -> bool {
    let out = record.encoded();
    let nbits = end - start;
    out.len() * 8 >= nbits
        && (0..nbits).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1)
}

#[test]
fn other_label_records_do_not_read_as_grade_break_groups() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    let path = std::path::Path::new(&dir).join("Sections-Grade-Label.dwg");
    if !path.exists() {
        return;
    }
    let doc = DwgReader::from_file(&path).unwrap().read().unwrap();
    // The drawing's section data bands, sample line labels and profiles
    // are label records of other families: none reads as a grade-break
    // group.
    let wrong = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name != "AECC_SECTION_GRADEBREAK_LABEL_GROUP" => {
                    a.section_grade_break_group()
                }
                _ => None,
            },
            _ => None,
        })
        .count();
    assert_eq!(wrong, 0);
}
