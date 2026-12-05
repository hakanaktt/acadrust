//! A layer's material (LAYER group code 347) survives a DXF round trip. AutoCAD writes 347 on every
//! layer from R2007 on (ACadSharp's `sample_AC1021_ascii.dxf` … `sample_AC1032_ascii.dxf`: 21 of 21
//! and 19 of 19 layers), and the DWG reader and writer keep `Layer::material`, but the DXF reader
//! ignored 347 and the DXF writer never wrote it, so the layer came back with no material.

use std::io::Cursor;

use acadrust::objects::{Material, ObjectType};
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter, Handle};

/// A drawing whose layer "0" uses the material "Tiles".
fn drawing(version: DxfVersion) -> CadDocument {
    let mut doc = CadDocument::with_version(version);
    let handle = doc.allocate_handle();
    let dictionary = doc.header.acad_material_dict_handle;
    let mut material = Material::new();
    material.name = "Tiles".to_string();
    material.handle = handle;
    material.owner = dictionary;
    doc.objects.insert(handle, ObjectType::Material(Box::new(material)));
    if let Some(ObjectType::Dictionary(entries)) = doc.objects.get_mut(&dictionary) {
        entries.add_entry("Tiles", handle);
    }
    doc.layers.get_mut("0").unwrap().material = handle;
    doc
}

fn through_dxf(doc: &CadDocument) -> CadDocument {
    let bytes = DxfWriter::new(doc).write_to_vec().unwrap();
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

/// The name of the material layer "0" points at, if any.
fn layer_material(doc: &CadDocument) -> Option<String> {
    let handle: Handle = doc.layers.get("0")?.material;
    match doc.objects.get(&handle)? {
        ObjectType::Material(material) => Some(material.name.clone()),
        _ => None,
    }
}

#[test]
fn a_layer_material_survives_a_dxf_round_trip() {
    for version in [DxfVersion::AC1021, DxfVersion::AC1024, DxfVersion::AC1032] {
        let doc = drawing(version);
        assert_eq!(layer_material(&doc).as_deref(), Some("Tiles"));
        assert_eq!(
            layer_material(&through_dxf(&doc)).as_deref(),
            Some("Tiles"),
            "layer material ({version:?})"
        );
    }
}

/// Group codes and values of the LAYER record named "0" in an ASCII DXF.
fn layer_zero_codes(dxf: &str) -> Vec<(i32, String)> {
    let lines: Vec<&str> = dxf.lines().collect();
    let mut records: Vec<Vec<(i32, String)>> = Vec::new();
    let mut inside = false;
    for pair in lines.chunks(2) {
        let [code, value] = pair else { break };
        let Ok(code) = code.trim().parse::<i32>() else {
            continue;
        };
        if code == 0 {
            inside = value.trim() == "LAYER";
            if inside {
                records.push(Vec::new());
            }
        } else if inside {
            records
                .last_mut()
                .unwrap()
                .push((code, value.trim().to_string()));
        }
    }
    records
        .into_iter()
        .find(|record| {
            record
                .iter()
                .any(|(code, value)| *code == 2 && value == "0")
        })
        .expect("layer 0 is written")
}

#[test]
fn the_dxf_writer_writes_group_347_from_r2007() {
    for version in [DxfVersion::AC1021, DxfVersion::AC1024, DxfVersion::AC1032] {
        let doc = drawing(version);
        let expected = format!("{:X}", doc.layers.get("0").unwrap().material.value());
        let text = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
        assert!(
            layer_zero_codes(&text)
                .iter()
                .any(|(code, value)| *code == 347 && *value == expected),
            "no 347 on layer 0 ({version:?})"
        );
    }
}

#[test]
fn the_dxf_writer_leaves_347_out_before_r2007() {
    let doc = drawing(DxfVersion::AC1018);
    let text = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
    assert!(!layer_zero_codes(&text).iter().any(|(code, _)| *code == 347));
}
