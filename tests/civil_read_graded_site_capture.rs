//! The graded-site create capture (Civil 3D 2027, 2026-12-01: site "Foo" on
//! the app's default template, two named feature lines, six the grading
//! create flow stored unnamed, two gradings of "Grading Group 1" over
//! grade-to-distance criteria, saved once). Set `ACADRUST_FLSITE_CAPTURE`
//! to the drawing's path; without it these checks skip. The typed decode
//! of every record the create flow wrote must match the writers' forms:
//! the tree, the with-members named group, the gradings and the graded
//! container's walk.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::GradingGroupRecord;
use acadrust::classes::ToolsetObject;
use acadrust::io::dwg::DwgReader;
use acadrust::objects::ObjectType;
use acadrust::types::Handle;

fn capture() -> Option<acadrust::CadDocument> {
    let path = std::env::var_os("ACADRUST_FLSITE_CAPTURE")?;
    Some(DwgReader::from_file(std::path::Path::new(&path)).ok()?.read().ok()?)
}

fn arch(doc: &acadrust::CadDocument, handle: Handle) -> Option<ToolsetObject> {
    match doc.objects.get(&handle) {
        Some(ObjectType::Civil(a)) => Some(a.clone()),
        _ => None,
    }
}

/// The tree lists the one named group under its tag; the group decodes
/// with its name, its parcel (the site) and its two member gradings, all
/// soft pointers, no terminator — the with-members handle stream.
#[test]
fn the_captured_group_and_tree_decode_by_the_with_members_form() {
    let Some(doc) = capture() else { return };
    let mut trees = Vec::new();
    let mut groups = Vec::new();
    #[expect(clippy::iter_over_hash_type, reason = "the capture holds one of each")]
    for (handle, o) in &doc.objects {
        let ObjectType::Civil(a) = o else { continue };
        if a.dxf_name != "AECC_GRADING_GROUP" {
            continue;
        }
        match a.grading_group() {
            Some(GradingGroupRecord::Tree(t)) => trees.push((*handle, t)),
            Some(GradingGroupRecord::Group(g)) => groups.push((*handle, g)),
            None => panic!("a grading group record of the capture does not decode"),
        }
    }
    assert_eq!(trees.len(), 1, "one root tree");
    let (tree_handle, tree) = trees.remove(0);
    assert_eq!(tree.names, ["Grading Group 1"]);
    assert_eq!(tree.members.len(), 1);
    assert_eq!(groups.len(), 1, "one named group");
    let (group_handle, group) = groups.remove(0);
    assert_eq!(tree.members, [group_handle.value()]);
    assert_eq!(group.name, "Grading Group 1");
    let site = group.parcel.expect("the group grades from a parcel");
    assert_eq!(group.references.len(), 2, "the two member gradings");
    // The parcel slot names the site entity (an `AECC_PARCEL` entity).
    let site_record = match doc.get_entity(Handle::new(site)) {
        Some(acadrust::entities::EntityType::Extended(x)) => match &x.data {
            acadrust::entities::ExtendedEntityData::Civil(a) => a,
            _ => panic!("the group's parcel is not an arch entity"),
        },
        _ => panic!("the group's parcel is in the drawing"),
    };
    assert_eq!(site_record.cpp_class_name, "AeccDbFace", "the parcel slot names the site entity");
    // The handle stream: parcel then members, all soft pointers (4), no
    // terminator; the texts: name, empty (no creator).
    let record = arch(&doc, group_handle).unwrap();
    assert_eq!(record.typed_handles(), [(site, 4u8), (group.references[0], 4u8), (group.references[1], 4u8)]);
    assert_eq!(record.decode().strings, ["Grading Group 1".to_string(), String::new()]);
    // The tree's handle stream: the member as a soft owner, then the null
    // terminator.
    let tree_record = arch(&doc, tree_handle).unwrap();
    assert_eq!(tree_record.typed_handles(), [(group_handle.value(), 2u8), (0u64, 4u8)]);
    // Each member grading decodes with the same parcel — the group's slot.
    for r in &group.references {
        let found = doc.entities().find_map(|e| match e {
            acadrust::entities::EntityType::Extended(x) if x.common.handle.value() == *r => match &x.data {
                acadrust::entities::ExtendedEntityData::Civil(a) => Some((a.cpp_class_name.clone(), a.grading())),
                _ => None,
            },
            _ => None,
        });
        let (cpp, grading) = found.expect("a member grading is in the drawing");
        assert_eq!(cpp, "AeccDbGrading");
        assert_eq!(grading.expect("the grading decodes").parcel, site);
    }
}

/// The graded container walks: its topology reads through the elements the
/// gradings added (the feature-line walk reads the same graph), and the
/// member list interleaves the gradings' records with the feature lines'.
#[test]
fn the_captured_graded_container_reads_through_the_elements() {
    let Some(doc) = capture() else { return };
    let containers: Vec<ToolsetObject> = doc.objects.values().filter_map(|o| match o {
        ObjectType::Civil(a) if a.dxf_name == "AECC_FEATURE_STYLE" && a.topology().is_some() => Some(a.clone()),
        _ => None,
    }).collect();
    assert_eq!(containers.len(), 1, "one site container with a graph");
    let c = &containers[0];
    let t = c.topology().unwrap();
    assert_eq!(t.edge_ids.len(), 8, "the eight feature lines");
    assert_eq!(t.next_key, 5, "four elevation points, keys 1..4");
    // The elements section does not stop the feature-line walk: both read
    // the same site graph.
    let ft = c.feature_line_topology().expect("the graded container's feature-line walk");
    assert_eq!(ft.edges, t.edges);
    assert_eq!(ft.edge_ids, t.edge_ids);
    // The member list carries the gradings and their records among the
    // feature lines before the site.
    let members = c.site_members();
    assert!(members.iter().any(|h| group_of(&doc).map(|g| g.references.contains(h)).unwrap_or(false)), "the gradings are listed among the members");
    assert_eq!(members.iter().filter(|h| **h == c.handle.value()).count() >= 4, true, "the container's self references");
    // Every feature line of the site reads: name, container, edge.
    let mut lines = 0;
    for e in doc.entities() {
        if let acadrust::entities::EntityType::Extended(x) = e {
            if let acadrust::entities::ExtendedEntityData::Civil(a) = &x.data {
                if a.dxf_name == "AECC_FEATURE_LINE" {
                    lines += 1;
                    assert_eq!(a.feature_line_container(), Some(c.handle.value()), "the line's container");
                    assert!(a.feature_line_edge().is_some(), "the line's edge word");
                    assert!(acadrust::classes::aec::civil::feature_line_vertices(&doc, x.common.handle).is_some(), "the line's vertices read through the topology");
                }
            }
        }
    }
    assert_eq!(lines, 8);
}

fn group_of(doc: &acadrust::CadDocument) -> Option<acadrust::classes::aec::civil::GradingGroup> {
    doc.objects.values().find_map(|o| match o {
        ObjectType::Civil(a) => match a.grading_group() {
            Some(GradingGroupRecord::Group(g)) => Some(g),
            _ => None,
        },
        _ => None,
    })
}
