//! The catchment's rename writer — the application's rename of a
//! catchment (`AECC_CATCHMENT`, the application's `AeccDbCatchmentArea`).
//!
//! The captured application form (the bandcatchedit capture, Civil 3D
//! 2027, the user's rename of a catchment on a scratch copy of the
//! tutorial corpus's Grading-3 round): the record's name string — the
//! third text of the record, after the class's own `AeccImp*` text and
//! an empty slot — carries the new name; every other text carries; the
//! class body's bits carry (the record's small per-save counter bytes
//! are save churn the writer does not claim); the references carry.
//! The record has no field decoder (a solver body), so the writer
//! replays its class body bit for bit and rewrites only the text list.
//!
//! The record must qualify before anything is written
//! (all-or-nothing): a catchment the crate reads by dxf name, with a
//! main stream and the captured text layout (the `AeccImp*` class text
//! first, the name in the third slot).

use super::intersection::qualify_civil_removal;
use super::network::{arch_entity, typed};
use super::support::{
    bits, finish, hard_pointer, invalid, object, put_entity, put_object, register, root_node,
    soft_owner, soft_pointer, VERSION, Body, Ref,
};
use super::tree::{ensure_point_tree, KEY_STYLES};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::objects::ObjectType;
use crate::types::DxfVersion;
use crate::CadDocument;
use crate::error::DxfError;
use crate::types::Handle;

/// The two label classes that ride on a catchment and fall with it.
const CATCHMENT_LABEL_CLASSES: [&str; 2] = ["AECC_CATCHMENTAREA_LABEL", "AECC_FLOWPATH_LABEL"];
/// The catchment's group class.
const GROUP_CLASS: &str = "AECC_STR_CATCHMENT_AREA_GROUP";

/// The name's slot in the record's text list: the class's own
/// `AeccImp*` text sits at 0, an empty slot at 1, the name at 2 (the
/// capture's three stages read `Catchment - (1)`, `Catchment - Bla`
/// and `Catchment - Foo` there, each rename writing exactly this slot).
const NAME_SLOT: usize = 2;

/// Renames an existing catchment (`catchment`) — the application's
/// rename of a catchment. The class body's bits, the record's other
/// texts and its references carry; only the name slot is written.
///
/// Refused, by name: a `catchment` that is not a civil record; a
/// record of another class; a record without a main stream; a record
/// whose texts do not read as the captured layout (no `AeccImp*` class
/// text first, no name slot); and an empty name.
pub fn set_catchment_name(doc: &mut CadDocument, catchment: Handle, name: &str) -> Result<(), DxfError> {
    if name.trim().is_empty() {
        return Err(invalid("a catchment needs a name"));
    }
    let refused = || invalid("not a catchment this crate renames");
    let a = arch_entity(doc, catchment).filter(|a| a.dxf_name == "AECC_CATCHMENT").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut strings = a.decode().strings;
    if strings.len() <= NAME_SLOT || !strings[0].starts_with("AeccImp") {
        return Err(invalid("the catchment's texts do not read as the captured layout"));
    }
    let dxf = a.dxf_name.clone();
    strings[NAME_SLOT] = name.to_string();
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(typed).collect();
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let common = doc.get_entity(catchment).ok_or_else(refused)?.common().clone();
    put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    Ok(())
}

/// The captured class bodies of the application's `Catchment.Create`
/// (the entitycap1 ECAP session, the create stage's three records). The
/// classes have no field decoder (solver bodies), so the create replays
/// the bodies bit for bit and the texts and references carry the
/// create's inputs. The entity's captured body is its class fields
/// (the reader strips the entity-common fields and the class version
/// word); the two objects' captured bodies embed the 18-bit class
/// version word, which `put_object` writes itself, so the fields
/// constants below start after it. A written object therefore reads
/// back as [`VERSION_WORD`] + its constant — the tests assert that.
const VERSION_WORD: &str = "001011111000000100";
const CATCHMENT_BODY: &str = "0101010000100101010000010101000010000000010001011111000000100001000000010000010001110100000000010000000010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000100000001010000000101000000011010010000010100111011000101000110111000100111100111110001000001000111100100000100010001101011011011110011001111010001110110001010001000010100000110001110110001010001101110001001111000001100010000110001111001000001000100011010110110111100110011110100011101100010100010000101000001100011101100010100011011100010011110000011000100001100011110010000010001000110101101101111001100111101111001011000101000100001010000011000111011000101000110111000100111100111110001000001000111100100000100010001101011011011110011001111011110010110001010001000010100000110001110110001010001101110001001111001111100010000010001111001000001000100011010110110111100110011110100011101100010100010000101000001100000001001001100101000000001001001101010011001100110011001100110011001100110011101100100111111000000000000000000000000000000000000000000000000001110000000111111100001011111000000100";
const GROUP_BODY: &str = "001000000100111010000000001000000010100100100000001";
/// [`GROUP_BODY`]'s captured erase form (`erase_form_fields` of it):
/// the trailing one-byte bit-short of 1 cleared to the zero form — the
/// sole record-level difference between the captured erase pairs'
/// group bytes and a plain re-encode of the before record.
#[cfg(test)]
const GROUP_BODY_ERASED: &str = "0010000001001110100000000010000000101001010";
const GROUPS_BODY: &str = "000000101000010110000000000000000001000000010010000001001110100000000010000000100100100000001";

/// Finds the drawing's catchment groups collection
/// (`AECC_STR_CATCHMENT_AREA_GROUPS`), `None` when it has none.
fn groups_collection(doc: &CadDocument) -> Option<Handle> {
    doc.objects
        .iter()
        .find_map(|(h, o)| matches!(o, ObjectType::Civil(a) if a.dxf_name == "AECC_STR_CATCHMENT_AREA_GROUPS").then_some(*h))
}

/// Creates a catchment the way the application's `Catchment.Create`
/// does (the captured create): it mints the catchment
/// (`AECC_CATCHMENT`), its group (`AECC_STR_CATCHMENT_AREA_GROUP`) and
/// — when the drawing has none — the catchment groups collection
/// (`AECC_STR_CATCHMENT_AREA_GROUPS`), and nothing else (no flow path,
/// no labels). The class bodies replay the captured create bit for bit;
/// the group carries the group's name slot texts and the collection
/// lists the group's name. `surface` is the catchment's boundary
/// surface — the capture's record soft-references one — and `style`
/// its catchment style; a `None` writes the slot null.
///
/// Returns the catchment's and the group's handles. Refused, by name: a
/// name or group name that is empty; a collection that is present but
/// does not read as the captured form.
pub fn add_catchment(
    doc: &mut CadDocument,
    name: &str,
    group_name: &str,
    surface: Option<Handle>,
    style: Option<Handle>,
    layer: Option<&str>,
) -> Result<(Handle, Handle), DxfError> {
    if name.trim().is_empty() {
        return Err(invalid("a catchment needs a name"));
    }
    if group_name.trim().is_empty() {
        return Err(invalid("a catchment needs a group name"));
    }
    // The collection: the capture's fresh form when the drawing has
    // none — texts `["", group]`, the leading empty text the capture
    // holds; a present one must read as the captured body, and the
    // create appends the group to it (the capture holds the one-group
    // form — the append is that form grown by one group, and no
    // two-group capture exists to prove it).
    let existing = groups_collection(doc);
    let mut owner = None;
    let mut strings = vec![String::new()];
    let mut refs: Vec<Ref> = Vec::new();
    if let Some(h) = existing {
        let o = object(doc, h).filter(|o| o.main_stream().is_some()).ok_or_else(|| invalid("not a catchment groups collection this crate writes"))?;
        if record_fields(o)? != GROUPS_BODY {
            return Err(invalid("the catchment groups collection does not read as the captured form"));
        }
        owner = Some(o.owner);
        strings = o.decode().strings;
        refs = o.typed_handles().into_iter().map(typed).collect();
    } else if root_node(doc, KEY_STYLES).is_none() && !ensure_point_tree(doc)? {
        return Err(invalid("drawing has a civil tree without a style tree"));
    } else if root_node(doc, KEY_STYLES).is_none() {
        return Err(invalid("drawing has no style tree"));
    }
    strings.push(group_name.to_string());
    let groups_h = existing.unwrap_or_else(|| doc.allocate_handle());
    let group_h = doc.allocate_handle();
    let catchment_h = doc.allocate_handle();
    refs.push(soft_owner(group_h.value()));
    refs.push(soft_pointer(group_h.value()));
    let owner = match owner {
        Some(o) => o,
        None => root_node(doc, KEY_STYLES).ok_or_else(|| invalid("drawing has no style tree"))?,
    };
    put_object(
        doc,
        "AECC_STR_CATCHMENT_AREA_GROUPS",
        groups_h,
        owner,
        Vec::new(),
        |w| bits(w, GROUPS_BODY),
        Body { refs, strings },
    )?;
    put_object(
        doc,
        "AECC_STR_CATCHMENT_AREA_GROUP",
        group_h,
        groups_h,
        Vec::new(),
        |w| bits(w, GROUP_BODY),
        Body {
            refs: vec![soft_pointer(catchment_h.value())],
            strings: vec![group_name.to_string(), String::new()],
        },
    )?;
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon {
        handle: catchment_h,
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    put_entity(
        doc,
        "AECC_CATCHMENT",
        common,
        |w| bits(w, CATCHMENT_BODY),
        Body {
            refs: vec![
                soft_pointer(0),
                hard_pointer(group_h.value()),
                soft_pointer(surface.map(|s| s.value()).unwrap_or(0)),
                hard_pointer(style.map(|s| s.value()).unwrap_or(0)),
                soft_pointer(0),
            ],
            strings: vec!["AeccImpCatchmentArea".into(), String::new(), name.to_string(), String::new()],
        },
    )?;
    Ok((catchment_h, group_h))
}

/// A written record's class-fields bits: its main-stream bits with the
/// class version word stripped — the form the fields closures take.
/// Refused when the record does not read as this writer's form.
fn record_fields(o: &crate::classes::arch::ToolsetObject) -> Result<String, DxfError> {
    let (data, start, end) = o
        .main_stream()
        .ok_or_else(|| invalid("the record's main stream does not read"))?;
    let body = (start..end)
        .map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' })
        .collect::<String>();
    let word = VERSION_WORD.len();
    let Some((head, tail)) = body.split_at_checked(word) else {
        return Err(invalid("the record does not read as this writer's form"));
    };
    if head != VERSION_WORD {
        return Err(invalid("the record does not read as this writer's form"));
    }
    Ok(tail.to_string())
}

/// The captured erase form of the group's class-fields bits: the
/// record's own bits with the trailing one-byte bit-short cleared to
/// the zero form. The two captured erase pairs (cat_cap2, catu) end
/// their group record with the zero bit-short `10` where the update
/// pairs carry the one-byte form of 1 (`0100000001`) in that place —
/// the sole record-level difference between the application's
/// after-erase bytes and a plain re-encode of the before record. A
/// record whose fields end otherwise is refused: no capture proves a
/// rule for it.
fn erase_form_fields(fields: &str) -> Result<String, DxfError> {
    let refused = || {
        invalid("the group's fields do not end in the one-byte bit-short of 1 the captured erases clear")
    };
    let Some(short_at) = fields.len().checked_sub(10) else {
        return Err(refused());
    };
    let Some((head, tail)) = fields.split_at_checked(short_at) else {
        return Err(refused());
    };
    if tail != "0100000001" {
        return Err(refused());
    }
    let mut out = head.to_string();
    out.push_str("10");
    Ok(out)
}

/// Removes a catchment the way the application's own erase does (the
/// entitycap1 capture's two erase pairs): the catchment goes, and the
/// two labels that ride on it — the catchment area label and the flow
/// path label — go with it, and the group record is written again with
/// the references that named a deleted record (the cat_cap2 pair: the
/// group's catchment slot) or that named the labels' shared label-set
/// node (the catu pair) dropped, and the record's trailing one-byte
/// bit-short cleared to the zero form the captured erases write
/// (`erase_form_fields`). Nothing else moves: the groups
/// collection keeps the group (both pairs), the label-set node object
/// stays, and the surviving records keep their bytes. Every record
/// qualifies by a bit-for-bit re-encode before anything moves
/// (all-or-nothing), and the refusals are named: a record of another
/// class, a catchment that names no group object, a label of another
/// class in the walk, or a record that no longer re-encodes.
///
/// Named gaps the captures pin but this erase does not fill: the
/// application's catchment-to-label association is invisible in the
/// records (both labels and the group point at the label-set node, a
/// `AECC_CLASS_FOLDER_NODE` the crate maps without members), so the
/// labels are found as the label-class records that name the catchment
/// back or share a reference target with the group — the two captured
/// forms; a wider drawing (a third form, or a group with references
/// beyond these) has no capture to prove a rule for.
pub fn remove_catchment(doc: &mut CadDocument, catchment: Handle) -> Result<(), DxfError> {
    let erased = catchment.value();
    qualify_civil_removal(doc, catchment, "AECC_CATCHMENT", "catchment")?;
    // The group: the catchment's hard reference that resolves to a
    // group object — slot 1 in the create's five-slot reference form,
    // slot 2 in the saved six-slot form (both captured), so the walk
    // takes the class, not the slot.
    let refs = match doc.get_entity(catchment) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.typed_handles(),
            _ => return Err(invalid("the record is not a catchment")),
        },
        _ => return Err(invalid("catchment was not found")),
    };
    let group_h = refs
        .iter()
        .filter(|(_, k)| *k == 5)
        .find_map(|(t, _)| {
            object(doc, Handle::new(*t)).filter(|o| o.dxf_name == GROUP_CLASS).map(|_| *t)
        })
        .ok_or_else(|| invalid("the catchment names no group object this crate rewrites"))?;
    let group = object(doc, Handle::new(group_h))
        .ok_or_else(|| invalid("the catchment names no group object this crate rewrites"))?
        .clone();
    let group_refs = group.typed_handles();
    let group_targets: Vec<u64> = group_refs.iter().map(|(t, _)| *t).collect();
    // The labels: the label-class records that name the catchment back
    // or share a reference target with the group.
    let mut labels: Vec<(Handle, String)> = Vec::new();
    let mut label_targets: Vec<u64> = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if !CATCHMENT_LABEL_CLASSES.contains(&a.dxf_name.as_str()) {
            continue;
        }
        let handles = a.typed_handles();
        if handles.iter().any(|(t, _)| *t == erased || group_targets.contains(t)) {
            labels.push((x.common.handle, a.dxf_name.clone()));
            label_targets.extend(handles.iter().map(|(t, _)| *t));
        }
    }
    for (handle, dxf) in &labels {
        qualify_civil_removal(doc, *handle, dxf, "a label of the catchment")?;
    }
    // The group's rewrite, all-or-nothing: the record re-encodes bit
    // for bit as it stands — with the owner chunk in the form the
    // record's own bytes use (the application saves these records with
    // a relative owner chunk; the crate's default writes an absolute
    // one, which is a different byte length) — and the repaired form
    // is encoded (not written) before anything moves.
    let group_fields = record_fields(&group)?;
    let erase_fields = erase_form_fields(&group_fields)?;
    let strings = group.decode().strings;
    let new_refs: Vec<Ref> = group_refs
        .iter()
        .filter(|(t, _)| *t != erased && !label_targets.contains(t))
        .copied()
        .map(typed)
        .collect();
    let owner_form = group.raw_dwg_data.as_deref().and_then(|raw| {
        let objects = crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader::new(
            Vec::new(),
            doc.version,
            Default::default(),
        )
        .ok()?;
        let (_, mut reader) = objects.read_raw_record(raw, group.raw_dwg_handle_bits).ok()?;
        let (_, form) = objects.read_common_non_entity_data_formed(&mut reader, 0);
        reader.check_error().ok()?;
        Some(form)
    }).flatten();
    let encode = |doc: &mut CadDocument, refs: &[Ref], fields: &str| -> Result<(Vec<u8>, i64), DxfError> {
        let type_code = register(doc, GROUP_CLASS)?;
        let mut writer = crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter::new(doc)?;
        Ok(writer.encode_civil_object_with_owner_form(
            type_code,
            Handle::new(group_h),
            group.owner,
            &group.reactors,
            &group.xdictionary_handle,
            owner_form,
            |w| {
                w.write_bit_short(VERSION);
                bits(w, fields);
                finish(w, &Body { refs: refs.to_vec(), strings: strings.clone() });
            },
        ))
    };
    let (raw0, _) = encode(doc, &group_refs.iter().copied().map(typed).collect::<Vec<_>>(), &group_fields)?;
    if !super::label_group_edit::same_record_bits(&raw0, group.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
        return Err(invalid("the catchment's group does not re-encode bit for bit"));
    }
    // The mutation: the three entities go, then the group's rewrite.
    if doc.remove_entity(catchment).is_none() {
        return Err(invalid("catchment was not found"));
    }
    for (handle, _) in &labels {
        if doc.remove_entity(*handle).is_none() {
            return Err(invalid("a label of the catchment was not found"));
        }
    }
    let (raw, handle_bits) = encode(doc, &new_refs, &erase_fields)?;
    let mut object = group;
    object.raw_dwg_data = Some(raw);
    object.raw_dwg_handle_bits = handle_bits;
    object.raw_dwg_version = Some(DxfVersion::AC1032);
    doc.objects.insert(Handle::new(group_h), ObjectType::Civil(object));
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::Vector3;

    /// The class body's bits of a record, read back from its main stream.
    fn bits_of(data: &[u8], start: usize, end: usize) -> String {
        (start..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()
    }

    /// How many records of a civil dxf name the drawing holds.
    fn census(doc: &CadDocument, dxf: &str) -> usize {
        let entities = doc
            .entities()
            .filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == dxf)))
            .count();
        let objects = doc.objects.values().filter(|o| matches!(o, ObjectType::Civil(a) if a.dxf_name == dxf)).count();
        entities + objects
    }

    #[test]
    fn create_emits_the_captured_form() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let p = |x: f64, y: f64, z: f64| Vector3::new(x, y, z);
        let surface = crate::classes::civil::add_tin_surface(&mut doc, "S", &[p(-10.0, -40.0, 0.0), p(110.0, -40.0, 0.0), p(110.0, 40.0, 0.0)], None).unwrap();
        let (catchment, group) = add_catchment(&mut doc, "ECAP CA 2", "ECAP group 1", Some(surface), None, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-catchment-create-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        // The create's census: the catchment, its group and the groups
        // collection — nothing else (no flow path, no labels).
        for (dxf, n) in [("AECC_CATCHMENT", 1), ("AECC_STR_CATCHMENT_AREA_GROUP", 1), ("AECC_STR_CATCHMENT_AREA_GROUPS", 1), ("AECC_CATCHMENTAREA_LABEL", 0), ("AECC_FLOWPATH_LABEL", 0)] {
            assert_eq!(census(&back, dxf), n, "{dxf}");
        }
        // The catchment record: the captured texts, body and references
        // (the style slot reads null — the crate passed no style).
        let a = arch_entity(&back, catchment).unwrap();
        assert_eq!(a.decode().strings, vec!["AeccImpCatchmentArea".to_string(), String::new(), "ECAP CA 2".to_string(), String::new()]);
        let (data, start, end) = a.main_stream().unwrap();
        assert_eq!(bits_of(data, start, end), CATCHMENT_BODY);
        assert_eq!(a.typed_handles(), vec![(0, 4), (group.value(), 5), (surface.value(), 4), (0, 5), (0, 4)]);
        // The group record.
        let g = object(&back, group).unwrap();
        assert_eq!(g.decode().strings, vec!["ECAP group 1".to_string(), String::new()]);
        let (data, start, end) = g.main_stream().unwrap();
        assert_eq!(bits_of(data, start, end), format!("{}{}", VERSION_WORD, GROUP_BODY));
        assert_eq!(g.typed_handles(), vec![(catchment.value(), 4)]);
        // The groups collection.
        let gs = groups_collection(&back).unwrap();
        let c = object(&back, gs).unwrap();
        assert_eq!(c.decode().strings, vec![String::new(), "ECAP group 1".to_string()]);
        let (data, start, end) = c.main_stream().unwrap();
        assert_eq!(bits_of(data, start, end), format!("{}{}", VERSION_WORD, GROUPS_BODY));
        assert_eq!(c.typed_handles(), vec![(group.value(), 2), (group.value(), 4)]);
        // The rename writer takes the created record.
        set_catchment_name(&mut doc, catchment, "Renamed").unwrap();
        let a = arch_entity(&doc, catchment).unwrap();
        assert_eq!(a.decode().strings[2], "Renamed");
    }

    #[test]
    fn a_second_create_appends_its_group_to_the_collection() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let (_, g1) = add_catchment(&mut doc, "C1", "G1", None, None, None).unwrap();
        let (_, g2) = add_catchment(&mut doc, "C2", "G2", None, None, None).unwrap();
        let gs = groups_collection(&doc).unwrap();
        let c = object(&doc, gs).unwrap();
        assert_eq!(c.decode().strings, vec![String::new(), "G1".to_string(), "G2".to_string()]);
        assert_eq!(c.typed_handles(), vec![(g1.value(), 2), (g1.value(), 4), (g2.value(), 2), (g2.value(), 4)]);
        assert_eq!(census(&doc, "AECC_CATCHMENT"), 2);
    }

    /// Writes the staged catchment create drawing when `EW_STAGED_DIR`
    /// is set (the lane's deliverable), proving the writer end to end
    /// through the file: the created records read back bit for bit.
    #[test]
    fn staged_create_drawing() {
        let Some(dir) = std::env::var_os("EW_STAGED_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let surface = crate::classes::civil::add_tin_surface(
            &mut doc,
            "Bestand - 1",
            &[Vector3::new(-10.0, -40.0, 0.0), Vector3::new(110.0, -40.0, 0.0), Vector3::new(110.0, 40.0, 0.0)],
            None,
        )
        .unwrap();
        let (catchment, group) = add_catchment(&mut doc, "ECAP CA 2", "ECAP group 1", Some(surface), None, None).unwrap();
        let path = dir.join("EW23c_crate.dwg");
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let a = arch_entity(&back, catchment).unwrap();
        assert_eq!(a.decode().strings[2], "ECAP CA 2");
        let (data, start, end) = a.main_stream().unwrap();
        assert_eq!(bits_of(data, start, end), CATCHMENT_BODY);
        let g = object(&back, group).unwrap();
        assert_eq!(g.typed_handles(), vec![(catchment.value(), 4)]);
        println!("staged {}", path.display());
    }

    #[test]
    fn refusals() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        add_catchment(&mut doc, "  ", "G", None, None, None).unwrap_err();
        add_catchment(&mut doc, "C", "", None, None, None).unwrap_err();
        add_catchment(&mut doc, "C", "G", None, None, Some("NOLAYER")).unwrap_err();
    }

    /// The erase's captured delta (the cat_cap2 pair, 808FFD1 -> the
    /// erase stage): the catchment falls, the group is written again
    /// with its catchment reference dropped and its trailing one-byte
    /// bit-short cleared to the zero form — its texts and its class
    /// body's other bits carry bit for bit — and the groups collection
    /// keeps the group. The crate-created drawing holds no labels, so
    /// nothing else moves.
    #[test]
    fn erase_takes_the_catchment_and_repairs_the_group() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let (catchment, group) = add_catchment(&mut doc, "ECAP CA 2", "ECAP group 1", None, None, None).unwrap();
        let gs = groups_collection(&doc).unwrap();
        remove_catchment(&mut doc, catchment).unwrap();
        // The census: the catchment is gone; the group and the
        // collection carry.
        assert_eq!(census(&doc, "AECC_CATCHMENT"), 0);
        assert_eq!(census(&doc, "AECC_STR_CATCHMENT_AREA_GROUP"), 1);
        assert_eq!(census(&doc, "AECC_STR_CATCHMENT_AREA_GROUPS"), 1);
        // The group's captured repaired form: texts and body bits
        // carry, the catchment reference is dropped.
        let g = object(&doc, group).unwrap();
        assert_eq!(g.decode().strings, vec!["ECAP group 1".to_string(), String::new()]);
        let (data, start, end) = g.main_stream().unwrap();
        assert_eq!(bits_of(data, start, end), format!("{}{}", VERSION_WORD, GROUP_BODY_ERASED));
        assert!(g.typed_handles().is_empty());
        // The collection keeps the group.
        let c = object(&doc, gs).unwrap();
        assert_eq!(c.typed_handles(), vec![(group.value(), 2), (group.value(), 4)]);
        // The written file reads back the repaired group.
        let path = std::env::temp_dir().join(format!("civil-catchment-erase-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(census(&back, "AECC_CATCHMENT"), 0);
        let g = object(&back, group).unwrap();
        assert!(g.typed_handles().is_empty());
        let (data, start, end) = g.main_stream().unwrap();
        assert_eq!(bits_of(data, start, end), format!("{}{}", VERSION_WORD, GROUP_BODY_ERASED));
    }

    /// A second catchment's erase leaves the first one and the
    /// collection alone: the captured single erase keeps the emptied
    /// group and the collection's reference to it (cat_cap2: the group
    /// survives with its reference dropped, the collection keeps the
    /// group), so the two-group case is that form carried over — no
    /// two-group erase capture exists (recorded as extrapolation).
    #[test]
    fn a_second_erase_leaves_the_surviving_group_alone() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let (c1, g1) = add_catchment(&mut doc, "C1", "G1", None, None, None).unwrap();
        let (c2, g2) = add_catchment(&mut doc, "C2", "G2", None, None, None).unwrap();
        remove_catchment(&mut doc, c2).unwrap();
        assert_eq!(census(&doc, "AECC_CATCHMENT"), 1);
        // The surviving group keeps its catchment; the erased one's
        // group survives emptied, as the captured erase's group does.
        let g = object(&doc, g1).unwrap();
        assert_eq!(g.typed_handles(), vec![(c1.value(), 4)]);
        assert_eq!(g.decode().strings, vec!["G1".to_string(), String::new()]);
        let ge = object(&doc, g2).unwrap();
        assert!(ge.typed_handles().is_empty());
        assert_eq!(ge.decode().strings, vec!["G2".to_string(), String::new()]);
        // The collection keeps both groups (it references groups, and
        // both survive).
        let gs = groups_collection(&doc).unwrap();
        let c = object(&doc, gs).unwrap();
        assert_eq!(c.typed_handles(), vec![(g1.value(), 2), (g1.value(), 4), (g2.value(), 2), (g2.value(), 4)]);
        assert_eq!(c.decode().strings, vec![String::new(), "G1".to_string(), "G2".to_string()]);
    }

    #[test]
    fn erase_refusals() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        // No such record; a handle that is not a catchment; then the
        // real one goes.
        assert!(remove_catchment(&mut doc, Handle::new(0x1234)).is_err());
        let (catchment, _) = add_catchment(&mut doc, "C", "G", None, None, None).unwrap();
        assert!(remove_catchment(&mut doc, Handle::new(0x4321)).is_err());
        remove_catchment(&mut doc, catchment).unwrap();
        assert_eq!(census(&doc, "AECC_CATCHMENT"), 0);
    }
}
