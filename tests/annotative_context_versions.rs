//! Annotative context data read back from every DWG version that stores it.
//!
//! An annotative entity lists the scales it supports behind its extension
//! dictionary: `AcDbContextDataManager`, then `ACDB_ANNOTATIONSCALES`, then
//! one `AcDb*ObjectContextData` object per scale. Each class the crate
//! models is written to R2007, R2010, R2013 and R2018 here and must come
//! back, through that chain, with the fields it was given and a scale that
//! is in the drawing's scale list.

use std::io::Cursor;

use acadrust::entities::multileader::MultiLeaderAnnotContext;
use acadrust::entities::{EntityType, HatchPatternLine, Text, Viewport};
use acadrust::objects::{
    Dictionary, DimContext, DimSubtype, EmbeddedMTextContext, HatchLoopContext, HatchScaleContext,
    LeaderContext, MTextAttributeContext, MTextColumns, MTextContext, ObjectContextData,
    ObjectContextKind, ObjectType, Scale,
};
use acadrust::types::{DxfVersion, Vector2, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, Handle};

const VERSIONS: [DxfVersion; 4] = [
    DxfVersion::AC1021,
    DxfVersion::AC1024,
    DxfVersion::AC1027,
    DxfVersion::AC1032,
];

fn dictionary(doc: &mut CadDocument, owner: Handle, hard_owner: bool) -> Handle {
    let handle = doc.allocate_handle();
    let mut dictionary = Dictionary::new();
    dictionary.handle = handle;
    dictionary.owner = owner;
    dictionary.hard_owner = hard_owner;
    doc.objects
        .insert(handle, ObjectType::Dictionary(dictionary));
    handle
}

fn add_entry(doc: &mut CadDocument, dictionary: Handle, key: &str, value: Handle) {
    let Some(ObjectType::Dictionary(dictionary)) = doc.objects.get_mut(&dictionary) else {
        panic!("not a dictionary");
    };
    dictionary.add_entry(key, value);
}

fn mtext_context() -> MTextContext {
    MTextContext {
        attachment: 1,
        x_axis_dir: Vector3::new(0.6, 0.8, 0.0),
        insertion: Vector3::new(1.0, 2.0, 3.0),
        rect_width: 100.0,
        rect_height: 50.0,
        extents_width: 90.0,
        extents_height: 45.0,
        column_type: 2,
        columns: Some(MTextColumns {
            num_heights: 2,
            width: 30.0,
            gutter: 5.0,
            auto_height: false,
            flow_reversed: true,
            heights: vec![10.0, 20.0],
        }),
    }
}

/// A multileader context with text content: a context without content
/// stores none of the text fields.
fn mleader_context() -> MultiLeaderAnnotContext {
    let mut context = MultiLeaderAnnotContext::new();
    context.has_text_contents = true;
    context.text_string = "note".to_string();
    context.text_location = Vector3::new(4.0, 5.0, 0.0);
    context.text_height = 2.5;
    context.scale_factor = 50.0;
    context
}

fn dim_context(subtype: DimSubtype) -> ObjectContextKind {
    ObjectContextKind::Dim(DimContext {
        def_pt: Vector2::new(11.5, 22.5),
        is_def_textloc: true,
        text_rotation: 0.25,
        block: Handle::NULL,
        b293: false,
        dimtofl: true,
        dimosxd: false,
        dimatfit: true,
        dimtix: false,
        dimtmove: true,
        override_code: 3,
        has_arrow2: true,
        flip_arrow2: false,
        flip_arrow1: true,
        subtype,
    })
}

/// One of every modelled class, with the scale `other` for the payloads
/// that name a second scale.
fn kinds(other: Handle) -> Vec<ObjectContextKind> {
    let point = |x: f64| Vector3::new(x, x + 1.0, x + 2.0);
    vec![
        ObjectContextKind::AnnotScale,
        ObjectContextKind::BlkRef {
            rotation: 0.75,
            insertion: Vector3::new(123.5, -42.25, 7.0),
            scale_factor: Vector3::new(2.0, 3.0, 4.0),
        },
        ObjectContextKind::Text {
            horizontal_mode: 1,
            rotation: 0.5,
            insertion: Vector2::new(10.0, 20.0),
            alignment: Vector2::new(-3.0, 4.0),
        },
        ObjectContextKind::MText(mtext_context()),
        dim_context(DimSubtype::Aligned {
            dimline_pt: point(1.0),
        }),
        dim_context(DimSubtype::Angular { arc_pt: point(2.0) }),
        dim_context(DimSubtype::Diametric {
            first_arc_pt: point(3.0),
            def_pt: point(4.0),
        }),
        dim_context(DimSubtype::Radial {
            first_arc_pt: point(5.0),
        }),
        dim_context(DimSubtype::RadialLarge {
            first_arc_pt: point(6.0),
            ovr_center: point(7.0),
            jog_point: point(8.0),
        }),
        dim_context(DimSubtype::Ordinate {
            feature_location_pt: point(9.0),
            leader_endpt: point(10.0),
        }),
        ObjectContextKind::MLeader(mleader_context()),
        ObjectContextKind::MTextAttribute(MTextAttributeContext {
            horizontal_mode: 2,
            rotation: 0.125,
            insertion: Vector2::new(5.0, 6.0),
            alignment: Vector2::new(7.0, 8.0),
            enable_context: true,
            context: Some(EmbeddedMTextContext {
                owner_handle: Handle::NULL,
                reactors: Vec::new(),
                xdictionary_handle: None,
                has_binary_data: false,
                class_version: 3,
                has_file_to_extension_dictionary: true,
                is_default: true,
                scale: other,
                mtext: mtext_context(),
            }),
        }),
        ObjectContextKind::Leader(LeaderContext {
            points: vec![point(0.0), point(4.0), point(9.0)],
            x_direction: Vector3::new(1.0, 0.0, 0.0),
            annotation_enabled: true,
            insertion_offset: point(0.5),
            endpoint_projection: point(0.25),
        }),
        ObjectContextKind::Fcf {
            location: point(12.0),
            horizontal_direction: Vector3::new(0.0, 1.0, 0.0),
        },
        ObjectContextKind::HatchScale(HatchScaleContext {
            pattern_lines: vec![HatchPatternLine {
                angle: 0.5,
                base_point: Vector2::new(5.0, 6.0),
                offset: Vector2::new(0.25, 0.5),
                dash_lengths: vec![1.0, -0.5],
            }],
            pattern_scale: 2.0,
            pattern_base: Vector3::new(7.0, 8.0, 9.0),
            loops: vec![HatchLoopContext {
                loop_type: 7,
                supports_context: true,
                boundary: None,
            }],
        }),
    ]
}

/// A drawing with one entity whose scale dictionary lists a leaf of every
/// kind, alternating between two scales.
fn document(
    version: DxfVersion,
) -> (
    CadDocument,
    Handle,
    Vec<(String, ObjectContextKind, String)>,
) {
    let mut doc = CadDocument::with_version(version);
    let mut scales = Vec::new();
    for (name, drawing) in [("1:50", 50.0), ("1:100", 100.0)] {
        let handle = doc.allocate_handle();
        let mut scale = Scale::new(name, 1.0, drawing);
        scale.handle = handle;
        doc.objects.insert(handle, ObjectType::Scale(scale));
        scales.push((name.to_string(), handle));
    }

    let entity = doc
        .add_entity(EntityType::Text(Box::new(Text::with_value(
            "annotative".to_string(),
            Vector3::new(1.0, 2.0, 0.0),
        ))))
        .expect("add entity");
    let extension = doc.ensure_extension_dictionary(entity);
    let manager = dictionary(&mut doc, extension, false);
    add_entry(&mut doc, extension, "AcDbContextDataManager", manager);
    let list = dictionary(&mut doc, manager, false);
    add_entry(&mut doc, manager, "ACDB_ANNOTATIONSCALES", list);

    let mut expected = Vec::new();
    for (index, kind) in kinds(scales[1].1).into_iter().enumerate() {
        let (scale_name, scale) = scales[index % 2].clone();
        let handle = doc.allocate_handle();
        let leaf = ObjectContextData {
            handle,
            owner_handle: list,
            reactors: vec![list],
            xdictionary_handle: None,
            class_version: 3,
            has_file_to_extension_dictionary: true,
            uses_legacy_mleader_context_base: false,
            is_default: index == 0,
            scale,
            kind: kind.clone(),
        };
        doc.register_object_context_class(leaf.class_name());
        doc.objects
            .insert(handle, ObjectType::ObjectContextData(Box::new(leaf)));
        let key = format!("*A{}", index + 1);
        add_entry(&mut doc, list, &key, handle);
        expected.push((key, kind, scale_name));
    }
    (doc, entity, expected)
}

/// The leaves behind `entity`, by dictionary key, as the renderer walks to
/// them: the kind of each and the name of its scale.
fn leaves(doc: &CadDocument, entity: Handle) -> Vec<(String, ObjectContextKind, String)> {
    let dictionary = |handle: Handle| match doc.objects.get(&handle) {
        Some(ObjectType::Dictionary(dictionary)) => dictionary,
        other => panic!("{handle:?} is not a dictionary: {other:?}"),
    };
    let entry = |dictionary: &Dictionary, key: &str| {
        dictionary
            .get(key)
            .unwrap_or_else(|| panic!("no {key} in {:?}", dictionary.entries))
    };
    let entity = doc.get_entity(entity).expect("the entity");
    let extension = dictionary(
        entity
            .common()
            .xdictionary_handle
            .expect("the entity's extension dictionary"),
    );
    let manager = dictionary(entry(extension, "AcDbContextDataManager"));
    let list = dictionary(entry(manager, "ACDB_ANNOTATIONSCALES"));
    list.entries
        .iter()
        .map(|(key, handle)| {
            let Some(ObjectType::ObjectContextData(leaf)) = doc.objects.get(handle) else {
                panic!("{key} is not context data: {:?}", doc.objects.get(handle));
            };
            let Some(ObjectType::Scale(scale)) = doc.objects.get(&leaf.scale) else {
                panic!("{key}: scale {:?} is not in the drawing", leaf.scale);
            };
            assert_eq!(leaf.is_default, key == "*A1", "{key}: default flag");
            (key.clone(), leaf.kind.clone(), scale.name.clone())
        })
        .collect()
}

#[test]
fn every_context_class_reads_back_in_every_version() {
    for version in VERSIONS {
        let (doc, entity, expected) = document(version);
        let bytes = DwgWriter::write_to_vec(&doc).expect("dwg write");
        let read = DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .expect("dwg read");
        assert_eq!(read.version, version);
        let entity = read
            .entities()
            .find(|candidate| matches!(candidate, EntityType::Text(text) if text.value == "annotative"))
            .map(|found| found.common().handle)
            .unwrap_or(entity);
        let mut found = leaves(&read, entity);
        found.sort_by(|a, b| a.0.cmp(&b.0));
        let mut wanted = expected;
        wanted.sort_by(|a, b| a.0.cmp(&b.0));
        assert_eq!(found.len(), wanted.len(), "{version:?}: leaf count");
        for (got, want) in found.iter().zip(&wanted) {
            assert_eq!(got, want, "{version:?}: leaf {}", want.0);
        }
    }
}

/// The scale list and a viewport's annotation scale, which is a handle in
/// the `ASDK_XREC_ANNOTATION_SCALE_INFO` record of the viewport's extension
/// dictionary: both name the same SCALE after a save in each version.
#[test]
fn a_viewport_annotation_scale_reads_back_in_every_version() {
    for version in VERSIONS {
        let mut doc = CadDocument::with_version(version);
        let handle = doc.allocate_handle();
        let mut scale = Scale::new("1:50", 1.0, 50.0);
        scale.handle = handle;
        doc.objects.insert(handle, ObjectType::Scale(scale));
        let mut viewport = Viewport::new();
        viewport.id = 2;
        viewport.width = 40.0;
        viewport.height = 30.0;
        viewport.view_height = 1500.0;
        let viewport = doc
            .add_entity_to_layout(EntityType::Viewport(Box::new(viewport)), "Layout1")
            .expect("a viewport in the layout");
        doc.set_viewport_annotation_scale(viewport, handle);

        let bytes = DwgWriter::write_to_vec(&doc).expect("dwg write");
        let read = DwgReader::from_stream(Cursor::new(bytes))
            .read()
            .expect("dwg read");
        let scales: Vec<(&str, f64)> = read
            .objects
            .values()
            .filter_map(|object| match object {
                ObjectType::Scale(scale) if scale.name == "1:50" => {
                    Some((scale.name.as_str(), scale.factor()))
                }
                _ => None,
            })
            .collect();
        assert_eq!(scales.len(), 1, "{version:?}: the scale list");
        assert!((scales[0].1 - 0.02).abs() < 1e-12, "{version:?}: {scales:?}");
        let named = read
            .viewport_annotation_scale(viewport)
            .unwrap_or_else(|| panic!("{version:?}: the viewport has no annotation scale"));
        let Some(ObjectType::Scale(scale)) = read.objects.get(&named) else {
            panic!("{version:?}: {named:?} is not a scale");
        };
        assert_eq!(scale.name, "1:50", "{version:?}");
    }
}
