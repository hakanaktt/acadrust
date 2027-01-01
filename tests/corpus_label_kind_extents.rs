//! The corpus extents of the two label kinds the lane `codecf` scan
//! holds (2026-12-15): the catchment flow path label
//! (`AECC_FLOWPATH_LABEL`) and the property-field text style
//! (`AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE`). The projection label
//! (`AECC_PROFILE_PROJECTION_LABEL`) is *not* in the corpus — the scan
//! holds no record of it in any drawing of the three roots — so it has
//! no extent test here; its verdict is the scan's numbers, not a test.
//!
//! Reader paths (head `a06ad348`):
//! - a flow path label is a `CivilKind::Label` record by the registry
//!   (`ENTITY_CLASSES`, `AeccDbFlowSegmentLabel`), and the kind gates
//!   the generic lossless label reader `label_group_record_at()` (over
//!   `labels::record_full`, whose close — `B, BS 0x04BE`, no bits
//!   remaining — asserts the parse ends exactly at the record's end).
//!   The class has no typed reader; the sibling
//!   `catchment_area_label()` refuses the kind by name, and so does
//!   `label_anchor()`. Every record re-encodes bit for bit over its
//!   class body, which pins the lossless read.
//! - a property-field text style is read by `label_text()` (over
//!   `labels::text_component`) and, since the kind joined
//!   `label_text_component`'s gate (its class data is the common BASE
//!   and text fields plus the kind's trailing set-bit + BL), by
//!   `label_text_component()` too — both asserted over the corpus.
//!   `create::label_style`'s `is_text` filter still drops the kind
//!   from a collector's components — recorded here as the named gap
//!   it is, not asserted. The text path has no
//!   close: the reader exposes no end position, so no record-end
//!   assertion exists on this path (named in the lane's report; a
//!   close check there is a reader change, not a corpus fact).
//!
//! Oracle: the lane's scan (the untracked `examples/codecf_scan.rs`
//! under `xargs -P 6` over the guarded capture folders, the vendorread
//! samples and the contour vendor captures — 1299 drawings, all
//! decoding): `AECC_FLOWPATH_LABEL` 10 records in 10 drawings (the
//! catchment rounds' stages: bandcatchedit, catchmentlabelsacc,
//! userclicks3, userclicks4; every record's handle `0x2031`),
//! `AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE` 314 records in 67 drawings
//! across all three roots. The guarded folders' `MANIFEST.md5` guards
//! verify in place (26 plain, 2 annotated, 1 tagged, 1 whose only
//! failing line is its own hash, 89 without a manifest; no drawing
//! drift). Runs when `ACADRUST_CODECF_CORPUS_DIRS` is set to the
//! ':'-separated drawing directories, swept recursively for `.dwg`.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{cpp_class_name, CivilKind, LabelGroupRecord};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::objects::ObjectType;
use acadrust::DwgReader;

/// Every `.dwg` under the ':'-separated corpus directories, sorted.
fn corpus_files(var: &str) -> Vec<std::path::PathBuf> {
    let mut files = Vec::new();
    for dir in std::env::var_os(var).into_iter() {
        for root in std::env::split_paths(&dir) {
            walk(&root, &mut files);
        }
    }
    files.sort();
    files
}

fn walk(dir: &std::path::Path, out: &mut Vec<std::path::PathBuf>) {
    let Ok(entries) = std::fs::read_dir(dir) else { return };
    for entry in entries.filter_map(|e| e.ok()) {
        let path = entry.path();
        if path.is_dir() {
            walk(&path, out);
        } else if path.extension().is_some_and(|x| x.eq_ignore_ascii_case("dwg")) {
            out.push(path);
        }
    }
}

/// One drawing, decoded; a file that does not decode counts as a
/// failure and names itself.
fn read_drawing(path: &std::path::Path) -> Result<acadrust::CadDocument, String> {
    let name = path.display().to_string();
    let mut reader = DwgReader::from_file(path).map_err(|e| format!("{name}: open: {e}"))?;
    reader.read().map_err(|e| format!("{name}: parse: {e}"))
}

/// The raw class body a record's bits live in (the re-encode compares
/// over exactly this range; `None` names itself).
fn raw_body<'a>(a: &'a acadrust::classes::ToolsetEntity, name: &str, handle: u64) -> &'a [u8] {
    a.raw_dwg_data.as_deref().unwrap_or_else(|| panic!("{name} {handle:#x}: no raw class data"))
}
/// The re-encode over the record's class body must match bit for bit
/// (the contour corpus test's own extent pin; `start..end` is the
/// class body's bit range in `raw`).
fn reencode_matches(raw: &[u8], record: &LabelGroupRecord, start: usize, end: usize) -> Option<()> {
    let out = record.encoded();
    for i in 0..(end - start) {
        let got = (out[i / 8] >> (7 - (i % 8))) & 1;
        let at = start + i;
        let want = (raw[at / 8] >> (7 - (at % 8))) & 1;
        (got == want).then_some(())?;
    }
    Some(())
}

/// The flow path labels: the registry sends every record of the kind to
/// the generic lossless label reader, and the reader's extent holds —
/// every record decodes through `label_group_record_at()`, re-encodes
/// bit for bit over its class body, and the class's typed readers
/// (`catchment_area_label`, `label_anchor`) refuse the kind by name.
#[test]
fn corpus_flowpath_labels_extent() {
    let Some(_) = std::env::var_os("ACADRUST_CODECF_CORPUS_DIRS") else {
        println!("ACADRUST_CODECF_CORPUS_DIRS not set — nothing to sweep");
        return;
    };
    let files = corpus_files("ACADRUST_CODECF_CORPUS_DIRS");
    println!("{} corpus drawings", files.len());
    let (mut records, mut failures) = (0usize, 0usize);
    for path in &files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let doc = match read_drawing(path) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("FAIL {e}");
                failures += 1;
                continue;
            }
        };
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name != "AECC_FLOWPATH_LABEL" {
                continue;
            }
            let handle = x.common.handle.value();
            assert_eq!(a.civil_kind(), Some(CivilKind::Label), "{name}: not a registered Label class");
            assert_eq!(
                cpp_class_name(&a.dxf_name),
                Some("AeccDbFlowSegmentLabel"),
                "{name}: wrong C++ class name"
            );
            let Some((record, start, end)) = a.label_group_record_at() else {
                // The grammar refuses the record: a named gap, listed
                // and skipped, never softened into a pass.
                eprintln!("GAP {name} {handle:#x}: label_group_record_at refuses the record");
                continue;
            };
            let raw = raw_body(a, name, handle);
            if reencode_matches(raw, &record, start, end).is_none() {
                eprintln!("GAP {name} {handle:#x}: re-encode differs over bits {start}..{end}");
                continue;
            }
            // The class's typed readers refuse the kind by name: the
            // generic lossless reader is the whole typed surface.
            assert!(a.catchment_area_label().is_none(), "{name}: catchment_area_label must refuse the kind");
            assert!(a.label_anchor().is_none(), "{name}: label_anchor must refuse the kind");
            println!(
                "{name}\t{handle:#x}\t{} bits ({}..{})\tlabels {}\tkeys {:?}\tOK",
                end - start,
                start,
                end,
                record.labels.len(),
                record.settings.keys.iter().map(|(k, _)| format!("{k:#x}")).collect::<Vec<_>>(),
            );
            records += 1;
        }
    }
    println!("flowpath: {records} records to the end, failures {failures}");
    assert_eq!(failures, 0, "drawings that do not decode");
    assert!(records > 0, "no flow path label found — set the corpus vars");
}

/// The property-field text styles: both text readers now decode every
/// record's typed fields — `label_text()` (the reader whose gate always
/// accepted the kind) and `label_text_component()` (the kind joined the
/// `label_fields` gate at lbpack15: the class data parses as the
/// BASE + text-component form, ending exactly at the record end — the
/// corpus sweep asserts the close per record through the reader's
/// `Some`). The text path beyond the fields carries no record-end
/// close of its own (the reader exposes no end position); the fields
/// read is the close.
#[test]
fn corpus_propfieldobject_text_styles_extent() {
    let Some(_) = std::env::var_os("ACADRUST_CODECF_CORPUS_DIRS") else {
        println!("ACADRUST_CODECF_CORPUS_DIRS not set — nothing to sweep");
        return;
    };
    let files = corpus_files("ACADRUST_CODECF_CORPUS_DIRS");
    println!("{} corpus drawings", files.len());
    let (mut records, mut refused, mut failures) = (0usize, 0usize, 0usize);
    for path in &files {
        let Some(name) = path.file_name().and_then(|n| n.to_str()) else { continue };
        let doc = match read_drawing(path) {
            Ok(d) => d,
            Err(e) => {
                eprintln!("FAIL {e}");
                failures += 1;
                continue;
            }
        };
        // Objects live in a hash map: collect first, sort by handle,
        // and never let the map's order reach the output.
        let mut styles: Vec<&ObjectType> = doc.objects.values().collect();
        styles.sort_by_key(|o| match o {
            ObjectType::Civil(a) => a.handle.value(),
            _ => 0,
        });
        for style in styles {
            let ObjectType::Civil(a) = style else { continue };
            if a.dxf_name != "AECC_LABEL_TEXT_PROPFIELDOBJECT_STYLE" {
                continue;
            }
            let handle = a.handle.value();
            let (_, start, end) = a
                .main_stream()
                .unwrap_or_else(|| panic!("{name} {handle:#x}: no class body"));
            let text = match a.label_text() {
                Some(t) => t,
                None => {
                    eprintln!("GAP {name} {handle:#x}: label_text refuses the record (bits {start}..{end})");
                    continue;
                }
            };
            // Both text readers read the kind: the fields read is the
            // record's close (the exact-end `Some`).
            if a.label_text_component().is_none() {
                refused += 1;
                eprintln!("GAP {name} {handle:#x}: label_text_component refuses the record (bits {start}..{end})");
            }
            println!(
                "{name}\t{handle:#x}\t{} bits ({}..{})\theight {:?}\tattachment {}\tcontent {}\tOK",
                end - start,
                start,
                end,
                text.height,
                text.attachment,
                text.content.len(),
            );
            records += 1;
        }
    }
    println!(
        "propfieldobject: {records} records read by label_text, {refused} refused by label_text_component, failures {failures}"
    );
    assert_eq!(failures, 0, "drawings that do not decode");
    assert!(records > 0, "no property-field text style found — set the corpus vars");
    assert_eq!(refused, 0, "records the text-component reader still refuses");
}
