//! Stormwater control entities: pond (`AECC_POND`), underground storage
//! (`AECC_UNDERGROUNDSTORAGE`) and channel (`AECC_CHANNEL`).
//!
//! A record carries the placement origin, the drawn outline (the sections of
//! the stormwater graphic image, world coordinates) and the style
//! reference — nothing else (see the reading side in
//! [`super::super::stormwater`]). The writers emit exactly those fields:
//! the outline is closed by repeating its first point, the axes are the
//! identity frame, and the style is a null hard pointer unless one is
//! given. The application completes the rest when it adopts the drawing:
//! the hydraulic parameters (a pond's depth, freeboard and infiltration, a
//! channel's Manning coefficient and trapezoidal cross-section) are not
//! stored in such records at all — the application derives them — and the
//! name is not in the record either (it lives in a sibling `AECC_COMPONENT`
//! record the application owns), so a written entity takes the name the
//! application gives it.
//!
//! Live adoption: a pond written as the record alone is retained but never
//! constructed, and the adoption-context pieces around it (an extension
//! dictionary at the handle after the entity's, naming the component
//! records, plus drawing-level component-versions and schema tables — the
//! readers at the bottom of this file map that context) moved nothing: the
//! seven-variant bisection over every emittable subset constructed no pond
//! at any stage (artifacts `2026-12-01T00-2x_swadopt`). The gate was the
//! entity body itself: the application's own ponds end their class body
//! with a 174-bit save-state tail no bisection variant wrote. [`add_pond`]
//! writes that recorded tail, and a pond written with it constructs as a
//! managed `AECC_POND` row — enumerated, no proxy, no zombie, audit clean
//! — and survives the application's own SaveAs and a fresh reopen
//! (artifacts `2026-12-01T02-6x_pondv7`, legs V7a–V7c; the tail alone is
//! the gate, the context records and the style family ride along as
//! payload). The model-context and style writers a written pond can carry
//! in the application's own full form live in
//! [`super::stormwater_context`]. Storage and channel end their bodies in
//! recorded constant tails of their own (see the two constants below):
//! the storage's is the pond's 174-bit tail itself — its body is the
//! pond's minus the pond's extra key-list block, every other bit
//! identical, in both vintages on record — and the channel's is a
//! 150-bit form ending its 290-bit recorded post-head payload,
//! bit-identical across every recorded 2027 channel. Those tails are
//! emitted on the same constant evidence; the host-side construction
//! legs that proved the pond's gate have not yet been run for either
//! family.
//!
//! Provenance (D013): the grammar comes from the one drawing these
//! families are known from, the application's regional sample
//! `DE_Regenwassersteuerung_2027.dwg` — cited for provenance, not a
//! reference corpus.

use super::support::{bits, hard_pointer, invalid, put_entity, soft_pointer, Body, Ref};
use super::label_group_edit::same_record_bits;
use crate::classes::ToolsetEntity;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::types::Vector3;
use crate::CadDocument;

/// Schema word of the graphic image, per family (recorded).
const POND_IMAGE: &str = "AeccDbPond (AeccStormWaterControl130)";
const STORAGE_IMAGE: &str = "AeccDbUndergroundStorage (AeccStormWaterControl130)";
const CHANNEL_IMAGE: &str = "AeccDbChannel (AeccDrainageChannel130)";

/// Kind word of the graphic image: 3 for an area control, 8 for a channel.
const IMAGE_AREA: u32 = 3;
const IMAGE_CHANNEL: u32 = 8;

/// The pond entity's class keys (recorded schema words; see the module
/// notes) — shared by [`add_pond`] and [`set_pond_style`].
const POND_KEYS: &[(u32, &[i32])] =
    &[(0x0B00_1081, &[0x74A5_FEB3, 0x0357_16D9]), (0x100A_9100, &[]), (0x040A_9091, &[])];

/// The storage entity's class keys (recorded schema words; see the
/// module notes) — two keyless groups, no per-instance list.
const STORAGE_KEYS: &[(u32, &[i32])] = &[(0x100A_91B1, &[]), (0x040A_9091, &[])];

/// The channel entity's class keys (recorded schema words; see the
/// module notes) — two keyless groups, no per-instance list.
const CHANNEL_KEYS: &[(u32, &[i32])] = &[(0x100A_B001, &[]), (0x040A_B002, &[])];

/// The pond body's recorded tail (174 bits): the key-list terminator in its
/// one-byte form (`BL` byte-code plus a zero byte, not the two-bit zero the
/// pre-2027 form ends with) and the save-state block that follows it —
/// three zero words, the constant word `0x54D4_D48B`, and a 26-bit coda.
/// Hex-identical in every app-written pond on record: the DE-2026 control,
/// both `DE_Regenwassersteuerung_2027` sample ponds, and the user's
/// fresh-drawing pond (`C:\Temp\pond_native.dwg`, md5 `90cbfc57…`,
/// artifacts `2026-12-01T02-5x_pondnat`) — a constant save-state, emittable
/// per the create-form-constant precedent (#690/#708/#3766). The #641-era
/// form stopped at the two-bit terminator; the application's own minimal
/// pond carries this block, and none of the adoption-bisection variants
/// wrote it.
const POND_BODY_TAIL: &str = "0100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000\
00000000000000000000000000000001010100110101001101010010001011111000000100";

/// The storage body's recorded tail: the pond's 174-bit tail itself. The
/// recorded storage body is the pond's body minus the pond's extra
/// key-list block (112 bits by the recorded primitive sizes — the storage
/// writes its own two keyless key groups where the pond carries the
/// per-instance `0x0B001081` list) with every other bit identical,
/// including the whole tail:
///
/// - both `DE_Regenwassersteuerung_2027` sample-drawing storages write
///   bit-identical 314-bit bodies whose post-key region is this tail
///   bit for bit (artifacts `2026-11-29T03-0x_swvar`,
///   `2026-11-29T14-5x_channel` — the dumper validated 41/41 against the
///   prior harvest);
/// - the DE-2026 control's storage body ends in the same constant
///   `…0x54D4_D48B` coda run as its pond, the same −112-bit structural
///   delta at the 2026 vintage (artifacts `2026-11-29T03-0x_swvar`) — a
///   constant save-state on record at both vintages, emittable per the
///   create-form-constant precedent (#690/#708/#3766).
///
/// The storage carries no per-instance words at all (the pond's
/// key-list pair does not occur), so its whole body is the recorded
/// constant. The host-side construction legs that proved the pond's
/// tail the gate (artifacts `2026-12-01T02-6x_pondv7`) are pending for
/// this family — the tail is emitted on the same constant evidence,
/// not on a proven adopt leg.
const STORAGE_BODY_TAIL: &str = POND_BODY_TAIL;

/// The channel body's recorded tail (150 bits): the same one-byte-form
/// `BL 0` terminator as the pond's, a 123-bit zero run, and the 17-bit
/// block `01011111000000100` — the pond tail's final 17 bits. The
/// channel form carries no `0x54D4_D48B` word (in the 2026 control the
/// channel's word region is zeros exactly where the pond and storage
/// carry the word), which is what shortens the block. Taken verbatim
/// from the recorded channel body's post-key region: the recorded body
/// is a 290-bit post-head payload (`payload_bits=290`, hash
/// `586FA883165EAA5B` in the harvest dumps) — 140 bits of head words,
/// flags and key groups after the dumper's separate `head=` word, then
/// this tail. Bit-identical across every recorded 2027 channel — three
/// instances in two drawings (`variants2027.dwg` and the user's
/// two-channel capture `channels2.dwg`, artifacts
/// `2026-11-29T14-5x_channel`) with freely varied origins, extents,
/// wall heights and reach parameters, and no per-instance words
/// anywhere in the body. Host construction legs pending for this
/// family, as for the storage.
const CHANNEL_BODY_TAIL: &str = "0100000000000000000000000000000000000000000000000000000000000000000000000000\
00000000000000000000000000000000000000000000000000000000001011111000000100";

// The class-body flags after the shared head and schema word (recorded:
// a pond writes 0b0011, a storage or channel 0b0010).

/// Adds a pond at `origin` with the closed outline `outline` (three or
/// more finite points; the record repeats the first point at the end, as
/// the application writes it). The points' elevations are the drawn
/// outline's elevations (the application reads a pond's top elevation from
/// them). `style`, when given, is the hard-pointed `AECC_POND_STYLE`;
/// without one the record refers to no style and the application
/// substitutes its default. The layer must exist.
///
/// The written record is the constructible form (the bisection's V7a): the
/// typed fields plus the recorded 174-bit body tail — the form the
/// application constructs as a managed row and keeps through its own
/// SaveAs (see the module notes). The model context and the style family
/// the application's own full pond carries are separate, optional staged
/// additions ([`attach_extension_dictionary`] and the `add_*`/`attach_*`
/// writers beside it); the bisection showed they are payload, not gate.
///
/// [`attach_extension_dictionary`]: super::stormwater_context::attach_extension_dictionary
pub fn add_pond(doc: &mut CadDocument, origin: Vector3, outline: &[Vector3], style: Option<Handle>, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_stormwater(
        doc,
        "AECC_POND",
        IMAGE_AREA,
        POND_IMAGE,
        "AeccImpPond",
        "0011",
        POND_KEYS,
        origin,
        outline,
        style,
        layer,
        POND_BODY_TAIL,
    )
}

/// Adds an underground storage; see [`add_pond`]. The written record is
/// the constructible-form body on the same evidence as the pond's: the
/// storage's recorded body is the pond's minus the pond's extra
/// key-list block, tail included (see [`STORAGE_BODY_TAIL`]); the
/// host-side construction legs are pending for this family.
pub fn add_underground_storage(doc: &mut CadDocument, origin: Vector3, outline: &[Vector3], style: Option<Handle>, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_stormwater(
        doc,
        "AECC_UNDERGROUNDSTORAGE",
        IMAGE_AREA,
        STORAGE_IMAGE,
        "AeccImpUndergroundStorage",
        "0010",
        STORAGE_KEYS,
        origin,
        outline,
        style,
        layer,
        STORAGE_BODY_TAIL,
    )
}

/// Adds a channel; see [`add_pond`]. The outline is the channel's drawn
/// plan rectangle; the application reads the channel's run from a feature
/// line it associates the record with (a written record carries no such
/// reference — the application completes one when the drawing is adopted).
/// The body ends in the channel family's own recorded 150-bit tail
/// (see [`CHANNEL_BODY_TAIL`]); the host-side construction legs are
/// pending for this family.
pub fn add_channel(doc: &mut CadDocument, origin: Vector3, outline: &[Vector3], style: Option<Handle>, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_stormwater(
        doc,
        "AECC_CHANNEL",
        IMAGE_CHANNEL,
        CHANNEL_IMAGE,
        "AeccImpChannel",
        "0010",
        CHANNEL_KEYS,
        origin,
        outline,
        style,
        layer,
        CHANNEL_BODY_TAIL,
    )
}

#[expect(clippy::too_many_arguments, reason = "the shared body of several public functions, which pass their arguments through")]
fn add_stormwater(
    doc: &mut CadDocument,
    dxf: &str,
    image_kind: u32,
    image_word: &str,
    imp: &str,
    flags: &str,
    keys: &[(u32, &[i32])],
    origin: Vector3,
    outline: &[Vector3],
    style: Option<Handle>,
    layer: Option<&str>,
    tail: &'static str,
) -> Result<Handle, DxfError> {
    if outline.len() < 3
        || outline
            .iter()
            .any(|p| !p.x.is_finite() || !p.y.is_finite() || !p.z.is_finite())
        || !origin.x.is_finite()
        || !origin.y.is_finite()
        || !origin.z.is_finite()
    {
        return Err(invalid("a stormwater outline needs three or more finite points"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let mut points = outline.to_vec();
    if points[0] != points[points.len() - 1] {
        points.push(points[0]);
    }
    let mut common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    common.graphic_data = Some(graphic_image(image_kind, image_word, 1, origin, &[points]));
    let refs: Vec<Ref> = vec![hard_pointer(style.map(|h| h.value()).unwrap_or(0)), soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0)];
    let strings = vec![imp.to_string(), String::new(), String::new(), "1.0.0".to_string()];
    put_entity(
        doc,
        dxf,
        common,
        |w| stormwater_fields(w, flags, keys, tail),
        Body { refs, strings },
    )
}

/// The class body the stormwater writers share: the recorded head words,
/// the class flags, the class keys and their terminator, and the
/// family's recorded save-state tail — the pond's and storage's 174-bit
/// form, the channel's 150-bit form (each includes the one-byte-form
/// `BL 0` terminator the 2027 bodies end with; the #641-era emitters
/// stopped at the two-bit terminator). Every app-written body on record
/// carries its family's tail bit for bit; see the constants.
fn stormwater_fields(w: &mut DwgMergedWriter, flags: &str, keys: &[(u32, &[i32])], tail: &str) {
    for v in [80, 0, 80, 80, 0, 0x1002_5F04, 80] {
        w.write_bit_long(v);
    }
    bits(w, flags);
    for (key, values) in keys {
        w.write_bit_long(*key as i32);
        match *values {
            [] => {}
            list => {
                w.write_bit_long(list.len() as i32);
                for v in list {
                    w.write_bit_long(*v);
                }
            }
        }
    }
    bits(w, tail);
}

/// Rewrites the pond's style hard pointer — the record's first body
/// reference (the recorded form; see [`add_pond`]) — to `style`, keeping
/// every field, the graphic image, the layer and the extension-dictionary
/// anchor as they are. Returns the entity's handle.
pub fn set_pond_style(doc: &mut CadDocument, entity: Handle, style: Option<Handle>) -> Result<Handle, DxfError> {
    let common = match doc.get_entity(entity) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_POND" => x.common.clone(),
            ExtendedEntityData::Civil(_) => return Err(invalid("entity is not a pond")),
            _ => return Err(invalid("entity is not an arch entity")),
        },
        _ => return Err(invalid("no pond to point at a style")),
    };
    let refs: Vec<Ref> = vec![hard_pointer(style.map(|h| h.value()).unwrap_or(0)), soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0)];
    put_entity(
        doc,
        "AECC_POND",
        common,
        |w| stormwater_fields(w, "0011", POND_KEYS, POND_BODY_TAIL),
        Body {
            refs,
            strings: vec!["AeccImpPond".into(), String::new(), String::new(), "1.0.0".into()],
        },
    )?;
    Ok(entity)
}

/// Qualifies the pond for the removal: a present arch entity of the
/// pond's class whose whole record (references included) re-encodes bit
/// for bit — the erase writers' all-or-nothing bound ("one this crate
/// reads" where the class has no typed reader of its own).
fn qualify_pond_removal(doc: &CadDocument, handle: Handle) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid("the pond was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a pond"));
    };
    if a.dxf_name != "AECC_POND" {
        return Err(invalid("the record is not a pond"));
    }
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw0, _) = writer.encode_aec_entity_with_references(&x.common, a, |_| {})?;
    if !same_record_bits(&raw0, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
        return Err(invalid("the pond does not re-encode bit for bit"));
    }
    Ok(())
}

/// Removes the pond `pond` the way the application's own deletion does —
/// the entdel capture's d16 pair (`ENTDEL_d16_1.dwg` → `ENTDEL_d16_2.dwg`,
/// the pond at handle `71B4`, its class's only member): the pond's record
/// goes, its extension dictionary — the handle after the entity's — goes
/// with it, and the family records the dictionary names go with both: the
/// capture's nine (six component records, the drainage connector and two
/// schema-based records). The application's after-file holds zero
/// `AECC_POND`, none of the nine family records, no dictionary, and no
/// surviving record naming the pond or a family record back — the only
/// record that names the pond back there, the drainage connector, is
/// itself a family record. No other record moves (the capture's census:
/// `AeccDbPond` 1→zero, no other class moves; every surviving record
/// carries byte for bit except the network part catalog def node's
/// volatile save-time stamps, which the crate leaves as the before-file
/// carries them — named in the proof test).
///
/// An *entity* that names the pond back is written again with the
/// reference dropped from its stream, its record qualified by a
/// bit-for-bit re-encode first — none exists in the capture. A record of
/// the pond's own family is removed whole, never re-encoded.
///
/// Refused, by name: a `pond` that is not a civil record; a record of
/// another class; a record (the pond's, a naming entity's) that is not
/// one this crate re-encodes bit for bit; a pond whose extension
/// dictionary is absent or not one this crate reads (the captured delete
/// is the dictionary-carrying full form — the family hangs there; the
/// bare pond's own delete is not captured).
pub fn remove_pond(doc: &mut CadDocument, pond: Handle) -> Result<(), DxfError> {
    let version = doc.version;
    let erased = pond.value();
    qualify_pond_removal(doc, pond)?;
    // The pond's extension dictionary: the family carrier (the readers
    // at the bottom of this file map it; the capture's dictionary names
    // nine records, all owned by it and reacting to it).
    let xdict = match doc.get_entity(pond) {
        Some(EntityType::Extended(x)) => x.common.xdictionary_handle,
        _ => None,
    }
    .ok_or_else(|| invalid("the pond carries no extension dictionary (the captured delete's family hangs there)"))?;
    let mut entries: Vec<Handle> = match doc.objects.get(&xdict) {
        Some(crate::objects::ObjectType::Dictionary(d)) => {
            d.entries.iter().map(|(_, h)| *h).collect()
        }
        _ => {
            return Err(invalid(
                "the pond's extension dictionary is not a dictionary this crate reads",
            ))
        }
    };
    entries.sort_unstable();
    entries.dedup();
    if entries.iter().any(|h| !doc.objects.contains_key(h)) {
        return Err(invalid(
            "the pond's extension dictionary names a record this crate does not hold",
        ));
    }
    // The naming entities, collected first (the scan's borrow ends
    // before anything is written), every record qualified before
    // anything is removed or written.
    let mut repairs: Vec<(Handle, EntityCommon, ToolsetEntity)> = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if x.common.handle.value() == erased || !a.typed_handles().iter().any(|(h, _)| *h == erased) {
            continue;
        }
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw0, _) = writer.encode_aec_entity_with_references(&x.common, a, |_| {})?;
        if !same_record_bits(&raw0, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
            return Err(invalid(
                "a record that names the pond back does not re-encode bit for bit",
            ));
        }
        repairs.push((x.common.handle, x.common.clone(), a.clone()));
    }
    // The removals, all-or-nothing: the family records, the dictionary,
    // the pond's own record.
    for h in &entries {
        if doc.objects.remove(h).is_none() {
            return Err(invalid("the pond's family record was not found"));
        }
    }
    if doc.objects.remove(&xdict).is_none() {
        return Err(invalid("the pond's extension dictionary was not found"));
    }
    if doc.remove_entity(pond).is_none() {
        return Err(invalid("the pond was not found"));
    }
    // The naming entities' repairs (none in the capture): the record is
    // written again with the references that name the erased pond
    // dropped from its stream.
    for (handle, common, mut data) in repairs {
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw, written) = writer.encode_aec_entity_with_references(&common, &data, |refs| {
            refs.retain(|r| r.handle.value() != erased);
        })?;
        let Some(EntityType::Extended(x)) = doc.get_entity_mut(handle) else {
            continue;
        };
        let ExtendedEntityData::Civil(a) = &mut x.data else {
            continue;
        };
        data.raw_dwg_data = Some(raw);
        data.dwg_handle_bits = written;
        data.dwg_source_version = Some(version);
        *a = data;
    }
    Ok(())
}

/// Builds the stormwater graphic image from its fields:
///
/// ```text
/// [u32 self size][u32 kind][u32 sections - 8][u32 36]
/// RD origin x y z, 3 x 3 RD identity axes,
/// UTF-16 NUL-terminated schema word,
/// u32 size (=12+24n), u32 6, u32 n, n x (RD x,y,z), u32 8, u32 21
/// ```
pub(super) fn graphic_image(kind: u32, word: &str, nul_units: usize, origin: Vector3, rings: &[Vec<Vector3>]) -> Vec<u8> {
    let mut blob = Vec::new();
    let u32_at = |blob: &mut Vec<u8>, v: u32| blob.extend_from_slice(&v.to_le_bytes());
    let double_at = |blob: &mut Vec<u8>, v: f64| blob.extend_from_slice(&v.to_le_bytes());
    u32_at(&mut blob, 0); // self size, patched below
    u32_at(&mut blob, kind);
    let text_units = word.encode_utf16().count() + nul_units;
    let sections_at = 16 + 96 + text_units * 2;
    u32_at(&mut blob, (sections_at - 8) as u32);
    u32_at(&mut blob, 36);
    double_at(&mut blob, origin.x);
    double_at(&mut blob, origin.y);
    double_at(&mut blob, origin.z);
    for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
        double_at(&mut blob, axis[0]);
        double_at(&mut blob, axis[1]);
        double_at(&mut blob, axis[2]);
    }
    for unit in word.encode_utf16() {
        blob.extend_from_slice(&unit.to_le_bytes());
    }
    for _ in 0..nul_units {
        blob.extend_from_slice(&[0, 0]);
    }
    debug_assert_eq!(blob.len(), sections_at);
    for ring in rings {
        let size = (12 + ring.len() * 24) as u32;
        u32_at(&mut blob, size);
        u32_at(&mut blob, 6);
        u32_at(&mut blob, ring.len() as u32);
        for p in ring {
            double_at(&mut blob, p.x);
            double_at(&mut blob, p.y);
            double_at(&mut blob, p.z);
        }
    }
    u32_at(&mut blob, 8);
    u32_at(&mut blob, 21);
    let total = blob.len() as u32;
    blob[0..4].copy_from_slice(&total.to_le_bytes());
    blob
}

// ---------------------------------------------------------------------------
// The adoption-context map
//
// A written stormwater record without its entity-body tail is *retained* by
// the application but never constructed — the V0–V6 bisection moved nothing
// and the application dropped the record on its own save. With the tail the
// pond constructs as a managed row (the V7 legs); the storage and channel
// tails are the same kind of recorded constant, their construction legs
// pending. Live adoption of the pond requires the tail, not the model
// context the application writes around each entity (that context is
// payload — but it is mapped here, and the staged writers beside it emit
// it). Mapped from the one drawing these families are known from
// (provenance below); the readers here expose it so a writer round can be
// verified against it.
//
// Per entity (recorded handles of the pond; the storage and channel follow
// the same layout at their own handles):
//
// ```text
// entity AECC_POND            202D682, owner 1F (modelspace root)
//   extension dictionary      202D683  (= entity handle + 1; the entity's
//                             {ACAD_XDICTIONARY} hard-owner reference)
//     AcDbDictionary, owner = the entity, hard-owner flag set,
//     duplicate-clone flag 1, nine entries (the component family names):
//       AeccDbDrainageConnector                     -> AECC_DRAINAGE_CONNECTOR
//       AnalysisComponent_BasicAnalysisParameters   -> AECC_COMPONENT
//       AnalysisComponent_DepthAreaVolumeTable      -> AECC_COMPONENT
//       AnalysisComponent_OutletDetails             -> AECC_COMPONENT
//       ConnectionComponent                         -> AECC_COMPONENT
//       IdentityComponent                           -> AECC_COMPONENT
//       MeshComponent_2_5D                          -> AECC_SCHEMA_BASED_OBJECT
//       StageStorageDesignTable                     -> AECC_SCHEMA_BASED_OBJECT
//       VolumeGeometryComponent                     -> AECC_COMPONENT
//   component records, each owned by the dictionary (hard owner):
//     [BS version 0x04BE][component words][text stream][handle stream]
//     IdentityComponent texts: "", "1.0.0", the object's name ("RRB - 001")
//     — the entity's *name* lives here, not in the entity record (#641's
//     documented omission). ConnectionComponent texts: "1.0.0", and its
//     handle stream soft-points at the drainage connector. A storage's
//     dictionary drops the `MeshComponent_2_5D` entry (8 entries), a
//     channel's has neither mesh nor table nor connector entries and names
//     the channel's own component families instead (7 entries:
//     AnalysisComponent_FromBaseline, AnalysisComponent_HydraulicParameters,
//     ConnectionComponent, DesignComponent_Baseline,
//     DesignComponent_CrossSection, GeometryComponent_LongitudeLines,
//     IdentityComponent).
// ```
//
// Drawing level, two named-objects entries (recorded: the pond/storage/
// channel drawing's root dictionary):
//
// ```text
// AECC_ENTITY_COMPONENT_VERSIONS -> AcDbDictionary (owner = root, 3 entries)
//   AeccDbPond             -> AECC_ENTITY_COMPONENT_VERSIONS record
//   AeccDbUndergroundStorage -> same class
//   AeccDbChannel            -> same class
//   each record's text stream: "AeccImpEntityComponentVersions", "", "",
//   then four texts per component: the family name and three version texts
//   (recorded "1.1.0", "1.1.0", "1.0.0" for the pond's depth-area-volume
//   component; the three slots' meaning is not established)
// AECC_SCHEMA_ROOT -> AcDbDictionary (owner = root, 4 entries)
//   AeccMeshDataSchema_1_0_0, AeccStageStorageDesignRecordSchema_1_0_0,
//   AeccTriangleIndicesSchema_1_0_0, StageStorageDesignTableSchema_1_0_0
//   -> AECC_SCHEMA_BASED_OBJECT records describing each schema's fields
// ```
//
// What the readers deliberately do not decode: the component records'
// binary payloads after the version word are the application's private
// save-state (the analysis parameters' and volumes' numbers, GUID lists,
// mesh vertices) in an encoding this one drawing does not name — the
// identity component's payload is bit-identical across all three entities
// (it is entity-independent), but it is still unnamed bits, so a writer
// cannot synthesize it (D015). Mapping that encoding, and proving which
// subset of the context the application requires for live adoption, is the
// documented follow-up (#641).
//
// Provenance (D013): `C3D\Sample\DE_Regenwassersteuerung_2027.dwg`, the
// application's regional stormwater sample — the only known drawing with
// these families; cited for provenance, not a reference corpus.

/// Named-objects entry of the drawing-level component-versions table.
const COMPONENT_VERSIONS_ENTRY: &str = "AECC_ENTITY_COMPONENT_VERSIONS";
/// Named-objects entry of the drawing-level schema root.
const SCHEMA_ROOT_ENTRY: &str = "AECC_SCHEMA_ROOT";
/// Extension-dictionary key of the drainage connector record.
const DRAINAGE_CONNECTOR_ENTRY: &str = "AeccDbDrainageConnector";

/// One component record of a stormwater entity's model context.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StormWaterComponentContext {
    /// The family name the extension dictionary keys the record with
    /// (`IdentityComponent`, `ConnectionComponent`, ...).
    pub family: String,
    /// The record's handle.
    pub handle: Handle,
    /// The object's name — only the identity component writes one (as the
    /// third of its three texts, after the empty prefix and the version).
    pub name: Option<String>,
    /// The version text the record writes (`1.0.0` and kin).
    pub version: Option<String>,
}

/// The model context the application writes around a stormwater control
/// entity: the entity's extension dictionary and the component records it
/// names. Read with [`stormwater_model_context`].
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StormWaterModelContext {
    /// The extension dictionary (recorded at the handle after the entity's
    /// own); its owner is the entity, its entries are hard owners.
    pub extension_dictionary: Handle,
    /// The `AECC_COMPONENT` and `AECC_SCHEMA_BASED_OBJECT` records the
    /// dictionary names (a pond's: eight, a storage's: seven, a channel's:
    /// seven). Only the `AECC_COMPONENT` records write name/version texts.
    pub components: Vec<StormWaterComponentContext>,
    /// The drainage connector the dictionary names, when the entity has one
    /// (the recorded pond and storage do, the channel does not).
    pub connector: Option<Handle>,
}

/// One class's entry of the drawing-level component-versions table.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StormWaterComponentVersions {
    /// The entity class the entry versions (`AeccDbPond`, ...).
    pub class: String,
    /// The `AECC_ENTITY_COMPONENT_VERSIONS` record's handle.
    pub record: Handle,
    /// The application-version text the 2027-form record writes between the
    /// two empty strings and the component groups (recorded: `2027.2.0`);
    /// the 2026 form writes nothing there.
    pub app_version: Option<String>,
    /// Per component: the family name and the three version texts the
    /// record writes. Empty when the record's text layout is not one of
    /// the two recorded ones (unmapped, not guessed).
    pub components: Vec<(String, [String; 3])>,
}

/// The model context around a stormwater control entity: `None` when the
/// entity is not one of the three families or carries no extension
/// dictionary (a bare, context-less drawing).
pub fn stormwater_model_context(doc: &CadDocument, entity: Handle) -> Option<StormWaterModelContext> {
    let xdict = match doc.get_entity(entity) {
        Some(EntityType::Extended(x)) => x.common.xdictionary_handle,
        _ => None,
    }?;
    let dictionary = match doc.objects.get(&xdict) {
        Some(crate::objects::ObjectType::Dictionary(d)) => d,
        _ => return None,
    };
    let is_stormwater = matches!(
        doc.get_entity(entity),
        Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Civil(a)
            if matches!(a.dxf_name.as_str(), "AECC_POND" | "AECC_UNDERGROUNDSTORAGE" | "AECC_CHANNEL"))
    );
    if !is_stormwater {
        return None;
    }
    let mut context = StormWaterModelContext {
        extension_dictionary: xdict,
        components: Vec::new(),
        connector: None,
    };
    for (family, handle) in &dictionary.entries {
        if family == DRAINAGE_CONNECTOR_ENTRY {
            context.connector = Some(*handle);
            continue;
        }
        let (name, version) = match doc.objects.get(handle) {
            Some(crate::objects::ObjectType::Civil(a)) if a.dxf_name == "AECC_COMPONENT" => {
                match a.decode().strings.as_slice() {
                    [prefix, version, name, ..] if prefix.is_empty() => {
                        (Some(name.clone()), Some(version.clone()))
                    }
                    [version] => (None, Some(version.clone())),
                    _ => (None, None),
                }            }
            _ => (None, None),
        };
        context.components.push(StormWaterComponentContext {
            family: family.clone(),
            handle: *handle,
            name,
            version,
        });
    }
    Some(context)
}

/// The drawing-level component-versions table (the named-objects entry
/// `AECC_ENTITY_COMPONENT_VERSIONS`): one entry per stormwater entity class
/// the drawing uses. Empty when the drawing has no such table.
pub fn stormwater_component_versions(doc: &CadDocument) -> Vec<StormWaterComponentVersions> {
    let Some(table) = named_entry(doc, COMPONENT_VERSIONS_ENTRY) else {
        return Vec::new();
    };
    let Some(crate::objects::ObjectType::Dictionary(d)) = doc.objects.get(&table) else {
        return Vec::new();
    };
    d.entries
        .iter()
        .map(|(class, record)| {
            let (app_version, components) = match doc.objects.get(record) {
                Some(crate::objects::ObjectType::Civil(a)) => versions_of(a),
                _ => (None, Vec::new()),
            };
            StormWaterComponentVersions {
                class: class.clone(),
                record: *record,
                app_version,
                components,
            }
        })
        .collect()
}

/// The drawing-level schema root (the named-objects entry
/// `AECC_SCHEMA_ROOT`): the schema records the application's stormwater
/// model data refers to, keyed by schema name. Empty without the entry.
pub fn stormwater_schema_root(doc: &CadDocument) -> Vec<(String, Handle)> {
    named_entry(doc, SCHEMA_ROOT_ENTRY)
        .and_then(|h| match doc.objects.get(&h) {
            Some(crate::objects::ObjectType::Dictionary(d)) => Some(d.entries.clone()),
            _ => None,
        })
        .unwrap_or_default()
}

/// The named-objects dictionary entry `key`, `None` without one.
fn named_entry(doc: &CadDocument, key: &str) -> Option<Handle> {
    let d = doc.named_objects_dictionary()?;
    d.get(key)
}

/// The versioned component names of an `AECC_ENTITY_COMPONENT_VERSIONS`
/// record: the text stream runs the class prefix, two empty strings, then
/// four texts per component. The 2027 form writes one more text — the
/// application's own version (recorded `2027.2.0`, per drawing
/// `variants2027.dwg`) — between the empties and the groups; the 2026 form
/// writes nothing there. A record of any other layout is unmapped.
fn versions_of(a: &crate::classes::ToolsetObject) -> (Option<String>, Vec<(String, [String; 3])>) {
    let strings = a.decode().strings;
    let Some(rest) = strings.strip_prefix(["AeccImpEntityComponentVersions".to_string(), String::new(), String::new()].as_slice()) else {
        return (None, Vec::new());
    };
    let (app_version, groups) = match rest.len() % 4 {
        0 => (None, rest),
        // One leading text over the groups: the application version.
        1 => (Some(rest[0].clone()), &rest[1..]),
        _ => return (None, Vec::new()),
    };
    let components = groups
        .as_chunks::<4>().0.iter()
        .map(|c| (c[0].clone(), [c[1].clone(), c[2].clone(), c[3].clone()]))
        .collect();
    (app_version, components)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::create::support::register;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        doc
    }

    fn outline(z: f64) -> Vec<Vector3> {
        vec![
            Vector3::new(10.0, 20.0, z),
            Vector3::new(50.0, 20.0, z),
            Vector3::new(50.0, 60.0, z),
            Vector3::new(10.0, 60.0, z),
        ]
    }

    fn aec_of(doc: &CadDocument, handle: Handle) -> ToolsetEntity {
        match doc.get_entity(handle) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!("not an arch entity"),
            },
            _ => panic!("entity missing"),
        }
    }

    #[test]
    fn writes_pond_storage_channel_round_trip() {
        let mut doc = drawing();
        let origin = Vector3::new(495600.609_566_662_8, 574_734.747_287_734_6, 476.7);
        let pond = add_pond(&mut doc, origin, &outline(476.7), None, None).unwrap();
        let storage = add_underground_storage(&mut doc, Vector3::new(1.0, 2.0, 475.0), &outline(475.0), None, None).unwrap();
        let channel = add_channel(&mut doc, Vector3::new(5.0, 6.0, 473.935_558_722_156_77), &outline(473.935_558_722_156_77), None, None).unwrap();

        let path = std::env::temp_dir().join(format!("sw_write_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        // The file header's two maintenance bytes must carry the reference
        // application's own value (0): a non-zero byte makes the
        // application report the drawing as written by a newer release.
        let bytes = std::fs::read(&path).unwrap();
        assert_eq!(&bytes[0..6], b"AC1032");
        assert_eq!(bytes[0x0B], 0, "maintenance byte 0x0B must match the application's files");
        assert_eq!(bytes[0x12], 0, "maintenance byte 0x12 must match the application's files");
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();

        let pond_data = aec_of(&back, pond);
        let sw = pond_data.stormwater().expect("pond does not decode");
        assert_eq!(sw.kind, crate::classes::aec::civil::stormwater::StormWaterKind::Pond);
        assert_eq!(sw.description, POND_IMAGE);
        assert_eq!(sw.origin, origin);
        assert_eq!(sw.style, 0);
        assert_eq!(sw.outlines.len(), 1);
        assert_eq!(sw.outlines[0].len(), 5);
        assert_eq!(sw.outlines[0][0].x, 10.0);
        assert_eq!(sw.outlines[0][0].z, 476.7);
        assert_eq!(sw.outlines[0][4], sw.outlines[0][0]);

        let storage_data = aec_of(&back, storage);
        let sw = storage_data.stormwater().expect("storage does not decode");
        assert_eq!(sw.kind, crate::classes::aec::civil::stormwater::StormWaterKind::UndergroundStorage);
        assert_eq!(sw.description, STORAGE_IMAGE);
        assert_eq!(sw.origin.z, 475.0);

        let channel_data = aec_of(&back, channel);
        let sw = channel_data.stormwater().expect("channel does not decode");
        assert_eq!(sw.kind, crate::classes::aec::civil::stormwater::StormWaterKind::Channel);
        assert_eq!(sw.description, CHANNEL_IMAGE);
        assert_eq!(sw.origin.z, 473.935_558_722_156_77);
    }

    #[test]
    fn writes_a_given_style_handle() {
        let mut doc = drawing();
        let style = doc.allocate_handle();
        let pond = add_pond(&mut doc, Vector3::new(0.0, 0.0, 100.0), &outline(100.0), Some(style), None).unwrap();
        let data = aec_of(&doc, pond);
        let sw = data.stormwater().unwrap();
        assert_eq!(sw.style, style.value());
        assert_eq!(data.typed_handles().first().copied(), Some((style.value(), 5)));
    }

    #[test]
    fn refuses_short_and_nonfinite_outlines() {
        let mut doc = drawing();
        add_pond(&mut doc, Vector3::new(0.0, 0.0, 0.0), &outline(0.0)[..2], None, None).unwrap_err();
        let mut nan = outline(0.0);
        nan[1].y = f64::NAN;
        add_pond(&mut doc, Vector3::new(0.0, 0.0, 0.0), &nan, None, None).unwrap_err();
        add_pond(&mut doc, Vector3::new(0.0, 0.0, 0.0), &outline(0.0), None, Some("no-such-layer")).unwrap_err();
        // the class registers even on refusals
        register(&mut doc, "AECC_POND").unwrap();
    }

    #[test]
    fn closes_an_open_outline_once() {
        let mut doc = drawing();
        let mut closed = outline(1.0);
        closed.push(closed[0]);
        let handle = add_pond(&mut doc, Vector3::new(0.0, 0.0, 1.0), &closed, None, None).unwrap();
        let data = aec_of(&doc, handle);
        let sw = data.stormwater().unwrap();
        // the closed input is stored as-is, not closed twice
        assert_eq!(sw.outlines[0].len(), 5);
    }

    /// The written bodies end in their recorded tails, bit for bit: the
    /// pond's and storage's 174-bit form, the channel's 150-bit form —
    /// and each body's total length matches the family's recorded
    /// post-head payload figure (pond 426 · storage 314 · channel 290
    /// bits, the harvest dumps' `payload_bits`): the written class body
    /// is that figure plus 10, the one-byte-form `BL` first head word
    /// (`0x50`) the dumper reports separately as `head=`. A dropped key
    /// group or a shortened tail run fails the length assertion even
    /// where the bit compare would still pass against its own constant.
    ///
    /// Constructibility expectation (host-side, cited not re-run): the
    /// application constructs a written pond as a managed `AECC_POND` row
    /// — enumerated, no proxy, no zombie, audit clean, surviving its own
    /// managed SaveAs and a fresh reopen — exactly when the body carries
    /// its tail (the V7 legs, artifacts `2026-12-01T02-6x_pondv7`; the
    /// V0–V6 bisection without it constructed nothing at any stage,
    /// artifacts `2026-12-01T00-2x_swadopt`). The pond tail is
    /// hex-identical in every app-written pond on record: the DE-2026
    /// control, both `DE_Regenwassersteuerung_2027` sample ponds, and the
    /// fresh-drawing oracle `C:\Temp\pond_native.dwg` (md5 `90cbfc57…`,
    /// artifacts `2026-12-01T02-5x_pondnat`). The storage tail is that
    /// same 174-bit form — the recorded storage bodies are the ponds'
    /// minus the ponds' extra key-list block, every other bit identical,
    /// bit-identical across the sample pair and constant to the 2026
    /// control's ending — and the channel tail is the recorded 150-bit
    /// form, bit-identical across all three 2027 channels in two drawings
    /// (artifacts `2026-11-29T03-0x_swvar`, `2026-11-29T14-5x_channel`).
    /// The storage/channel construction legs are pending host-side; the
    /// tails are emitted as recorded constants per the
    /// create-form-constant precedent (#690/#708/#3766).
    #[test]
    fn the_written_bodies_end_in_their_recorded_tails() {
        let mut doc = drawing();
        let pond = add_pond(&mut doc, Vector3::new(0.0, 0.0, 1.0), &outline(1.0), None, None).unwrap();
        let storage = add_underground_storage(&mut doc, Vector3::new(1.0, 2.0, 3.0), &outline(3.0), None, None).unwrap();
        let channel = add_channel(&mut doc, Vector3::new(4.0, 5.0, 6.0), &outline(6.0), None, None).unwrap();

        // Recorded post-head payload lengths (the harvest dumps'
        // `payload_bits`): pond 426, storage 314, channel 290.
        for (handle, flags, keys, tail, recorded, what) in [
            (pond, 0b0011u8, POND_KEYS, POND_BODY_TAIL, 426usize, "pond"),
            (storage, 0b0010, STORAGE_KEYS, STORAGE_BODY_TAIL, 314, "storage"),
            (channel, 0b0010, CHANNEL_KEYS, CHANNEL_BODY_TAIL, 290, "channel"),
        ] {
            let want: Vec<bool> = tail.chars().map(|c| c == '1').collect();
            // In memory.
            let a = aec_of(&doc, handle);
            let (data, start, end) = a.main_stream().unwrap_or_else(|| panic!("{what} body"));
            let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
            for head in [80, 0, 80, 80, 0, 0x1002_5F04, 80] {
                assert_eq!(b.bit_long().unwrap(), head, "{what} head word");
            }
            assert_eq!(b.bits_value(4).unwrap(), flags, "{what} flags");
            for (key, values) in keys {
                assert_eq!(b.bit_long().unwrap(), *key as i32, "{what} key");
                if !values.is_empty() {
                    assert_eq!(b.bit_long().unwrap(), values.len() as i32);
                    for v in *values {
                        assert_eq!(b.bit_long().unwrap(), *v);
                    }
                }
            }
            let got: Vec<bool> = (0..want.len()).map(|_| b.bit().unwrap()).collect();
            assert_eq!(got, want, "{what} tail (in memory)");
            assert_eq!(b.remaining(), 0, "nothing after the {what} tail");
            assert_eq!(end - start - 10, recorded, "{what} body length vs the recorded figure");
        }

        // The file round-trip: every tail survives the DWG encode bit-exact.
        let path = std::env::temp_dir().join(format!("sw_tail_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        for (handle, flags, keys, tail, recorded, what) in [
            (pond, 0b0011u8, POND_KEYS, POND_BODY_TAIL, 426usize, "pond"),
            (storage, 0b0010, STORAGE_KEYS, STORAGE_BODY_TAIL, 314, "storage"),
            (channel, 0b0010, CHANNEL_KEYS, CHANNEL_BODY_TAIL, 290, "channel"),
        ] {
            let want: Vec<bool> = tail.chars().map(|c| c == '1').collect();
            let a = aec_of(&back, handle);
            let (data, start, end) = a.main_stream().unwrap_or_else(|| panic!("{what} body (file)"));
            let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
            for head in [80, 0, 80, 80, 0, 0x1002_5F04, 80] {
                assert_eq!(b.bit_long().unwrap(), head, "{what} head word (file)");
            }
            assert_eq!(b.bits_value(4).unwrap(), flags, "{what} flags (file)");
            for (key, values) in keys {
                assert_eq!(b.bit_long().unwrap(), *key as i32, "{what} key (file)");
                if !values.is_empty() {
                    assert_eq!(b.bit_long().unwrap(), values.len() as i32);
                    for v in *values {
                        assert_eq!(b.bit_long().unwrap(), *v);
                    }
                }
            }
            let got: Vec<bool> = (0..want.len()).map(|_| b.bit().unwrap()).collect();
            assert_eq!(got, want, "{what} tail (file)");
            assert_eq!(b.remaining(), 0, "nothing after the {what} tail (file)");
            assert_eq!(end - start - 10, recorded, "{what} body length vs the recorded figure (file)");
        }
    }

    // -- the adoption-context readers -------------------------------------

    use crate::classes::aec::civil::create::support::{put_object, put_plain_object};
    use crate::objects::{Dictionary, ObjectType};

    /// Writes one `AECC_COMPONENT` record of the recorded layout: the
    /// version word, the recorded `BD 1.0` word, and the recorded texts.
    /// The record's unnamed payload bits (identity: entity-independent,
    /// connection: per-record) are deliberately omitted — they are not
    /// synthesizable (see the module's context map).
    fn put_component(doc: &mut CadDocument, handle: Handle, owner: Handle, strings: Vec<String>, refs: Vec<Ref>) {
        put_object(doc, "AECC_COMPONENT", handle, owner, vec![], |w| {
            w.write_bit_double(1.0);
        }, Body { refs, strings }).unwrap();
    }

    /// Writes the recorded model context of one entity: the extension
    /// dictionary at the next handle with the family entries, and the
    /// component records it names. Returns the dictionary's handle.
    fn put_context(doc: &mut CadDocument, entity: Handle, entries: &[(&str, Vec<String>)], connector: Option<Handle>) -> Handle {
        let xdict = doc.allocate_handle();
        let mut d = Dictionary::new();
        d.handle = xdict;
        d.owner = entity;
        d.hard_owner = true;
        d.duplicate_cloning = 1;
        for (family, texts) in entries {
            let h = doc.allocate_handle();
            let refs = if *family == "ConnectionComponent" {
                connector.map(|c| vec![soft_pointer(c.value())]).unwrap_or_default()
            } else {
                vec![]
            };
            put_component(doc, h, xdict, texts.clone(), refs);
            d.add_entry(*family, h);
        }
        if connector.is_some() {
            let h = doc.allocate_handle();
            put_object(doc, "AECC_DRAINAGE_CONNECTOR", h, xdict, vec![], |w| {
                w.write_bit_double(1.0);
            }, Body { refs: vec![], strings: vec![] }).unwrap();
            d.add_entry("AeccDbDrainageConnector", h);
        }
        doc.objects.insert(xdict, ObjectType::Dictionary(d));
        match doc.get_entity_mut(entity) {
            Some(EntityType::Extended(x)) => x.common.xdictionary_handle = Some(xdict),
            _ => panic!("entity missing"),
        }
        xdict
    }

    /// The recorded pond component set (family, texts).
    fn pond_components(name: &str) -> Vec<(&'static str, Vec<String>)> {
        vec![
            ("IdentityComponent", vec!["".into(), "1.0.0".into(), name.into()]),
            ("ConnectionComponent", vec!["1.0.0".into()]),
            ("AnalysisComponent_DepthAreaVolumeTable", vec!["".into(), "1.1.0".into()]),
            ("AnalysisComponent_OutletDetails", vec!["Auslass - (1)".into(), "1.0.0".into()]),
            ("AnalysisComponent_BasicAnalysisParameters", vec!["1.0.0".into()]),
            ("VolumeGeometryComponent", vec!["1.0.0".into()]),
        ]
    }

    #[test]
    fn maps_the_model_context_round_trip() {
        let mut doc = drawing();
        let pond = add_pond(&mut doc, Vector3::new(495600.609_566_662_8, 574_734.747_287_734_6, 476.7), &outline(476.7), None, None).unwrap();
        let storage = add_underground_storage(&mut doc, Vector3::new(1.0, 2.0, 475.0), &outline(475.0), None, None).unwrap();
        let channel = add_channel(&mut doc, Vector3::new(5.0, 6.0, 473.9), &outline(473.9), None, None).unwrap();

        let pond_xdict = put_context(&mut doc, pond, &pond_components("RRB - 001"), None);
        put_context(&mut doc, storage, &pond_components("Speicher - 001"), None);
        let mut channel_components = pond_components("Kanal - 001");
        channel_components[1] = ("ConnectionComponent", vec!["1.0.0".into()]);
        put_context(&mut doc, channel, &channel_components, None);

        // The drawing-level tables under the named-objects dictionary.
        let nod = doc.header.named_objects_dict_handle;
        let versions_dict = doc.allocate_handle();
        let schema_dict = doc.allocate_handle();
        for (key, _class, handle, owner) in [
            ("AECC_ENTITY_COMPONENT_VERSIONS", "AECC_ENTITY_COMPONENT_VERSIONS", versions_dict, nod),
            ("AECC_SCHEMA_ROOT", "AECC_SCHEMA_BASED_OBJECT", schema_dict, nod),
        ] {
            let mut d = Dictionary::new();
            d.handle = handle;
            d.owner = owner;
            doc.objects.insert(handle, ObjectType::Dictionary(d));
            match doc.objects.get_mut(&nod) {
                Some(ObjectType::Dictionary(n)) => n.add_entry(key, handle),
                _ => panic!("no named objects dictionary"),
            }
        }
        // One recorded versions record per class: the prefix, two empties,
        // then four texts per component.
        let mut versions = Dictionary::new();
        versions.handle = versions_dict;
        versions.owner = nod;
        for (class, count) in [("AeccDbPond", 10usize), ("AeccDbUndergroundStorage", 8), ("AeccDbChannel", 8)] {
            let h = doc.allocate_handle();
            let mut strings = vec!["AeccImpEntityComponentVersions".to_string(), String::new(), String::new()];
            for i in 0..count {
                strings.push(format!("Component{i}"));
                strings.push("1.0.0".into());
                strings.push("1.0.0".into());
                strings.push("1.0.0".into());
            }
            put_plain_object(&mut doc, "AECC_ENTITY_COMPONENT_VERSIONS", h, versions_dict, vec![], |w| {
                w.write_bit_short(80);
                w.write_bit(true);
                w.write_bit(false);
            }, Body { refs: vec![], strings }).unwrap();
            versions.add_entry(class, h);
        }
        doc.objects.insert(versions_dict, ObjectType::Dictionary(versions));
        let mut schemas = Dictionary::new();
        schemas.handle = schema_dict;
        schemas.owner = nod;
        for schema in [
            "AeccMeshDataSchema_1_0_0",
            "AeccStageStorageDesignRecordSchema_1_0_0",
            "AeccTriangleIndicesSchema_1_0_0",
            "StageStorageDesignTableSchema_1_0_0",
        ] {
            let h = doc.allocate_handle();
            put_plain_object(&mut doc, "AECC_SCHEMA_BASED_OBJECT", h, schema_dict, vec![], |w| {
                w.write_bit_short(80);
                w.write_bit(false);
            }, Body { refs: vec![], strings: vec![schema.split("_1_0_0").next().unwrap().to_string()] }).unwrap();
            schemas.add_entry(schema, h);
        }
        doc.objects.insert(schema_dict, ObjectType::Dictionary(schemas));

        let path = std::env::temp_dir().join(format!("sw_ctx_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();

        // The pond's context: dictionary, entries, the name, the version.
        let ctx = stormwater_model_context(&back, pond).expect("pond context missing");
        assert_eq!(ctx.extension_dictionary, pond_xdict);
        assert_eq!(ctx.components.len(), 6);
        let identity = ctx.components.iter().find(|c| c.family == "IdentityComponent").unwrap();
        assert_eq!(identity.name.as_deref(), Some("RRB - 001"));
        assert_eq!(identity.version.as_deref(), Some("1.0.0"));
        let connection = ctx.components.iter().find(|c| c.family == "ConnectionComponent").unwrap();
        assert_eq!(connection.name, None);
        assert_eq!(connection.version.as_deref(), Some("1.0.0"));

        let storage_ctx = stormwater_model_context(&back, storage).unwrap();
        assert_eq!(storage_ctx.components.iter().find(|c| c.family == "IdentityComponent").unwrap().name.as_deref(), Some("Speicher - 001"));
        let channel_ctx = stormwater_model_context(&back, channel).unwrap();
        assert_eq!(channel_ctx.components.iter().find(|c| c.family == "IdentityComponent").unwrap().name.as_deref(), Some("Kanal - 001"));

        // The drawing-level tables.
        let versions = stormwater_component_versions(&back);
        assert_eq!(versions.len(), 3);
        let pond_versions = versions.iter().find(|v| v.class == "AeccDbPond").unwrap();
        assert_eq!(pond_versions.components.len(), 10);
        assert_eq!(pond_versions.components[0].0, "Component0");
        assert_eq!(pond_versions.components[0].1, ["1.0.0".to_string(), "1.0.0".into(), "1.0.0".into()]);
        // The written records use the 2026 form: no application-version text.
        assert!(versions.iter().all(|v| v.app_version.is_none()));
        assert!(versions.iter().all(|v| !v.components.is_empty()));

        let schemas = stormwater_schema_root(&back);
        assert_eq!(schemas.len(), 4);
        assert!(schemas.iter().any(|(k, _)| k == "AeccMeshDataSchema_1_0_0"));

        // The context did not disturb the records: all three still decode.
        for (handle, kind) in [(pond, "Pond"), (storage, "UndergroundStorage"), (channel, "Channel")] {
            let data = aec_of(&back, handle);
            let sw = data.stormwater().expect(kind);
            assert_eq!(sw.description.split(' ').next().unwrap(), format!("AeccDb{kind}"));
        }
    }

    #[test]
    fn a_bare_entity_has_no_context() {
        let mut doc = drawing();
        let pond = add_pond(&mut doc, Vector3::new(0.0, 0.0, 1.0), &outline(1.0), None, None).unwrap();
        let path = std::env::temp_dir().join(format!("sw_bare_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(stormwater_model_context(&back, pond), None);
        assert!(stormwater_component_versions(&back).is_empty());
        assert!(stormwater_schema_root(&back).is_empty());
    }

    #[test]
    fn refuses_foreign_versions_layout() {
        let mut doc = drawing();
        // The recorded layout: the named-objects entry points at a table
        // dictionary, the per-class records at its entries.
        let nod = doc.header.named_objects_dict_handle;
        let table = doc.allocate_handle();
        let mut d = Dictionary::new();
        d.handle = table;
        d.owner = nod;
        doc.objects.insert(table, ObjectType::Dictionary(d));
        match doc.objects.get_mut(&nod) {
            Some(ObjectType::Dictionary(n)) => n.add_entry("AECC_ENTITY_COMPONENT_VERSIONS", table),
            _ => panic!("no named objects dictionary"),
        }
        let h = doc.allocate_handle();
        // A record whose text stream is not the recorded four-per-component
        // layout: unmapped, so the entry reads with no components.
        put_plain_object(&mut doc, "AECC_ENTITY_COMPONENT_VERSIONS", h, table, vec![], |w| {
            w.write_bit_short(80);
            w.write_bit(true);
            w.write_bit(false);
        }, Body { refs: vec![], strings: vec!["AeccImpEntityComponentVersions".into(), "x".into()] }).unwrap();
        match doc.objects.get_mut(&table) {
            Some(ObjectType::Dictionary(t)) => t.add_entry("AeccDbPond", h),
            _ => panic!("versions table missing"),
        }
        let versions = stormwater_component_versions(&doc);
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].class, "AeccDbPond");
        assert!(versions[0].components.is_empty());
    }

    /// The 2027 versions-record form: the prefix, two empties, the
    /// application's version text, then four texts per component (recorded
    /// from `variants2027.dwg`, the user's 2027-native drawing: 44 texts,
    /// ten pond components, application version `2027.2.0`).
    #[test]
    fn reads_the_2027_versions_form_with_its_application_version() {
        let mut doc = drawing();
        let nod = doc.header.named_objects_dict_handle;
        let table = doc.allocate_handle();
        let record = doc.allocate_handle();
        let mut strings = vec![
            "AeccImpEntityComponentVersions".to_string(),
            String::new(),
            String::new(),
            "2027.2.0".into(),
        ];
        for family in ["AnalysisComponent_BasicAnalysisParameters", "AnalysisComponent_DepthAreaVolumeTable"] {
            strings.push(family.into());
            strings.push("1.0.0".into());
            strings.push("1.0.0".into());
            strings.push("1.0.0".into());
        }
        put_plain_object(&mut doc, "AECC_ENTITY_COMPONENT_VERSIONS", record, nod, vec![], |w| {
            w.write_bit_short(80);
            w.write_bit(true);
            w.write_bit(false);
        }, Body { refs: vec![], strings }).unwrap();
        let mut d = Dictionary::new();
        d.handle = table;
        d.owner = nod;
        d.add_entry("AeccDbPond", record);
        doc.objects.insert(table, ObjectType::Dictionary(d));
        match doc.objects.get_mut(&nod) {
            Some(ObjectType::Dictionary(n)) => n.add_entry("AECC_ENTITY_COMPONENT_VERSIONS", table),
            _ => panic!("no named objects dictionary"),
        }
        let versions = stormwater_component_versions(&doc);
        assert_eq!(versions.len(), 1);
        assert_eq!(versions[0].app_version.as_deref(), Some("2027.2.0"));
        assert_eq!(versions[0].components.len(), 2);
        assert_eq!(versions[0].components[0].0, "AnalysisComponent_BasicAnalysisParameters");
        assert_eq!(versions[0].components[1].1, ["1.0.0".to_string(), "1.0.0".into(), "1.0.0".into()]);
    }
}
