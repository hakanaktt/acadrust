//! Point cloud records carry the DXF names other readers and files written by
//! other programs use: POINTCLOUD, POINTCLOUDEX, POINTCLOUDDEF,
//! POINTCLOUDDEFEX, POINTCLOUDDEF_REACTOR, POINTCLOUDDEF_REACTOR_EX and
//! POINTCLOUDCOLORMAP. The library's readers take these and the older
//! `ACDBPOINTCLOUD…` spellings; its writers must write the former, in the
//! DWG class table, the DXF CLASSES section and the DXF record names.

use std::io::Cursor;

use acadrust::entities::{
    EntityCommon, EntityType, ExtendedEntity, ExtendedEntityData, PointCloudData,
};
use acadrust::objects::{
    ClassObject, ClassObjectData, ObjectType, PointCloudColorMap, PointCloudDefinition,
    PointCloudDefinitionReactor,
};
use acadrust::types::{DxfVersion, Handle, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfWriter};

const OLD_PREFIX: &str = "ACDBPOINTCLOUD";

fn point_cloud_data(definition: Handle, reactor: Handle) -> PointCloudData {
    PointCloudData {
        class_version: 1,
        origin: Vector3::new(0.0, 0.0, 0.0),
        saved_filename: "scan.rcp".to_string(),
        source_files: Vec::new(),
        extents_min: Vector3::new(0.0, 0.0, 0.0),
        extents_max: Vector3::new(10.0, 10.0, 3.0),
        point_count: 1000,
        ucs_name: String::new(),
        ucs_origin: Vector3::new(0.0, 0.0, 0.0),
        ucs_x_direction: Vector3::new(1.0, 0.0, 0.0),
        ucs_y_direction: Vector3::new(0.0, 1.0, 0.0),
        ucs_z_direction: Vector3::new(0.0, 0.0, 1.0),
        definition_handle: definition,
        reactor_handle: reactor,
        show_intensity: false,
        intensity_scheme: 0,
        minimum_intensity: 0.0,
        maximum_intensity: 255.0,
        low_intensity_threshold: 0.0,
        high_intensity_threshold: 255.0,
        show_clipping: false,
        clippings: Vec::new(),
    }
}

fn add_object(doc: &mut CadDocument, owner: Handle, data: ClassObjectData) -> Handle {
    let mut object = ClassObject::new(data);
    object.handle = doc.allocate_handle();
    object.owner = owner;
    let handle = object.handle;
    doc.objects.insert(handle, ObjectType::ClassObject(object));
    handle
}

/// A point cloud with its definition, the definition's reactor and a colour map.
fn document(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    let root = doc.header.named_objects_dict_handle;
    let definition = add_object(
        &mut doc,
        root,
        ClassObjectData::PointCloudDefinition(PointCloudDefinition {
            class_version: 1,
            source_filename: "scan.rcp".to_string(),
            is_loaded: true,
            point_count: 1000,
            extents_min: Vector3::new(0.0, 0.0, 0.0),
            extents_max: Vector3::new(10.0, 10.0, 3.0),
        }),
    );
    let reactor = add_object(
        &mut doc,
        definition,
        ClassObjectData::PointCloudDefinitionReactor(PointCloudDefinitionReactor {
            class_version: 1,
        }),
    );
    add_object(
        &mut doc,
        root,
        ClassObjectData::PointCloudColorMap(PointCloudColorMap::default()),
    );
    doc.add_entity(EntityType::Extended(Box::new(ExtendedEntity {
        common: EntityCommon::default(),
        data: ExtendedEntityData::PointCloud(point_cloud_data(definition, reactor)),
    })))
    .unwrap();
    doc
}

/// The group pairs of a DXF text file, codes and values trimmed.
fn pairs(dxf: &[u8]) -> Vec<(i32, String)> {
    let text = String::from_utf8_lossy(dxf);
    let lines: Vec<&str> = text.lines().collect();
    lines
        .as_chunks::<2>()
        .0
        .iter()
        .map(|pair| {
            (
                pair[0].trim().parse().expect("group code"),
                pair[1].trim().to_string(),
            )
        })
        .collect()
}

#[test]
fn point_cloud_records_are_named_as_dxf_names_them() {
    let names = [
        (
            ClassObjectData::PointCloudDefinition(PointCloudDefinition::default()),
            "POINTCLOUDDEF",
        ),
        (
            ClassObjectData::PointCloudDefinitionEx(PointCloudDefinition::default()),
            "POINTCLOUDDEFEX",
        ),
        (
            ClassObjectData::PointCloudDefinitionReactor(PointCloudDefinitionReactor::default()),
            "POINTCLOUDDEF_REACTOR",
        ),
        (
            ClassObjectData::PointCloudDefinitionReactorEx(PointCloudDefinitionReactor::default()),
            "POINTCLOUDDEF_REACTOR_EX",
        ),
        (
            ClassObjectData::PointCloudColorMap(PointCloudColorMap::default()),
            "POINTCLOUDCOLORMAP",
        ),
    ];
    for (data, name) in names {
        assert_eq!(data.dxf_name(), name);
    }
    let entity = ExtendedEntity {
        common: EntityCommon::default(),
        data: ExtendedEntityData::PointCloud(point_cloud_data(Handle::NULL, Handle::NULL)),
    };
    assert_eq!(entity.class_name(), "POINTCLOUD");
}

#[test]
fn a_dwg_declares_the_point_cloud_classes_by_their_dxf_names() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1032] {
        let doc = document(version);
        let bytes = DwgWriter::write_to_vec(&doc).expect("DWG write");
        let read = DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .expect("DWG read");
        let names: Vec<String> = read
            .classes
            .iter()
            .map(|class| class.dxf_name.to_ascii_uppercase())
            .collect();
        for name in [
            "POINTCLOUD",
            "POINTCLOUDDEF",
            "POINTCLOUDDEF_REACTOR",
            "POINTCLOUDCOLORMAP",
        ] {
            assert!(
                names.iter().any(|n| n == name),
                "{version:?}: {name} in {names:?}"
            );
        }
        assert!(
            !names.iter().any(|n| n.starts_with(OLD_PREFIX)),
            "{version:?}: {names:?}"
        );
    }
}

#[test]
fn a_dxf_names_point_cloud_records_and_classes_by_their_dxf_names() {
    let doc = document(DxfVersion::AC1032);
    let dxf = DxfWriter::new(&doc).write_to_vec().expect("DXF write");
    let pairs = pairs(&dxf);
    let records: Vec<&str> = pairs
        .iter()
        .filter(|(code, _)| *code == 0)
        .map(|(_, value)| value.as_str())
        .collect();
    for name in [
        "POINTCLOUD",
        "POINTCLOUDDEF",
        "POINTCLOUDDEF_REACTOR",
        "POINTCLOUDCOLORMAP",
    ] {
        assert!(records.contains(&name), "{name} record");
    }
    // Record names (0) and class names in the CLASSES section (1).
    let old: Vec<&(i32, String)> = pairs
        .iter()
        .filter(|(code, value)| (*code == 0 || *code == 1) && value.starts_with(OLD_PREFIX))
        .collect();
    assert!(old.is_empty(), "{old:?}");
}

#[test]
fn point_clouds_read_back_from_dwg_as_point_clouds() {
    let doc = document(DxfVersion::AC1032);
    let bytes = DwgWriter::write_to_vec(&doc).expect("DWG write");
    let read = DwgReader::from_stream(Cursor::new(bytes))
        .read()
        .expect("DWG read");
    assert!(read.entities().any(|entity| matches!(
        entity,
        EntityType::Extended(extended)
            if matches!(extended.data, ExtendedEntityData::PointCloud(_))
    )));
    assert!(read.objects.values().any(|object| matches!(
        object,
        ObjectType::ClassObject(ClassObject {
            data: ClassObjectData::PointCloudDefinition(_),
            ..
        })
    )));
}
