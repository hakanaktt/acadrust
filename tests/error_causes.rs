//! An error that stands for another one says what the first one said.
#![cfg(feature = "import")]

use acadrust::io::import::gltf::GltfImporter;
use acadrust::io::interchange::read_gltf_bytes;

/// A JSON text whose byte 9 is not UTF-8.
const BAD_JSON: &[u8; 12] = b"{\"asset\":\xFF1}";

fn glb(json: &[u8]) -> Vec<u8> {
    let mut out = b"glTF".to_vec();
    for word in [2, 20 + json.len() as u32, json.len() as u32, 0x4E4F_534A] {
        out.extend(word.to_le_bytes());
    }
    out.extend(json);
    out
}

#[test]
fn gltf_text_that_is_not_utf8_names_the_byte() {
    let error = read_gltf_bytes(BAD_JSON, None).unwrap_err().to_string();
    assert!(error.contains("from index 9"), "{error}");
}

#[test]
fn glb_json_that_is_not_utf8_names_the_byte() {
    let error = read_gltf_bytes(&glb(BAD_JSON), None).unwrap_err().to_string();
    assert!(error.contains("from index 9"), "{error}");
}

#[test]
fn imported_glb_json_that_is_not_utf8_names_the_byte() {
    let error = GltfImporter::from_bytes(glb(BAD_JSON)).import().unwrap_err().to_string();
    assert!(error.contains("from index 9"), "{error}");
}
