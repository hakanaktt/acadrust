//! Annotative objects a down-save decomposed are rebuilt on read (#1583).
//!
//! A drawing saved as 2007 with SAVEFIDELITY = 1 replaces each annotative
//! object with an INSERT of an anonymous block, marked with the XDATA
//! `AcadAnnotativeDecomposition`, or `AcadAnnotativeMTextDecomposition` for
//! MTEXT. The block holds one plain copy per annotation scale, each on a
//! `<layer> @ <scale>` layer whose `ASDK_XREC_ANNO_SCALE_INFO` record names the
//! copy's scale, its original layer and its view. An object with one scale is
//! stored in place on its scale layer. Annotative block references are
//! decomposed the same way in 2010 and 2013 saves too.
//!
//! Fixtures in `tests/fixtures/issue1583`, all drawn from scratch:
//! - `annotative_2007.dwg` / `.dxf`: `tests/fixtures/issue177/annotative_2018.dwg`
//!   saved as 2007 (an aligned dimension, a text, an MTEXT, a leader, a
//!   multileader and a hatch, each annotative at 1:1 and 1:2).
//! - `annotative-block-2007.dwg`, `-2013.dwg`, `-2018.dwg`: one annotative block
//!   `MARK` inserted once on layer `MARK` at 1:1, then given 1:50 and 1:100.
//! - `annotative-single-2007.dwg`: a text and a linear dimension, each
//!   annotative at 1:20 only.
//! - `annotative-mixed-2007.dwg`: an ANSI31 hatch, a solid hatch, a text and a
//!   linear dimension at 1:20 (default), 1:50 and 1:100, with four viewports at
//!   1:20, 1:50 turned 6.5° with its own UCS, 1:100, and 1:10.
//! - `annotative-mixed-2010.dwg`: the same drawing saved as 2010, which stores
//!   the text itself.

use acadrust::entities::EntityType;
use acadrust::objects::{ObjectContextKind, ObjectType, XRecordValue};
use acadrust::types::Handle;
use acadrust::xdata::XDataValue;
use acadrust::{
    CadDocument, DwgReadOptions, DwgReader, DwgWriter, DxfReader, DxfVersion, DxfWriter,
};
use std::collections::HashSet;
use std::io::Cursor;

const DIR: &str = "tests/fixtures/issue1583";
const NATIVE: &str = "tests/fixtures/issue177/annotative_2018.dwg";

/// A test for one kind of entity.
type Kind = fn(&EntityType) -> bool;
const MARKERS: [&str; 2] = [
    "AcadAnnotativeDecomposition",
    "AcadAnnotativeMTextDecomposition",
];

// Handles of the decomposition INSERTs in `annotative_2007.dwg` and `.dxf`:
// the rebuilt objects keep them.
const MTEXT: u64 = 0x2D9;
const LEADER: u64 = 0x2DF;
const MULTILEADER: u64 = 0x2E1;

fn read_dwg(path: &str) -> CadDocument {
    DwgReader::from_file_with_options(path, DwgReadOptions::default())
        .unwrap()
        .read()
        .unwrap_or_else(|error| panic!("{path}: {error}"))
}

fn fixture(name: &str) -> CadDocument {
    read_dwg(&format!("{DIR}/{name}"))
}

fn read_dxf(name: &str) -> CadDocument {
    DxfReader::from_file(format!("{DIR}/{name}"))
        .unwrap()
        .read()
        .unwrap()
}

fn read_shards(bytes: &[u8]) -> Vec<CadDocument> {
    let mut shards = Vec::new();
    DwgReader::from_stream(Cursor::new(bytes))
        .read_sharded(1, |shard| {
            shards.push(shard.document);
            Ok(())
        })
        .unwrap();
    assert!(shards.len() > 1, "the drawing is read in several shards");
    shards
}

fn scale_name(doc: &CadDocument, scale: Handle) -> String {
    match doc.objects.get(&scale) {
        Some(ObjectType::Scale(scale)) => scale.name.clone(),
        _ => format!("?{:X}", scale.value()),
    }
}

/// The entity's annotation contexts, in collection order: handle, scale name,
/// default flag and payload.
fn contexts<'a>(
    doc: &'a CadDocument,
    entity: &EntityType,
) -> Vec<(Handle, String, bool, &'a ObjectContextKind)> {
    let dictionary = |handle: Handle| match doc.objects.get(&handle) {
        Some(ObjectType::Dictionary(dictionary)) => Some(dictionary),
        _ => None,
    };
    let Some(collection) = entity
        .common()
        .xdictionary_handle
        .and_then(dictionary)
        .and_then(|xdict| xdict.get("AcDbContextDataManager"))
        .and_then(dictionary)
        .and_then(|manager| manager.get("ACDB_ANNOTATIONSCALES"))
        .and_then(dictionary)
    else {
        return Vec::new();
    };
    collection
        .entries
        .iter()
        .filter_map(|(_, leaf)| match doc.objects.get(leaf) {
            Some(ObjectType::ObjectContextData(context)) => Some((
                *leaf,
                scale_name(doc, context.scale),
                context.is_default,
                &context.kind,
            )),
            _ => None,
        })
        .collect()
}

fn scales(doc: &CadDocument, entity: &EntityType) -> Vec<(String, bool)> {
    contexts(doc, entity)
        .into_iter()
        .map(|(_, name, is_default, _)| (name, is_default))
        .collect()
}

fn entity(doc: &CadDocument, handle: u64) -> &EntityType {
    doc.get_entity(Handle::new(handle))
        .unwrap_or_else(|| panic!("no entity {handle:X}"))
}

/// A multileader is annotative through its own flag, MTEXT through its flag
/// and the `AcadAnnotative` XDATA `{ 1, 1 }`, other kinds through the XDATA.
fn is_annotative(entity: &EntityType) -> bool {
    match entity {
        EntityType::MultiLeader(mleader) => return mleader.enable_annotation_scale,
        EntityType::MText(mtext) if !mtext.is_annotative => return false,
        _ => {}
    }
    entity
        .common()
        .extended_data
        .get_record("AcadAnnotative")
        .is_some_and(|record| {
            matches!(
                record.values.as_slice(),
                [_, _, XDataValue::Integer16(1), XDataValue::Integer16(1), _]
            )
        })
}

fn has_annotative_xdata(entity: &EntityType) -> bool {
    entity
        .common()
        .extended_data
        .get_record("AcadAnnotative")
        .is_some()
}

fn decomposition_inserts(doc: &CadDocument) -> Vec<String> {
    doc.entities()
        .filter(|entity| matches!(entity, EntityType::Insert(_)))
        .filter(|entity| {
            MARKERS
                .iter()
                .any(|marker| entity.common().extended_data.get_record(marker).is_some())
        })
        .map(|entity| format!("{:X}", entity.common().handle.value()))
        .collect()
}

fn decomposition_layers(doc: &CadDocument) -> Vec<String> {
    doc.layers
        .iter()
        .filter(|layer| layer.name.contains(" @ "))
        .map(|layer| layer.name.clone())
        .collect()
}

fn recompose_list(doc: &CadDocument) -> Vec<Handle> {
    let Some(ObjectType::Dictionary(root)) = doc.objects.get(&doc.header.named_objects_dict_handle)
    else {
        return Vec::new();
    };
    let Some(ObjectType::XRecord(record)) = root
        .get("ACDB_RECOMPOSE_DATA")
        .and_then(|h| doc.objects.get(&h))
    else {
        return Vec::new();
    };
    record
        .entries
        .iter()
        .filter_map(|entry| match (entry.code, &entry.value) {
            (330, XRecordValue::Handle(handle)) => Some(*handle),
            _ => None,
        })
        .collect()
}

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

/// The one model-space entity of a kind that carries annotation contexts.
fn annotative_of_kind(doc: &CadDocument, kind: Kind) -> &EntityType {
    let found: Vec<&EntityType> = doc
        .model_space_entities()
        .filter(|entity| kind(entity) && !contexts(doc, entity).is_empty())
        .collect();
    assert_eq!(found.len(), 1, "one annotative entity of that kind");
    found[0]
}

fn is_mtext(e: &EntityType) -> bool {
    matches!(e, EntityType::MText(_))
}
fn is_leader(e: &EntityType) -> bool {
    matches!(e, EntityType::Leader(_))
}
fn is_multileader(e: &EntityType) -> bool {
    matches!(e, EntityType::MultiLeader(_))
}

const KINDS: [(u64, Kind, &str); 3] = [
    (MTEXT, is_mtext, "mtext"),
    (LEADER, is_leader, "leader"),
    (MULTILEADER, is_multileader, "multileader"),
];

fn two_scales() -> [(String, bool); 2] {
    [("1:1".to_owned(), true), ("1:2".to_owned(), false)]
}

// MTEXT: its INSERT carries `AcadAnnotativeMTextDecomposition`.

#[test]
fn an_mtext_comes_back_from_its_own_marker() {
    let doc = fixture("annotative_2007.dwg");
    let native = read_dwg(NATIVE);
    let mtext = entity(&doc, MTEXT);
    let EntityType::MText(rebuilt) = mtext else {
        panic!("{MTEXT:X} is an MTEXT again");
    };
    assert_eq!(mtext.common().layer, "0", "back on its own layer");
    assert!(rebuilt.is_annotative, "its own annotative flag is set");
    assert!(is_annotative(mtext), "annotative");
    assert_eq!(scales(&doc, mtext), two_scales());

    let theirs = contexts(&native, annotative_of_kind(&native, is_mtext));
    let ours = contexts(&doc, mtext);
    assert_eq!(ours.len(), theirs.len());
    for ((_, scale, _, a), (_, _, _, b)) in ours.iter().zip(&theirs) {
        let (ObjectContextKind::MText(a), ObjectContextKind::MText(b)) = (a, b) else {
            panic!("{scale}: MTEXT contexts");
        };
        assert_eq!(a.attachment, b.attachment, "{scale}: attachment");
        assert!(
            close(a.insertion.x, b.insertion.x) && close(a.insertion.y, b.insertion.y),
            "{scale}: insertion {:?}, natively {:?}",
            a.insertion,
            b.insertion
        );
    }
}

// Leaders and multileaders: they have typed contexts.

#[test]
fn leaders_and_multileaders_come_back() {
    let doc = fixture("annotative_2007.dwg");
    let native = read_dwg(NATIVE);
    for (handle, kind, name) in &KINDS[1..] {
        let rebuilt = entity(&doc, *handle);
        assert!(kind(rebuilt), "{handle:X} is a {name} again");
        assert_eq!(
            rebuilt.common().layer,
            "0",
            "{name} is back on its own layer"
        );
        assert!(is_annotative(rebuilt), "{name} is annotative");
        let theirs = annotative_of_kind(&native, *kind);
        assert!(
            is_annotative(theirs),
            "the native {name} is annotative the same way"
        );
        assert_eq!(
            has_annotative_xdata(rebuilt),
            has_annotative_xdata(theirs),
            "{name} carries the AcadAnnotative XDATA when the native one does"
        );
        assert_eq!(scales(&doc, rebuilt), two_scales(), "{name}");
    }

    let ours = contexts(&doc, entity(&doc, MULTILEADER));
    let theirs = contexts(&native, annotative_of_kind(&native, is_multileader));
    assert_eq!(ours.len(), theirs.len());
    for ((_, scale, _, a), (_, _, _, b)) in ours.iter().zip(&theirs) {
        let (ObjectContextKind::MLeader(a), ObjectContextKind::MLeader(b)) = (a, b) else {
            panic!("{scale}: multileader contexts");
        };
        assert!(
            close(a.scale_factor, b.scale_factor),
            "{scale}: scale {} natively {}",
            a.scale_factor,
            b.scale_factor
        );
    }

    let ours = contexts(&doc, entity(&doc, LEADER));
    let theirs = contexts(&native, annotative_of_kind(&native, is_leader));
    assert_eq!(ours.len(), theirs.len());
    for ((_, scale, _, a), (_, _, _, b)) in ours.iter().zip(&theirs) {
        let (ObjectContextKind::Leader(a), ObjectContextKind::Leader(b)) = (a, b) else {
            panic!("{scale}: leader contexts");
        };
        assert_eq!(a.points.len(), b.points.len(), "{scale}: leader vertices");
        for (pa, pb) in a.points.iter().zip(&b.points) {
            assert!(
                close(pa.x, pb.x) && close(pa.y, pb.y),
                "{scale}: vertex {pa:?}, natively {pb:?}"
            );
        }
    }
}

#[test]
fn no_copy_or_scale_layer_is_left() {
    let doc = fixture("annotative_2007.dwg");
    assert_eq!(decomposition_inserts(&doc), Vec::<String>::new());
    assert_eq!(decomposition_layers(&doc), Vec::<String>::new());
    assert!(!doc.recomposed_layer_handles().is_empty());
    for h in doc.recomposed_layer_handles() {
        assert!(doc.layers.iter().all(|layer| layer.handle != *h));
    }
    let listed = recompose_list(&doc);
    for (handle, _, name) in KINDS {
        assert!(
            !listed.contains(&Handle::new(handle)),
            "{name} {handle:X} is no longer waiting to be rebuilt"
        );
    }
}

/// Extended data is looked up by handle: what is left under the handle of a removed layer,
/// block or object is written nowhere (#1988).
#[test]
fn no_extended_data_of_a_removed_record_is_left() {
    for doc in [
        fixture("annotative_2007.dwg"),
        fixture("annotative-mixed-2007.dwg"),
        read_dxf("annotative_2007.dxf"),
    ] {
        let removed = doc.recomposed_layer_handles();
        assert!(!removed.is_empty(), "the drawing had scale layers");
        for handle in removed {
            assert!(!doc.object_xdata.contains_key(handle), "extended data of the layer {handle}");
        }
        let mut held: HashSet<Handle> = doc.objects.keys().copied().collect();
        held.extend(doc.entities().map(|e| e.common().handle));
        macro_rules! table {
            ($($table:ident)*) => {$(
                held.insert(doc.$table.handle());
                held.extend(doc.$table.iter().map(|e| e.handle));
            )*};
        }
        table!(layers line_types text_styles dim_styles app_ids views vports ucss vx_table);
        held.insert(doc.block_records.handle());
        for block in doc.block_records.iter() {
            held.extend([block.handle, block.block_entity_handle, block.block_end_handle]);
        }
        let mut dead: Vec<_> = doc.object_xdata.keys().filter(|h| !held.contains(h)).collect();
        dead.sort_unstable();
        assert!(dead.is_empty(), "extended data of nothing: {dead:?}");
    }
}

#[test]
fn the_dxf_reader_rebuilds_them_too() {
    let doc = read_dxf("annotative_2007.dxf");
    assert_eq!(decomposition_inserts(&doc), Vec::<String>::new());
    assert_eq!(decomposition_layers(&doc), Vec::<String>::new());
    for (handle, kind, name) in KINDS {
        let rebuilt = entity(&doc, handle);
        assert!(kind(rebuilt), "{handle:X} is a {name} again");
        assert!(is_annotative(rebuilt), "{name} is annotative");
        assert_eq!(scales(&doc, rebuilt), two_scales(), "{name}");
    }
}

fn dwg_round_trip(doc: &CadDocument) -> CadDocument {
    let dwg = DwgWriter::write_to_vec(doc).expect("write dwg");
    DwgReader::from_stream(Cursor::new(dwg))
        .read()
        .expect("read dwg back")
}

/// The context classes are declared, so a save writes the contexts; a 2018
/// DWG also keeps each object annotative (MTEXT and multileaders by their own
/// flags).
#[test]
fn a_save_keeps_their_contexts() {
    let doc = fixture("annotative_2007.dwg");
    let dwg = dwg_round_trip(&doc);
    let dxf = DxfWriter::new(&doc).write_to_vec().expect("write dxf");
    let dxf = DxfReader::from_reader(Cursor::new(dxf))
        .unwrap()
        .read()
        .expect("read dxf back");
    let mut as_2018 = doc.clone();
    as_2018.version = DxfVersion::AC1032;
    let dwg_2018 = dwg_round_trip(&as_2018);
    for (format, back) in [("dwg", &dwg), ("dxf", &dxf), ("2018 dwg", &dwg_2018)] {
        for (handle, kind, name) in KINDS {
            let rebuilt = entity(back, handle);
            assert!(kind(rebuilt), "{format}: {name}");
            assert_eq!(scales(back, rebuilt), two_scales(), "{format}: {name}");
        }
    }
    for (handle, _, name) in KINDS {
        assert!(
            is_annotative(entity(&dwg_2018, handle)),
            "2018 dwg: {name} is annotative"
        );
    }
}

// Sharded reads: the copies are block contents, which a sharded read decodes
// with the first shard only.

#[test]
fn a_sharded_read_rebuilds_each_object_in_its_own_shard() {
    let bytes = std::fs::read(format!("{DIR}/annotative-mixed-2007.dwg")).unwrap();
    let single = DwgReader::from_stream(Cursor::new(&bytes)).read().unwrap();
    let mut rebuilt = Vec::new();
    for shard in read_shards(&bytes) {
        assert_eq!(decomposition_inserts(&shard), Vec::<String>::new());
        assert_eq!(decomposition_layers(&shard), Vec::<String>::new());
        for entity in shard.model_space_entities() {
            let ours = contexts(&shard, entity);
            if ours.is_empty() {
                continue;
            }
            let handle = entity.common().handle;
            let theirs = contexts(&single, single.get_entity(handle).unwrap());
            let handles = |list: &[(Handle, String, bool, &ObjectContextKind)]| {
                list.iter()
                    .map(|(leaf, name, _, _)| (leaf.value(), name.clone()))
                    .collect::<Vec<_>>()
            };
            assert_eq!(
                handles(&ours),
                handles(&theirs),
                "{:X}: the same contexts as in a single read",
                handle.value()
            );
            rebuilt.push(handle.value());
        }
    }
    rebuilt.sort_unstable();
    assert_eq!(rebuilt, [0x2EE, 0x2F3, 0x454, 0x49C]);
}

#[test]
fn a_single_scale_object_gets_the_same_context_in_every_shard() {
    let bytes = std::fs::read(format!("{DIR}/annotative-single-2007.dwg")).unwrap();
    let single = DwgReader::from_stream(Cursor::new(&bytes)).read().unwrap();
    let mut seen = Vec::new();
    for shard in read_shards(&bytes) {
        for handle in [0x2D9, 0x2DE] {
            let Some(object) = shard.get_entity(Handle::new(handle)) else {
                continue;
            };
            let ours: Vec<u64> = contexts(&shard, object)
                .iter()
                .map(|(leaf, ..)| leaf.value())
                .collect();
            let theirs: Vec<u64> = contexts(&single, entity(&single, handle))
                .iter()
                .map(|(leaf, ..)| leaf.value())
                .collect();
            assert_eq!(ours.len(), 1, "{handle:X} has its one context");
            assert_eq!(
                ours, theirs,
                "{handle:X}: the same context as in a single read"
            );
            seen.push(handle);
        }
    }
    seen.sort_unstable();
    assert_eq!(seen, [0x2D9, 0x2DE]);
}

// What #1585 rebuilds already, with the #1583 drawings.

#[test]
fn an_annotative_block_reference_comes_back_from_2007_and_2013() {
    let native = fixture("annotative-block-2018.dwg");
    let theirs = contexts(&native, entity(&native, 0x2E4));
    assert_eq!(theirs.len(), 3);
    for name in ["annotative-block-2007.dwg", "annotative-block-2013.dwg"] {
        let doc = fixture(name);
        assert_eq!(decomposition_inserts(&doc), Vec::<String>::new(), "{name}");
        assert_eq!(decomposition_layers(&doc), Vec::<String>::new(), "{name}");
        let insert = entity(&doc, 0x2E4);
        let EntityType::Insert(reference) = insert else {
            panic!("{name}: 2E4 is a block reference");
        };
        assert_eq!(reference.block_name, "MARK", "{name}");
        assert_eq!(insert.common().layer, "MARK", "{name}");
        assert_eq!(
            scales(&doc, insert),
            [
                ("1:1".to_owned(), true),
                ("1:50".to_owned(), false),
                ("1:100".to_owned(), false)
            ],
            "{name}"
        );
        for ((_, scale, _, a), (_, _, _, b)) in contexts(&doc, insert).iter().zip(&theirs) {
            let (
                ObjectContextKind::BlkRef {
                    insertion: ia,
                    scale_factor: sa,
                    rotation: ra,
                },
                ObjectContextKind::BlkRef {
                    insertion: ib,
                    scale_factor: sb,
                    rotation: rb,
                },
            ) = (a, b)
            else {
                panic!("{name}: block reference contexts");
            };
            assert!(
                close(ia.x, ib.x) && close(ia.y, ib.y) && close(*ra, *rb),
                "{name} {scale}: placement"
            );
            assert!(
                close(sa.x, sb.x) && close(sa.y, sb.y) && close(sa.z, sb.z),
                "{name} {scale}: scale {sa:?}, natively {sb:?}"
            );
        }
    }
}

#[test]
fn viewports_stop_freezing_the_copies() {
    let doc = fixture("annotative-mixed-2007.dwg");
    assert_eq!(decomposition_inserts(&doc), Vec::<String>::new());
    assert_eq!(decomposition_layers(&doc), Vec::<String>::new());
    for viewport in doc.entities() {
        let EntityType::Viewport(v) = viewport else {
            continue;
        };
        assert_eq!(
            v.frozen_layers,
            Vec::<Handle>::new(),
            "viewport {:X} froze only copies",
            viewport.common().handle.value()
        );
    }
    // Text 2EE, dimension 2F3, ANSI31 hatch 454, solid hatch 49C.
    let three = [
        ("1:20".to_owned(), true),
        ("1:50".to_owned(), false),
        ("1:100".to_owned(), false),
    ];
    for handle in [0x2EE, 0x2F3, 0x454, 0x49C] {
        assert_eq!(scales(&doc, entity(&doc, handle)), three, "{handle:X}");
    }
}

#[test]
fn a_single_scale_object_goes_back_to_its_own_layer() {
    let doc = fixture("annotative-single-2007.dwg");
    assert_eq!(decomposition_layers(&doc), Vec::<String>::new());
    for (handle, layer) in [(0x2D9, "TXT"), (0x2DE, "DIM")] {
        let object = entity(&doc, handle);
        assert_eq!(object.common().layer, layer, "{handle:X}");
        assert!(is_annotative(object), "{handle:X}");
        assert_eq!(
            scales(&doc, object),
            [("1:20".to_owned(), true)],
            "{handle:X}"
        );
    }
}

#[test]
fn an_unrelated_scale_layer_survives_recomposition() {
    use acadrust::objects::{XRecord, XRecordEntry};
    use acadrust::tables::Layer;

    let mut doc = fixture("annotative_2007.dwg");
    let scale = doc.objects.iter().find_map(|(handle, object)| {
        matches!(object, ObjectType::Scale(_)).then_some(*handle)
    }).unwrap();
    let original = doc.layers.get("0").unwrap().handle;
    let mut layer = Layer::new("Unused scale");
    let handle = doc.allocate_handle();
    layer.handle = handle;
    doc.layers.add(layer).unwrap();
    let key = "ASDK_XREC_ANNO_SCALE_INFO";
    doc.ensure_xrecord(handle, key);
    let info = doc.xrecord_mut(handle, key).unwrap();
    info.add_entry(XRecordEntry::int16(70, 1));
    info.add_entry(XRecordEntry::handle(340, scale));
    info.add_entry(XRecordEntry::handle(340, original));
    info.add_entry(XRecordEntry::int16(70, -1));
    info.synchronize_object_references();

    // The recompose list is shared by other objects. Its presence does
    // not imply that this layer was ever used by a decomposed copy.
    let list = "ACDB_RECOMPOSE_DATA";
    let mut record = XRecord::named(list);
    let id = doc.allocate_handle();
    record.handle = id;
    record.owner = doc.header.named_objects_dict_handle;
    record.add_entry(XRecordEntry::int32(90, 1));
    record.add_entry(XRecordEntry::handle(330, Handle::new(MTEXT)));
    record.synchronize_object_references();
    doc.objects.insert(id, ObjectType::XRecord(record));
    doc.named_objects_dictionary_mut().unwrap().add_entry(list, id);

    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let check = |drawing: &CadDocument| {
        assert!(!drawing.recomposed_layer_handles().contains(&handle));
        assert_eq!(drawing.layers.get("Unused scale").map(|l| l.handle), Some(handle));
        assert_eq!(drawing.xrecord(handle, key).unwrap().entries.len(), 4);
    };
    check(&DwgReader::from_stream(Cursor::new(&bytes)).read().unwrap());
    for shard in read_shards(&bytes) {
        check(&shard);
    }
}

#[test]
fn an_in_place_dimension_keeps_its_own_dstyle_overrides() {
    use XDataValue::{ControlString, Integer16, Real, String as Text};
    let doc = fixture("annotative-single-2007.dwg");
    let expected = [
        Text("DSTYLE".into()),
        ControlString("{".into()),
        Integer16(40),
        Real(20.0),
        Integer16(279),
        Integer16(0),
        Integer16(289),
        Integer16(3),
        Integer16(174),
        Integer16(0),
        Integer16(175),
        Integer16(0),
        Integer16(172),
        Integer16(1),
        ControlString("}".into()),
    ];
    for drawing in [&doc, &dwg_round_trip(&doc)] {
        let dim = entity(drawing, 0x2DE);
        assert_eq!(dim.common().layer, "DIM");
        assert_eq!(scales(drawing, dim), [("1:20".to_owned(), true)]);
        assert_eq!(
            dim.common().extended_data.get_record("ACAD").map(|r| r.values.as_slice()),
            Some(expected.as_slice())
        );
    }
}

#[test]
fn a_multi_scale_dimension_does_not_inherit_the_first_copys_scale() {
    let doc = fixture("annotative-mixed-2007.dwg");
    let dim = entity(&doc, 0x2F3);
    assert_eq!(scales(&doc, dim).len(), 3);
    if let Some(acad) = dim.common().extended_data.get_record("ACAD") {
        assert!(!acad.values.windows(2).any(|pair| {
            matches!(pair, [XDataValue::Integer16(40), XDataValue::Real(v)] if *v == 20.0)
        }));
    }
}

/// The height of the text at 1:20 (default), 1:50 and 1:100, 50 at 1:20.
fn mixed_text_height(doc: &CadDocument) -> f64 {
    let object = entity(doc, 0x2EE);
    assert_eq!(scales(doc, object).len(), 3);
    let EntityType::Text(text) = object else {
        panic!("2EE is not a TEXT");
    };
    text.height
}

#[test]
fn a_rebuilt_text_has_the_height_of_the_native_one() {
    assert_eq!(mixed_text_height(&fixture("annotative-mixed-2010.dwg")), 50.0);
    assert_eq!(mixed_text_height(&fixture("annotative-mixed-2007.dwg")), 50.0);
}

#[test]
fn a_rebuilt_text_keeps_its_height_in_a_newer_save() {
    let mut doc = fixture("annotative-mixed-2007.dwg");
    doc.version = DxfVersion::AC1032;
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let doc = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(mixed_text_height(&doc), 50.0);
}

#[cfg(feature = "render-compile")]
#[test]
fn a_rebuilt_text_is_drawn_as_high_as_the_native_one() {
    let drawn = |name: &str| {
        let scene = acadrust::render::compile(&fixture(name), &Default::default());
        let ys = scene
            .strokes
            .iter()
            .filter(|stroke| stroke.source.handle == Handle::new(0x2EE))
            .flat_map(|stroke| stroke.points.iter().map(|point| point.y));
        let (low, high) = ys.fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), y| {
            (low.min(y), high.max(y))
        });
        high - low
    };
    let native = drawn("annotative-mixed-2010.dwg");
    assert!(native > 50.0, "{native}");
    assert!((drawn("annotative-mixed-2007.dwg") - native).abs() < 1e-6);
}

#[test]
fn unrelated_recompose_entries_do_not_consume_handles_on_each_read() {
    use acadrust::objects::{XRecord, XRecordEntry};

    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let target = doc.add_entity(EntityType::MText(Box::new(acadrust::entities::MText::new()))).unwrap();
    let key = "ACDB_RECOMPOSE_DATA";
    let id = doc.allocate_handle();
    let mut record = XRecord::named(key);
    record.handle = id;
    record.owner = doc.header.named_objects_dict_handle;
    record.add_entry(XRecordEntry::int32(90, 1));
    record.add_entry(XRecordEntry::handle(330, target));
    record.synchronize_object_references();
    doc.objects.insert(id, ObjectType::XRecord(record));
    doc.named_objects_dictionary_mut().unwrap().add_entry(key, id);

    let round_trip = |drawing: &CadDocument| {
        let bytes = DwgWriter::write_to_vec(drawing).unwrap();
        DwgReader::from_stream(Cursor::new(bytes)).read().unwrap()
    };
    let first = round_trip(&doc);
    let second = round_trip(&first);
    assert_eq!(recompose_list(&first), vec![target]);
    assert_eq!(recompose_list(&second), vec![target]);
    assert_eq!(second.header.handle_seed, first.header.handle_seed);
    assert_eq!(second.next_handle(), first.next_handle());
}

#[test]
fn copy_handle_metadata_from_restores_recomposed_scale_layer_metadata() {
    let path = format!("{DIR}/annotative-single-2007.dwg");
    let recomposed = DwgReader::from_file(&path).unwrap().read().unwrap();
    let layers: HashSet<Handle> = recomposed.recomposed_layer_handles().iter().copied().collect();
    assert!(!layers.is_empty());

    let stored = DwgReader::from_file(&path)
        .unwrap()
        .read_visiting(|_, entity| {
            if entity.common().layer_handle.is_some_and(|h| layers.contains(&h)) {
                None
            } else {
                Some(entity)
            }
        })
        .unwrap();
    assert!(stored.recomposed_layer_handles().is_empty());

    let mut restored = recomposed.clone();
    restored.layers = stored.layers.clone();
    restored.objects.retain(|handle, _| stored.objects.contains_key(handle));
    for (&handle, object) in &stored.objects {
        if restored.objects.get(&handle) != Some(object) {
            restored.objects.insert(handle, object.clone());
            restored.copy_handle_metadata_from(&stored, handle);
        }
    }
    for &layer in &layers {
        assert!(!recomposed.object_xdata.contains_key(&layer));
        restored.copy_handle_metadata_from(&stored, layer);
    }

    // Re-attach the original in-place entities from a fresh visiting read.
    let mut copies = Vec::new();
    let _ = DwgReader::from_file(&path)
        .unwrap()
        .read_visiting(|_, entity| {
            if entity.common().layer_handle.is_some_and(|h| layers.contains(&h)) {
                copies.push(entity);
                None
            } else {
                Some(entity)
            }
        })
        .unwrap();
    for copy in copies {
        let handle = copy.common().handle;
        let _ = restored.replace_entity_arc(handle, copy.into());
    }

    let bytes = DwgWriter::write_to_vec(&restored).unwrap();
    let reopened = DwgReader::from_stream(Cursor::new(bytes)).read().unwrap();
    assert_eq!(reopened.recomposed_layer_handles(), recomposed.recomposed_layer_handles());
}
