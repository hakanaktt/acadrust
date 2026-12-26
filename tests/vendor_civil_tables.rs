//! The vendor sweep of the schedule tables: every `AECC_LEGEND_TABLE`,
//! `AECC_ALIGNMENT_TABLE`, `AECC_PIPE_STRUCTURE_TABLE` and
//! `AECC_PRESSURE_PART_TABLE` record of the AutoCAD 2026 sample
//! drawings decodes through the shared table grammar
//! (`ToolsetEntity::segment_table` — the parcel segment table's
//! reader, opened for these classes by the vendorread leg). The four
//! classes entered the entity registry this leg. Runs when
//! `ACADRUST_VENDOR_SAMPLE_DIR` is set (the vendor `samples/` folder;
//! the drawings are never committed).
//!
//! Oracle (census
//! `artifacts/2026-12-14_samplefolders/sample_scan_decode.tsv`): 12
//! legend records (CH-DE DGM 7, DE_DGM 4, AT_Stilbeispiele 1), 6
//! alignment records (CH-DE Strasse 4, CH Beispielprojekt 1,
//! AT_Stilbeispiele 1), 8 pipe structure records (Kanal 6,
//! Kanalnetzänderung 1, Schachtskizzen 1), 2 pressure part records
//! (Druckleitung 2).
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{cpp_class_name, CivilKind};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

/// The class's records in one drawing, decoded through the shared
/// table grammar; returns the members counts in stream order. Panics
/// on any shape the grammar does not map.
fn sweep(
    path: &std::path::Path,
    name: &str,
    class: &str,
    cpp: &str,
    expected: usize,
) -> Vec<usize> {
    let mut reader = DwgReader::from_file(path).expect("vendor drawing opens");
    let doc = reader.read().expect("vendor drawing parses");
    let mut members = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else {
            continue;
        };
        if a.dxf_name != class {
            continue;
        }
        let handle = x.common.handle.value();
        assert_eq!(
            a.civil_kind(),
            Some(CivilKind::Label),
            "{name} {handle:#x}: registered Label class"
        );
        assert_eq!(
            cpp_class_name(&a.dxf_name),
            Some(cpp),
            "{name}: wrong C++ class name"
        );
        let table = a
            .segment_table()
            .unwrap_or_else(|| panic!("{name} {handle:#x}: table does not decode"));
        // The shared grammar's fields: the state word's high nibble is
        // 2 in every record (the member/pair form family), the table
        // style is always linked, no record pairs with a sibling
        // table, and every record lists at least one member row.
        assert_eq!(
            table.state & 0xF0,
            0x20,
            "{name} {handle:#x}: the state family"
        );
        assert!(
            table.table_style.is_some(),
            "{name} {handle:#x}: the table style"
        );
        assert!(table.sibling.is_none(), "{name} {handle:#x}: no sibling");
        assert!(!table.members.is_empty(), "{name} {handle:#x}: member rows");
        members.push(table.members.len());
    }
    assert_eq!(members.len(), expected, "{name}: record count");
    members
}

#[test]
fn vendor_civil_tables_decode() {
    let Some(dir) = std::env::var_os("ACADRUST_VENDOR_SAMPLE_DIR") else {
        println!("ACADRUST_VENDOR_SAMPLE_DIR not set — nothing to sweep");
        return;
    };
    let dir = std::path::PathBuf::from(dir);

    // The legend tables: 12 records. The DGM drawings' tables list two
    // member rows each; the AT style-example's one table lists ten.
    let mut legend = sweep(
        &dir.join("CH-DE-Beispielzeichnung_DGM_2026.dwg"),
        "CH-DE-Beispielzeichnung_DGM_2026.dwg",
        "AECC_LEGEND_TABLE",
        "AeccDbLegendScheduleTable",
        7,
    );
    legend.extend(sweep(
        &dir.join("DE_DGM 2026.DWG"),
        "DE_DGM 2026.DWG",
        "AECC_LEGEND_TABLE",
        "AeccDbLegendScheduleTable",
        4,
    ));
    legend.extend(sweep(
        &dir.join("AT_Stilbeispiele_AN06.dwg"),
        "AT_Stilbeispiele_AN06.dwg",
        "AECC_LEGEND_TABLE",
        "AeccDbLegendScheduleTable",
        1,
    ));
    assert_eq!(legend.len(), 12, "12 legend table records");
    assert_eq!(
        *legend.last().expect("the AT legend table"),
        2,
        "the AT style example's legend lists two rows"
    );

    // The alignment tables: 6 records. The Strasse drawing's one
    // volume table lists fourteen rows, its three element tables two.
    let mut strasse = sweep(
        &dir.join("CH-DE-Beispielzeichnung_Strasse_2026.dwg"),
        "CH-DE-Beispielzeichnung_Strasse_2026.dwg",
        "AECC_ALIGNMENT_TABLE",
        "AeccDbAlignmentTable",
        4,
    );
    strasse.sort();
    assert_eq!(
        strasse,
        vec![2, 2, 2, 14],
        "Strasse: three 2-row + one 14-row table"
    );
    let ch = sweep(
        &dir.join("CH Beispielprojekt 2017.dwg"),
        "CH Beispielprojekt 2017.dwg",
        "AECC_ALIGNMENT_TABLE",
        "AeccDbAlignmentTable",
        1,
    );
    assert_eq!(ch, vec![6], "CH Beispielprojekt: one 6-row table");
    let at = sweep(
        &dir.join("AT_Stilbeispiele_AN06.dwg"),
        "AT_Stilbeispiele_AN06.dwg",
        "AECC_ALIGNMENT_TABLE",
        "AeccDbAlignmentTable",
        1,
    );
    assert_eq!(at, vec![10], "AT style example: one 10-row alignment table");

    // The pipe structure tables: 8 records, every one a single-member
    // table.
    let mut pipe = sweep(
        &dir.join("DE_Kanal 2026.DWG"),
        "DE_Kanal 2026.DWG",
        "AECC_PIPE_STRUCTURE_TABLE",
        "AeccDbPipeAndStructureTable",
        6,
    );
    pipe.extend(sweep(
        &dir.join("Kanalnetzänderung/DE_Kanalnetzänderung_2026.dwg"),
        "DE_Kanalnetzänderung_2026.dwg",
        "AECC_PIPE_STRUCTURE_TABLE",
        "AeccDbPipeAndStructureTable",
        1,
    ));
    pipe.extend(sweep(
        &dir.join("Schachtskizzen/DE_Schachtskizzen_2026.dwg"),
        "DE_Schachtskizzen_2026.dwg",
        "AECC_PIPE_STRUCTURE_TABLE",
        "AeccDbPipeAndStructureTable",
        1,
    ));
    assert_eq!(pipe.len(), 8, "8 pipe structure table records");
    assert!(
        pipe.iter().all(|&m| m == 1),
        "every pipe table lists one member row"
    );

    // The pressure part tables: 2 records in the one drawing, both
    // single-member and both pairing with the same table style.
    sweep(
        &dir.join("DE_Druckleitung 2026.DWG"),
        "DE_Druckleitung 2026.DWG",
        "AECC_PRESSURE_PART_TABLE",
        "AeccDbPressurePartTable",
        2,
    );
    println!("swept: 12 legend + 6 alignment + 8 pipe structure + 2 pressure part table records, all decoded");
}
