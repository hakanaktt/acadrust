//! A standalone vertical-curve label group, written from its fields.
//!
//! The corpus's curve label groups (`AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP`,
//! `AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP`) are keyed-label-grammar
//! records (see `super::super::labels`) whose label list is empty: the
//! group's labels live in its references (the profile's curves through
//! its label style) and in the class's own run the record carries after
//! its settings — the cached per-curve label data the application
//! recomputes on edit. The record form:
//!
//! ```text
//! header (the shared class header: 80, 0, 80, 80, 0, 0x10025F04, tag
//!         0b010010, 16 zero bytes, 80, 80, 0x04BE0000, 0x00FFFFFF, 010)
//! BL 0           (no keyed labels)
//! settings       (the label set's reference keys, two words, four
//!                 doubles, the stagger — see [`CurveLabelGroup`])
//! class run      (the recorded form's 125-bit run, verbatim)
//! B, BS 0x04BE   (close)
//! references: soft 0, soft 0, the profile (soft), the label style
//!   (hard), the view (soft)
//! texts: the class's `AeccImp*` name, four empty texts
//! ```
//!
//! The writer's constants are the corpus's create form (the #690/#708
//! precedent): the settings of the Sections-Project-Objects groups
//! (`69, 1`, `0.125, 0, 1/12, 1/6`, the label-set key `0x0F00B413`) and
//! that drawing's recorded 125-bit class run (profile 2's sag group —
//! the shortest of the drawing's four forms; the application recomputes
//! the run's cached values on edit). A group rebuilt from a recorded
//! drawing carries the drawing's own recorded run instead ([the round
//! pin proves the run rides the record bit for bit](super::super::labels)).

use super::support::*;
use crate::classes::aec::civil::labels::LabelGroupRecord;
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Which vertical curve a group labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CurveKind {
    /// A sag (valley) curve: `AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP`.
    Sag,
    /// A crest (summit) curve: `AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP`.
    Crest,
}

impl CurveKind {
    /// The record's dxf name.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::Sag => "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP",
            Self::Crest => "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP",
        }
    }

    /// The implementation class name the record's first text carries (the
    /// object enabler resolves it at load; the RX class name alone falls
    /// back to a zombie — the #713 lesson).
    pub fn class_text(self) -> &'static str {
        match self {
            Self::Sag => "AeccImpVAlignmentSagCurveLabeling",
            Self::Crest => "AeccImpVAlignmentCrestCurveLabeling",
        }
    }
}

/// The class's own run: its cached bits (whole bytes, then the run's
/// final partial byte, high-aligned) and their count.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ClassRun {
    pub bytes: Vec<u8>,
    pub bits: usize,
}

/// The class run the created groups get: the corpus's recorded 125-bit
/// form (Sections-Project-Objects, profile 2's sag group; see the module
/// docs).
pub fn default_class_run() -> ClassRun {
    ClassRun {
        bytes: vec![
            0xf0, 0x11, 0x56, 0x6b, 0x7a, 0x62, 0x09, 0x36, 0x80, 0xa8, 0x2a, 0x00, 0x00, 0x05, 0xf0, 0x20,
        ],
        bits: 125,
    }
}

/// A standalone vertical-curve label group, by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CurveLabelGroup {
    /// Which curve the group labels.
    pub kind: CurveKind,
    /// The settings' reference keys (keys that take their value from the
    /// handle stream — the profile label set; the corpus records carry
    /// the one key `0x0F00B413`).
    pub keys: Vec<(u32, crate::classes::aec::civil::KeyValue)>,
    /// The settings' two words (`69, 1` in the corpus records).
    pub words: (u32, u32),
    /// The settings' four doubles: the default dimension anchor value,
    /// the weeding, and the two stagger line heights (`0.125, 0, 1/12,
    /// 1/6` in the corpus records).
    pub doubles: [f64; 4],
    /// The label stagger (0 none, 1 both sides, 2 right, 3 left).
    pub stagger: u32,
    /// The class's own run (see [`LabelGroupRecord`]); created groups get
    /// [`DEFAULT_CLASS_RUN`], a group rebuilt from a recorded drawing the
    /// drawing's recorded run.
    pub class_run: ClassRun,
}

impl CurveLabelGroup {
    /// The corpus's create form: the Sections-Project-Objects groups'
    /// settings and the recorded class run.
    pub fn new(kind: CurveKind) -> Self {
        Self {
            kind,
            keys: vec![(0x0F00_B413, crate::classes::aec::civil::KeyValue::None)],
            words: (69, 1),
            doubles: [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            class_run: default_class_run(),
        }
    }

    /// The group's record, ready to encode.
    fn record(&self) -> LabelGroupRecord {
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: Vec::new(),
            settings: crate::classes::aec::civil::labels::LabelGroupSettings {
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

/// Writes a standalone vertical-curve label group for `profile`, labeled
/// with `style`, in `view`, on `layer` (the drawing's default when
/// `None`). The record is [`CurveLabelGroup`]; the references are the
/// samples': soft 0, soft 0, the profile (soft), the style (hard), the
/// view (soft).
///
/// Refuses an unknown layer, a profile that is not an `AECC_PROFILE` and
/// a class run wider than its bytes.
pub fn add_valignment_curve_label_group(
    doc: &mut CadDocument,
    profile: Handle,
    style: Handle,
    view: Handle,
    layer: Option<&str>,
    group: &CurveLabelGroup,
) -> Result<Handle, DxfError> {
    let is_profile = aec_of(doc, profile).is_some_and(|name| crate::classes::aec::civil::kind_of(&name) == Some(crate::classes::aec::civil::CivilKind::Profile));
    if !is_profile {
        return Err(invalid("the curve label group's profile is not an AECC_PROFILE"));
    }
    if !(aec_of(doc, style).is_some() || object(doc, style).is_some())
        || !(aec_of(doc, view).is_some() || object(doc, view).is_some())
    {
        return Err(invalid("the curve label group's style and view must be civil records"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if group.class_run.bits > group.class_run.bytes.len() * 8 {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let refs = vec![soft_pointer(0), soft_pointer(0), soft_pointer(profile.value()), hard_pointer(style.value()), soft_pointer(view.value())];
    let strings = vec![group.kind.class_text().to_string(), String::new(), String::new(), String::new(), String::new()];
    let record = group.record();
    put_entity(
        doc,
        group.kind.dxf(),
        common,
        |w| crate::classes::aec::civil::labels::write_record(w, &record),
        Body { refs, strings },
    )?;
    Ok(handle)
}

/// The dxf name of the entity at `handle`, when it is an Arch entity.
fn aec_of(doc: &CadDocument, handle: Handle) -> Option<String> {
    match doc.get_entity(handle) {
        Some(crate::entities::EntityType::Extended(e)) => match &e.data {
            crate::entities::ExtendedEntityData::Civil(a) => Some(a.dxf_name.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// A standalone profile grade-break (PVI) label group, by its fields.
///
/// The corpus's PVI label groups (`AECC_VALIGNMENT_PVI_LABEL_GROUP`) are
/// keyed-label-grammar records that, unlike the curve groups, carry
/// their labels keyed: one grade-in and one grade-out label per
/// grade-break pair. Their keys' meaning is not decoded — the values
/// ride the record verbatim.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PviLabelGroup {
    /// The record's keyed labels (one grade-in and one grade-out label
    /// in the captured form).
    pub labels: Vec<crate::classes::aec::civil::labels::LabelGroupLabel>,
    /// The settings' reference keys (the captured form's `0x0F00B414`).
    pub keys: Vec<(u32, crate::classes::aec::civil::KeyValue)>,
    /// The settings' two words (`69, 1` in the captured form).
    pub words: (u32, u32),
    /// The settings' four doubles: the default dimension anchor value,
    /// the weeding, and the two stagger line heights (`0.125, 100, 1/12,
    /// 1/6` in the captured form).
    pub doubles: [f64; 4],
    /// The label stagger (0 none, 1 both sides, 2 right, 3 left).
    pub stagger: u32,
    /// The class's own run (see [`LabelGroupRecord`]); created groups get
    /// [`default_pvi_class_run`], the pfgrade captures' recorded run.
    pub class_run: ClassRun,
}

/// The class run the created PVI groups get: the pfgrade captures'
/// recorded 61-bit form (identical in every captured PVI record; the
/// application recomputes the run's cached values on edit).
pub fn default_pvi_class_run() -> ClassRun {
    ClassRun {
        bytes: vec![0xf4, 0xa8, 0x2a, 0x00, 0x00, 0x05, 0xf0, 0x20],
        bits: 61,
    }
}

impl PviLabelGroup {
    /// The captured create form: the pfgrade stages' created groups'
    /// settings (the label-set key `0x0F00B414`, words `69, 1`, doubles
    /// `0.125, 100, 1/12, 1/6`, no stagger), the pair's two keyed labels
    /// — grade-in `0x100FC32=0, 0x100FC33=2, 0x1A00FF1A=0` and grade-out
    /// `0x100FC32=7, 0x100FC33=0, 0x1A00FF1A=0`, each label's keys in
    /// the captured storage order and its three ids ascending — and the
    /// captures' recorded class run.
    #[must_use]
    pub fn new() -> Self {
        let label = |keys: Vec<(u32, crate::classes::aec::civil::KeyValue)>| crate::classes::aec::civil::labels::LabelGroupLabel {
            node: crate::classes::aec::civil::labels::LabelNode {
                keys,
                head: (0, 1, 8195),
                ids: vec![0x100FC32, 0x100FC33, 0x1A00FF1A],
                nested: Vec::new(),
            },
            overrides: Vec::new(),
        };
        Self {
            labels: vec![
                label(vec![
                    (0x100FC33, crate::classes::aec::civil::KeyValue::Long(2)),
                    (0x1A00FF1A, crate::classes::aec::civil::KeyValue::Byte(0)),
                    (0x100FC32, crate::classes::aec::civil::KeyValue::Long(0)),
                ]),
                label(vec![
                    (0x1A00FF1A, crate::classes::aec::civil::KeyValue::Byte(0)),
                    (0x100FC33, crate::classes::aec::civil::KeyValue::Long(0)),
                    (0x100FC32, crate::classes::aec::civil::KeyValue::Long(7)),
                ]),
            ],
            keys: vec![(0x0F00_B414, crate::classes::aec::civil::KeyValue::None)],
            words: (69, 1),
            doubles: [0.125, 100.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            class_run: default_pvi_class_run(),
        }
    }

    /// The group's record, ready to encode.
    fn record(&self) -> LabelGroupRecord {
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: self.labels.clone(),
            settings: crate::classes::aec::civil::labels::LabelGroupSettings {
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

impl Default for PviLabelGroup {
    fn default() -> Self {
        Self::new()
    }
}

/// Writes a standalone profile grade-break label group for `profile`,
/// labeled with `style`, in `view`, on `layer` (the drawing's default
/// when `None`). The record is [`PviLabelGroup`]; the references are the
/// pfgrade captures' (the `userclicks5` stages): soft 0, soft 0, the
/// profile (soft), the style (hard), then per label the view (soft) and
/// the profile (hard), then the view (soft) again.
///
/// Refuses an unknown layer, a profile that is not an `AECC_PROFILE`, a
/// style that is not an `AECC_LABEL_COLLECTOR_STYLE`, a view that is not
/// a civil record and a class run wider than its bytes.
pub fn add_valignment_pvi_label_group(
    doc: &mut CadDocument,
    profile: Handle,
    style: Handle,
    view: Handle,
    layer: Option<&str>,
    group: &PviLabelGroup,
) -> Result<Handle, DxfError> {
    let is_profile = aec_of(doc, profile).is_some_and(|name| crate::classes::aec::civil::kind_of(&name) == Some(crate::classes::aec::civil::CivilKind::Profile));
    if !is_profile {
        return Err(invalid("the PVI label group's profile is not an AECC_PROFILE"));
    }
    if !super::label_group_edit::is_collector(doc, style.value()) {
        return Err(invalid("the PVI label group's style is not an AECC_LABEL_COLLECTOR_STYLE"));
    }
    if !(aec_of(doc, view).is_some() || object(doc, view).is_some()) {
        return Err(invalid("the PVI label group's view is not a civil record"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if group.class_run.bits > group.class_run.bytes.len() * 8 {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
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
    for _ in 0..group.labels.len() {
        refs.push(soft_pointer(view.value()));
        refs.push(hard_pointer(profile.value()));
    }
    refs.push(soft_pointer(view.value()));
    let strings = vec![
        "AeccImpVAlignmentPVILabeling".to_string(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ];
    let record = group.record();
    put_entity(
        doc,
        "AECC_VALIGNMENT_PVI_LABEL_GROUP",
        common,
        |w| crate::classes::aec::civil::labels::write_record(w, &record),
        Body { refs, strings },
    )?;
    Ok(handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::{add_profile, add_profile_view};
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2};

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_valign_curve_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn entity(doc: &CadDocument, h: Handle) -> crate::classes::ToolsetEntity {
        match doc.get_entity(h) {
            Some(EntityType::Extended(e)) => match &e.data {
                ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    /// A created curve label group round-trips its fields and decodes as
    /// the same form the oracle records carry.
    #[test]
    fn a_created_curve_label_group_round_trips() {
        let mut doc = drawing();
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL-C", &[Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)], None).unwrap();
        let prof = add_profile(&mut doc, al, "PF-C", &[Vector2::new(0.0, 600.0), Vector2::new(200.0, 640.0), Vector2::new(600.0, 636.0)], &[0.0], None).unwrap();
        let view = add_profile_view(&mut doc, al, "PV-C", Vector2::new(0.0, 0.0), None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "CURVE LABEL", |_| {}).unwrap();
        let group = CurveLabelGroup::new(CurveKind::Sag);
        let h = add_valignment_curve_label_group(&mut doc, prof, style, view, None, &group).unwrap();
        let back = roundtrip(&doc, "sag");
        let e = entity(&back, h);
        assert_eq!(e.dxf_name, "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP");
        assert_eq!(e.cpp_class_name, "AeccDbVAlignmentSagCurveLabeling");
        // The decoded record carries the written fields.
        let record = e.label_group_record().expect("the group decodes");
        assert!(record.labels.is_empty());
        assert_eq!(record.settings.words, (69, 1));
        assert_eq!(record.settings.keys, vec![(0x0F00_B413, crate::classes::aec::civil::KeyValue::None)]);
        assert_eq!(record.residual_bits, default_class_run().bits);
        assert_eq!(record.residual, default_class_run().bytes);
        // References: soft 0, soft 0, profile (soft), style (hard), view (soft).
        let refs = e.typed_handles();
        assert_eq!(refs.len(), 5);
        assert_eq!(refs[0], (0, 4));
        assert_eq!(refs[1], (0, 4));
        assert_eq!(refs[2], (prof.value(), 4));
        assert_eq!(refs[3], (style.value(), 5));
        assert_eq!(refs[4], (view.value(), 4));
        assert_eq!(e.decode().strings[0], "AeccImpVAlignmentSagCurveLabeling");
    }

    /// The crest form and a named layer round-trip too.
    #[test]
    fn a_crest_group_on_a_named_layer_round_trips() {
        let mut doc = drawing();
        doc.layers.add(crate::tables::Layer::new("C-PROF-TEXT")).unwrap();
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL-D", &[Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)], None).unwrap();
        let prof = add_profile(&mut doc, al, "PF-D", &[Vector2::new(0.0, 600.0), Vector2::new(200.0, 640.0), Vector2::new(600.0, 636.0)], &[0.0], None).unwrap();
        let view = add_profile_view(&mut doc, al, "PV-D", Vector2::new(0.0, 0.0), None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "CURVE LABEL", |_| {}).unwrap();
        let mut group = CurveLabelGroup::new(CurveKind::Crest);
        group.class_run.bytes[0] ^= 0xFF; // a run is carried verbatim, whatever it holds
        let h = add_valignment_curve_label_group(&mut doc, prof, style, view, Some("C-PROF-TEXT"), &group).unwrap();
        let back = roundtrip(&doc, "crest");
        let e = entity(&back, h);
        assert_eq!(e.dxf_name, "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP");
        assert_eq!(e.decode().strings[0], "AeccImpVAlignmentCrestCurveLabeling");
        let record = e.label_group_record().unwrap();
        assert_eq!(record.residual, group.class_run.bytes);
        let common = match back.get_entity(h) {
            Some(EntityType::Extended(e)) => e.common.clone(),
            _ => panic!("missing"),
        };
        assert_eq!(common.layer, "C-PROF-TEXT");
    }

    /// The writer refuses a non-profile, an unknown layer and an
    /// over-long class run.
    #[test]
    fn the_writer_refuses_out_of_form_groups() {
        let mut doc = drawing();
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL-R", &[Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)], None).unwrap();
        let prof = add_profile(&mut doc, al, "PF-R", &[Vector2::new(0.0, 600.0), Vector2::new(200.0, 640.0), Vector2::new(600.0, 636.0)], &[0.0], None).unwrap();
        let view = add_profile_view(&mut doc, al, "PV-R", Vector2::new(0.0, 0.0), None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "CURVE LABEL", |_| {}).unwrap();
        let group = CurveLabelGroup::new(CurveKind::Sag);
        // An alignment is not a profile.
        add_valignment_curve_label_group(&mut doc, al, style, view, None, &group).unwrap_err();
        add_valignment_curve_label_group(&mut doc, prof, style, view, Some("NO-SUCH"), &group).unwrap_err();
        let mut long = CurveLabelGroup::new(CurveKind::Crest);
        long.class_run.bits = long.class_run.bytes.len() * 8 + 1;
        add_valignment_curve_label_group(&mut doc, prof, style, view, None, &long).unwrap_err();
    }

    /// The pfgrade captures (the `userclicks5` stages, gated by
    /// `PFGRADE_CAP_DIR`): every stage's PVI records decode and re-encode
    /// bit for bit, the created groups equal the application's P1 creates
    /// record for record, reference for reference and text for text, and
    /// the base group keeps its P0 form in the created file — the
    /// application's own P1 save reorders the base group's label keys
    /// (the same keys and values, the record's bit count unchanged):
    /// the named per-save normalization the writers do not reproduce.
    #[test]
    fn the_pfgrade_stages_create_like_the_application() {
        let Some(dir) = std::env::var_os("PFGRADE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        // (1) the lossless reader: every stage's records (P4 holds none).
        for (name, count) in
            [("P0_pfgrade_0.dwg", 1), ("P1_pfgrade_1.dwg", 4), ("P2_pfgrade_2.dwg", 4), ("P3_pfgrade_3.dwg", 3)]
        {
            let doc = open(name);
            let mut n = 0;
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != "AECC_VALIGNMENT_PVI_LABEL_GROUP" {
                    continue;
                }
                let (record, start, end) = a.label_group_record_at().unwrap();
                let out = record.encoded();
                let raw = a.raw_dwg_data.as_deref().unwrap_or(&[]);
                for i in 0..(end - start) {
                    assert_eq!(
                        (out[i / 8] >> (7 - (i % 8))) & 1,
                        (raw[(start + i) / 8] >> (7 - ((start + i) % 8))) & 1,
                        "{name}: the record re-encodes bit for bit"
                    );
                }
                n += 1;
            }
            assert_eq!(n, count, "{name}: the stage's PVI record count");
        }
        // (2) the create: P0 plus the three captured creates equals P1's
        // three new groups (the captures' handles: the profile 0x1DED,
        // the collector styles 0x6F0/0x14FC, the views 0x1F84/0x1DDF).
        let mut doc = open("P0_pfgrade_0.dwg");
        let p1 = open("P1_pfgrade_1.dwg");
        let group = PviLabelGroup::new();
        let created: Vec<Handle> = [
            (0x14FC_u64, 0x1F84_u64),
            (0x6F0, 0x1DDF),
            (0x14FC, 0x1DDF),
        ]
        .iter()
        .map(|(style, view)| add_valignment_pvi_label_group(&mut doc, Handle::new(0x1DED), Handle::new(*style), Handle::new(*view), None, &group).unwrap())
        .collect();
        for (created, want) in created.iter().zip([0x2982_u64, 0x2983, 0x2984]) {
            let got = entity(&doc, *created);
            let want_entity = entity(&p1, Handle::new(want));
            assert_eq!(
                got.label_group_record_at().unwrap().0,
                want_entity.label_group_record_at().unwrap().0,
                "{want:#x}: the created record"
            );
            assert_eq!(got.typed_handles(), want_entity.typed_handles(), "{want:#x}: the created references");
            assert_eq!(got.decode().strings, want_entity.decode().strings, "{want:#x}: the created texts");
        }
        // (3) the base group keeps its P0 form.
        assert_eq!(
            entity(&doc, Handle::new(0x295B)).label_group_record_at().unwrap().0,
            entity(&open("P0_pfgrade_0.dwg"), Handle::new(0x295B)).label_group_record_at().unwrap().0,
            "the base group keeps its P0 form"
        );
        // (4) the refusals: a style that is not a collector style (the
        // profile — an entity, not a style object), a profile that is
        // not a profile, an unknown layer and a class run wider than
        // its bytes.
        assert!(matches!(
            add_valignment_pvi_label_group(&mut doc, Handle::new(0x1DED), Handle::new(0x1DED), Handle::new(0x1F84), None, &group),
            Err(_)
        ));
        assert!(matches!(
            add_valignment_pvi_label_group(&mut doc, Handle::new(0x295B), Handle::new(0x6F0), Handle::new(0x1F84), None, &group),
            Err(_)
        ));
        assert!(matches!(
            add_valignment_pvi_label_group(&mut doc, Handle::new(0x1DED), Handle::new(0x6F0), Handle::new(0x1F84), Some("NO-SUCH"), &group),
            Err(_)
        ));
        let mut wide = PviLabelGroup::new();
        wide.class_run.bits = wide.class_run.bytes.len() * 8 + 1;
        assert!(matches!(
            add_valignment_pvi_label_group(&mut doc, Handle::new(0x1DED), Handle::new(0x6F0), Handle::new(0x1F84), None, &wide),
            Err(_)
        ));
    }
}
