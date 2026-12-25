//! A section view's grade-break labels, written as the application
//! creates them.
//!
//! When the application labels a section view's grade breaks (the
//! `userclicks5` svgrade stages, 2026-12-14), it writes the section
//! view's grade-break label group (`AECC_SECTION_GRADEBREAK_LABEL_GROUP`,
//! `AeccDbSectionGradeBreakLabeling`) with a **keyed-label record**: one
//! keyed label per grade-break label, four in every captured creation —
//! unlike the corpus's label-less form
//! ([`add_section_grade_break_label_group`](super::add_section_grade_break_label_group),
//! the form whose labels the application generates at layout). The
//! record form (the shared label grammar, see
//! [`super::super::labels`]):
//!
//! ```text
//! header + labels (BL n, one keyed label per grade-break label) +
//! settings + class run + B, BS 0x04BE   (the shared grammar)
//! references: soft 0, soft 0, the section (soft), the style (hard),
//!   then per label the view (soft) and the section (hard), then the
//!   view (soft) again
//! texts: the class text, four empty texts
//! ```
//!
//! The writer's constants are the captured create form: all four
//! created bodies of the stages (`0x27C1`, `0x27C2` of P0 and the two
//! groups P1 adds) are byte-identical — the settings key `0x0F00B451`,
//! words `(69, 1)`, doubles `[0.125, 100, 1/12, 1/6]`, no stagger, 16
//! zero guid bytes, and the grammar's recorded 61-bit class run
//! (`f4a82a000005f020`, byte-identical to the pfgrade family's). Each
//! label's node carries the captured keys — `(0x1A02C10F, Byte 0)` and
//! `(0x102C10E, Long component)` in the captured storage order, the
//! node head `(0, 1, 12290)`, the ids `[0x102C10E, 0x1A02C10F]` — with
//! the components `9, 17, 9, 1` of the captures; their meaning the
//! record does not name.

use super::support::*;
use super::valignment_labels::ClassRun;
use crate::classes::aec::civil::labels::LabelGroupRecord;
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The section view's grade-break labels, as created: one keyed label
/// per grade-break label (the captured creations carry four), the
/// settings and the class run of the captured form.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GradeBreakLabels {
    /// The labels' component indices, in the record's stored order (the
    /// captures' `9, 17, 9, 1`; the keys' meaning the record does not
    /// name).
    pub components: Vec<i32>,
    /// The settings' two words (`69, 1` in the captures).
    pub words: (u32, u32),
    /// The settings' four doubles (`0.125, 100, 1/12, 1/6` in the
    /// captures).
    pub doubles: [f64; 4],
    /// The label stagger (0 none, 1 both sides, 2 right, 3 left; 0 in
    /// the captures).
    pub stagger: u32,
    /// The class's own run behind the settings —
    /// [`default_gradebreak_class_run`], the captures' recorded run.
    pub class_run: ClassRun,
}

/// The class run the created grade-break label groups get: the svgrade
/// captures' recorded 61-bit form, byte-identical in every captured
/// record of this family and in the pfgrade family's (the shared
/// grammar's trailing run; the application recomputes the run's cached
/// values on edit).
pub fn default_gradebreak_class_run() -> ClassRun {
    ClassRun {
        bytes: vec![0xf4, 0xa8, 0x2a, 0x00, 0x00, 0x05, 0xf0, 0x20],
        bits: 61,
    }
}

impl GradeBreakLabels {
    /// The captured create form: the four keyed labels of the stages'
    /// creations (the components `9, 17, 9, 1`), the settings (the
    /// label-set key `0x0F00B451`, words `69, 1`, doubles `0.125, 100,
    /// 1/12, 1/6`, no stagger) and the captures' recorded class run.
    #[must_use]
    pub fn new() -> Self {
        Self {
            components: vec![9, 17, 9, 1],
            words: (69, 1),
            doubles: [0.125, 100.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            class_run: default_gradebreak_class_run(),
        }
    }

    /// The group's record, ready to encode.
    fn record(&self) -> LabelGroupRecord {
        let label = |component: i32| crate::classes::aec::civil::labels::LabelGroupLabel {
            node: crate::classes::aec::civil::labels::LabelNode {
                keys: vec![
                    (0x1A02C10F, crate::classes::aec::civil::KeyValue::Byte(0)),
                    (0x102C10E, crate::classes::aec::civil::KeyValue::Long(component)),
                ],
                head: (0, 1, 12290),
                ids: vec![0x102C10E, 0x1A02C10F],
                nested: Vec::new(),
            },
            overrides: Vec::new(),
        };
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: self.components.iter().copied().map(label).collect(),
            settings: crate::classes::aec::civil::labels::LabelGroupSettings {
                keys: vec![(0x0F00_B451, crate::classes::aec::civil::KeyValue::None)],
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

impl Default for GradeBreakLabels {
    fn default() -> Self {
        Self::new()
    }
}

/// Writes a section view's grade-break labels for `view` (the
/// `AECC_GRAPH_SECTION_VIEW` whose grade breaks the labels read), over
/// `section` (the `AECC_SECTION` or `AECC_SECTION_CORRIDOR`), labeled
/// with `style` (the group's collector style), on `layer` (the
/// drawing's default when `None`). The record is [`GradeBreakLabels`];
/// the references are the svgrade captures': soft 0, soft 0, the
/// section (soft), the style (hard), then per label the view (soft) and
/// the section (hard), then the view (soft) again.
///
/// Refuses an unknown layer, a view that is not an
/// `AECC_GRAPH_SECTION_VIEW`, a section that is neither an
/// `AECC_SECTION` nor an `AECC_SECTION_CORRIDOR`, a style that is not
/// an `AECC_LABEL_COLLECTOR_STYLE`, an empty component list (the
/// label-less form is
/// [`add_section_grade_break_label_group`](super::add_section_grade_break_label_group)'s)
/// and a class run wider than its bytes.
pub fn add_section_gradebreak_labels(
    doc: &mut CadDocument,
    view: Handle,
    section: Handle,
    style: Handle,
    layer: Option<&str>,
    labels: &GradeBreakLabels,
) -> Result<Handle, DxfError> {
    let is_view = super::section_grade_break::aec_of(doc, view).is_some_and(|name| name == "AECC_GRAPH_SECTION_VIEW");
    if !is_view {
        return Err(invalid("the grade-break labels' view is not an AECC_GRAPH_SECTION_VIEW"));
    }
    let is_section = super::section_grade_break::aec_of(doc, section).is_some_and(|name| {
        name == "AECC_SECTION" || name == "AECC_SECTION_CORRIDOR"
    });
    if !is_section {
        return Err(invalid(
            "the grade-break labels' section is neither an AECC_SECTION nor an AECC_SECTION_CORRIDOR",
        ));
    }
    if !super::label_group_edit::is_collector(doc, style.value()) {
        return Err(invalid("the grade-break labels' style is not an AECC_LABEL_COLLECTOR_STYLE"));
    }
    if labels.components.is_empty() {
        return Err(invalid(
            "the grade-break labels' component list is empty (the label-less form is add_section_grade_break_label_group's)",
        ));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if labels.class_run.bits > labels.class_run.bytes.len() * 8 {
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
    let mut refs = vec![soft_pointer(0), soft_pointer(0), soft_pointer(section.value()), hard_pointer(style.value())];
    for _ in 0..labels.components.len() {
        refs.push(soft_pointer(view.value()));
        refs.push(hard_pointer(section.value()));
    }
    refs.push(soft_pointer(view.value()));
    let strings = vec![
        "AeccImpSectionGradeBreakLabeling".to_string(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ];
    let record = labels.record();
    put_entity(
        doc,
        "AECC_SECTION_GRADEBREAK_LABEL_GROUP",
        common,
        |w| crate::classes::aec::civil::labels::write_record(w, &record),
        Body { refs, strings },
    )?;
    Ok(handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::io::dwg::DwgReader;

    /// The class entity at a raw handle value.
    fn entity(doc: &CadDocument, h: u64) -> crate::classes::ToolsetEntity {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == h => match &x.data {
                    ExtendedEntityData::Civil(a) => Some(a.clone()),
                    _ => None,
                },
                _ => None,
            })
            .unwrap()
    }

    /// The svgrade captures (the `userclicks5` stages, gated by
    /// `SVGRADE_CAP_DIR`): every stage's records decode and re-encode
    /// bit for bit, the application's P1 creation of two grade-break
    /// label groups reproduces record for record, reference for
    /// reference and text for text, the untouched groups keep their P0
    /// forms, and a form that is not one of the captures is refused by
    /// name.
    #[test]
    fn the_svgrade_stages_create_like_the_application() {
        let Some(dir) = std::env::var_os("SVGRADE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        // (1) the lossless reader: every stage's records.
        for (name, count) in
            [("P0_svgrade_0.dwg", 57), ("P1_svgrade_1.dwg", 59), ("P2_svgrade_2.dwg", 59), ("P3_svgrade_3.dwg", 58), ("P4_svgrade_4.dwg", 57)]
        {
            let doc = open(name);
            let mut n = 0;
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != "AECC_SECTION_GRADEBREAK_LABEL_GROUP" {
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
            assert_eq!(n, count, "{name}: the stage's grade-break record count");
        }
        // (2) the create: P0 plus the two captured creations equals P1's
        // two new groups (the captures' handles: the sections 0x1C9F and
        // 0x1CA9, the collector style 0x925, the views 0x1EA0/0x1EA6).
        let mut doc = open("P0_svgrade_0.dwg");
        let p1 = open("P1_svgrade_1.dwg");
        let labels = GradeBreakLabels::new();
        let created: Vec<Handle> = [(0x1C9F_u64, 0x1EA0_u64), (0x1CA9, 0x1EA6)]
            .iter()
            .map(|(section, view)| {
                add_section_gradebreak_labels(&mut doc, Handle::new(*view), Handle::new(*section), Handle::new(0x925), None, &labels).unwrap()
            })
            .collect();
        for (created, want) in created.iter().zip([0x27EA_u64, 0x27ED]) {
            let got = entity(&doc, created.value());
            let want_entity = entity(&p1, want);
            assert_eq!(
                got.label_group_record_at().unwrap().0,
                want_entity.label_group_record_at().unwrap().0,
                "{want:#x}: the created record"
            );
            assert_eq!(got.typed_handles(), want_entity.typed_handles(), "{want:#x}: the created references");
            assert_eq!(got.decode().strings, want_entity.decode().strings, "{want:#x}: the created texts");
        }
        // (3) the untouched groups keep their P0 forms.
        for h in [0x27BF_u64, 0x27C0, 0x27C1, 0x27C2] {
            assert_eq!(
                entity(&doc, h).label_group_record_at().unwrap().0,
                entity(&open("P0_svgrade_0.dwg"), h).label_group_record_at().unwrap().0,
                "{h:#x}: the untouched group keeps its P0 form"
            );
        }
        // (4) the refusals: a view that is not a section view (the
        // section), a section that is not a section (the view), a style
        // that is not a collector style (the section), an empty
        // component list, an unknown layer and a class run wider than
        // its bytes.
        assert!(matches!(
            add_section_gradebreak_labels(&mut doc, Handle::new(0x1C9F), Handle::new(0x1CA9), Handle::new(0x925), None, &labels),
            Err(_)
        ));
        assert!(matches!(
            add_section_gradebreak_labels(&mut doc, Handle::new(0x1EA0), Handle::new(0x1EA0), Handle::new(0x925), None, &labels),
            Err(_)
        ));
        assert!(matches!(
            add_section_gradebreak_labels(&mut doc, Handle::new(0x1EA0), Handle::new(0x1C9F), Handle::new(0x1C9F), None, &labels),
            Err(_)
        ));
        let none = GradeBreakLabels { components: Vec::new(), ..Default::default() };
        assert!(matches!(
            add_section_gradebreak_labels(&mut doc, Handle::new(0x1EA0), Handle::new(0x1C9F), Handle::new(0x925), None, &none),
            Err(_)
        ));
        assert!(matches!(
            add_section_gradebreak_labels(&mut doc, Handle::new(0x1EA0), Handle::new(0x1C9F), Handle::new(0x925), Some("NO-SUCH"), &labels),
            Err(_)
        ));
        let wide = GradeBreakLabels {
            class_run: ClassRun { bytes: vec![0xf4, 0xa8, 0x2a, 0x00, 0x00, 0x05, 0xf0, 0x20], bits: 65 },
            ..Default::default()
        };
        assert!(matches!(
            add_section_gradebreak_labels(&mut doc, Handle::new(0x1EA0), Handle::new(0x1C9F), Handle::new(0x925), None, &wide),
            Err(_)
        ));
    }
}
