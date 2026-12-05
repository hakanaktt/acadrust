//! The built-in materials (ByLayer, ByBlock, Global) are written in the minimal form, but a map
//! matrix that is not the identity is kept. AutoCAD writes its Global material that way: in
//! ACadSharp's `sample_AC1032_ascii.dxf` it has only the diffuse, reflection, opacity and bump map
//! matrices (43, 49, 142, 144, scale 0.0208) and 94. The writer dropped the matrices, so Global came
//! back with identity maps.

use std::io::Cursor;

use acadrust::objects::{Material, ObjectType};
use acadrust::{CadDocument, DxfReader, DxfVersion, DxfWriter};

const SCALE: f64 = 0.0208;

fn scaled() -> [f64; 16] {
    let mut matrix = [0.0; 16];
    matrix[0] = SCALE;
    matrix[5] = SCALE;
    matrix[10] = 1.0;
    matrix[15] = 1.0;
    matrix
}

fn identity() -> [f64; 16] {
    let mut matrix = [0.0; 16];
    for i in [0, 5, 10, 15] {
        matrix[i] = 1.0;
    }
    matrix
}

/// A drawing with a built-in material whose diffuse, reflection, opacity and bump maps are scaled.
fn drawing(name: &str) -> CadDocument {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let handle = doc.allocate_handle();
    let dictionary = doc.header.acad_material_dict_handle;
    let mut material = Material::new();
    material.name = name.to_string();
    material.handle = handle;
    material.owner = dictionary;
    material.diffuse_map.transform = scaled();
    material.reflection_map.transform = scaled();
    material.opacity_map.transform = scaled();
    material.bump_map.transform = scaled();
    doc.objects.insert(handle, ObjectType::Material(Box::new(material)));
    if let Some(ObjectType::Dictionary(entries)) = doc.objects.get_mut(&dictionary) {
        entries.add_entry(name, handle);
    }
    doc
}

fn material<'a>(doc: &'a CadDocument, name: &str) -> &'a Material {
    doc.objects
        .values()
        .find_map(|object| match object {
            ObjectType::Material(m) if m.name == name => Some(m),
            _ => None,
        })
        .expect("the material comes back")
}

/// Group codes of the MATERIAL record named `name`, without the common object codes.
fn material_codes(dxf: &str, name: &str) -> Vec<i32> {
    let lines: Vec<&str> = dxf.lines().collect();
    let mut records: Vec<Vec<(i32, String)>> = Vec::new();
    let mut inside = false;
    for pair in lines.chunks(2) {
        let [code, value] = pair else { break };
        let Ok(code) = code.trim().parse::<i32>() else {
            continue;
        };
        if code == 0 {
            inside = value.trim() == "MATERIAL";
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
                .any(|(code, value)| *code == 1 && value == name)
        })
        .expect("the material is written")
        .into_iter()
        .map(|(code, _)| code)
        .filter(|code| ![5, 102, 330, 360, 100, 1].contains(code) && *code < 1000)
        .collect()
}

#[test]
fn a_built_in_material_keeps_its_map_matrices_through_dxf() {
    for name in ["Global", "ByLayer", "ByBlock"] {
        let bytes = DxfWriter::new(&drawing(name)).write_to_vec().unwrap();
        let back = DxfReader::from_reader(Cursor::new(bytes))
            .unwrap()
            .read()
            .unwrap();
        let m = material(&back, name);
        assert_eq!(m.diffuse_map.transform, scaled(), "{name} diffuse");
        assert_eq!(m.reflection_map.transform, scaled(), "{name} reflection");
        assert_eq!(m.opacity_map.transform, scaled(), "{name} opacity");
        assert_eq!(m.bump_map.transform, scaled(), "{name} bump");
        assert_eq!(m.specular_map.transform, identity(), "{name} specular");
    }
}

#[test]
fn a_built_in_material_stays_in_the_minimal_form() {
    let text =
        String::from_utf8(DxfWriter::new(&drawing("Global")).write_to_vec().unwrap()).unwrap();
    let codes = material_codes(&text, "Global");
    let allowed = [72, 94, 43, 49, 142, 144];
    assert!(
        codes.iter().all(|code| allowed.contains(code)),
        "unexpected codes in the built-in material: {codes:?}"
    );
    // Identity matrices are left out, as AutoCAD does.
    assert!(!codes.contains(&47) && !codes.contains(&147));
    assert_eq!(codes.iter().filter(|code| **code == 43).count(), 16);
}
