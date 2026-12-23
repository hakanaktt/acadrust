//! The same input gives the same output, run after run.
//!
//! Every `HashMap` iterates in an order of its own, so each test builds the
//! same thing several times, each with its own maps, and compares the results.

#[cfg(feature = "arch")]
use acadrust::classes::arch::entities_anchored_to;
#[cfg(feature = "arch")]
use acadrust::classes::{ToolsetEntity, ToolsetObject};
#[cfg(feature = "arch")]
use acadrust::entities::{EntityCommon, ExtendedEntity, ExtendedEntityData};
use acadrust::entities::{EntityType, LwPolyline, LwVertex, Mesh, Table};
use acadrust::objects::{
    AssocDependency, AssocGeomDependency, AssocPersistentSubentId, AssociativeData,
    AssociativeObject, Dictionary, Group, ObjectType, TableStyle,
};
#[cfg(feature = "arch")]
use acadrust::types::DxfVersion;
use acadrust::types::{Handle, Vector3};
use acadrust::{
    CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, SemanticObjectV1, SemanticPartV1,
};
use std::io::Cursor;

const RUNS: usize = 12;
const RECORDS: usize = 12;

/// `build` gives the same value every time; returns it.
fn same_every_time<T: PartialEq + std::fmt::Debug>(build: impl Fn() -> T) -> T {
    let first = build();
    for run in 1..RUNS {
        assert_eq!(build(), first, "run {run} differs from the first");
    }
    first
}

fn add_dictionary(document: &mut CadDocument, owner: Handle) -> Handle {
    let handle = document.allocate_handle();
    let mut dictionary = Dictionary::new();
    dictionary.handle = handle;
    dictionary.owner = owner;
    document.objects.insert(handle, ObjectType::Dictionary(dictionary));
    handle
}

#[cfg(feature = "arch")]
fn add_wall(document: &mut CadDocument) -> Handle {
    let data = ToolsetEntity::from_parts("AEC_WALL", "AecDbWall", None);
    document
        .add_entity(EntityType::Extended(Box::new(ExtendedEntity {
            common: EntityCommon::default(),
            data: ExtendedEntityData::Arch(data),
        })))
        .unwrap()
}

fn add_edge_dependency(document: &mut CadDocument, owner: Handle, host: Handle, from: i32, to: i32) {
    let handle = document.allocate_handle();
    document.objects.insert(
        handle,
        ObjectType::Associative(AssociativeObject {
            handle,
            owner,
            dxf_name: "ACDBASSOCGEOMDEPENDENCY".to_string(),
            cpp_class_name: "AcDbAssocGeomDependency".to_string(),
            data: AssociativeData::GeomDependency(Box::new(AssocGeomDependency {
                dependency: AssocDependency { dependent_on: host, ..Default::default() },
                persistent_subent: AssocPersistentSubentId {
                    class_name: "AcDbAssocEdgePersSubentId".to_string(),
                    values: vec![0, from, to],
                    ..Default::default()
                },
                ..Default::default()
            })),
            ..Default::default()
        }),
    );
}

#[cfg(feature = "arch")]
/// A drawing with Arch objects that no format but their own DWG can hold.
fn arch_objects() -> (CadDocument, Vec<Handle>) {
    let mut document = CadDocument::new();
    let owner = document.header.named_objects_dict_handle;
    let handles = (0..RECORDS)
        .map(|_| {
            let handle = document.allocate_handle();
            let object = ToolsetObject::new("AEC_WALL_STYLE", handle, owner);
            document.objects.insert(handle, ObjectType::Arch(object));
            handle
        })
        .collect();
    (document, handles)
}

#[test]
fn mesh_edges_follow_the_faces() {
    let edges = same_every_time(|| {
        let vertices = (0..8).map(|i| Vector3::new(f64::from(i), 0.0, 0.0)).collect();
        let mut mesh = Mesh::from_quads(vertices, &[(0, 1, 5, 4), (1, 2, 6, 5), (2, 3, 7, 6)]);
        mesh.compute_edges();
        mesh.edges.iter().map(|edge| (edge.start, edge.end)).collect::<Vec<_>>()
    });
    assert_eq!(
        edges,
        [(0, 1), (1, 5), (4, 5), (0, 4), (1, 2), (2, 6), (5, 6), (2, 3), (3, 7), (6, 7)]
    );
}

#[test]
fn audit_lists_its_issues_in_handle_order() {
    let issues = same_every_time(|| {
        let mut document = CadDocument::new();
        let missing = Handle::new(0xF_FFFF);
        for _ in 0..RECORDS {
            let dictionary = add_dictionary(&mut document, missing);
            let Some(ObjectType::Dictionary(entries)) = document.objects.get_mut(&dictionary) else {
                panic!("the dictionary was just added")
            };
            entries.add_entry("missing", missing);
        }
        // Dictionaries that own each other.
        for _ in 0..RECORDS {
            let first = add_dictionary(&mut document, Handle::NULL);
            let second = add_dictionary(&mut document, first);
            let Some(ObjectType::Dictionary(entries)) = document.objects.get_mut(&first) else {
                panic!("the dictionary was just added")
            };
            entries.owner = second;
        }
        document.audit().issues
    });
    assert!(issues.len() >= 4 * RECORDS, "{} issues", issues.len());
}

#[cfg(feature = "arch")]
#[test]
fn anchored_entities_come_in_handle_order() {
    let (anchored, openings) = same_every_time(|| {
        let mut document = CadDocument::new();
        let wall = add_wall(&mut document);
        let openings: Vec<Handle> = (0..RECORDS)
            .map(|_| {
                let opening = add_wall(&mut document);
                add_edge_dependency(&mut document, opening, wall, 1, 2);
                opening
            })
            .collect();
        (entities_anchored_to(&document, wall), openings)
    });
    assert_eq!(anchored, openings);
}

#[test]
fn an_owner_of_several_dictionaries_gets_the_first() {
    let (found, first) = same_every_time(|| {
        let mut document = CadDocument::new();
        let owner = document.layers.get("0").unwrap().handle;
        let first = add_dictionary(&mut document, owner);
        for _ in 1..RECORDS {
            add_dictionary(&mut document, owner);
        }
        (document.extension_dictionary_handle(owner), first)
    });
    assert_eq!(found, Some(first));
}

#[test]
fn constraint_edges_that_fork_number_a_polyline_the_same_way() {
    same_every_time(|| {
        let mut document = CadDocument::new();
        let mut polyline = LwPolyline::new();
        for x in 0..3 {
            polyline.vertices.push(LwVertex::from_coords(f64::from(x), 0.0));
        }
        let host = document.add_entity(EntityType::LwPolyline(polyline)).unwrap();
        let owner = document.header.named_objects_dict_handle;
        add_edge_dependency(&mut document, owner, host, 1, 2);
        for to in 10..20 {
            add_edge_dependency(&mut document, owner, host, 2, to);
        }
        document.restore_constraint_vertex_ids();
        let Some(EntityType::LwPolyline(polyline)) = document.get_entity(host) else {
            panic!("the polyline was just added")
        };
        polyline.vertices.iter().map(|vertex| vertex.vertex_id).collect::<Vec<_>>()
    });
}

#[test]
fn semantic_inventory_visits_objects_in_handle_order() {
    let visited = same_every_time(|| {
        let mut visited = Vec::new();
        CadDocument::new().semantic_inventory_v1().visit(|part| {
            if let SemanticPartV1::Object(SemanticObjectV1::Typed(object)) = part {
                visited.push(object.intrinsic_handle());
            }
        });
        visited
    });
    assert!(visited.is_sorted(), "{visited:?}");
}

#[cfg(feature = "arch")]
#[test]
fn dxf_omissions_come_in_handle_order() {
    let (omitted, handles) = same_every_time(|| {
        let (document, handles) = arch_objects();
        let omitted = DxfWriter::new(&document).omitted_architecture_records();
        (omitted.iter().map(|record| record.handle).collect::<Vec<_>>(), handles)
    });
    assert_eq!(omitted, handles);
}

#[cfg(feature = "arch")]
#[test]
fn a_refused_write_names_the_first_record() {
    let (errors, first) = same_every_time(|| {
        let (document, handles) = arch_objects();
        let r12 = DxfWriter::new(&document)
            .with_version(DxfVersion::AC1009)
            .write_to_vec()
            .unwrap_err();
        let dwg = DwgWriter::write_to_vec(&document).unwrap_err();
        ([r12.to_string(), dwg.to_string()], handles[0])
    });
    for error in errors {
        assert!(error.contains(&format!("at handle {first} ")), "{error}");
    }
}

#[test]
fn table_style_templates_get_the_same_dictionaries() {
    let dictionaries = same_every_time(|| {
        let mut document = CadDocument::new();
        let root = document.header.named_objects_dict_handle;
        let styles: Vec<Handle> = (0..RECORDS)
            .map(|index| {
                let style_handle = document.allocate_handle();
                let template_handle = document.allocate_handle();
                let mut style = TableStyle::new(&format!("Style {index}"));
                style.handle = style_handle;
                style.owner_handle = root;
                style.modern_cell_style_handle = template_handle;
                let mut template = Table::new(Vector3::ZERO, 1, 1);
                template.common.handle = template_handle;
                template.common.owner_handle = style_handle;
                document.objects.insert(style_handle, ObjectType::TableStyle(Box::new(style)));
                document
                    .objects
                    .insert(template_handle, ObjectType::TableTemplate(Box::new(template)));
                style_handle
            })
            .collect();
        let bytes = DxfWriter::new(&document).write_to_vec().unwrap();
        let saved = DxfReader::from_reader(Cursor::new(bytes)).unwrap().read().unwrap();
        styles
            .iter()
            .map(|style| saved.extension_dictionary_handle(*style).expect("dictionary of the template"))
            .collect::<Vec<_>>()
    });
    assert!(dictionaries.is_sorted(), "{dictionaries:?}");
}

#[test]
fn a_group_in_several_dictionaries_keeps_one_name() {
    let mut document = CadDocument::new();
    let root = document.header.named_objects_dict_handle;
    let group_handle = document.allocate_handle();
    let mut group = Group::new("name 0");
    group.handle = group_handle;
    for index in 0..RECORDS {
        let dictionary = add_dictionary(&mut document, root);
        if index == 0 {
            group.owner = dictionary;
        }
        for (owner, key, target) in [
            (dictionary, format!("name {index}"), group_handle),
            (root, format!("groups {index}"), dictionary),
        ] {
            let Some(ObjectType::Dictionary(entries)) = document.objects.get_mut(&owner) else {
                panic!("{owner} is a dictionary")
            };
            entries.add_entry(key, target);
        }
    }
    document.objects.insert(group_handle, ObjectType::Group(group));
    let bytes = DwgWriter::write_to_vec(&document).unwrap();

    let name = same_every_time(|| {
        let saved = DwgReader::from_stream(Cursor::new(bytes.clone())).read().unwrap();
        let Some(ObjectType::Group(group)) = saved.objects.get(&group_handle) else {
            panic!("the group was not read")
        };
        group.name.clone()
    });
    assert_eq!(name, "name 0");
}
