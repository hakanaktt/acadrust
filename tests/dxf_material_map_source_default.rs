//! AutoCAD leaves a MATERIAL map's source code out of DXF when the source is a file (1) and writes
//! it only for the other sources (0 = scene, 2 = procedural): ACadSharp's `sample_AC1032_ascii.dxf`
//! writes "Aluminum Cast" with a diffuse file name and no group 72, while the same material read
//! from `sample_AC1032.dwg` has diffuse source 1. The DXF reader kept its own default (0), so these
//! maps read as "scene", and the DWG writer, which writes a file name only for source 1, then
//! dropped the file name.

use std::io::Cursor;

use acadrust::objects::{Material, ObjectType};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfVersion};

/// A minimal AC1032 DXF holding one MATERIAL record, with the given body after the name.
fn dxf_with_material(body: &str) -> String {
    format!(
        "  0\nSECTION\n  2\nHEADER\n  9\n$ACADVER\n  1\nAC1032\n  0\nENDSEC\n\
         \x20 0\nSECTION\n  2\nOBJECTS\n\
         \x20 0\nDICTIONARY\n  5\nC\n330\n0\n100\nAcDbDictionary\n  3\nACAD_MATERIAL\n350\n1A\n\
         \x20 0\nDICTIONARY\n  5\n1A\n330\nC\n100\nAcDbDictionary\n  3\nTiles\n350\n1B\n\
         \x20 0\nMATERIAL\n  5\n1B\n330\n1A\n100\nAcDbMaterial\n  1\nTiles\n{body}\
         \x20 0\nENDSEC\n  0\nEOF\n"
    )
}

fn read_dxf(text: &str) -> CadDocument {
    DxfReader::from_reader(Cursor::new(text.as_bytes().to_vec()))
        .unwrap()
        .read()
        .unwrap()
}

fn material<'a>(doc: &'a CadDocument, name: &str) -> &'a Material {
    doc.objects
        .values()
        .find_map(|object| match object {
            ObjectType::Material(m) if m.name == name => Some(m),
            _ => None,
        })
        .expect("the material is read")
}

/// The map file name (code) and source code of each of the six MATERIAL maps.
const MAPS: [(&str, i32, i32); 6] = [
    ("diffuse", 3, 72),
    ("specular", 4, 77),
    ("reflection", 6, 171),
    ("opacity", 7, 175),
    ("bump", 8, 179),
    ("refraction", 9, 273),
];

fn map_source(m: &Material, name: &str) -> u8 {
    match name {
        "diffuse" => m.diffuse_map.source,
        "specular" => m.specular_map.source,
        "reflection" => m.reflection_map.source,
        "opacity" => m.opacity_map.source,
        "bump" => m.bump_map.source,
        "refraction" => m.refraction_map.source,
        _ => unreachable!(),
    }
}

#[test]
fn an_omitted_map_source_reads_as_a_file() {
    let doc = read_dxf(&dxf_with_material(""));
    let m = material(&doc, "Tiles");
    for (name, _, _) in MAPS {
        assert_eq!(map_source(m, name), 1, "{name} map source");
    }
}

#[test]
fn a_written_map_source_is_kept() {
    for source in [0, 1, 2] {
        let body: String = MAPS
            .iter()
            .map(|(_, _, code)| format!("{code}\n{source}\n"))
            .collect();
        let doc = read_dxf(&dxf_with_material(&body));
        let m = material(&doc, "Tiles");
        for (name, _, _) in MAPS {
            assert_eq!(map_source(m, name), source, "{name} map source {source}");
        }
    }
}

#[test]
fn a_map_file_name_without_a_source_survives_saving_as_dwg() {
    let doc = read_dxf(&dxf_with_material("  3\nC:\\Textures\\tiles.png\n"));
    assert_eq!(
        material(&doc, "Tiles").diffuse_map.file_name,
        "C:\\Textures\\tiles.png"
    );

    let mut doc = doc;
    doc.version = DxfVersion::AC1032;
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    let m = material(&back, "Tiles");
    assert_eq!(m.diffuse_map.source, 1);
    assert_eq!(m.diffuse_map.file_name, "C:\\Textures\\tiles.png");
}
