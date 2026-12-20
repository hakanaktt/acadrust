//! $DIMMZF, $DIMMZS, $DIMALTMZF and $DIMALTMZS are not in the DXF header AutoCAD writes, and it reports each as
//! "Unknown header variable" when it reads one: a drawing that keeps their defaults does not write them.

use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DxfWriter};

const NAMES: [&str; 4] = ["$DIMALTMZF", "$DIMALTMZS", "$DIMMZF", "$DIMMZS"];

fn written(doc: &CadDocument, tag: &str) -> String {
    let path = std::env::temp_dir().join(format!("acadrust_mz_header_{tag}.dxf"));
    DxfWriter::new(doc).write_to_file(&path).expect("write dxf");
    let text = std::fs::read_to_string(&path).expect("read dxf");
    std::fs::remove_file(&path).unwrap();
    text
}

#[test]
fn default_values_are_not_written() {
    let text = written(&CadDocument::with_version(DxfVersion::AC1032), "default");

    for name in NAMES {
        assert!(
            !text.lines().any(|line| line.trim() == name),
            "{name} written"
        );
    }
}

#[test]
fn changed_values_are_still_written() {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    doc.header.dim_alt_mzf = 2.5;
    doc.header.dim_alt_mzs = "yy".to_string();
    doc.header.dim_mzf = 1.5;
    doc.header.dim_mzs = "xx".to_string();
    let text = written(&doc, "changed");

    for name in NAMES {
        assert!(
            text.lines().any(|line| line.trim() == name),
            "{name} missing"
        );
    }
}
