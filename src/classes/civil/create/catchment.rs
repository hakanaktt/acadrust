//! The catchment's writers — the application's rename and CurveNumber
//! edit of a catchment (`AECC_CATCHMENT`, the application's
//! `AeccDbCatchmentArea`).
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
//! The CurveNumber edit's captured form (the catu capture, Civil 3D
//! 2027, `40 -> 80` on the tutorial corpus's catchment round) is a
//! class-body field: the record keeps its length, its texts and its
//! references, and the two stages differ in exactly the eight payload
//! bits of a bit-short ending 163 bits before the body's end — so this
//! writer replays the record and rewrites only that payload.
//!
//! The record must qualify before anything is written
//! (all-or-nothing): a catchment the crate reads by dxf name, with a
//! main stream and the captured text layout (the `AeccImp*` class text
//! first, the name in the third slot).

use super::network::{arch_entity, typed};
use super::support::{
    bits, hard_pointer, invalid, object, put_entity, put_object, root_node, soft_owner, soft_pointer,
    Body, Ref,
};
use super::tree::{ensure_point_tree, KEY_STYLES};
use crate::entities::EntityCommon;
use crate::CadDocument;
use crate::error::DxfError;
use crate::types::Handle;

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

/// The curve number's bit-short payload ends this many bits before the
/// record's class body ends (the catu capture: the body spans record
/// bits 2757..21935, the payload is bits 21764..21772, the stages read
/// 40 and 80 there).
const CURVE_NUMBER_PAYLOAD_ENDS_BEFORE_BODY_END: usize = 163;
/// The curve number's bit-short code sits just before the payload and
/// reads `01` — the bit-short's 8-bit-value form (the capture's two
/// code bits at record bits 21762..21764).
const CURVE_NUMBER_CODE_ENDS_BEFORE_BODY_END: usize = 172;

/// Updates a catchment's curve number (`curve_number`) — the
/// application's CurveNumber edit of a catchment. The record keeps its
/// length; the field's payload is written and the class body's other
/// bits, the record's texts and its references carry (the captured
/// stages' records differ in exactly the field's eight payload bits).
///
/// Refused, by name: a `catchment` that is not a civil record; a
/// record of another class; a record without a main stream; a record
/// whose curve-number field does not read as the captured bit-short
/// layout (the code bits not `01`, the 8-bit-value form — a field the
/// application stores in a wider or zero form is a layout this writer
/// does not claim); and a curve number of zero, whose application form
/// the capture does not pin.
pub fn set_catchment_curve_number(
    doc: &mut CadDocument,
    catchment: Handle,
    curve_number: u8,
) -> Result<(), DxfError> {
    if curve_number == 0 {
        return Err(invalid("the capture does not pin the application's form of a zero curve number"));
    }
    let refused = || invalid("not a catchment this crate updates");
    let a = arch_entity(doc, catchment).filter(|a| a.dxf_name == "AECC_CATCHMENT").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let body_len = end - start;
    if body_len <= CURVE_NUMBER_CODE_ENDS_BEFORE_BODY_END {
        return Err(invalid("the catchment's class body is shorter than the captured layout"));
    }
    let bit = |p: usize| data[p / 8] >> (7 - p % 8) & 1 == 1;
    let code = [
        bit(end - CURVE_NUMBER_CODE_ENDS_BEFORE_BODY_END - 1),
        bit(end - CURVE_NUMBER_CODE_ENDS_BEFORE_BODY_END),
    ];
    if code != [false, true] {
        return Err(invalid(
            "the catchment's curve-number field does not read as the captured bit-short layout",
        ));
    }
    let strings = a.decode().strings;
    let dxf = a.dxf_name.clone();
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(typed).collect();
    let mut bits: Vec<bool> = (start..end).map(bit).collect();
    let payload = body_len - CURVE_NUMBER_PAYLOAD_ENDS_BEFORE_BODY_END - 8;
    for k in 0..8 {
        bits[payload + k] = curve_number >> (7 - k) & 1 == 1;
    }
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
const GROUPS_BODY: &str = "000000101000010110000000000000000001000000010010000001001110100000000010000000100100100000001";

/// Finds the drawing's catchment groups collection
/// (`AECC_STR_CATCHMENT_AREA_GROUPS`), `None` when it has none.
fn groups_collection(doc: &CadDocument) -> Option<Handle> {
    doc.objects
        .iter()
        .find_map(|(h, o)| matches!(o, crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_STR_CATCHMENT_AREA_GROUPS").then_some(*h))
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
        let (data, start, end) = o.main_stream().unwrap();
        let body: String = (start..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect();
        if body != format!("{}{}", VERSION_WORD, GROUPS_BODY) {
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::objects::ObjectType;
    use crate::types::{DxfVersion, Vector3};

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
}
