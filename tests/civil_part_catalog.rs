//! The typed part-catalog reader against hand-written fixtures and, when
//! `ACADRUST_PART_CATALOG_DIR` names one, the installed `Pipes Catalog`
//! folder: every part-size identity the corpus's 332 `AECC_NETWORK_PART_DEF`
//! records collapse to (the 2026-11-28 pipe-parts census) resolves against
//! the catalog set the folder holds.
//!
//! The fixtures are invented (no installed-catalog content; the element
//! and attribute vocabulary is the format's grammar). The installed-catalog
//! gate carries no vendor GUIDs either: it finds each identity by the
//! row-pick fields and the size name the in-DWG definition replays.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::partcatalog::{CatalogSet, PartFamily, Row, Value};
use std::path::Path;

/// A hand-written manifest: one chapter, one part, invented ids and names.
const FIXTURE_MANIFEST: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<pXML id="12345678-1234-4678-8234-567812345678" version="1.0" name="Test Pipe Catalog" xml:lang="en" xmlns:xlink="http://www.w3.org/1999/xlink">
	<Desc>Hand-written test catalog</Desc>
	<DefaultLinearUnits>inch</DefaultLinearUnits>
	<Chapter name="Round Pipes">Round Pipes
		<Part name="TestRoundConcretePipe" id="11111111-2222-4333-8444-555555555555">
			<Desc>Test round pipe</Desc>
			<Images>
				<Image>
					<URL xlink:title="Test round pipe" xlink:href="Round Pipes\TestRoundConcretePipe.bmp" xlink:show="embed" xlink:actuate="onLoad"/>
				</Image>
			</Images>
			<TableRef>
				<URL xlink:href="Round Pipes\TestRoundConcretePipe.xml"/>
			</TableRef>
			<Extrinsics>
				<Extrinsic name="AeccPartSearchAttribList">
					<AeccPartSearchAttribList domain="Pipe_Domain" part_type="Pipe" part_subtype="Undefined" part_shape="SweptShape_Circular" placeholder="False" hidepart="False"/>
				</Extrinsic>
			</Extrinsics>
		</Part>
	</Chapter>
</pXML>"#;

/// A hand-written keyed table for the manifest's part: three rows keyed
/// by their `ColumnUnique`, invented values.
const FIXTURE_TABLE: &str = r#"<?xml version="1.0"?>
<LandPart desc="Part Table" version="1.0" xmlns:xlink="http://www.w3.org/1999/xlink" fixColumn="C1">
	<ColumnConstView desc="Parameter-driven Display" id="CCV1" viewKey="3d" viewName="AeccPartRecipe" pathsRelativeTo="Table">
		<Images>
			<Image>
				<URL xlink:title="Part Reference Image" xlink:href="TestRoundConcretePipe.bmp"/>
			</Image>
		</Images>
		<Recipe>TestRoundConcretePipe.dwg</Recipe>
	</ColumnConstView>
	<ColumnUnique desc="Primary Key" datatype="string" name="UUID" visible="0">
		<RowUnique id="r0">aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa0</RowUnique>
		<RowUnique id="r1">aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa1</RowUnique>
		<RowUnique id="r2">aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa2</RowUnique>
	</ColumnUnique>
	<Column desc="Inner Diameter" dataType="float" unit="inch" name="PID" id="C1" visible="1" context="PipeInnerDiameter" index="0">
		<Row id="r0">12.0000</Row>
		<Row id="r1">15.0000</Row>
		<Row id="r2">18.0000</Row>
	</Column>
	<Column desc="Wall Thickness" dataType="float" unit="inch" name="WTh" id="C2" visible="1" context="WallThickness" index="0">
		<Row id="r0">2.0000</Row>
		<Row id="r1">2.2500</Row>
		<Row id="r2">2.5000</Row>
	</Column>
	<ColumnConstList desc="Flow Coefficient" dataType="float" unit="" name="ACMan" id="CCL1" visible="1" context="FlowAnalysis_Manning" index="0">
		<Item id="i0">0.0130</Item>
		<Item id="i1">0.0090</Item>
	</ColumnConstList>
	<ColumnConst desc="Part Name" dataType="string" unit="" name="PrtNm" id="CC3" visible="0" context="Catalog_PartName" index="0">TestRoundConcretePipe</ColumnConst>
	<ColumnConst desc="Part Id" dataType="string" unit="" name="PrtID" id="CC4" visible="0" context="Catalog_PartId" index="0">11111111-2222-4333-8444-555555555555</ColumnConst>
	<ColumnConst desc="Material" dataType="string" unit="" name="Mat" id="CC5" visible="0" context="Catalog_Material" index="0">Test Material</ColumnConst>
	<ColumnCalc desc="Part Size Name" dataType="string" unit="" name="PrtSN" id="CCA0" visible="1" context="Catalog_PartSizeName" index="0">FormatNumber($PID,0) + " inch Test Pipe"</ColumnCalc>
	<ColumnCalc desc="Body Diameter  1" dataType="float" unit="inch" name="BdyD1" id="CCA1" visible="0" context="BodyGeometry_Diameter" index="1">$PID</ColumnCalc>
</LandPart>"#;

/// The fixture catalog, laid out on disk the way an installed one is (a
/// `.apc` at a folder root, the family tables under it) so the `TableRef`
/// resolution runs for real.
fn fixture_catalog() -> (std::path::PathBuf, CatalogSet) {
    let out = std::env::temp_dir().join(format!("acadrust-part-catalog-{}", std::process::id()));
    let manifest = out.join("Test Pipe Catalog/Test Pipe Catalog.apc");
    let table = out.join("Test Pipe Catalog/Round Pipes/TestRoundConcretePipe.xml");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::create_dir_all(table.parent().unwrap()).unwrap();
    std::fs::write(&manifest, FIXTURE_MANIFEST).unwrap();
    std::fs::write(&table, FIXTURE_TABLE).unwrap();
    let set = CatalogSet::open(&out).unwrap();
    (out, set)
}

/// The semantic gate, on the fixture: an in-DWG part definition's identity
/// (`CatID` = the manifest's `pXML` `id`, `PrtID` = the manifest part's,
/// `BTRowID` = the table's row key) resolves to its catalog row, to the
/// digits.
#[test]
fn the_fixture_gate_row_resolves_to_the_table_digits() {
    let (dir, set) = fixture_catalog();
    let cat = set.by_id("12345678-1234-4678-8234-567812345678").unwrap();
    assert_eq!(cat.name, "Test Pipe Catalog");
    assert_eq!(cat.default_linear_units, "inch");
    let (_, family) = cat.family_by_id("11111111-2222-4333-8444-555555555555").unwrap();
    assert_eq!(family.name, "TestRoundConcretePipe");
    assert_eq!(family.description, "Test round pipe");
    let search = family.search.clone().unwrap();
    assert_eq!((search.domain.as_str(), search.part_type.as_str(), search.part_shape.as_str()), ("Pipe_Domain", "Pipe", "SweptShape_Circular"));
    assert_eq!(family.images, vec![r"Round Pipes\TestRoundConcretePipe.bmp".to_string()]);
    // The TableRef resolves under the manifest's folder.
    let table: PartFamily = set.family_table("12345678-1234-4678-8234-567812345678", "11111111-2222-4333-8444-555555555555").unwrap().unwrap();
    assert_eq!(table.name, "TestRoundConcretePipe");
    assert_eq!(table.recipe, "TestRoundConcretePipe.dwg");
    assert_eq!(table.row_count(), 3);
    let r = table.row_by_unique("aaaaaaaa-aaaa-4aaa-8aaa-aaaaaaaaaaa2").unwrap();
    // To the digits: f64 equality on every number the definition replays.
    assert_eq!(r.value("PID").unwrap(), Value::Number(18.0));
    assert_eq!(r.value("WTh").unwrap(), Value::Number(2.5));
    assert_eq!(r.value("BdyD1").unwrap(), Value::Number(18.0));
    // The choices column carries no per-row pick: the replayed value is
    // matched against the column's choices.
    r.value("ACMan").unwrap_err();
    assert!(r.choices("ACMan").unwrap().iter().any(|v| v.number() == Some(0.013)));
    // The identity constants and the size name.
    assert_eq!(r.value("PrtNm").unwrap(), Value::Text("TestRoundConcretePipe".into()));
    assert_eq!(r.value("PrtID").unwrap(), Value::Text("11111111-2222-4333-8444-555555555555".into()));
    assert_eq!(r.value("Mat").unwrap(), Value::Text("Test Material".into()));
    assert_eq!(r.size_name().unwrap(), "18 inch Test Pipe");
    // Context lookups carry the field's unit story.
    assert_eq!(table.column_by_context("PipeInnerDiameter").unwrap().unit, "inch");
    _ = std::fs::remove_dir_all(dir);
}

/// One corpus part-size identity: the in-DWG snapshot's family, size name
/// and the row-pick fields it replays (2026-11-28 pipe-parts census,
/// `nets.jsonl` — the Civil Tutorials Drawings' part definitions). No
/// vendor GUIDs: the identity is found by the fields and size name it
/// replays. A structure's size name does not pin its row (the frame
/// height is no part of it), so the fields carry it; range parameters
/// (user-set, not row picks) stay out.
struct Identity {
    /// The definition's family (`PrtNm`), for the failure messages.
    family: &'static str,
    size_name: &'static str,
    /// The row-pick fields the definition replays, exact.
    fields: &'static [(&'static str, f64)],
    /// `true` for the Part-Builder-3b user part: a family no installed
    /// catalog holds (graceful absence, never an error).
    custom: bool,
}

/// The 14 identities the corpus's 332 part definitions collapse to; the
/// last is the custom vault the tutorial builds.
const IDENTITIES: &[Identity] = &[
    Identity { family: "AeccCircularConcretePipe_Imperial", size_name: "12 inch Concrete Pipe", fields: &[("PID", 12.0), ("WTh", 2.0), ("BdyD1", 12.0)], custom: false },
    Identity { family: "AeccCircularConcretePipe_Imperial", size_name: "18 inch Concrete Pipe", fields: &[("PID", 18.0), ("WTh", 2.5), ("ACMan", 0.013), ("BdyD1", 18.0)], custom: false },
    // Quantities-1's 18-inch definition carries another table's row GUID
    // (the tables reuse row GUIDs) and a user-set wall thickness, so its
    // row keys by the diameter alone.
    Identity { family: "AeccCircularConcretePipe_Imperial", size_name: "18 inch Concrete Pipe", fields: &[("PID", 18.0)], custom: false },
    Identity { family: "AeccCircularConcretePipe_Imperial", size_name: "24 inch Concrete Pipe", fields: &[("PID", 24.0), ("WTh", 3.0), ("BdyD1", 24.0)], custom: false },
    Identity { family: "AeccCircularConcretePipe_Metric", size_name: "450 mm Concrete Pipe", fields: &[("PID", 450.0), ("WTh", 100.0), ("BdyD1", 450.0)], custom: false },
    // Part Builder-3a/3b's 8-inch PVC definitions keep a wall thickness of
    // 0.24 where the installed table has 0.28 (a snapshot drift, recorded
    // below), so the row keys by the diameter.
    Identity { family: "AeccCircularPvcPipe_Imperial", size_name: "8 inch PVC Pipe", fields: &[("PID", 8.0)], custom: false },
    Identity { family: "AeccStructConcentricCylinder_Imperial", size_name: "Concentric Structure 48 dia 18 frame 24 cone 5 wall 6 floor", fields: &[("SID", 48.0), ("SFD", 18.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0), ("SFH", 4.0)], custom: false },
    Identity { family: "AeccStructConcentricCylinder_Imperial", size_name: "Concentric Structure 48 dia 24 frame 24 cone 5 wall 6 floor", fields: &[("SID", 48.0), ("SFD", 24.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0), ("SFH", 4.0)], custom: false },
    Identity { family: "AeccStructEccentricCylinder_Imperial", size_name: "Eccentric Structure 48 dia 18 frame 24 cone 5 wall 6 floor", fields: &[("SID", 48.0), ("SFD", 18.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0), ("SFH", 4.0)], custom: false },
    Identity { family: "AeccStructEccentricCylinder_Imperial", size_name: "Eccentric Structure 48 dia 24 frame 24 cone 5 wall 6 floor", fields: &[("SID", 48.0), ("SFD", 24.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0), ("SFH", 4.0)], custom: false },
    Identity { family: "AeccStructEccentricCylinder_Metric", size_name: "Eccentric Structure 1,500 dia 530 frame 900 cone 125 wall 150 floor", fields: &[("SID", 1500.0), ("SFD", 530.0), ("SCH", 900.0), ("WTh", 125.0), ("FTh", 150.0), ("SFH", 100.0)], custom: false },
    Identity { family: "AeccStructRectHeadwall_Imperial", size_name: "44 x 6 x 37 inch Concrete Rectangular Headwall", fields: &[("SHBW", 44.0), ("SBSH", 37.0), ("SHBTh", 6.0)], custom: false },
    Identity { family: "AeccStructRectHeadwall_Imperial", size_name: "51 x 6 x 51 inch Concrete Rectangular Headwall", fields: &[("SHBW", 51.0), ("SBSH", 51.0), ("SHBTh", 6.0)], custom: false },
    // Part Builder-3b's user-built vault: an own family under the US
    // Imperial Structures catalog, in no installed table.
    Identity { family: "Vault 5106-LA with Top 5106-TL3-332", size_name: "Vault 5106-LA with Top 5106-TL3-332", fields: &[], custom: true },
];

/// A definition's replayed field agrees with a row when it equals the
/// row's own cell or pick. Only a row with no value there (a keyed
/// table's choices column) falls back to the column's choices; a
/// cross-product row's pick is its value, so rows differing only in a
/// pick the size name does not show stay apart.
fn agrees(r: &Row<'_>, column: &str, value: f64) -> bool {
    match r.value(column) {
        Ok(v) => v.number() == Some(value),
        Err(_) => r.choices(column).is_some_and(|ch| ch.iter().any(|v| v.number() == Some(value))),
    }
}

/// The families holding a row that agrees with an identity on its fields
/// and its size name.
fn resolves(set: &CatalogSet, id: &Identity) -> Result<Vec<String>, String> {
    let mut found = Vec::new();
    for c in &set.catalogs {
        for ch in &c.chapters {
            for f in &ch.parts {
                let Some(table) = set.family_table(&c.id, &f.id).map_err(|e| e.to_string())? else {
                    continue;
                };
                for r in table.rows() {
                    if r.size_name().map(|n| n == id.size_name).unwrap_or(false)
                        && id.fields.iter().all(|(column, v)| agrees(&r, column, *v))
                    {
                        found.push(f.name.clone());
                    }
                }
            }
        }
    }
    Ok(found)
}

/// The corpus gate: every identity resolves against the installed enu
/// catalog when `ACADRUST_PART_CATALOG_DIR` names its `Pipes Catalog`
/// folder (the folder that holds `US Imperial Pipes` & co).
#[test]
fn the_corpus_identities_resolve_against_the_installed_catalog() {
    let Some(dir) = std::env::var_os("ACADRUST_PART_CATALOG_DIR") else { return };
    let dir = Path::new(&dir);
    if !dir.exists() {
        return;
    }
    let set = CatalogSet::open(dir).unwrap();
    assert_eq!(set.catalogs.len(), 8, "the installed gravity catalogs");
    for id in IDENTITIES {
        let found = resolves(&set, id).unwrap();
        if id.custom {
            assert!(found.is_empty(), "{} is a user part, in no installed table", id.family);
        } else {
            assert_eq!(found, vec![id.family.to_string()], "{} resolves, in exactly its family", id.family);
        }
    }
    // The recorded snapshot drift: the tutorial's 8-inch PVC definitions
    // keep a wall thickness of 0.24 where the installed table's row has
    // 0.28 — the definitions were written against another catalog state.
    // The identity still resolves, by its diameter.
    let pvc = set.catalogs.iter().find_map(|c| c.family("AeccCircularPvcPipe_Imperial").map(|(_, f)| (c, f))).unwrap();
    let table = set.family_table(&pvc.0.id, &pvc.1.id).unwrap().unwrap();
    let r8 = table.rows().find(|r| r.value("PID").map(|v| v.number() == Some(8.0)).unwrap_or(false)).unwrap();
    assert_eq!(r8.size_name().unwrap(), "8 inch PVC Pipe");
    assert_eq!(r8.value("WTh").unwrap(), Value::Number(0.28));
}
