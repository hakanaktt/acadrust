//! A drawing's georeference: `CadDocument::set_model_space_geodata` and
//! `model_space_geodata`, `GeoData::georeference` and the definition of
//! `GeoCoordinateSystem`.

use std::io::Cursor;

use acadrust::document::GEODATA_DICTIONARY_KEY;
use acadrust::objects::{Dictionary, GeoData, ObjectType};
use acadrust::types::{DxfVersion, Handle, Vector2, Vector3};
use acadrust::{
    CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, GeoAxis, GeoCoordinateSystem,
};

/// The definition of EPSG:5514 as a GEODATA stores it.
const KROVAK_DEFINITION: &str = r#"<?xml version="1.0" encoding="UTF-16" standalone="no" ?>
<Dictionary version="1.0" xmlns="http://www.osgeo.org/mapguide/coordinatesystem">
<ProjectedCoordinateSystem id="EPSG:5514">
<Name>S-JTSK / Krovak East North</Name>
<Axis uom="m">
<CoordinateSystemAxis>
<AxisOrder>1</AxisOrder>
<AxisName>Easting</AxisName>
<AxisAbbreviation>E</AxisAbbreviation>
<AxisDirection>East</AxisDirection>
</CoordinateSystemAxis>
<CoordinateSystemAxis>
<AxisOrder>2</AxisOrder>
<AxisName>Northing</AxisName>
<AxisAbbreviation>N</AxisAbbreviation>
<AxisDirection>North</AxisDirection>
</CoordinateSystemAxis>
</Axis>
</ProjectedCoordinateSystem>
<Alias id="5514" type="CoordinateSystem">
<ObjectId>EPSG:5514</ObjectId>
<Namespace>EPSG Code</Namespace>
</Alias>
</Dictionary>"#;

fn krovak() -> GeoCoordinateSystem {
    GeoCoordinateSystem::projected(
        5514,
        "S-JTSK / Krovak East North",
        "m",
        [GeoAxis::East, GeoAxis::North],
    )
}

fn design_point() -> Vector3 {
    Vector3::new(-742_925.25, -1_043_020.5, 0.0)
}

fn reference_point() -> Vector3 {
    Vector3::new(-742_900.0, -1_043_000.0, 0.0)
}

/// A drawing in metres with an EPSG:5514 georeference.
fn georeferenced() -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.header.insertion_units = 6;
    let geodata = GeoData::georeference(
        &krovak(),
        doc.header.insertion_units,
        design_point(),
        reference_point(),
    );
    let handle = doc.set_model_space_geodata(geodata).expect("model space");
    (doc, handle)
}

fn model_space(doc: &CadDocument) -> Handle {
    doc.block_records.get("*Model_Space").unwrap().handle
}

fn extension_dictionary(doc: &CadDocument) -> &Dictionary {
    let handle = doc
        .extension_dictionary_handle(model_space(doc))
        .expect("model space has an extension dictionary");
    match doc.objects.get(&handle) {
        Some(ObjectType::Dictionary(dictionary)) => dictionary,
        other => panic!("extension dictionary is {other:?}"),
    }
}

fn geodata_entries(doc: &CadDocument) -> Vec<Handle> {
    extension_dictionary(doc)
        .entries
        .iter()
        .filter(|(key, _)| key == GEODATA_DICTIONARY_KEY)
        .map(|(_, handle)| *handle)
        .collect()
}

/// The GEODATA is linked as AutoCAD links it: named by model space's
/// extension dictionary, owned by it with it as reactor, hosted by model space.
fn assert_linked(doc: &CadDocument, handle: Handle) {
    let geodata = doc.model_space_geodata().expect("georeference");
    let dictionary = extension_dictionary(doc);
    assert_eq!(geodata.handle, handle);
    assert_eq!(geodata.owner, dictionary.handle);
    assert_eq!(geodata.reactors, vec![dictionary.handle]);
    assert_eq!(geodata.host_block, model_space(doc));
    assert_eq!(geodata_entries(doc), vec![handle]);
}

/// The fields of a new EPSG:5514 georeference of a drawing in metres.
fn assert_krovak_in_metres(geodata: &GeoData) {
    assert_eq!(geodata.version, 3);
    assert_eq!(geodata.coordinate_type, 2);
    assert_eq!(geodata.coordinate_system_definition, KROVAK_DEFINITION);
    assert_eq!(geodata.design_point, design_point());
    assert_eq!(geodata.reference_point, reference_point());
    assert_eq!(geodata.north_direction, Vector2::new(0.0, 1.0));
    assert_eq!(geodata.up_direction, Vector3::new(0.0, 0.0, 1.0));
    assert_eq!(geodata.horizontal_units, 6);
    assert_eq!(geodata.vertical_units, 6);
    assert_eq!(geodata.horizontal_unit_scale, 1.0);
    assert_eq!(geodata.vertical_unit_scale, 1.0);
    assert_eq!(geodata.scale_estimation_method, 1);
    assert_eq!(geodata.user_scale_factor, 1.0);
}

#[test]
fn the_definition_of_a_projected_system_names_it_by_its_epsg_code() {
    let crs = krovak();
    assert_eq!(crs.definition(), KROVAK_DEFINITION);
    assert_eq!(crs.coordinate_type(), 2);
}

#[test]
fn a_geographic_system_is_coordinate_type_3_with_its_own_element() {
    let crs =
        GeoCoordinateSystem::geographic(4326, "WGS 84", "degree", [GeoAxis::North, GeoAxis::East]);
    assert_eq!(crs.coordinate_type(), 3);
    let definition = crs.definition();
    assert!(definition.contains(
        "<GeographicCoordinateSystem id=\"EPSG:4326\">\n<Name>WGS 84</Name>\n<Axis uom=\"degree\">"
    ));
    assert!(definition
        .contains("</GeographicCoordinateSystem>\n<Alias id=\"4326\" type=\"CoordinateSystem\">"));
    assert!(!definition.contains("Projected"));
    // the axes in the order given
    assert!(definition.contains(
        "<AxisOrder>1</AxisOrder>\n<AxisName>Northing</AxisName>\n<AxisAbbreviation>N</AxisAbbreviation>\n<AxisDirection>North</AxisDirection>"
    ));
    assert!(definition.contains(
        "<AxisOrder>2</AxisOrder>\n<AxisName>Easting</AxisName>\n<AxisAbbreviation>E</AxisAbbreviation>\n<AxisDirection>East</AxisDirection>"
    ));

    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let geodata =
        GeoData::georeference(&crs, 0, Vector3::default(), Vector3::new(14.42, 50.08, 0.0));
    assert_eq!(geodata.coordinate_type, 3);
    doc.set_model_space_geodata(geodata).unwrap();
    assert_eq!(doc.model_space_geodata().unwrap().coordinate_type, 3);
}

#[test]
fn the_name_and_unit_are_xml_escaped() {
    let crs = GeoCoordinateSystem::projected(
        32633,
        r#"Odd <CRS> & "Name""#,
        "m&<>",
        [GeoAxis::East, GeoAxis::North],
    );
    let definition = crs.definition();
    assert!(definition.contains("<Name>Odd &lt;CRS&gt; &amp; &quot;Name&quot;</Name>"));
    assert!(definition.contains("<Axis uom=\"m&amp;&lt;&gt;\">"));
    assert!(definition.contains("<ObjectId>EPSG:32633</ObjectId>"));
}

#[test]
fn a_new_georeference_takes_the_drawing_units() {
    for (insunits, units, scale) in [
        (6, 6, 1.0),
        (4, 4, 0.001),
        (2, 2, 0.3048),
        (0, 0, 1.0),
        (99, 0, 1.0),
    ] {
        let geodata =
            GeoData::georeference(&krovak(), insunits, Vector3::default(), Vector3::default());
        assert_eq!(geodata.horizontal_units, units, "INSUNITS {insunits}");
        assert_eq!(geodata.vertical_units, units, "INSUNITS {insunits}");
        assert_eq!(geodata.horizontal_unit_scale, scale, "INSUNITS {insunits}");
        assert_eq!(geodata.vertical_unit_scale, scale, "INSUNITS {insunits}");
    }
}

#[test]
fn the_wkt_goes_into_the_wkt_field_only_when_given() {
    let mut geodata = GeoData::georeference(&krovak(), 6, Vector3::default(), Vector3::default());
    assert_eq!(geodata.coordinate_system_wkt, "");
    krovak()
        .with_wkt("PROJCS[\"S-JTSK / Krovak East North\"]")
        .apply_to(&mut geodata);
    assert_eq!(
        geodata.coordinate_system_wkt,
        "PROJCS[\"S-JTSK / Krovak East North\"]"
    );
    assert_eq!(geodata.coordinate_system_definition, KROVAK_DEFINITION);
    // another system without WKT empties it rather than keep a stale one
    GeoCoordinateSystem::projected(
        32633,
        "WGS 84 / UTM zone 33N",
        "m",
        [GeoAxis::East, GeoAxis::North],
    )
    .apply_to(&mut geodata);
    assert_eq!(geodata.coordinate_system_wkt, "");
}

#[test]
fn set_on_a_new_document_links_the_georeference_into_model_space() {
    let doc = CadDocument::with_version(DxfVersion::AC1032);
    assert!(doc.model_space_geodata().is_none());

    let (doc, handle) = georeferenced();
    assert_eq!(doc.model_space_geodata_handle(), Some(handle));
    assert_linked(&doc, handle);
    assert_krovak_in_metres(doc.model_space_geodata().unwrap());
}

#[test]
fn the_georeference_reads_back_from_dxf() {
    let (doc, handle) = georeferenced();
    let bytes = DxfWriter::new(&doc).write_to_vec().unwrap();
    let back = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    assert_linked(&back, handle);
    assert_krovak_in_metres(back.model_space_geodata().unwrap());
    assert_eq!(back.header.insertion_units, 6);
}

#[test]
fn the_georeference_reads_back_from_dwg() {
    let (doc, handle) = georeferenced();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_linked(&back, handle);
    assert_krovak_in_metres(back.model_space_geodata().unwrap());
    assert_eq!(back.header.insertion_units, 6);
}

#[test]
fn set_again_replaces_the_georeference_under_one_entry() {
    let (mut doc, handle) = georeferenced();
    let objects = doc.objects.len();
    let utm = GeoCoordinateSystem::projected(
        32633,
        "WGS 84 / UTM zone 33N",
        "m",
        [GeoAxis::East, GeoAxis::North],
    );
    let geodata = GeoData::georeference(
        &utm,
        6,
        Vector3::default(),
        Vector3::new(500_000.0, 0.0, 0.0),
    );
    assert_eq!(doc.set_model_space_geodata(geodata), Some(handle));
    assert_eq!(doc.objects.len(), objects, "no object added");
    assert_linked(&doc, handle);
    let geodata = doc.model_space_geodata().unwrap();
    assert!(geodata.coordinate_system_definition.contains("EPSG:32633"));
    assert_eq!(geodata.reference_point, Vector3::new(500_000.0, 0.0, 0.0));

    // in place: the system changes, the points stay
    krovak().apply_to(doc.model_space_geodata_mut().unwrap());
    let geodata = doc.model_space_geodata().unwrap();
    assert_eq!(geodata.coordinate_system_definition, KROVAK_DEFINITION);
    assert_eq!(geodata.reference_point, Vector3::new(500_000.0, 0.0, 0.0));
    assert_eq!(geodata_entries(&doc), vec![handle]);
}

#[test]
fn a_stale_entry_is_skipped_and_replaced_in_place() {
    let (mut doc, first) = georeferenced();
    // the GEODATA goes while its entry stays behind
    doc.objects.remove(&first);
    assert!(doc.model_space_geodata().is_none());
    assert!(doc.model_space_geodata_handle().is_none());

    let geodata = GeoData::georeference(&krovak(), 6, design_point(), reference_point());
    let second = doc.set_model_space_geodata(geodata).unwrap();
    assert_ne!(second, first);
    assert_linked(&doc, second);
}

#[test]
fn a_stale_entry_before_a_live_one_is_skipped_and_the_set_leaves_one_entry() {
    let (mut doc, live) = georeferenced();
    let dictionary = doc.extension_dictionary_handle(model_space(&doc)).unwrap();
    let stale = doc.allocate_handle();
    if let Some(ObjectType::Dictionary(d)) = doc.objects.get_mut(&dictionary) {
        d.entries
            .insert(0, (GEODATA_DICTIONARY_KEY.to_string(), stale));
        d.entries
            .push((GEODATA_DICTIONARY_KEY.to_string(), doc_stale_marker()));
    }
    assert_eq!(doc.model_space_geodata_handle(), Some(live));

    let geodata = GeoData::georeference(&krovak(), 6, design_point(), reference_point());
    assert_eq!(doc.set_model_space_geodata(geodata), Some(live));
    assert_linked(&doc, live);
}

/// A second handle that names nothing.
fn doc_stale_marker() -> Handle {
    Handle::new(0xFFFF_FFF0)
}

#[test]
fn a_document_without_model_space_has_no_georeference_to_set() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let name = doc.block_records.get("*Model_Space").unwrap().name.clone();
    doc.block_records.remove(&name);
    assert!(doc.model_space_geodata().is_none());
    let geodata = GeoData::georeference(&krovak(), 6, Vector3::default(), Vector3::default());
    assert_eq!(doc.set_model_space_geodata(geodata), None);
}
