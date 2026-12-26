//! The station elevation label writer — `AECC_STATION_ELEVATION_LABEL`
//! (`AeccDbStaElevLabel`), the profile view's station-and-elevation
//! label (read by the shared label grammar,
//! [`label_group_record`](crate::classes::aec::civil::ToolsetEntity::label_group_record),
//! and the anchor by
//! [`label_anchor`](crate::classes::aec::civil::ToolsetEntity::label_anchor);
//! no dedicated reader was needed). Four writers:
//! [`add_station_elevation_label`], the application's create
//! (`AeccDbStaElevLabel.Create(view, labelStyle, markerStyle, station,
//! elevation)`), proved against the row-24 capture; the row-24 restyle
//! [`set_station_elevation_label`], proved against the row-24 restyle
//! capture (the application's `Add(name)` + restyle pair); and the
//! profile view depth label's create and erase (row 25,
//! `AECC_PROFILE_VIEW_DEPTH_LABEL` / `AeccDbProfileViewDepthLabel`,
//! `ProfileViewDepthLabel.Create(view, labelStyle, Point3d, Point3d)`,
//! `Erase()`), proved against the row-25 `pv25` capture — the same
//! single-label create form (the depth label's record is the
//! section-view labels' seven-slot reference form, no marker slot),
//! filed here because the two creates are the application's one form
//! on one entity family.

use super::label_group_edit::reencodes;
use super::support::*;
use crate::classes::aec::civil::{
    KeyValue, LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode, LabelOverride,
    LabelOverrideBlock, LabelProperty, LabelValue,
};
use crate::classes::{DxfClass, ProxyFlags};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The label's elevation key (`Double`): the stored value is the
/// label's elevation (the capture's record carries 34.0 here).
const ELEVATION_KEY: u32 = 0x0201_8007;

/// The label's station key (`Double`): the stored value is the label's
/// station (the capture's record carries 370.0 here).
const STATION_KEY: u32 = 0x0200_D020;

/// The label set's reference key in the settings (the reader reads the
/// settings' one `0x0F..` key only).
const STYLE_KEY: u32 = 0x0F00_B41A;

/// The class's recorded run — the 17 bytes (135 bits: the anchor point
/// the reader's `label_anchor` reads, and 3 trailing bits) the
/// application's created record carries after the settings. CARRIED,
/// not derived: the anchor is the captured create's drawn position,
/// not a position computed from the caller's station and elevation
/// (the profile view's graph mapping would need the view's axes, and
/// one captured create cannot attest it — this create's named gap, the
/// record's keys carry the caller's values regardless).
const RUN: [u8; 17] = [
    22, 151, 58, 230, 119, 48, 111, 80, 2, 197, 212, 226, 157, 129, 139, 20, 8,
];

/// The recorded run's bit length (16 bytes and 7 bits; the last byte's
/// remaining bit is padding and reads as zero).
const RUN_BITS: usize = 135;

/// The created record's one override block: the anchor override (set
/// `0x0CC0`, property id 28, a reference property — the stored form
/// names a reference in the record's handle stream and carries no
/// value). Carried from the capture's record; the reference rides the
/// written reference list below.
fn anchor_override() -> LabelOverride {
    LabelOverride {
        blocks: vec![LabelOverrideBlock {
            words: (0, 0),
            bits: 0,
            rc: 8,
            properties: vec![LabelProperty {
                id: 28,
                set: 0x0CC0,
                value: LabelValue::Ref,
            }],
        }],
    }
}

/// The record's class name and texts: the entity's dxf name, its class
/// text and how many empty texts follow. The class text follows the
/// corpus's rule for the label classes' records (`AeccImp` + the
/// `AeccDb…` suffix — the offset elevation, depth, parcel segment
/// table and network label classes' attested texts), four empties like
/// the section-view labels' records.
const CLASS_DXF: &str = "AECC_STATION_ELEVATION_LABEL";
const CLASS_TEXT: &str = "AeccImpStaElevLabel";
const CLASS_EMPTY_TEXTS: usize = 4;

/// The class's registration values, measured from the row-24 capture:
/// the parent stage's class table does NOT hold the class (P0: 644
/// entries, no `AECC_STATION_ELEVATION_LABEL`) — the application adds
/// the entry itself when the create is saved, and the application's
/// P1 entry reads: cpp `AeccDbStaElevLabel`, proxy capability flags
/// `0x37d`, an entity, DWG schema version 25, maintenance 0. The
/// application name is the module name alone (`AeccLand130`; the long
/// product string the file carries is accepted shortened — the
/// established class-table form, docs/civil-write.md).
const CLASS_CPP: &str = "AeccDbStaElevLabel";
const CLASS_MODULE: &str = "AeccLand130";
const CLASS_PROXY_FLAGS: u16 = 0x37d;
const CLASS_DWG_VERSION: i32 = 25;

/// Writes a station elevation label on the profile view `view` with
/// `style` (the label style — the capture's "Station and Elevation") and
/// `marker` (the marker style), naming `station` and `elevation`, on
/// `layer` (the drawing's default when `None`).
///
/// The record is the shared label grammar's form: the header (the
/// plain 6-bit tag, no guid — the created record's 16 guid bytes are
/// zero — the `0x00FFFFFF` word and the `0b010` trailing bits), the
/// one label over the station and elevation keys (stored elevation
/// first: `0x02018007` carries the elevation, `0x0200D020` the
/// station; the ids list station, elevation), the anchor override
/// block, the settings with the label set's reference key
/// (`0x0F00B41A`, words (77, 1), the four setting doubles), the
/// class's 135-bit run carried verbatim ([`RUN`]), and the `B, BS
/// 0x04BE` close. The reference list is the section-view labels'
/// eight-slot form with the caller's handles: the view soft and hard
/// (slots 2 and 4), the label style hard (slot 3), the marker style
/// hard (slot 7).
///
/// Refused, by name: a `view` that is not an `AECC_PROFILE_VIEW`, a
/// `style` or a `marker` that is not a civil object this crate reads,
/// a non-finite station or elevation, and an unknown layer. The
/// anchor position is the captured create's ([`RUN`]'s carried form —
/// the named gap above).
pub fn add_station_elevation_label(
    doc: &mut CadDocument,
    view: Handle,
    style: Handle,
    marker: Handle,
    station: f64,
    elevation: f64,
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(view) else {
        return Err(invalid("the label's view is not an AECC_PROFILE_VIEW"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the label's view is not an AECC_PROFILE_VIEW"));
    };
    if a.dxf_name != "AECC_PROFILE_VIEW" {
        return Err(invalid("the label's view is not an AECC_PROFILE_VIEW"));
    }
    if object(doc, style).is_none() {
        return Err(invalid("the label's style is not a civil object this crate reads"));
    }
    if object(doc, marker).is_none() {
        return Err(invalid("the label's marker style is not a civil object this crate reads"));
    }
    if !station.is_finite() || !elevation.is_finite() {
        return Err(invalid("the label's station or elevation is not finite"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc
        .layers
        .get(layer)
        .map(|l| l.handle)
        .ok_or_else(|| invalid("layer does not exist"))?;
    // The class the way the application registers it at create time
    // (the parent stage's table does not hold it — the measured values
    // above); registered once, then the shared `put_entity` path sees
    // it in the document's table.
    if doc.classes.get_by_name(CLASS_DXF).is_none() {
        let mut entry = DxfClass::new_entity(CLASS_DXF, CLASS_CPP);
        entry.application_name = CLASS_MODULE.into();
        entry.proxy_flags = ProxyFlags(CLASS_PROXY_FLAGS);
        entry.dwg_version = CLASS_DWG_VERSION;
        doc.classes.add_or_update(entry);
    }
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let handle = common.handle;
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(view.value()),
        hard_pointer(style.value()),
        hard_pointer(view.value()),
        soft_pointer(0),
        hard_pointer(0),
        hard_pointer(marker.value()),
    ];
    put_entity(doc, CLASS_DXF, common, |w| {
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![
                        (ELEVATION_KEY, KeyValue::Double(elevation)),
                        (STATION_KEY, KeyValue::Double(station)),
                    ],
                    head: (0, 1, 1),
                    ids: vec![STATION_KEY, ELEVATION_KEY],
                    nested: Vec::new(),
                },
                overrides: vec![anchor_override()],
            }],
            settings: LabelGroupSettings {
                keys: vec![(STYLE_KEY, KeyValue::None)],
                words: (77, 1),
                doubles: [0.0, 0.0, 0.025, 0.05],
                stagger: 0,
            },
            residual: RUN.into(),
            residual_bits: RUN_BITS,
            close: false,
        };
        crate::classes::aec::civil::labels::write_record(w, &record);
    }, Body {
        refs,
        strings: std::iter::once(CLASS_TEXT.to_string())
            .chain(std::iter::repeat_n(String::new(), CLASS_EMPTY_TEXTS))
            .collect(),
    })?;
    Ok(handle)
}

// ---- the profile view depth label (row 25) ----

/// The depth label's four key ids in the record's `ids` order. The
/// field map's reading — the `0x…8011`/`0x…800F` pair the depth at the
/// label's two ends, the `0x…8010`/`0x…8012` pair the station pair —
/// is inferred from the value pairs and unproven against the
/// application; the writer carries the ids and the stored order, and
/// the caller's four values land in the record's stored key order.
const DEPTH_KEY_IDS: [u32; 4] = [0x0201_800F, 0x0201_8010, 0x0201_8011, 0x0201_8012];

/// The four keys' stored order (the record's `keys` list): `0x02018011`
/// first, then `0x02018010`, `0x02018012`, `0x0201800F`.
const DEPTH_KEY_STORED: [u32; 4] = [0x0201_8011, 0x0201_8010, 0x0201_8012, 0x0201_800F];

/// The depth label's settings' reference key (the reader reads the
/// settings' one `0x0F..` key only).
const DEPTH_SETTINGS_KEY: u32 = 0x0F00_B41B;

/// The class's recorded run — the 17 bytes (135 bits) the application's
/// created record carries after the settings (the pv25 capture's
/// residual; the created position data, carried, not derived — the
/// create's named gap, as the station elevation's above).
const DEPTH_RUN: [u8; 17] = [0, 0, 0, 0, 0, 16, 31, 208, 0, 0, 0, 0, 0, 2, 5, 116, 8];

/// The recorded run's bit length (16 bytes and 7 bits).
const DEPTH_RUN_BITS: usize = 135;

/// The class's class name and texts, measured from the pv25 capture:
/// the dxf name, the class text (`AeccImp` + the class's own suffix —
/// the corpus's label rule), three empties — the capture's four
/// strings in total.
const DEPTH_CLASS_DXF: &str = "AECC_PROFILE_VIEW_DEPTH_LABEL";
const DEPTH_CLASS_TEXT: &str = "AeccImpProfileViewDepthLabel";
const DEPTH_EMPTY_TEXTS: usize = 3;

/// The class's registration values, measured from the pv25 capture:
/// the parent stage's class table does NOT hold the class (the walk:
/// `ABSENT` in `LN_pv25_0`, present from `LN_pv25_1`) — cpp
/// `AeccDbProfileViewDepthLabel`, proxy capability flags `0x37d`, an
/// entity, DWG schema version 25, maintenance 0, module `AeccLand130`.
const DEPTH_CLASS_CPP: &str = "AeccDbProfileViewDepthLabel";
const DEPTH_CLASS_MODULE: &str = "AeccLand130";
const DEPTH_CLASS_PROXY_FLAGS: u16 = 0x37d;
const DEPTH_CLASS_DWG_VERSION: i32 = 25;

/// The created record's one override block: the two properties (id 53
/// `Double 0.0`, id 51 `Long 1`, both set 100) the capture's created
/// record carries — carried, not derived.
fn depth_base_override() -> LabelOverride {
    LabelOverride {
        blocks: vec![LabelOverrideBlock {
            words: (0, 0),
            bits: 0,
            rc: 16,
            properties: vec![
                LabelProperty { id: 53, set: 100, value: LabelValue::Double(0.0) },
                LabelProperty { id: 51, set: 100, value: LabelValue::Long(1) },
            ],
        }],
    }
}

/// Qualifies `label` as a profile view depth label the crate reads and
/// can re-encode bit for bit (the erase's all-or-nothing gate).
/// The fields an update writer carries or rewrites over a qualified
/// depth label: the entity's common part, the decoded record, the
/// reference list as `(handle, flag)` pairs and the class texts.
type DepthQualified = (EntityCommon, LabelGroupRecord, Vec<(u64, u8)>, Vec<String>);

/// Qualifies `label` as a profile view depth label the crate reads and
/// can re-encode bit for bit (the writers' all-or-nothing gate), and
/// returns the fields the writers carry or rewrite.
fn qualify_depth(doc: &CadDocument, label: Handle) -> Result<DepthQualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the depth label was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a profile view depth label"));
    };
    if a.dxf_name != DEPTH_CLASS_DXF {
        return Err(invalid("the record is not a profile view depth label"));
    }
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the depth label's record is not one this crate reads"));
    };
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    if !reencodes(&data, &record, start, end) {
        return Err(invalid("the depth label's record does not re-encode bit for bit"));
    }
    Ok((x.common.clone(), record, a.typed_handles(), a.decode().strings))
}

/// Writes a profile view depth label on the profile view `view` with
/// `style`, naming the record's four depth values `values` (the
/// caller's, in the record's stored key order — the application's
/// `ProfileViewDepthLabel.Create(view, labelStyle, Point3d, Point3d)`
/// computes them from the two points; the writer carries them as
/// named, the same carried-values form the station elevation create
/// uses), on `layer` (the drawing's default when `None`).
///
/// The record is the shared label grammar's form: the header (the
/// plain 6-bit tag `0b010010`, no guid — the created record's 16 guid
/// bytes are zero — the `0x00FFFFFF` word and the `0b110` trailing
/// bits), the one label over the four depth keys (stored order, see
/// the key consts; node head `(0, 1, 36864)`), the created record's
/// one override block ([`depth_base_override`]), the settings with the
/// label set's reference key (`0x0F00B41B`, words (124, 1), the four
/// setting doubles), the class's 135-bit run carried verbatim
/// ([`DEPTH_RUN`]), and the `B, BS 0x04BE` close.
///
/// The reference list is the section-view labels' seven-slot form
/// WITHOUT the marker slot: the view soft and hard (slots 2 and 4),
/// the label style hard (slot 3), the closing null pair (slots 5 and
/// 6) — the slot the application's later text override fills (see the
/// `set_profile_view_depth_label` note when it lands).
///
/// Refused, by name: a `view` that is not an `AECC_PROFILE_VIEW`, a
/// `style` that is not a civil object this crate reads, a non-finite
/// depth value, and an unknown layer.
pub fn add_profile_view_depth_label(
    doc: &mut CadDocument,
    view: Handle,
    style: Handle,
    values: [f64; 4],
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(view) else {
        return Err(invalid("the label's view is not an AECC_PROFILE_VIEW"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the label's view is not an AECC_PROFILE_VIEW"));
    };
    if a.dxf_name != "AECC_PROFILE_VIEW" {
        return Err(invalid("the label's view is not an AECC_PROFILE_VIEW"));
    }
    if object(doc, style).is_none() {
        return Err(invalid("the label's style is not a civil object this crate reads"));
    }
    if !values.iter().all(|v| v.is_finite()) {
        return Err(invalid("a depth value is not finite"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc
        .layers
        .get(layer)
        .map(|l| l.handle)
        .ok_or_else(|| invalid("layer does not exist"))?;
    // The class the way the application registers it at create time
    // (the parent stage's table does not hold it — DECODE.md, the walk);
    // registered once, then the shared `put_entity` path sees it in the
    // document's table.
    if doc.classes.get_by_name(DEPTH_CLASS_DXF).is_none() {
        let mut entry = DxfClass::new_entity(DEPTH_CLASS_DXF, DEPTH_CLASS_CPP);
        entry.application_name = DEPTH_CLASS_MODULE.into();
        entry.proxy_flags = ProxyFlags(DEPTH_CLASS_PROXY_FLAGS);
        entry.dwg_version = DEPTH_CLASS_DWG_VERSION;
        doc.classes.add_or_update(entry);
    }
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let handle = common.handle;
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(view.value()),
        hard_pointer(style.value()),
        hard_pointer(view.value()),
        soft_pointer(0),
        hard_pointer(0),
    ];
    put_entity(doc, DEPTH_CLASS_DXF, common, |w| {
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b110,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: DEPTH_KEY_STORED
                        .iter()
                        .zip(values)
                        .map(|(k, v)| (*k, KeyValue::Double(v)))
                        .collect(),
                    head: (0, 1, 36864),
                    ids: DEPTH_KEY_IDS.to_vec(),
                    nested: Vec::new(),
                },
                overrides: vec![depth_base_override()],
            }],
            settings: LabelGroupSettings {
                keys: vec![(DEPTH_SETTINGS_KEY, KeyValue::None)],
                words: (124, 1),
                doubles: [0.0, 0.0, 0.025, 0.05],
                stagger: 0,
            },
            residual: DEPTH_RUN.into(),
            residual_bits: DEPTH_RUN_BITS,
            close: false,
        };
        crate::classes::aec::civil::labels::write_record(w, &record);
    }, Body {
        refs,
        strings: std::iter::once(DEPTH_CLASS_TEXT.to_string())
            .chain(std::iter::repeat_n(String::new(), DEPTH_EMPTY_TEXTS))
            .collect(),
    })?;
    Ok(handle)
}

/// Removes an existing profile view depth label (`label`) from the
/// drawing — the application's `Erase()` on such a label. All-or-nothing:
/// the label is qualified first (class, lossless decode, bit-exact
/// re-encode, as in [`qualify_depth`]), so a refusal leaves the drawing
/// untouched. The capture's erase (`LN_pv25_3`) removes the record
/// alone: no sibling, no cascade, no object removal.
///
/// Refused, by name: the qualification refusals.
pub fn remove_profile_view_depth_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualify_depth(doc, label)?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the depth label was not found"));
    }
    Ok(())
}

/// Restyles an existing profile view depth label (`label`) the
/// application's one-save restyle form writes it: the new label
/// `style`, the text override (`text` on the component whose style is
/// `text_style`) and the drag to `position` — the captured restyle
/// stage (`LN_pv25_1` → `LN_pv25_2`) does all three in one save and no
/// stage isolates one of them, so the writer serves that whole form.
/// The text is stored the application's way, with the trailing NUL
/// ([`LabelValue::Text`] carries it; the corpus's other strings do not
/// carry one). Everything else carries: the label's four depth keys,
/// the settings, the class run, the texts, the handle, the owner and
/// the layer.
///
/// The record is qualified first (all-or-nothing, as in
/// [`qualify_depth`]). The captured form, written: the style slot (the
/// reference list's slot 3) becomes the new style; the text style
/// fills the create's null marker slot (slot 7, hard); the label's
/// override block gains the drag property (id 2, set `0x0CC0`, the
/// offset point) after its carried properties, and the text override
/// is the second block (id 44 the text, id 42 the flag byte, both set
/// `0x0CC0`).
///
/// Refused, by name: a record that is not a profile view depth label,
/// not one this crate reads, or does not re-encode bit for bit; a
/// reference list that is not the create's base seven-slot form (a
/// saved text override already sits beside it — the application's
/// re-edit form is not captured); a style slot that is not the class's
/// hard style reference; override blocks that are not the create's
/// base form; a `text` that carries its own trailing NUL; a
/// non-finite drag position double; a `style` or `text_style` that is
/// not a civil object this crate reads.
pub fn set_profile_view_depth_label(
    doc: &mut CadDocument,
    label: Handle,
    style: Handle,
    text_style: Handle,
    text: &str,
    position: [f64; 3],
) -> Result<(), DxfError> {
    if !position.iter().all(|d| d.is_finite()) {
        return Err(invalid("a drag position double is not finite"));
    }
    if text.ends_with('\0') {
        return Err(invalid(
            "the text carries its own trailing NUL; the writer stores the application's trailing-NUL form itself — pass the text without it",
        ));
    }
    if object(doc, style).is_none() {
        return Err(invalid("the label's style is not a civil object this crate reads"));
    }
    if object(doc, text_style).is_none() {
        return Err(invalid("the label's text style is not a civil object this crate reads"));
    }
    let (common, mut record, refs, strings) = qualify_depth(doc, label)?;
    if refs.len() != 7 {
        return Err(invalid(
            "the label's reference list is not the create's base seven-slot form (a saved text override already sits beside it; the application's re-edit form is not captured)",
        ));
    }
    if refs[3].1 != 5 {
        return Err(invalid("the label's style slot is not the class's hard style reference"));
    }
    if record.labels.len() != 1
        || record.labels[0].overrides.len() != 1
        || record.labels[0].overrides[0].blocks.len() != 1
    {
        return Err(invalid(
            "the label's override blocks are not the create's base form (a saved text override already sits beside it; the application's re-edit form is not captured)",
        ));
    }
    let mut new_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    new_refs[3] = hard_pointer(style.value());
    new_refs.push(hard_pointer(text_style.value()));
    let mut props = record.labels[0].overrides[0].blocks[0].properties.clone();
    props.push(LabelProperty { id: 2, set: 0x0CC0, value: LabelValue::Offset(position) });
    record.labels[0].overrides[0].blocks = vec![
        LabelOverrideBlock { words: (0, 0), bits: 0, rc: 24, properties: props },
        LabelOverrideBlock {
            words: (0, 0),
            bits: 0,
            rc: 16,
            properties: vec![
                LabelProperty { id: 44, set: 0x0CC0, value: LabelValue::Text(format!("{text}\0")) },
                LabelProperty { id: 42, set: 0x0CC0, value: LabelValue::Byte(1) },
            ],
        },
    ];
    put_entity(doc, DEPTH_CLASS_DXF, common, |w| {
        crate::classes::aec::civil::labels::write_record(w, &record)
    }, Body { refs: new_refs, strings })?;
    Ok(())
}

/// The station elevation label's qualified form — the depth label's
/// carriers (one class's common fields, record, reference list and
/// class texts).
type StaElevQualified = (EntityCommon, LabelGroupRecord, Vec<(u64, u8)>, Vec<String>);

/// The station elevation label as the create's form: the common fields,
/// the decoded record, the reference list and the class texts — the
/// update's carriers.
fn qualify(
    doc: &CadDocument,
    label: Handle,
) -> Result<StaElevQualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the station elevation label was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a station elevation label"));
    };
    if a.dxf_name != CLASS_DXF {
        return Err(invalid("the record is not a station elevation label"));
    }
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the station elevation label's record is not one this crate reads"));
    };
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    if !reencodes(&data, &record, start, end) {
        return Err(invalid("the station elevation label's record does not re-encode bit for bit"));
    }
    Ok((x.common.clone(), record, a.typed_handles(), a.decode().strings))
}

/// Restyles the drawing's station elevation label `label`: `style` set
/// writes the given style into the label style's hard slot (the
/// create's slot 3); `None` keeps the record's own (the deltas-only
/// update form). Every other byte of the record is carried verbatim —
/// the keys, the anchor override block and the settings included; the
/// reference list stays the create's eight-slot form (the view soft
/// and hard at slots 2 and 4, the label style hard at slot 3, the
/// marker style hard at slot 7).
///
/// Refused, by name: a label that is not an
/// `AECC_STATION_ELEVATION_LABEL`, a record that is not one this crate
/// reads or does not re-encode bit for bit, a `style` that is not a
/// civil object this crate reads, and a reference list that is not the
/// create's eight-slot form or whose style slot is not the class's
/// hard style reference.
pub fn set_station_elevation_label(
    doc: &mut CadDocument,
    label: Handle,
    style: Option<Handle>,
) -> Result<(), DxfError> {
    if let Some(style) = style {
        if object(doc, style).is_none() {
            return Err(invalid("the label's style is not a civil object this crate reads"));
        }
    }
    let (common, record, refs, strings) = qualify(doc, label)?;
    if refs.len() != 8 {
        return Err(invalid(
            "the label's reference list is not the create's base eight-slot form",
        ));
    }
    if refs[3].1 != 5 {
        return Err(invalid("the label's style slot is not the class's hard style reference"));
    }
    let style_value = style.map_or(refs[3].0, |h| h.value());
    let mut new_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    new_refs[3] = hard_pointer(style_value);
    put_entity(doc, CLASS_DXF, common, |w| {
        crate::classes::aec::civil::labels::write_record(w, &record)
    }, Body { refs: new_refs, strings })?;
    Ok(())
}

/// Removes an existing station elevation label (`label`) from the
/// drawing — the application's `Erase()` on such a label. The capture
/// (the stages6b lane's stage pair `LN_pv24b_1` → `LN_pv24b_erase_1`,
/// 2026-12-17) shows what that leaves in the file: the label's record
/// disappears and no other record changes — the application's save
/// toggles fourteen other AECC records at one bit each (the create
/// stage's own churn set again), and nothing names the label back (its
/// reference slots name the profile view, the label style and the
/// marker style, itself), so no repair is written and no derived
/// record is removed.
///
/// The record is qualified first (all-or-nothing, as [`qualify`]), so
/// a refusal leaves the drawing untouched.
///
/// Refused, by name: the qualification refusals.
pub fn remove_station_elevation_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualify(doc, label)?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the station elevation label was not found"));
    }
    Ok(())
}
