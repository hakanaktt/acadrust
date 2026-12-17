//! The station elevation label writer — `AECC_STATION_ELEVATION_LABEL`
//! (`AeccDbStaElevLabel`), the profile view's station-and-elevation
//! label (read by the shared label grammar,
//! [`label_group_record`](crate::classes::civil::ArchEntityData::label_group_record),
//! and the anchor by
//! [`label_anchor`](crate::classes::civil::ArchEntityData::label_anchor);
//! no dedicated reader was needed). One writer:
//! [`add_station_elevation_label`], the application's create
//! (`AeccDbStaElevLabel.Create(view, labelStyle, markerStyle, station,
//! elevation)`), proved against the row-24 capture.

use super::support::*;
use crate::classes::civil::{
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
    let ExtendedEntityData::Arch(a) = &x.data else {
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
        crate::classes::civil::labels::write_record(w, &record);
    }, Body {
        refs,
        strings: std::iter::once(CLASS_TEXT.to_string())
            .chain(std::iter::repeat_n(String::new(), CLASS_EMPTY_TEXTS))
            .collect(),
    })?;
    Ok(handle)
}
