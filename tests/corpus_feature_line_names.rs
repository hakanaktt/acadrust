//! The corpus sweep of the feature-line name grammar: every
//! `AECC_FEATURE_LINE` record of the D013 corpus carries one text form —
//! the schema's class name, then two reserved texts the corpus keeps
//! empty, then the name — and [`ToolsetEntity::feature_line_name`]
//! reads every record (the 25 the application left unnamed read
//! `("", "")`, never a missed slot).
//!
//! Oracle: the Civil Tutorials Drawings corpus (D013) — all 30 feature
//! lines across its eight carrier drawings (Grading-3/3A/4/5/6/7/8,
//! Assembly-3a). Runs when `ACADRUST_CIVIL_TUTORIALS_DIR` is set.
#![cfg(feature = "civil")]

use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;
use std::collections::BTreeMap;

#[test]
fn corpus_feature_line_names_decode() {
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
    let mut per_file: BTreeMap<String, usize> = BTreeMap::new();
    let mut names: Vec<String> = Vec::new();
    let mut failures = 0usize;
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
        let doc = match reader.read_with_stats() {
            Ok(d) => d.document,
            Err(e) => {
                eprintln!("FAIL {name}: parse: {e}");
                failures += 1;
                continue;
            }
        };
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name != "AECC_FEATURE_LINE" {
                continue;
            }
            let at = |what: &str| -> String {
                format!("{name} {} {:#x}: {what}", a.dxf_name, x.common.handle.value())
            };
            // The one text form the corpus keeps: the class name, two
            // reserved texts (the description and a created-by slot the
            // application leaves empty here), the name. Four strings,
            // nothing else — the stream is read to its end.
            let strings = a.decode().strings;
            assert_eq!(strings.len(), 4, "{}: unexpected text stream", at("form"));
            assert_eq!(strings[0], "AeccImpFeatureLine", "{}: class-name head", at("form"));
            assert!(strings[1].is_empty() && strings[2].is_empty(), "{}: reserved texts", at("form"));
            let Some((read_name, description)) = a.feature_line_name() else {
                panic!("{}", at("the name read fails"));
            };
            assert_eq!(read_name, strings[3], "{}: name is the fourth slot", at("form"));
            assert!(description.is_empty(), "{}: description", at("form"));
            *per_file.entry(name.trim_end_matches(".dwg").to_string()).or_default() += 1;
            if !read_name.is_empty() {
                names.push(read_name);
            }
        }
    }
    let total: usize = per_file.values().sum();
    println!("swept: {total} feature lines across {} files, named {}, failures {failures}", per_file.len(), names.len());
    // The recorded census (the 2027 corpus install): 30 records in 8
    // carriers; 5 named, 25 genuinely unnamed.
    let expected: [(&str, usize); 8] =
        [("Assembly-3a", 1), ("Grading-3", 3), ("Grading-3A", 14), ("Grading-4", 2), ("Grading-5", 2), ("Grading-6", 1), ("Grading-7", 3), ("Grading-8", 4)];
    for (file, count) in expected {
        assert_eq!(per_file.get(file), Some(&count), "{file}: census drift");
    }
    assert_eq!(per_file.len(), 8, "the carriers must not drift");
    names.sort();
    assert_eq!(
        names,
        ["ABC 1", "ABC 1", "ABC 2", "ABC 2", "CDEF 1", "Existing Road EOP"],
        "the named records must not drift"
    );
    assert_eq!(failures, 0, "every corpus file must open and parse");
}
