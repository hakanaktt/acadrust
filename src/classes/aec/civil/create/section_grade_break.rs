//! Section view grade label groups, written by their fields.
//!
//! The record is the one
//! [`section_grade_breaks.rs`](super::super::section_grade_breaks) reads
//! (there for the grammar and the two recorded forms): the label grammar's
//! class header, the group's stored labels, the settings with the label
//! set's reference key, the class's own run, closed by `B, BS 0x04BE`.
//! Two stored forms are recorded, and the writer writes both:
//!
//! * the corpus's **label-less** form — the corpus's five drawings (53
//!   groups per drawing) store no stored labels (the application
//!   generates the grade-break labels from the section when it lays the
//!   view);
//! * the app-saved stages' **stored-label** form — five labels of the
//!   one keyed form (the node head `(0, 1, 0x3002)`, the long key
//!   `0x0102C10E` and the byte key `0x1A02C10F`, the byte key's value
//!   stored first), as the appcheck3 P1/P2 stages carry and the
//!   labelcap1 capture's `LB34c3` create pair proves written: the
//!   application's added group `0x26B6` there stores the five labels of
//!   the model's pre-existing group `0x268C`, and each stored label
//!   adds its own (section hard, view soft) pair to the reference
//!   stream — fifteen slots over the label-less five.
//!
//! The section, the label style and the section view are the entity's
//! references:
//!
//! ```text
//! references: soft 0, soft 0, the section (soft), the label style
//!   (hard), the section view (soft), then per stored label the
//!   section (hard) and the view (soft)
//! texts: the class text, four empty texts
//! ```

use super::support::*;
use super::super::section_grade_breaks::{LABEL_BYTE_KEY, LABEL_LONG_KEY};
use crate::classes::aec::civil::labels::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};
use crate::classes::aec::civil::KeyValue;
use crate::classes::aec::civil::SectionGradeBreakGroup;
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Writes a section view grade label group for `view` (the
/// `AECC_GRAPH_SECTION_VIEW` whose grade-break labels the group names)
/// over `section` (the `AECC_SECTION` or `AECC_SECTION_CORRIDOR` whose
/// grade breaks the labels read), naming `style` (the group's label
/// style, the record's hard reference), on `layer` (the drawing's
/// default when `None`).
///
/// Refused, by name: a `view` that is not an `AECC_GRAPH_SECTION_VIEW`,
/// a `section` that is neither an `AECC_SECTION` nor an
/// `AECC_SECTION_CORRIDOR`, a style key that is not a reference key
/// (`0x0F..` — the reader reads the settings' one reference key only),
/// a non-finite settings double, and a class run that is not in the
/// reader's own byte form (a length other than `run_bits.div_ceil(8)`
/// bytes, or padding bits in the last byte — a run the reader would
/// read back as different bytes).
pub fn add_section_grade_break_label_group(
    doc: &mut CadDocument,
    view: Handle,
    section: Handle,
    style: Handle,
    layer: Option<&str>,
    group: &SectionGradeBreakGroup,
) -> Result<Handle, DxfError> {
    let is_view = aec_of(doc, view).is_some_and(|name| name == "AECC_GRAPH_SECTION_VIEW");
    if !is_view {
        return Err(invalid("the label group's view is not an AECC_GRAPH_SECTION_VIEW"));
    }
    let is_section = aec_of(doc, section).is_some_and(|name| {
        name == "AECC_SECTION" || name == "AECC_SECTION_CORRIDOR"
    });
    if !is_section {
        return Err(invalid(
            "the label group's section is neither an AECC_SECTION nor an AECC_SECTION_CORRIDOR",
        ));
    }
    if group.style_key >> 24 != 0x0F {
        return Err(invalid("the label set's key is not a reference key (0x0F..)"));
    }
    if group.doubles.iter().any(|d| !d.is_finite()) {
        return Err(invalid("a settings double is not finite"));
    }
    let bytes = group.run_bits.div_ceil(8);
    if group.run.len() != bytes {
        return Err(invalid(
            "the class run's bytes are not the reader's form (run.len() != run_bits.div_ceil(8))",
        ));
    }
    if let (Some(last), rem) = (group.run.last(), group.run_bits % 8) {
        if rem > 0 && last & ((1u8 << (8 - rem)) - 1) != 0 {
            return Err(invalid("the class run's last byte carries bits past run_bits"));
        }
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc
        .layers
        .get(layer)
        .map(|l| l.handle)
        .ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let mut refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(section.value()),
        hard_pointer(style.value()),
        // The view rides soft: every captured record of this class
        // carries the view's slot as a soft pointer (the userclicks5
        // svgrade stages' 55 label-less records; the pre-capture writer's
        // hard slot was never capture-proven).
        soft_pointer(view.value()),
    ];
    // Each stored label carries its own (section hard, view soft) pair:
    // the labelcap1 LB34c3 create's added group 0x26B6 (five stored
    // labels, five pairs over the head's five slots; the corpus's
    // label-less groups stop at the view).
    for _ in &group.labels {
        refs.push(hard_pointer(section.value()));
        refs.push(soft_pointer(view.value()));
    }
    let strings = vec![
        "AeccImpSectionGradeBreakLabeling".to_string(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ];
    // The record, through the shared lossless writer — the label-less
    // form stores no labels (`BL 0`), the stored-label form the keyed
    // nodes the app-saved stages prove: each label's node is the head
    // `(0, 1, 0x3002)` with the long key and the byte key in the ids
    // and the byte key's value stored first (the LB34c3 create's added
    // group `0x26B6` decodes so, field for field with the model's
    // pre-existing `0x268C`).
    let record = LabelGroupRecord {
        tag: 0b01_0010,
        tag_bits: None,
        guid: group.guid,
        word: 0x00FF_FFFF,
        bits: 0b010,
        form_byte: None,
        class_word: 0x1002_5F04,
        labels: group
            .labels
            .iter()
            .map(|l| LabelGroupLabel {
                node: LabelNode {
                    keys: vec![
                        (LABEL_BYTE_KEY, KeyValue::Byte(l.unknown_byte)),
                        (LABEL_LONG_KEY, KeyValue::Long(l.unknown_long)),
                    ],
                    head: (0, 1, 0x3002),
                    ids: vec![LABEL_LONG_KEY, LABEL_BYTE_KEY],
                    nested: Vec::new(),
                },
                overrides: Vec::new(),
            })
            .collect(),
        settings: LabelGroupSettings {
            keys: vec![(group.style_key, KeyValue::None)],
            words: group.words,
            doubles: group.doubles,
            stagger: group.stagger,
        },
        residual: group.run.clone(),
        residual_bits: group.run_bits,
        close: false,
    };
    put_entity(
        doc,
        "AECC_SECTION_GRADEBREAK_LABEL_GROUP",
        common,
        |w| crate::classes::aec::civil::labels::write_record(w, &record),
        Body { refs, strings },
    )?;
    Ok(handle)
}

/// The dxf name of the entity at `handle`, when it is an Arch entity.
pub(super) fn aec_of(doc: &CadDocument, handle: Handle) -> Option<String> {
    match doc.get_entity(handle) {
        Some(crate::entities::EntityType::Extended(e)) => match &e.data {
            crate::entities::ExtendedEntityData::Civil(a) => Some(a.dxf_name.clone()),
            _ => None,
        },
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::{
        add_alignment, add_sample_line, add_sample_line_group, add_section_view, add_sections,
        add_tin_surface,
    };
    use crate::classes::aec::civil::bits::Bits;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2, Vector3};

    /// The corpus's recorded form (a group the reader of a corpus
    /// drawing reads back field for field).
    fn corpus_group() -> SectionGradeBreakGroup {
        SectionGradeBreakGroup {
            style_key: 0x0F00_B451,
            words: (69, 1),
            doubles: [0.0, 5.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            labels: Vec::new(),
            guid: [0; 16],
            run: vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x20],
            run_bits: 61,
        }
    }

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    /// A drawing with one section view of one sampled line: the
    /// alignment, the group, the line, the surface, the section, the
    /// view — and their handles.
    fn with_view(tag: &str) -> (CadDocument, Handle, Handle) {
        let v = Vector2::new;
        let mut doc = drawing();
        let al = add_alignment(&mut doc, &format!("AL-{tag}"), &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        let g = add_sample_line_group(&mut doc, al, &format!("SLG-{tag}"), None).unwrap();
        let line = add_sample_line(&mut doc, g, &format!("SL-{tag}"), 20.0, 10.0, 10.0, None).unwrap();
        let p = |x: f64, y: f64| Vector3::new(x, y, 10.0);
        let surface = add_tin_surface(&mut doc, &format!("S-{tag}"), &[p(-10.0, -40.0), p(110.0, -40.0), p(110.0, 40.0)], None).unwrap();
        let sections = add_sections(&mut doc, g, surface).unwrap();
        let view = add_section_view(&mut doc, line, &format!("SV-{tag}"), v(500.0, 0.0), None).unwrap();
        (doc, sections[0], view)
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_gradebreak_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn entity(doc: &CadDocument, h: Handle) -> crate::classes::ToolsetEntity {
        match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(e)) => match &e.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    #[test]
    fn the_create_form_round_trips_by_its_fields() {
        let (mut doc, section, view) = with_view("RT");
        let group = corpus_group();
        let style = Handle::new(0x1999);
        let h = add_section_grade_break_label_group(&mut doc, view, section, style, None, &group).unwrap();
        assert_eq!(entity(&doc, h).dxf_name, "AECC_SECTION_GRADEBREAK_LABEL_GROUP");
        // The references: soft 0, soft 0, the section (soft), the style
        // (hard), the view (soft — the svgrade captures' form).
        let refs: Vec<(u64, u8)> = entity(&doc, h).typed_handles().iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(refs, vec![(0, 4), (0, 4), (section.value(), 4), (style.value(), 5), (view.value(), 4)]);
        // The class text, then four empty texts.
        assert_eq!(entity(&doc, h).decode().strings[0], "AeccImpSectionGradeBreakLabeling");
        // It survives a file round trip and reads back by its fields.
        let back = roundtrip(&doc, "fields");
        let g = entity(&back, h).section_grade_break_group().expect("the written group reads back");
        assert_eq!(g, group);
        // And the record re-encodes bit for bit (the update writers'
        // qualification holds for the create form too).
        let data = entity(&back, h).raw_dwg_data.clone().unwrap_or_default();
        let (record, start, end) = entity(&back, h).label_group_record_at().expect("the record decodes");
        let out = record.encoded();
        assert!((0..end - start).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1));
    }

    /// The app-saved stages' stored-label form (the labelcap1 LB34c3
    /// create's group `0x268C`/`0x26B6` fields): five stored labels over
    /// the stage doubles — the weeding 100.0 where the corpus's
    /// label-less groups carry 5.0 — and the stages' class run.
    fn stored_group() -> SectionGradeBreakGroup {
        SectionGradeBreakGroup {
            style_key: 0x0F00_B451,
            words: (69, 1),
            doubles: [0.0, 100.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            labels: vec![5, 9, 10, 5, 0]
                .into_iter()
                .map(|long| crate::classes::aec::civil::SectionGradeBreakLabel { unknown_long: long, unknown_byte: 0 })
                .collect(),
            guid: [0; 16],
            run: vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x20],
            run_bits: 61,
        }
    }

    #[test]
    fn the_stored_label_form_round_trips_by_its_fields() {
        let (mut doc, section, view) = with_view("STORED");
        let group = stored_group();
        let style = Handle::new(0x1999);
        let h = add_section_grade_break_label_group(&mut doc, view, section, style, None, &group).unwrap();
        // The references: the head's five slots, then per stored label
        // its own (section hard, view soft) pair — five labels, five
        // pairs, fifteen slots (the LB34c3 create's added group).
        let refs: Vec<(u64, u8)> = entity(&doc, h).typed_handles().iter().map(|r| (r.0, r.1)).collect();
        let mut want = vec![
            (0, 4),
            (0, 4),
            (section.value(), 4),
            (style.value(), 5),
            (view.value(), 4),
        ];
        for _ in &group.labels {
            want.push((section.value(), 5));
            want.push((view.value(), 4));
        }
        assert_eq!(refs, want);
        // It survives a file round trip and reads back by its fields.
        let back = roundtrip(&doc, "stored");
        let g = entity(&back, h).section_grade_break_group().expect("the written group reads back");
        assert_eq!(g, group);
        // And the record re-encodes bit for bit.
        let data = entity(&back, h).raw_dwg_data.clone().unwrap_or_default();
        let (record, start, end) = entity(&back, h).label_group_record_at().expect("the record decodes");
        let out = record.encoded();
        assert!((0..end - start).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1));
    }

    #[test]
    fn unwritable_groups_are_refused_by_name() {
        let (mut doc, section, view) = with_view("REFUSE");
        let group = corpus_group();
        let style = Handle::new(0x1999);
        // The view must be a section view.
        add_section_grade_break_label_group(&mut doc, section, section, style, None, &group).unwrap_err();
        // The section must be a section.
        add_section_grade_break_label_group(&mut doc, view, view, style, None, &group).unwrap_err();
        // The style key must be a reference key.
        let wrong_key = SectionGradeBreakGroup { style_key: 0x0101_5013, ..corpus_group() };
        add_section_grade_break_label_group(&mut doc, view, section, style, None, &wrong_key).unwrap_err();
        // A non-finite settings double is refused.
        let nan = SectionGradeBreakGroup { doubles: [0.0, f64::NAN, 1.0 / 12.0, 1.0 / 6.0], ..corpus_group() };
        add_section_grade_break_label_group(&mut doc, view, section, style, None, &nan).unwrap_err();
        // A run that is not in the reader's own byte form is refused:
        // the wrong byte count, then bits past run_bits.
        let short = SectionGradeBreakGroup { run: group.run[..7].to_vec(), ..corpus_group() };
        add_section_grade_break_label_group(&mut doc, view, section, style, None, &short).unwrap_err();
        let padded = SectionGradeBreakGroup {
            run: vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x21],
            ..corpus_group()
        };
        add_section_grade_break_label_group(&mut doc, view, section, style, None, &padded).unwrap_err();
        // An unknown layer is refused.
        add_section_grade_break_label_group(&mut doc, view, section, style, Some("NO-SUCH"), &group).unwrap_err();
        // Nothing was written.
        assert_eq!(
            doc.entities()
                .filter(|e| matches!(e, crate::entities::EntityType::Extended(x) if matches!(&x.data, crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_SECTION_GRADEBREAK_LABEL_GROUP")))
                .count(),
            0
        );
    }

    /// The corpus's groups, rebuilt in a drawing of this crate, come
    /// back bit for bit: the class body of every written record equals
    /// the source record's class body, residual bytes included. (The
    /// class body holds no handles, so the written records' references
    /// — this drawing's section and view instead of the records' own —
    /// do not enter the compare.)
    #[test]
    fn the_drawing_groups_rebuild_bit_for_bit() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else {
            return;
        };
        let path = std::path::Path::new(&dir).join("Sections-Grade-Label.dwg");
        if !path.exists() {
            return;
        }
        let oracle = DwgReader::from_file(&path).unwrap().read().unwrap();
        let mut groups = Vec::new();
        for e in oracle.entities() {
            if let crate::entities::EntityType::Extended(x) = e {
                if let crate::entities::ExtendedEntityData::Civil(a) = &x.data {
                    if a.dxf_name == "AECC_SECTION_GRADEBREAK_LABEL_GROUP" {
                        let g = a.section_grade_break_group().expect("an oracle group decodes");
                        let (raw, start, end) = main_stream(a);
                        groups.push((g, raw.to_vec(), start, end));
                    }
                }
            }
        }
        assert_eq!(groups.len(), 53);
        let (mut doc, section, view) = with_view("ORACLE");
        let style = Handle::new(0x1999);
        for (g, _, _, _) in &groups {
            add_section_grade_break_label_group(&mut doc, view, section, style, None, g).unwrap();
        }
        let back = roundtrip(&doc, "oracle");
        let mut written = Vec::new();
        for e in back.entities() {
            if let crate::entities::EntityType::Extended(x) = e {
                if let crate::entities::ExtendedEntityData::Civil(a) = &x.data {
                    if a.dxf_name == "AECC_SECTION_GRADEBREAK_LABEL_GROUP" {
                        let (raw, start, end) = main_stream(a);
                        written.push((raw.to_vec(), start, end));
                    }
                }
            }
        }
        assert_eq!(written.len(), 53);
        for (n, ((_, oraw, ostart, oend), (raw, start, end))) in groups.iter().zip(&written).enumerate() {
            let mut a = Bits::new(oraw, *ostart, *oend);
            let mut b = Bits::new(raw, *start, *end);
            assert_eq!(a.remaining(), b.remaining(), "bit length of rebuilt group {n}");
            let mut byte = 0;
            while a.remaining() >= 8 {
                let (x, y) = (a.raw_short_byte(), b.raw_short_byte());
                assert_eq!(x, y, "rebuilt group {n} differs at byte {byte}");
                byte += 1;
            }
            // The records end on a partial byte; its bits compare too.
            let last = a.remaining();
            assert_eq!(last, b.remaining(), "final bits of rebuilt group {n}");
            assert_eq!(a.bits_value(last), b.bits_value(last), "a rebuilt group's final bits");
        }
    }

    /// The record's class body bit range of an arch entity (the crate's
    /// private accessor, mirrored for the test).
    fn main_stream(a: &crate::classes::ToolsetEntity) -> (&[u8], usize, usize) {
        let reader = crate::classes::aec::decode::open_entity(a).unwrap();
        let start = reader.position_in_bits().try_into().unwrap();
        let len: usize = reader.main_remaining_bits().try_into().unwrap();
        (a.raw_dwg_data.as_deref().unwrap(), start, start + len)
    }
}