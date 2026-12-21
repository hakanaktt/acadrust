//! DXF DIMENSION group 70: bit 32 says the dimension's own block is referenced by this dimension only, so it is written
//! only for a dimension that has a block.

use acadrust::entities::{Dimension, DimensionAligned};
use acadrust::types::Vector3;
use acadrust::{CadDocument, DxfWriter, EntityType};

/// Group 70 of the first DIMENSION the writer makes of an aligned dimension with this block name.
fn flags(block: &str, user_text: bool, tag: &str) -> i16 {
    let mut doc = CadDocument::new();
    let mut d = DimensionAligned::new(Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 0.0));
    d.base.block_name = block.to_string();
    d.base.text_user_positioned = user_text;
    doc.add_entity(EntityType::Dimension(Box::new(Dimension::Aligned(d))))
        .unwrap();

    let path = std::env::temp_dir().join(format!("acadrust_dim_flag_{tag}.dxf"));
    DxfWriter::new(&doc)
        .write_to_file(&path)
        .expect("write dxf");
    let text = std::fs::read_to_string(&path).expect("read dxf");
    std::fs::remove_file(&path).unwrap();

    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    let entities = lines
        .iter()
        .position(|l| *l == "ENTITIES")
        .expect("ENTITIES");
    let start = entities
        + lines[entities..]
            .iter()
            .position(|l| *l == "DIMENSION")
            .expect("DIMENSION");
    lines[start + 1..]
        .chunks(2)
        .find(|pair| pair[0] == "70")
        .map(|pair| pair[1].parse().expect("group 70"))
        .expect("no group 70")
}

#[test]
fn a_dimension_without_a_block_does_not_claim_one() {
    assert_eq!(flags("", false, "none") & 32, 0);
}

#[test]
fn a_dimension_without_a_block_with_placed_text_does_not_claim_one() {
    assert_eq!(flags("", true, "none_text") & (32 | 128), 128);
}

#[test]
fn a_dimension_with_its_block_says_so() {
    assert_eq!(flags("*D1", false, "block") & 32, 32);
}
