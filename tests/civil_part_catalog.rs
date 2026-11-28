//! The typed part-catalog reader against the fixture-embedded extracts and,
//! when `ACADRUST_PART_CATALOG_DIR` names one, the installed `Pipes
//! Catalog` folder: every part-size identity the corpus's 332
//! `AECC_NETWORK_PART_DEF` records collapse to (the 2026-11-28 pipe-parts
//! census) resolves against the catalog the identity's `CatID` names.

use acadrust::classes::civil::partcatalog::{CatalogSet, PartFamily, Value};
use std::path::Path;

/// The fixture catalog, laid out on disk the way the installed one is (a
/// `.apc` at a folder root, the family tables under it) so the `TableRef`
/// resolution runs for real.
fn fixture_catalog() -> (std::path::PathBuf, CatalogSet) {
    let out = std::env::temp_dir().join(format!("acadrust-part-catalog-{}", std::process::id()));
    let manifest = out.join("US Imperial Pipes/US Imperial Pipes.apc");
    let table = out.join("US Imperial Pipes/Circular Pipes/AeccCircularConcretePipe_Imperial.xml");
    std::fs::create_dir_all(manifest.parent().unwrap()).unwrap();
    std::fs::create_dir_all(table.parent().unwrap()).unwrap();
    std::fs::write(&manifest, include_str!("fixtures/partcatalog/US Imperial Pipes.apc")).unwrap();
    std::fs::write(&table, include_str!("fixtures/partcatalog/Circular Pipes/AeccCircularConcretePipe_Imperial.xml")).unwrap();
    let set = CatalogSet::open(&out).unwrap();
    (out, set)
}

/// The semantic gate: Pipe Networks-2.dwg's part definition 1601 (the
/// census's `BTRowID B5930E3F-…, PID 18.0, WTh 2.5, ACMan 0.013, size name
/// "18 inch Concrete Pipe"`) must match its catalog row, r2 of the concrete
/// pipe table, to the digits.
#[test]
fn the_semantic_gate_row_resolves_to_the_catalog_digits() {
    let (dir, set) = fixture_catalog();
    // The manifest is the in-DWG identity's CatID; its one family is the
    // identity's PrtID.
    let cat = set.by_id("16C49365-B844-484b-92CE-9A8ACE681B57").unwrap();
    assert_eq!(cat.name, "US Imperial Pipes");
    assert_eq!(cat.default_linear_units, "inch");
    let (_, family) = cat.family_by_id("30921980-2D9B-493A-88C5-6D10AEA8B835").unwrap();
    assert_eq!(family.name, "AeccCircularConcretePipe_Imperial");
    assert_eq!(family.description, "Concrete Pipe");
    let search = family.search.clone().unwrap();
    assert_eq!((search.domain.as_str(), search.part_type.as_str(), search.part_shape.as_str()), ("Pipe_Domain", "Pipe", "SweptShape_Circular"));
    // The TableRef resolves under the manifest's folder.
    let table: PartFamily = set.family_table("16C49365-B844-484b-92CE-9A8ACE681B57", "30921980-2D9B-493A-88C5-6D10AEA8B835").unwrap().unwrap();
    assert_eq!(table.name, "AeccCircularConcretePipe_Imperial");
    assert_eq!(table.recipe, "AeccCircularConcretePipe_Imperial.dwg");
    assert_eq!(table.row_count(), 5);
    let r = table.row_by_unique("B5930E3F-A457-4877-8037-67F3F4B28A88").unwrap();
    // To the digits: f64 equality on every number the definition replays.
    assert_eq!(r.value("PID").unwrap(), Value::Number(18.0));
    assert_eq!(r.value("WTh").unwrap(), Value::Number(2.5));
    assert_eq!(r.value("ACMan").unwrap(), Value::Number(0.013));
    assert_eq!(r.value("BdyD1").unwrap(), Value::Number(18.0));
    // The identity constants and the size name.
    assert_eq!(r.value("PrtNm").unwrap(), Value::Text("AeccCircularConcretePipe_Imperial".into()));
    assert_eq!(r.value("PrtID").unwrap(), Value::Text("30921980-2D9B-493A-88C5-6D10AEA8B835".into()));
    assert_eq!(r.value("PDom").unwrap(), Value::Text("Pipe_Domain".into()));
    assert_eq!(r.value("PTyp").unwrap(), Value::Text("Pipe".into()));
    assert_eq!(r.value("CSS").unwrap(), Value::Text("SweptShape_Circular".into()));
    assert_eq!(r.value("Mat").unwrap(), Value::Text("Reinforced Concrete Pipe".into()));
    assert_eq!(r.size_name().unwrap(), "18 inch Concrete Pipe");
    // Context lookups carry the field's unit story.
    assert_eq!(table.column_by_context("PipeInnerDiameter").unwrap().unit, "inch");
    std::fs::remove_dir_all(dir).ok();
}

/// One corpus part-size identity: the in-DWG snapshot's identity constants
/// and the row-pick fields it replays (2026-11-28 pipe-parts census,
/// `nets.jsonl`). A structure's size name does not pin its row (the frame
/// height is no part of it), so the row is the one that agrees on the
/// listed picks; range parameters (`SRS` is Min 12 / Max 6000 / Default 60)
/// are user-set, not row picks, and stay out.
struct Identity {
    family: &'static str,
    part_id: &'static str,
    catalog_id: &'static str,
    size_name: &'static str,
    row_id: Option<&'static str>,
    /// The row-pick fields the definition replays, exact.
    fields: &'static [(&'static str, f64)],
    /// `true` for the Part-Builder-3b user part: a PrtID the installed
    /// catalog deliberately does not hold (graceful `None`, never an
    /// error).
    custom: bool,
}

/// The 14 identities the corpus's 332 part definitions collapse to; the
/// last is the custom vault the tutorial builds.
const IDENTITIES: &[Identity] = &[
    Identity { family: "AeccCircularConcretePipe_Imperial", part_id: "30921980-2D9B-493A-88C5-6D10AEA8B835", catalog_id: "16C49365-B844-484b-92CE-9A8ACE681B57", size_name: "12 inch Concrete Pipe", row_id: Some("1815E08D-5B6A-42B0-8711-3F4839A38301"), fields: &[("PID", 12.0), ("WTh", 2.0), ("BdyD1", 12.0)], custom: false },
    Identity { family: "AeccCircularConcretePipe_Imperial", part_id: "30921980-2D9B-493A-88C5-6D10AEA8B835", catalog_id: "16C49365-B844-484b-92CE-9A8ACE681B57", size_name: "18 inch Concrete Pipe", row_id: Some("B5930E3F-A457-4877-8037-67F3F4B28A88"), fields: &[("PID", 18.0), ("WTh", 2.5), ("ACMan", 0.013), ("BdyD1", 18.0)], custom: false },
    // Quantities-1's 18-inch definition carries metric-concrete row r2's
    // GUID (the tables reuse row GUIDs) and a user-set wall thickness, so
    // its row keys by the diameter alone.
    Identity { family: "AeccCircularConcretePipe_Imperial", part_id: "30921980-2D9B-493A-88C5-6D10AEA8B835", catalog_id: "16C49365-B844-484b-92CE-9A8ACE681B57", size_name: "18 inch Concrete Pipe", row_id: Some("9651A85A-17F5-40F6-B50E-0887D25D5F7A"), fields: &[("PID", 18.0)], custom: false },
    Identity { family: "AeccCircularConcretePipe_Imperial", part_id: "30921980-2D9B-493A-88C5-6D10AEA8B835", catalog_id: "16C49365-B844-484b-92CE-9A8ACE681B57", size_name: "24 inch Concrete Pipe", row_id: Some("922E587D-75AF-4901-8424-37B7BC940758"), fields: &[("PID", 24.0), ("WTh", 3.0), ("BdyD1", 24.0)], custom: false },
    Identity { family: "AeccCircularConcretePipe_Metric", part_id: "C71BCD45-9DB0-468E-8A26-D364D8AF42BD", catalog_id: "F670B5B9-DA12-476d-B461-4FB5C5650A82", size_name: "450 mm Concrete Pipe", row_id: Some("0C717102-9358-43A1-B031-3459250182E1"), fields: &[("PID", 450.0), ("WTh", 100.0), ("BdyD1", 450.0)], custom: false },
    // Part Builder-3a/3b's 8-inch PVC definitions keep a wall thickness of
    // 0.24 where the installed table has 0.28 (a snapshot drift, recorded
    // below), so the row keys by the diameter.
    Identity { family: "AeccCircularPvcPipe_Imperial", part_id: "2588E334-29D8-4398-973B-A6D2458D46C3", catalog_id: "16C49365-B844-484b-92CE-9A8ACE681B57", size_name: "8 inch PVC Pipe", row_id: None, fields: &[("PID", 8.0)], custom: false },
    Identity { family: "AeccStructConcentricCylinder_Imperial", part_id: "CFDB68E2-8070-4463-8BA0-F44037BAF991", catalog_id: "DCE203A2-D381-466f-A23E-08A9D9F8FDBD", size_name: "Concentric Structure 48 dia 18 frame 24 cone 5 wall 6 floor", row_id: None, fields: &[("SID", 48.0), ("SFD", 18.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0), ("SFH", 4.0)], custom: false },
    Identity { family: "AeccStructConcentricCylinder_Imperial", part_id: "CFDB68E2-8070-4463-8BA0-F44037BAF991", catalog_id: "DCE203A2-D381-466f-A23E-08A9D9F8FDBD", size_name: "Concentric Structure 48 dia 24 frame 24 cone 5 wall 6 floor", row_id: None, fields: &[("SID", 48.0), ("SFD", 24.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0), ("SFH", 4.0)], custom: false },
    Identity { family: "AeccStructEccentricCylinder_Imperial", part_id: "CDDA3357-DB83-4B96-B177-5181978C1E1D", catalog_id: "DCE203A2-D381-466f-A23E-08A9D9F8FDBD", size_name: "Eccentric Structure 48 dia 18 frame 24 cone 5 wall 6 floor", row_id: None, fields: &[("SID", 48.0), ("SFD", 18.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0), ("SFH", 4.0)], custom: false },
    Identity { family: "AeccStructEccentricCylinder_Imperial", part_id: "CDDA3357-DB83-4B96-B177-5181978C1E1D", catalog_id: "DCE203A2-D381-466f-A23E-08A9D9F8FDBD", size_name: "Eccentric Structure 48 dia 24 frame 24 cone 5 wall 6 floor", row_id: None, fields: &[("SID", 48.0), ("SFD", 24.0), ("SCH", 24.0), ("WTh", 5.0), ("FTh", 6.0), ("SFH", 4.0)], custom: false },
    Identity { family: "AeccStructEccentricCylinder_Metric", part_id: "A160595E-3B24-4B41-AA42-5183FB59E938", catalog_id: "F1FEBE2D-D589-4f85-BF8E-650ED06A5EA5", size_name: "Eccentric Structure 1,500 dia 530 frame 900 cone 125 wall 150 floor", row_id: None, fields: &[("SID", 1500.0), ("SFD", 530.0), ("SCH", 900.0), ("WTh", 125.0), ("FTh", 150.0), ("SFH", 100.0)], custom: false },
    Identity { family: "AeccStructRectHeadwall_Imperial", part_id: "1E8D9D89-ECB0-4D90-86DB-ABD08C8DB55D", catalog_id: "DCE203A2-D381-466f-A23E-08A9D9F8FDBD", size_name: "44 x 6 x 37 inch Concrete Rectangular Headwall", row_id: None, fields: &[("SHBW", 44.0), ("SBSH", 37.0), ("SHBTh", 6.0)], custom: false },
    Identity { family: "AeccStructRectHeadwall_Imperial", part_id: "1E8D9D89-ECB0-4D90-86DB-ABD08C8DB55D", catalog_id: "DCE203A2-D381-466f-A23E-08A9D9F8FDBD", size_name: "51 x 6 x 51 inch Concrete Rectangular Headwall", row_id: None, fields: &[("SHBW", 51.0), ("SBSH", 51.0), ("SHBTh", 6.0)], custom: false },
    // Part Builder-3b's user-built vault: an own PrtID under the US
    // Imperial Structures CatID, in no installed table.
    Identity { family: "Vault 5106-LA with Top 5106-TL3-332", part_id: "2E23D5E7-6063-4518-9326-B8D17D9B87DC", catalog_id: "DCE203A2-D381-466f-A23E-08A9D9F8FDBD", size_name: "Vault 5106-LA with Top 5106-TL3-332", row_id: None, fields: &[], custom: true },
];

/// Resolves one identity against a catalog set: the family its `PrtID`
/// names, then the row its `BTRowID` keys — or, when the definition's row
/// GUID is not the table's (the reused-GUID quirk) or the family keys rows
/// by pick lists, the rows agreeing on the definition's picks and size
/// name.
fn resolves(set: &CatalogSet, id: &Identity) -> Result<Option<String>, String> {
    let Some(family) = set.family_table(id.catalog_id, id.part_id).map_err(|e| e.to_string())? else {
        return Ok(None);
    };
    let by_key = id.row_id.and_then(|b| family.row_by_unique(b)).filter(|r| {
        id.fields.iter().all(|(c, v)| r.value(c).map(|x| x.number() == Some(*v)).unwrap_or(false))
    });
    let rows: Vec<_> = match by_key {
        Some(r) => vec![r],
        None => family
            .rows()
            .filter(|r| {
                r.size_name().map(|n| n == id.size_name).unwrap_or(false)
                    && id.fields.iter().all(|(c, v)| r.value(c).map(|x| x.number() == Some(*v)).unwrap_or(false))
            })
            .collect(),
    };
    if rows.len() != 1 {
        return Err(format!("{}: {} rows agree with {:?} {}", id.family, rows.len(), id.fields, id.size_name));
    }
    let name = rows[0].size_name().map_err(|e| e.to_string())?;
    if name != id.size_name {
        return Err(format!("{}: row sizes to {name:?}, not {:?}", id.family, id.size_name));
    }
    Ok(Some(name))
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
    let mut ok = 0;
    for id in IDENTITIES {
        let got = resolves(&set, id);
        if id.custom {
            assert_eq!(got.unwrap(), None, "{} is a user part, in no installed table", id.family);
        } else {
            assert_eq!(got.unwrap(), Some(id.size_name.to_string()), "{} resolves", id.family);
            ok += 1;
        }
    }
    assert_eq!(ok, 13, "the 13 placed-part identities of the 14 resolve; the 14th is the custom vault");
    // The recorded snapshot drift: the tutorial's 8-inch PVC definitions
    // keep a wall thickness of 0.24 where the installed table's row has
    // 0.28 — the definitions were written against another catalog state.
    // The identity still resolves, by its diameter.
    let pvc = set.family_table("16C49365-B844-484b-92CE-9A8ACE681B57", "2588E334-29D8-4398-973B-A6D2458D46C3").unwrap().unwrap();
    let r8 = pvc.rows().find(|r| r.value("PID").map(|v| v.number() == Some(8.0)).unwrap_or(false)).unwrap();
    assert_eq!(r8.size_name().unwrap(), "8 inch PVC Pipe");
    assert_eq!(r8.value("WTh").unwrap(), Value::Number(0.28));
    // And the manifest side: the two pipe catalogs' ids are the corpus's
    // imperial and metric CatIDs.
    assert!(set.by_id("16C49365-B844-484b-92CE-9A8ACE681B57").is_some());
    assert!(set.by_id("F670B5B9-DA12-476d-B461-4FB5C5650A82").is_some());
    assert!(set.by_id("DCE203A2-D381-466f-A23E-08A9D9F8FDBD").is_some());
    assert!(set.by_id("F1FEBE2D-D589-4f85-BF8E-650ED06A5EA5").is_some());
}

/// The fixtures stay in sync with the installed tables they trim: when the
/// real catalog is present, the gate row's values must agree there too.
#[test]
fn the_fixture_gate_agrees_with_the_installed_gate_row() {
    let Some(dir) = std::env::var_os("ACADRUST_PART_CATALOG_DIR") else { return };
    let dir = Path::new(&dir);
    if !dir.exists() {
        return;
    }
    let table = dir.join("US Imperial Pipes/Circular Pipes/AeccCircularConcretePipe_Imperial.xml");
    if !table.exists() {
        return;
    }
    let f = PartFamily::parse(&std::fs::read_to_string(&table).unwrap()).unwrap();
    assert_eq!(f.row_count(), 23, "the installed concrete pipe table's rows");
    let r = f.row_by_unique("B5930E3F-A457-4877-8037-67F3F4B28A88").unwrap();
    assert_eq!(r.value("PID").unwrap(), Value::Number(18.0));
    assert_eq!(r.value("WTh").unwrap(), Value::Number(2.5));
    assert_eq!(r.value("ACMan").unwrap(), Value::Number(0.013));
    assert_eq!(r.size_name().unwrap(), "18 inch Concrete Pipe");
    // Every row of the fixture's trimmed table keeps the installed values.
    let fixture = include_str!("fixtures/partcatalog/Circular Pipes/AeccCircularConcretePipe_Imperial.xml");
    let trimmed = PartFamily::parse(fixture).unwrap();
    for (a, b) in f.rows().zip(trimmed.rows()).take(5) {
        assert_eq!(a.size_name().unwrap(), b.size_name().unwrap());
        assert_eq!(a.value("WTh").unwrap(), b.value("WTh").unwrap());
    }
}
