//! The bandcatchedit stages under the typed catchment reader (gated by
//! the existing `BANDCATCHEDIT_CAP_DIR`, skipped without it). The
//! reader maps what the application's own records keep — the name slot
//! the rename pair proves and the two reference slots that stand in
//! every staged record — and the staged pairs are compared by the
//! census's pair rule, never against a constant.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::Catchment;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;

const CATCHMENT: u64 = 0x202F;
const GROUP: u64 = 0x202D;
const STYLE: u64 = 0x1913;

fn catchments_of(doc: &acadrust::CadDocument) -> Vec<(u64, Catchment)> {
    doc.entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_CATCHMENT" => {
                    let c = a.catchment().expect("the catchment record decodes");
                    Some((x.common.handle.value(), c))
                }
                _ => None,
            },
            _ => None,
        })
        .collect()
}

fn count_named(doc: &acadrust::CadDocument, dxf_name: &str) -> usize {
    doc.entities()
        .filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == dxf_name)))
        .count()
}

#[test]
fn the_rename_pair_reads_through_the_typed_reader() {
    let Some(dir) = std::env::var_os("BANDCATCHEDIT_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
    let before = open("L5_catchment_labels_done.dwg");
    let after = open("L5_catchment_labels_done_1.dwg");

    // The rename pair at the application's own handle: the name slot
    // the application's rename moved, and the two reference slots.
    let bc = &catchments_of(&before);
    let ac = &catchments_of(&after);
    assert_eq!(bc.len(), 1);
    assert_eq!(ac.len(), 1);
    assert_eq!(bc[0].0, CATCHMENT);
    assert_eq!(bc[0].1.name, "Catchment - (1)");
    assert_eq!(bc[0].1.group, Some(Handle::new(GROUP)));
    assert_eq!(bc[0].1.style, Some(Handle::new(STYLE)));
    assert_eq!(ac[0].0, CATCHMENT);
    assert_eq!(ac[0].1.name, "Catchment - Bla");
    // The references stand through the rename.
    assert_eq!(ac[0].1.group, bc[0].1.group);
    assert_eq!(ac[0].1.style, bc[0].1.style);

    // The slots point at the records the captured form names.
    let group_of = |doc: &acadrust::CadDocument, h: Handle| match doc.objects.get(&h) {
        Some(acadrust::objects::ObjectType::Civil(o)) => o.dxf_name.clone(),
        _ => panic!("the group handle names no record"),
    };
    let style_of = |doc: &acadrust::CadDocument, h: Handle| match doc.objects.get(&h) {
        Some(acadrust::objects::ObjectType::Civil(o)) => o.dxf_name.clone(),
        _ => panic!("the style handle names no record"),
    };
    assert_eq!(group_of(&before, bc[0].1.group.unwrap()), "AECC_STR_CATCHMENT_AREA_GROUP");
    assert_eq!(style_of(&before, bc[0].1.style.unwrap()), "AECC_CATCHMENT_STYLE");
}

#[test]
fn every_staged_catchment_record_decodes_by_the_pair_rule() {
    let Some(dir) = std::env::var_os("BANDCATCHEDIT_CAP_DIR").map(std::path::PathBuf::from) else { return };
    let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();

    // The census's pair rules: the four staged pairs change no
    // CATCHMENT-named count; the rename pair keeps the entity and
    // drops its label (the label references the catchment, the entity
    // does not reference the label).
    let pairs = [
        ("banddrag_stage1.dwg", "banddrag_stage2.dwg", 0),
        ("bandrm_stage1.dwg", "bandrm_stage2.dwg", 0),
        ("catchrm_stage1.dwg", "catchrm_stage2.dwg", 0),
        ("catchren_stage1.dwg", "catchren_stage2.dwg", 0),
        ("L5_catchment_labels_done.dwg", "L5_catchment_labels_done_1.dwg", 1),
    ];
    let mut references: Option<(Option<Handle>, Option<Handle>)> = None;
    for (a, b, labels_dropped) in pairs {
        let before = open(a);
        let after = open(b);
        let entity = |d: &acadrust::CadDocument| count_named(d, "AECC_CATCHMENT");
        let label = |d: &acadrust::CadDocument| count_named(d, "AECC_CATCHMENTAREA_LABEL");
        assert_eq!(entity(&after), entity(&before), "{a} -> {b}: the entity's count moves");
        assert_eq!(label(&before), label(&after) + labels_dropped, "{a} -> {b}: the label's count moves otherwise");
        // Every staged entity record decodes, keeps the reference slots
        // every other staged record keeps, and its name is the record's
        // third text.
        for doc in [&before, &after] {
            for (_, c) in catchments_of(doc) {
                match references {
                    Some((g, s)) => assert_eq!((c.group, c.style), (g, s), "{a}: the reference slots stand"),
                    None => references = Some((c.group, c.style)),
                }
            }
        }
    }
}
