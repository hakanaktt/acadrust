//! Where a surface contour group keeps its label styles: the object's
//! handle stream. The restyle capture (group A: the major style swaps
//! `0x25C7` "Proposed Major Labels" for `0x25C9` "Existing Major
//! Labels", the minor labels switch off) leaves the class body's
//! content untouched and the style objects untouched; the only change
//! outside the preview picture is the handle stream's first style
//! slot. The minor visibility appears nowhere in the object.
//!
//! Oracle: `probes/C-Temp-scratch/mcpwshed` `P1_contour_1.dwg` /
//! `P2_contour_2.dwg`, group A (14 labels). Runs when
//! `ACADRUST_CONTOUR_CAP_DIR` is set.
#![cfg(feature = "civil")]

use acadrust::classes::ToolsetEntity;
use acadrust::entities::{EntityCommon, EntityType, ExtendedEntityData};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader};

/// Group A's handle, pinned by the capture census (`contour.txt`:
/// `P1 createdA h=742D`, `P2 groupA h=742D`). The files carry several
/// 14-label groups with record content identical to group A's, so the
/// content alone does not identify it — the handle does.
const GROUP_A: u64 = 0x742D;

/// Group A of the file, with its document.
fn group_of(
    dir: &std::path::Path,
    file: &str,
) -> (CadDocument, ToolsetEntity, EntityCommon, Vec<(u64, u8)>) {
    let mut reader = DwgReader::from_file(dir.join(file)).expect("capture drawing opens");
    let doc = reader.read().expect("capture drawing parses");
    /// The group's entity, its common part and its references as
    /// `(handle, flag)` pairs.
    type Group = (ToolsetEntity, EntityCommon, Vec<(u64, u8)>);
    let mut found: Option<Group> = None;
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else {
            continue;
        };
        if a.dxf_name == "AECC_SURFACE_CONTOUR_LABEL_GROUP" && x.common.handle.value() == GROUP_A {
            assert!(a.decode().is_entity, "{file}: group A is an entity");
            assert!(
                a.label_group_record_at()
                    .is_some_and(|(r, _, _)| r.labels.len() == 14),
                "{file}: group A carries 14 labels"
            );
            found = Some((a.clone(), x.common.clone(), a.typed_handles()));
            break;
        }
    }
    let (a, common, handles) = found.unwrap_or_else(|| panic!("{file}: no group A ({GROUP_A:#X})"));
    (doc, a, common, handles)
}

/// The `AECC_LABEL_COLLECTOR_STYLE` whose first class string is `name`
/// — exactly one must exist (the style collection's names are unique
/// among the collector styles).
fn style_named(doc: &CadDocument, name: &str) -> u64 {
    let mut hits: Vec<u64> = Vec::new();
    // Iterate the handle map in a deterministic order (a hash map's order
    // must never reach an assertion or an output).
    let mut objects: Vec<(u64, &ObjectType)> =
        doc.objects.iter().map(|(h, o)| (h.value(), o)).collect();
    objects.sort_by_key(|(h, _)| *h);
    for (h, o) in objects {
        let ObjectType::Civil(a) = o else { continue };
        if a.dxf_name != "AECC_LABEL_COLLECTOR_STYLE" {
            continue;
        }
        if a.decode().strings.first().is_some_and(|s| s == name) {
            hits.push(h);
        }
    }
    assert_eq!(hits.len(), 1, "exactly one collector style named {name}");
    hits[0]
}

#[test]
fn contour_style_refs_live_in_the_handle_stream() {
    let Some(dir) = std::env::var_os("ACADRUST_CONTOUR_CAP_DIR") else {
        println!("ACADRUST_CONTOUR_CAP_DIR not set — nothing to check");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let (doc1, group1, common1, handles1) = group_of(&dir, "P1_contour_1.dwg");
    let (doc2, group2, common2, handles2) = group_of(&dir, "P2_contour_2.dwg");

    // No reactors, no extension dictionary, no xdata in either file.
    for (file, common) in [("P1", &common1), ("P2", &common2)] {
        assert!(common.reactors.is_empty(), "{file}: no reactors");
        assert!(
            common.xdictionary_handle.is_none(),
            "{file}: no extension dictionary"
        );
        assert!(
            common.extended_data.records().is_empty()
                && common.extended_data.raw_dwg_eed.is_empty(),
            "{file}: no xdata"
        );
    }

    // The style slots are the last three hard pointers of the handle
    // stream; reference kind 5.
    assert!(
        handles1.len() >= 21 && handles2.len() >= 21,
        "21 handle-stream slots"
    );
    let slots1 = &handles1[handles1.len() - 3..];
    let slots2 = &handles2[handles2.len() - 3..];
    for (_, k) in slots1.iter().chain(slots2.iter()) {
        assert_eq!(*k, 5, "a style slot is a hard pointer");
    }
    let proposed = style_named(&doc1, "Proposed Major Labels");
    let existing = style_named(&doc2, "Existing Major Labels");
    assert_ne!(proposed, existing, "the two style objects are distinct");
    let values1: Vec<u64> = slots1.iter().map(|(h, _)| *h).collect();
    let values2: Vec<u64> = slots2.iter().map(|(h, _)| *h).collect();
    // Before the restyle all three slots carry the proposed style.
    assert_eq!(
        values1,
        vec![proposed, proposed, proposed],
        "P1's style slots"
    );
    // After the restyle only the major slot (the first) carries the
    // new style; the minor slot keeps the proposed style — the minor
    // visibility change appears NOWHERE in the object.
    assert_eq!(
        values2,
        vec![existing, proposed, proposed],
        "P2's style slots"
    );
    // The style objects themselves are unchanged by the restyle.
    let style_body = |doc: &CadDocument, handle: u64| -> Vec<u8> {
        match doc.objects.get(&Handle::new(handle)) {
            Some(ObjectType::Civil(a)) => a.raw_dwg_data.clone().unwrap_or_default(),
            _ => panic!("style {handle:#X} missing"),
        }
    };
    assert_eq!(
        style_body(&doc1, proposed),
        style_body(&doc2, proposed),
        "the proposed style object is byte-identical"
    );
    assert_eq!(
        style_body(&doc1, existing),
        style_body(&doc2, existing),
        "the existing style object is byte-identical"
    );
    // The restyle changes no object size (the byte census — 9 preview
    // flag bytes, 516 main-stream key-order bytes, 1 style-slot byte —
    // lives in `STYLE_REFS.md`; the class body's CONTENT equality is
    // pinned by `corpus_contour_surface_labels_decode`).
    let g1 = group1.raw_dwg_data.as_deref().expect("P1 raw");
    let g2 = group2.raw_dwg_data.as_deref().expect("P2 raw");
    assert_eq!(g1.len(), g2.len(), "the restyle changes no object size");
    println!("style refs: P1 slots {values1:?}, P2 slots {values2:?}");
}
