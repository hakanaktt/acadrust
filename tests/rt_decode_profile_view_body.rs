//! The profile view's typed class-body walk (`AECC_PROFILE_VIEW` `476F`,
//! `AeccDbGraphProfile`): the decode-model ruling of PR #1646. The four
//! captured delete records — the pipe pair's before and after, the
//! structure pair's before and after — all walk from the class body's
//! first bit: the graph-list count reads 5 before a deletion and 4 after
//! one, the tail closes on `bit_short` 607, and the walk ends exactly at
//! the class body's last bit. Skipped without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::path::PathBuf;

/// The profile view the four records share (same handle in every one).
const VIEW: u64 = 0x476F;

/// The captured records and the graph-list count each must arrive at.
const RECORDS: [(&str, i32); 4] = [
    ("ENTDEL_d9pipe_1.dwg", 5),
    ("ENTDEL_d9pipe_2.dwg", 4),
    ("ENTDEL_d9structure_1.dwg", 5),
    ("ENTDEL_d9structure_2.dwg", 4),
];

#[test]
fn the_profile_view_class_body_walks_to_its_graph_list_count() {
    let Some(cap) = std::env::var_os("ENTDEL_CAP_DIR").map(PathBuf::from) else {
        eprintln!("ENTDEL_CAP_DIR unset: the profile-view body walk is skipped");
        return;
    };
    for (name, want_count) in RECORDS {
        let doc = DwgReader::from_file(cap.join(name)).unwrap().read().unwrap();
        let EntityType::Extended(x) = doc.get_entity(Handle::new(VIEW)).expect("the view is in the record") else {
            panic!("{name}: the view is not an extended entity");
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            panic!("{name}: the view is not an application record");
        };
        let body = a.profile_view_body().unwrap_or_else(|| panic!("{name}: the view body does not walk"));
        let (_, _, end) = a.main_stream().expect("the record's class body");
        assert_eq!(body.head_at, 2661, "{name}: the head opens the class body");
        assert_eq!(body.head_word, -14504, "{name}: the head's 16-bit word");
        assert_eq!(body.version, 0x50, "{name}: the head's version byte");
        assert_eq!(body.body_at, 2711, "{name}: the body's first field");
        assert_eq!(body.graph_list_count, want_count, "{name}: the graph-list count");
        assert_eq!(body.count_at, 11094, "{name}: the count's position");
        assert_eq!(body.closing_word, 607, "{name}: the tail's closing word");
        assert_eq!(body.closing_word_at, 11162, "{name}: the closing word's position");
        assert_eq!(body.end_at, 11181, "{name}: the walk's end");
        assert_eq!(body.end_at, end, "{name}: the walk ends at the class body's end");
    }
}
