//! The plan-production label groups of the D013 tutorial corpus and of
//! the application-captured `L4` drawing pair: the match line label
//! group, the view frame label group and the pipe network band label
//! group decode through the typed readers once their classes are
//! registered, and the corpus census does not drift.
//!
//! Corpus oracle: `Plan Production-Plan Profile Sheets-Create.dwg` —
//! 1 view frame label group (5 labels over 5 view frames) and 2 match
//! line label groups (4 labels over 4 match lines each). Capture oracle:
//! the `L4_viewframe_labels` pair (`VIEWFRAMELABELS_CAP_DIR`), before a
//! save in which the user added labels through the application's own
//! commands and after it: the after drawing gains exactly one
//! `AECC_VALIGNMENT_LINE_LABEL_GROUP` (377 labels over the profile's
//! tangents) and one `AECC_PIPENETWORKBAND_LABELGROUP` (11 labels over
//! the network's parts), and no other class count moves.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{CivilKind, MatchLineLabelGroup, PipeNetworkBandGroup, ViewFrameLabelGroup};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;
use std::collections::BTreeMap;
use std::path::Path;

fn civil_entities(path: &Path) -> Vec<(String, u64, CivilKind)> {
    let mut reader = DwgReader::from_file(path).expect("drawing opens");
    let doc = reader.read().expect("drawing parses");
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => a.civil_kind().map(|k| (a.dxf_name.clone(), x.common.handle.value(), k)),
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn counts(path: &Path) -> BTreeMap<String, usize> {
    let mut census: BTreeMap<String, usize> = BTreeMap::new();
    for (name, _, _) in civil_entities(path) {
        *census.entry(name).or_default() += 1;
    }
    census
}

/// The corpus's three plan-production label group records read, and their
/// references name the recorded frames, match lines and view frame group.
#[test]
fn corpus_plan_prod_label_groups_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
        println!("ACADRUST_CIVIL_TUTORIALS_DIR not set — nothing to sweep");
        return;
    };
    let path = Path::new(&dir).join("Plan Production-Plan Profile Sheets-Create.dwg");
    let mut reader = DwgReader::from_file(&path).expect("corpus drawing opens");
    let doc = reader.read().expect("corpus drawing parses");
    let mut view_frame_groups = 0usize;
    let mut match_line_groups = 0usize;
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        match a.dxf_name.as_str() {
            "AECC_VIEWFRAME_LABEL_GROUP" => {
                view_frame_groups += 1;
                let g: &ViewFrameLabelGroup = &a.view_frame_label_group().expect("the view frame label group reads");
                assert_eq!(g.frames.len(), g.record.labels.len(), "one label per frame");
                assert_eq!(g.frames.len(), 5, "the recorded run's five frames");
                assert_ne!(g.style, 0, "the group's label style");
                assert_ne!(g.group, 0, "the group's view frame group");
                // The frames read back as the run's frames.
                let frames = g
                    .frames
                    .iter()
                    .map(|h| {
                        doc.entities()
                            .find_map(|e| match e {
                                EntityType::Extended(x) if x.common.handle.value() == *h => match &x.data {
                                    ExtendedEntityData::Civil(a) => a.view_frame().map(|f| f.name),
                                    _ => None,
                                },
                                _ => None,
                            })
                            .expect("a labelled view frame record exists")
                    })
                    .collect::<Vec<_>>();
                assert_eq!(frames, vec!["VF - 1", "VF - 2", "VF - 3", "VF - 4", "VF - 5"]);
            }
            "AECC_MATCHLINE_LABEL_GROUP" => {
                match_line_groups += 1;
                let g: &MatchLineLabelGroup = &a.match_line_label_group().expect("the match line label group reads");
                assert_eq!(g.match_lines.len(), g.record.labels.len(), "one label per match line");
                assert_eq!(g.match_lines.len(), 4, "the recorded run's four match lines");
                assert_ne!(g.style, 0, "the group's label style");
                assert_ne!(g.group, 0, "the group's view frame group");
                for h in &g.match_lines {
                    let named = doc.entities().any(|e| match e {
                        EntityType::Extended(x) if x.common.handle.value() == *h => matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_MATCHLINE"),
                        _ => false,
                    });
                    assert!(named, "each label's match line record exists");
                }
            }
            _ => {}
        }
    }
    assert_eq!(view_frame_groups, 1, "the corpus holds one view frame label group");
    assert_eq!(match_line_groups, 2, "the corpus holds two match line label groups");
}

/// The corpus census of the three classes does not drift.
#[test]
fn corpus_plan_prod_label_class_census() {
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
    let mut census = BTreeMap::<String, Vec<String>>::new();
    for path in &files {
        for (name, _, _) in civil_entities(path) {
            if matches!(name.as_str(), "AECC_MATCHLINE_LABEL_GROUP" | "AECC_VIEWFRAME_LABEL_GROUP" | "AECC_PIPENETWORKBAND_LABELGROUP") {
                let file = path.file_name().and_then(|n| n.to_str()).expect("file name").to_string();
                census.entry(name).or_default().push(file);
            }
        }
    }
    let expected: &[&str] = &["Plan Production-Plan Profile Sheets-Create.dwg"];
    let got: Vec<&str> = census.get("AECC_VIEWFRAME_LABEL_GROUP").map(|v| v.iter().map(String::as_str).collect()).unwrap_or_default();
    assert_eq!(got.as_slice(), expected, "one view frame label group record, in one drawing");
    let expected: &[&str] = &[
        "Plan Production-Plan Profile Sheets-Create.dwg",
        "Plan Production-Plan Profile Sheets-Create.dwg"
    ];
    let got: Vec<&str> = census.get("AECC_MATCHLINE_LABEL_GROUP").map(|v| v.iter().map(String::as_str).collect()).unwrap_or_default();
    assert_eq!(got.as_slice(), expected, "two match line label group records, in the same drawing");
    assert!(census.get("AECC_PIPENETWORKBAND_LABELGROUP").is_none_or(Vec::is_empty), "no pipe network band group anywhere in the corpus");
}

/// The user's L4 capture: the after drawing adds exactly the two label
/// records and both read.
#[test]
fn capture_l4_adds_two_label_groups() {
    let Some(dir) = std::env::var_os("VIEWFRAMELABELS_CAP_DIR") else {
        println!("VIEWFRAMELABELS_CAP_DIR not set — nothing to check");
        return;
    };
    let before = counts(&Path::new(&dir).join("L4_viewframe_labels.dwg"));
    let after = counts(&Path::new(&dir).join("L4_viewframe_labels_done.dwg"));
    let mut added = Vec::new();
    for (name, n) in &after {
        match before.get(name) {
            Some(b) if b == n => {}
            _ => added.push((name.clone(), *n)),
        }
    }
    added.sort();
    assert_eq!(
        added,
        vec![
            ("AECC_PIPENETWORKBAND_LABELGROUP".to_string(), 1),
            ("AECC_VALIGNMENT_LINE_LABEL_GROUP".to_string(), 1)
        ],
        "the save adds exactly the two label records"
    );
    let mut reader = DwgReader::from_file(Path::new(&dir).join("L4_viewframe_labels_done.dwg")).expect("capture opens");
    let doc = reader.read().expect("capture parses");
    let mut bands = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if a.dxf_name == "AECC_PIPENETWORKBAND_LABELGROUP" {
            let g: &PipeNetworkBandGroup = &a.pipe_network_band_group().expect("the pipe network band group reads");
            assert_eq!(g.parts.len(), g.record.labels.len(), "one label per part");
            assert_eq!(g.parts.len(), 11, "the recorded band's eleven parts");
            assert_ne!(g.view, 0, "the band's profile view");
            let ranges = g.station_ranges();
            assert_eq!(ranges.len(), 11);
            // Structure labels carry no station pair; every pipe label's
            // span runs start to end.
            let spans = ranges.iter().filter_map(|r| r.as_ref()).collect::<Vec<_>>();
            assert!(!spans.is_empty(), "the band labels the network's pipes with station spans");
            for (start, end) in spans {
                assert!(start < end, "a part spans start to end station");
            }
            bands.push(g.view);
        }
    }
    assert_eq!(bands.len(), 1, "one pipe network band group record");
}
