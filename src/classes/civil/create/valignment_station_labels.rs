//! A standalone vertical-alignment station-type label group, written from
//! its fields.
//!
//! The station-type classes (`AECC_VALIGNMENT_STATION_LABEL_GROUP`,
//! `AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP`,
//! `AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP`) are keyed-label-grammar
//! records like the curve groups (see
//! [`super::valignment_labels`]), but their label list is not empty: the
//! station and minor-station groups carry one label per station (the
//! station value is the label's own double key), and a geometry-point
//! group carries one label per geometry point. The record form:
//!
//! ```text
//! header (the shared class header: 80, 0, 80, 80, 0, 0x10025F04, tag,
//!         16 bytes, 80, 80, 0x04BE0000, 0x00FFFFFF, 010)
//! BL n          (n keyed labels)
//! settings      (the label set's reference keys, two words, four
//!                doubles, the stagger — see [`StationLabelGroup`])
//! class run     (the class's cached bits, carried verbatim — see
//!                [`ClassRun`])
//! B, BS 0x04BE  (close)
//! references: soft 0, soft 0, the profile (soft), the label style
//!   (hard), per label the view (soft) and the profile (hard), the view
//!   (soft) again, and for a minor-station group its sibling station
//!   group (hard) when the drawing carries one
//! texts: the class's `AeccImp*` name, four empty texts
//! ```
//!
//! The writer's constants are the corpus's create form (the #690/#708
//! precedent, the curve groups' #724 shape): the settings of the
//! Assembly-2a groups (`69, 1`, the per-kind anchor value, `0, 1/12,
//! 1/6`, the per-kind label-set key), the Assembly-2a header form
//! (`010110` + `010`, zero guid), and the shortest recorded class run of
//! each class (Assembly-2a's 191-bit station and 127-bit minor-station
//! runs, Profile-6A's 513-bit zero-label geometry-point run — the one
//! recorded run of a group with no labels). The application recomputes
//! the run's cached values on edit; a group rebuilt from a recorded
//! drawing carries the drawing's own recorded header, labels and run
//! instead (the round pin proves [the whole record rides bit for
//! bit](super::super::labels) — every one of the 60 corpus records
//! re-encodes exactly from its decoded fields).

use super::support::*;
use super::valignment_labels::ClassRun;
use crate::classes::civil::labels::{LabelGroupLabel, LabelGroupRecord};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Which station-type set a group labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum StationLabelGroupKind {
    /// Major station labels (`AECC_VALIGNMENT_STATION_LABEL_GROUP`).
    Station,
    /// Minor station labels (`AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP`).
    MinorStation,
    /// Horizontal geometry point labels
    /// (`AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP`).
    HAGeomPoint,
}

impl StationLabelGroupKind {
    /// The record's dxf name.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::Station => "AECC_VALIGNMENT_STATION_LABEL_GROUP",
            Self::MinorStation => "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP",
            Self::HAGeomPoint => "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP",
        }
    }

    /// The implementation class name the record's first text carries (the
    /// object enabler resolves it at load; the RX class name alone falls
    /// back to a zombie — the #713 lesson). Verified against the Civil 3D
    /// 2027 Object Enabler's `AeccLand.dbx` string table and the corpus
    /// records' own text sections.
    pub fn class_text(self) -> &'static str {
        match self {
            Self::Station => "AeccImpVAlignmentStationLabeling",
            Self::MinorStation => "AeccImpVAlignmentMinorStationLabeling",
            Self::HAGeomPoint => "AeccImpVAlignmentHAGeomPointLabeling",
        }
    }

    /// The label-set key the group's settings name (a bare key: type
    /// 0x0F carries no value). Pinned per class on the 60 corpus records
    /// (see `labels.rs`'s `STATION_CAPTURES`).
    pub fn set_key(self) -> u32 {
        match self {
            Self::Station => 0x0F00_B40D,
            Self::MinorStation => 0x0F00_B402,
            Self::HAGeomPoint => 0x0F00_B40F,
        }
    }

    /// The settings' four doubles: the default dimension anchor value,
    /// the weeding, and the two stagger line heights. The station and
    /// minor-station groups anchor at 0.0, the geometry-point groups at
    /// 0.125 (the corpus records' anchors; the anchor option itself is
    /// 1 in every record).
    fn doubles(self) -> [f64; 4] {
        match self {
            Self::Station | Self::MinorStation => [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            Self::HAGeomPoint => [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0],
        }
    }

    /// The class run the created groups get: the shortest recorded run
    /// of the class in the corpus (Assembly-2a's 191-bit station and
    /// 127-bit minor-station runs; Profile-6A's 513-bit zero-label
    /// geometry-point run).
    fn default_class_run(self) -> ClassRun {
        let (bytes, bits) = match self {
            Self::Station => (
                vec![
                    0xf0, 0x00, 0xd0, 0x60, 0x81, 0x03, 0xd5, 0x32, 0x80, 0xa8, 0x2a, 0x00, 0x00, 0x05, 0xf0, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0xb2, 0x80,
                ],
                191,
            ),
            Self::MinorStation => (
                vec![0xf4, 0xa8, 0x2a, 0x00, 0x00, 0x05, 0xf0, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x92, 0x80],
                127,
            ),
            Self::HAGeomPoint => (
                vec![
                    0xf4, 0xa8, 0x2a, 0x00, 0x00, 0x05, 0xf0, 0x22, 0x1a, 0x00, 0x80, 0x80, 0x00, 0x00, 0x40, 0x20, 0x00, 0x00, 0x18, 0x08, 0x00, 0x00, 0x08, 0x02, 0x00, 0x00, 0x02, 0x80, 0x80, 0x00, 0x00, 0xc0, 0x20, 0x00, 0x00, 0x38, 0x08, 0x00, 0x00, 0x10, 0x02, 0x00, 0x00, 0x04, 0x80, 0x80, 0x00, 0x01, 0x40, 0x20, 0x00, 0x00, 0x58, 0x08, 0x00, 0x00, 0x18, 0x02, 0x00, 0x00, 0x06, 0x80, 0x80, 0x00, 0x00,
                ],
                513,
            ),
        };
        ClassRun { bytes, bits }
    }
}

/// A standalone vertical-alignment station-type label group, by its
/// fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct StationLabelGroup {
    /// Which labeled set the group places labels for.
    pub kind: StationLabelGroupKind,
    /// The shared class header's 6-bit class tag (`0b010110` — the
    /// `010110` + 3 bits form — in the corpus's minimal records; the
    /// plain `0b010010` form decodes too and a rebuilt record carries
    /// whichever the source carried).
    pub tag: u8,
    /// The 3 extra bits of the `0b010110` tag form.
    pub tag_bits: Option<u8>,
    /// The header's 16 bytes (the corpus's minimal records carry zeros;
    /// recorded records may carry UTF-16 fragments and heap addresses —
    /// carried, never interpreted).
    pub guid: [u8; 16],
    /// The long between the `0x04BE0000` word and the trailing 3 bits.
    pub word: u32,
    /// The header's trailing 3 bits.
    pub bits: u8,
    /// The shared class header's own long.
    pub class_word: u32,
    /// The labels, in order — one per station or geometry point, each
    /// label's keys, node head, ids and overrides exactly as the grammar
    /// stores them (typed; see [`LabelGroupLabel`]). The corpus's records
    /// carry no overrides and no nested labels; the writer refuses both
    /// (nothing beyond the recorded form can ship — #518).
    pub labels: Vec<LabelGroupLabel>,
    /// The settings' reference keys (the label set; the corpus records
    /// carry the one per-kind key [`StationLabelGroupKind::set_key`]).
    pub keys: Vec<(u32, crate::classes::civil::KeyValue)>,
    /// The settings' two words (`69, 1` in the corpus records).
    pub words: (u32, u32),
    /// The settings' four doubles (see
    /// [`StationLabelGroupKind::doubles`]).
    pub doubles: [f64; 4],
    /// The label stagger (0 none, 1 both sides, 2 right, 3 left).
    pub stagger: u32,
    /// The class's own run (see [`ClassRun`]); created groups get the
    /// class's shortest recorded run, a group rebuilt from a recorded
    /// drawing the drawing's recorded run.
    pub class_run: ClassRun,
}

impl StationLabelGroup {
    /// The corpus's create form: the Assembly-2a header form, the
    /// per-kind settings, no labels and the class's shortest recorded
    /// run.
    pub fn new(kind: StationLabelGroupKind) -> Self {
        Self {
            kind,
            tag: 0b01_0110,
            tag_bits: Some(0b010),
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            class_word: 0x1002_5F04,
            labels: Vec::new(),
            keys: vec![(kind.set_key(), crate::classes::civil::KeyValue::None)],
            words: (69, 1),
            doubles: kind.doubles(),
            stagger: 0,
            class_run: kind.default_class_run(),
        }
    }

    /// The group's record bits, re-encoded (the writer pads the stream
    /// to whole bytes; compare bit for bit against the source's class
    /// body).
    pub fn encoded(&self) -> Vec<u8> {
        self.record().encoded()
    }

    /// The group's record, ready to encode.
    fn record(&self) -> LabelGroupRecord {
        LabelGroupRecord {
            tag: self.tag,
            tag_bits: self.tag_bits,
            guid: self.guid,
            word: self.word,
            bits: self.bits,
            class_word: self.class_word,
            labels: self.labels.clone(),
            settings: crate::classes::civil::labels::LabelGroupSettings {
                keys: self.keys.clone(),
                words: self.words,
                doubles: self.doubles,
                stagger: self.stagger,
            },
            residual: self.class_run.bytes.clone(),
            residual_bits: self.class_run.bits,
            close: false,
        }
    }
}

/// Writes a standalone station-type label group for `profile`, labeled
/// with `style`, in `view`, on `layer` (the drawing's default when
/// `None`). The record is [`StationLabelGroup`]; the references are the
/// oracles': soft 0, soft 0, the profile (soft), the style (hard), per
/// label the view (soft) and the profile (hard), the view (soft) again,
/// and for a minor-station group the station group of the same profile
/// (hard) when the drawing carries one (the E-3 sibling rule, the
/// VALIGNMENT records' own form: Assembly-2a's minor group ends
/// 4163/5).
///
/// Refuses an unknown layer, a profile that is not an `AECC_PROFILE`, a
/// class run wider than its bytes, and labels with overrides or nested
/// labels (no corpus record of these classes carries either).
pub fn add_valignment_station_label_group(
    doc: &mut CadDocument,
    profile: Handle,
    style: Handle,
    view: Handle,
    layer: Option<&str>,
    group: &StationLabelGroup,
) -> Result<Handle, DxfError> {
    let is_profile = arch_of(doc, profile).is_some_and(|name| crate::classes::civil::kind_of(&name) == Some(crate::classes::civil::CivilKind::Profile));
    if !is_profile {
        return Err(invalid("the station label group's profile is not an AECC_PROFILE"));
    }
    if !(arch_of(doc, style).is_some() || object(doc, style))
        || !(arch_of(doc, view).is_some() || object(doc, view))
    {
        return Err(invalid("the station label group's style and view must be civil records"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if group.class_run.bits > group.class_run.bytes.len() * 8 {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    if let Some(label) = group.labels.iter().find(|l| !l.overrides.is_empty() || !l.node.nested.is_empty()) {
        let _ = label;
        return Err(invalid("the station label group's labels carry overrides or nested labels — out of the recorded form"));
    }
    // A minor-station group points at its sibling station group — the
    // station group of the same profile, when the drawing carries one.
    let sibling = if group.kind == StationLabelGroupKind::MinorStation {
        doc.entities().find_map(|e| {
            let crate::entities::EntityType::Extended(x) = e else { return None };
            let crate::entities::ExtendedEntityData::Arch(a) = &x.data else { return None };
            if a.dxf_name != StationLabelGroupKind::Station.dxf() {
                return None;
            }
            a.typed_handles().get(2).filter(|r| r.0 == profile.value()).map(|_| x.common.handle)
        })
    } else {
        None
    };
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let mut refs = vec![soft_pointer(0), soft_pointer(0), soft_pointer(profile.value()), hard_pointer(style.value())];
    for _ in &group.labels {
        refs.push(soft_pointer(view.value()));
        refs.push(hard_pointer(profile.value()));
    }
    refs.push(soft_pointer(view.value()));
    if let Some(sibling) = sibling {
        refs.push(hard_pointer(sibling.value()));
    }
    let strings = vec![group.kind.class_text().to_string(), String::new(), String::new(), String::new(), String::new()];
    let record = group.record();
    put_entity(
        doc,
        group.kind.dxf(),
        common,
        |w| crate::classes::civil::labels::write_record(w, &record),
        Body { refs, strings },
    )?;
    Ok(handle)
}

/// The dxf name of the entity at `handle`, when it is an Arch entity.
fn arch_of(doc: &CadDocument, handle: Handle) -> Option<String> {
    match doc.get_entity(handle) {
        Some(crate::entities::EntityType::Extended(e)) => match &e.data {
            crate::entities::ExtendedEntityData::Arch(a) => Some(a.dxf_name.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `handle` resolves to a non-entity object (a style record).
fn object(doc: &CadDocument, handle: Handle) -> bool {
    doc.objects.contains_key(&handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{add_profile, add_profile_view, ensure_civil};
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2};

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_valign_station_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        back
    }

    fn entity(doc: &CadDocument, h: Handle) -> crate::classes::arch::ArchEntityData {
        match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(e)) => match &e.data {
                crate::entities::ExtendedEntityData::Arch(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    fn stage() -> (CadDocument, Handle, Handle, Handle) {
        let mut doc = drawing();
        let al = crate::classes::civil::add_alignment(&mut doc, "AL-S", &[Vector2::new(0.0, 0.0), Vector2::new(2000.0, 0.0)], None).unwrap();
        let prof = add_profile(&mut doc, al, "PF-S", &[Vector2::new(0.0, 600.0), Vector2::new(200.0, 640.0), Vector2::new(2000.0, 636.0)], &[0.0], None).unwrap();
        let view = add_profile_view(&mut doc, al, "PV-S", Vector2::new(0.0, 0.0), None).unwrap();
        let style = crate::classes::civil::add_point_label_style(&mut doc, "STATION LABEL", |_| {}).unwrap();
        (doc, prof, style, view)
    }

    /// A created station label group round-trips its fields and decodes
    /// as the same form the oracle records carry.
    #[test]
    fn a_created_station_label_group_round_trips() {
        let (mut doc, prof, style, view) = stage();
        let group = StationLabelGroup::new(StationLabelGroupKind::Station);
        let h = add_valignment_station_label_group(&mut doc, prof, style, view, None, &group).unwrap();
        let back = roundtrip(&doc, "station");
        let e = entity(&back, h);
        assert_eq!(e.dxf_name, "AECC_VALIGNMENT_STATION_LABEL_GROUP");
        assert_eq!(e.cpp_class_name, "AeccDbVAlignmentStationLabeling");
        let record = e.label_group_record().expect("the group decodes");
        assert!(record.labels.is_empty());
        assert_eq!(record.settings.words, (69, 1));
        assert_eq!(record.settings.keys, vec![(0x0F00_B40D, crate::classes::civil::KeyValue::None)]);
        assert_eq!(record.residual_bits, 191);
        assert_eq!(record.residual, StationLabelGroupKind::Station.default_class_run().bytes);
        // References: soft 0, soft 0, profile (soft), style (hard), the
        // view (soft) — the zero-label form.
        let refs = e.typed_handles();
        assert_eq!(refs.len(), 5);
        assert_eq!(refs[0], (0, 4));
        assert_eq!(refs[1], (0, 4));
        assert_eq!(refs[2], (prof.value(), 4));
        assert_eq!(refs[3], (style.value(), 5));
        assert_eq!(refs[4], (view.value(), 4));
        assert_eq!(e.decode().strings[0], "AeccImpVAlignmentStationLabeling");
    }

    /// A minor-station group on a named layer carries the sibling
    /// station group's hard pointer when the drawing holds one, and its
    /// own class text.
    #[test]
    fn a_minor_group_points_at_its_sibling_station_group() {
        let (mut doc, prof, style, view) = stage();
        let _ = doc.layers.add(crate::tables::Layer::new("C-PROF-TICK"));
        let station = StationLabelGroup::new(StationLabelGroupKind::Station);
        let sh = add_valignment_station_label_group(&mut doc, prof, style, view, None, &station).unwrap();
        let minor = StationLabelGroup::new(StationLabelGroupKind::MinorStation);
        let h = add_valignment_station_label_group(&mut doc, prof, style, view, Some("C-PROF-TICK"), &minor).unwrap();
        let back = roundtrip(&doc, "minor");
        let e = entity(&back, h);
        assert_eq!(e.dxf_name, "AECC_VALIGNMENT_MINOR_STATION_LABEL_GROUP");
        assert_eq!(e.decode().strings[0], "AeccImpVAlignmentMinorStationLabeling");
        let record = e.label_group_record().unwrap();
        assert_eq!(record.residual_bits, 127);
        // References: the zero-label form plus the sibling (hard).
        let refs = e.typed_handles();
        assert_eq!(refs.len(), 6);
        assert_eq!(refs[5], (sh.value(), 5));
        let common = match back.get_entity(h) {
            Some(crate::entities::EntityType::Extended(e)) => e.common.clone(),
            _ => panic!("missing"),
        };
        assert_eq!(common.layer, "C-PROF-TICK");
    }

    /// The geometry-point form carries its own anchor and class text.
    #[test]
    fn a_geometry_point_group_round_trips() {
        let (mut doc, prof, style, view) = stage();
        let group = StationLabelGroup::new(StationLabelGroupKind::HAGeomPoint);
        let h = add_valignment_station_label_group(&mut doc, prof, style, view, None, &group).unwrap();
        let back = roundtrip(&doc, "hgeom");
        let e = entity(&back, h);
        assert_eq!(e.dxf_name, "AECC_VALIGNMENT_HAGEOMPOINT_LABEL_GROUP");
        assert_eq!(e.decode().strings[0], "AeccImpVAlignmentHAGeomPointLabeling");
        let record = e.label_group_record().unwrap();
        assert_eq!(record.settings.keys, vec![(0x0F00_B40F, crate::classes::civil::KeyValue::None)]);
        assert_eq!(record.settings.doubles[0], 0.125);
        assert_eq!(record.residual_bits, 513);
    }

    /// The writer refuses a non-profile, an unknown layer, an over-long
    /// class run and labels with overrides (out of the recorded form).
    #[test]
    fn the_writer_refuses_out_of_form_groups() {
        let (mut doc, prof, style, view) = stage();
        let al = crate::classes::civil::add_alignment(&mut doc, "AL-R", &[Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)], None).unwrap();
        let group = StationLabelGroup::new(StationLabelGroupKind::Station);
        // An alignment is not a profile.
        assert!(add_valignment_station_label_group(&mut doc, al, style, view, None, &group).is_err());
        assert!(add_valignment_station_label_group(&mut doc, prof, style, view, Some("NO-SUCH"), &group).is_err());
        let mut long = StationLabelGroup::new(StationLabelGroupKind::HAGeomPoint);
        long.class_run.bits = long.class_run.bytes.len() * 8 + 1;
        assert!(add_valignment_station_label_group(&mut doc, prof, style, view, None, &long).is_err());
        // An overridden label: no corpus record of these classes carries
        // one, so the writer refuses (the reference form beyond the
        // recorded one cannot ship).
        let mut overridden = StationLabelGroup::new(StationLabelGroupKind::Station);
        let mut label = crate::classes::civil::labels::LabelGroupLabel {
            node: crate::classes::civil::labels::LabelNode { keys: Vec::new(), head: (0, 0, 0), ids: Vec::new(), nested: Vec::new() },
            overrides: vec![crate::classes::civil::labels::LabelOverride { blocks: Vec::new() }],
        };
        label.node.head = (0, 0, 0);
        overridden.labels.push(label);
        assert!(add_valignment_station_label_group(&mut doc, prof, style, view, None, &overridden).is_err());
    }
}
