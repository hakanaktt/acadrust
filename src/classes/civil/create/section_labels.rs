//! The section view's label groups, written by their fields.
//!
//! The records are the ones
//! [`section_labels.rs`](super::super::section_labels) reads (there for
//! the grammar and the captures' forms): the shared label-group
//! grammar — the class header, the labels, the settings with the
//! label set's reference key, the class's own run, closed by
//! `B, BS 0x04BE`. An offset or minor offset group stores one label
//! per labelled offset, a segment group one per labelled link; a
//! corridor point group either stores no labels (the application
//! generates the labels from the corridor's feature points — the
//! section grade break groups' precedent) or one per labelled point.
//! The section, the label style and the section view are the entity's
//! references:
//!
//! ```text
//! references: soft 0, soft 0, the section (soft), the label style
//!   (hard), the section view (soft), then a (section hard, view soft)
//!   pair per stored label — a (subassembly soft, section hard, view
//!   soft) triple for a stored corridor point label, the subassembly
//!   the labelled point's shape belongs to; the minor offset group
//!   ends in one more reference, the offset label group of the same
//!   view (hard)
//! texts: the class text, four empty texts
//! ```
//!
//! The labels' key order is the captures' recorded order (constant
//! across each group's labels for the offset, minor offset and link
//! classes; a stored corridor point label's key order varies label to
//! label in the capture, so the writer writes one recorded order and
//! the typed group does not carry the order). Groups the reader
//! refuses are not writable: the typed fields cannot hold a nested
//! label, an override block or a key block beyond the class's own
//! keys, and the writer leaves such a group as a gap.

use super::support::*;
use crate::classes::civil::labels::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};
use crate::classes::civil::{
    KeyValue, SectionCorridorPointGroup, SectionCorridorPointLabel, SectionLabelSettings, SectionMinorOffsetLabelGroup,
    SectionOffsetLabelGroup, SectionOffsetPosition, SectionSegmentLabelGroup,
};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The offset labels' offset key (`0x0202C012`): the labelled offset.
const OFFSET_KEY: u32 = 0x0202_C012;
/// The offset labels' second double key (`0x0202C10A`).
const EXTRA_DOUBLE_KEY: u32 = 0x0202_C10A;
/// The minor offset labels' second double key (`0x0202C10B`).
const MINOR_DOUBLE_KEY: u32 = 0x0202_C10B;
/// The link labels' position key (`0x0202C10C`).
const POSITION_KEY: u32 = 0x0202_C10C;
/// The link labels' link key (`0x0102C10D`).
const LINK_KEY: u32 = 0x0102_C10D;
/// The byte key every label of the four classes carries (`0x1A02C10F`).
const BYTE_KEY: u32 = 0x1A02_C10F;
/// The first of the two keys the offset labels list whose values they
/// do not store (`0x0302C108`).
const ELEVATION_ID_KEY: u32 = 0x0302_C108;
/// The second of the two (`0x0302C109`).
const GRADE_ID_KEY: u32 = 0x0302_C109;
/// The stored corridor point label's index key (`0x0102C115`).
const POINT_INDEX_KEY: u32 = 0x0102_C115;
/// The first of the three zero long keys (`0x0104A608`).
const POINT_LONG_KEY: u32 = 0x0104_A608;
/// The second of the three zero long keys (`0x0104A609`).
const POINT_LONG_KEY_2: u32 = 0x0104_A609;
/// The third of the three zero long keys (`0x0104A61D`).
const POINT_LONG_KEY_3: u32 = 0x0104_A61D;
/// The zero byte key (`0x0304D216`).
const POINT_BYTE_KEY: u32 = 0x0304_D216;
/// The first of the two keys a stored corridor point label lists whose
/// values it does not store (`0x0404D20A`).
const POINT_NONE_KEY: u32 = 0x0404_D20A;
/// The second of the two (`0x0F04D215` — a reference key).
const POINT_REF_KEY: u32 = 0x0F04_D215;

/// Writes a section view offset label group for `view` (the
/// `AECC_GRAPH_SECTION_VIEW` whose offset labels the group names) over
/// `section` (the `AECC_SECTION` or `AECC_SECTION_CORRIDOR` whose
/// offsets the labels read), naming `style` (the group's label style,
/// the record's hard reference), on `layer` (the drawing's default
/// when `None`).
///
/// Refused, by name: a `view` that is not an `AECC_GRAPH_SECTION_VIEW`,
/// a `section` that is neither an `AECC_SECTION` nor an
/// `AECC_SECTION_CORRIDOR`, a style key that is not a reference key
/// (`0x0F..` — the reader reads the settings' one reference key only),
/// a non-finite settings or label double, an id list that is not the
/// reader's own form, and a class run that is not in the reader's own
/// byte form (a length other than `run_bits.div_ceil(8)` bytes, or
/// padding bits in the last byte — a run the reader would read back as
/// different bytes). A label whose position rides the elevation's or
/// grade's slot (see [`SectionOffsetPosition`]) writes the slot key
/// with its byte — the application's own saved stages' form.
pub fn add_section_offset_label_group(
    doc: &mut CadDocument,
    view: Handle,
    section: Handle,
    style: Handle,
    layer: Option<&str>,
    group: &SectionOffsetLabelGroup,
) -> Result<Handle, DxfError> {
    qualify(doc, view, section, &group.settings, &group.run, group.run_bits)?;
    let mut labels = Vec::new();
    for label in &group.labels {
        if label.ids != [OFFSET_KEY, ELEVATION_ID_KEY, GRADE_ID_KEY, BYTE_KEY] {
            return Err(invalid("an offset label's id list is not the reader's own form"));
        }
        let position_key = match label.position {
            SectionOffsetPosition::Offset(d) => {
                if !d.is_finite() {
                    return Err(invalid("an offset label's double is not finite"));
                }
                (OFFSET_KEY, KeyValue::Double(d))
            }
            SectionOffsetPosition::Elevation(b) => (ELEVATION_ID_KEY, KeyValue::Byte(b)),
            SectionOffsetPosition::Grade(b) => (GRADE_ID_KEY, KeyValue::Byte(b)),
        };
        if !label.unknown_double.is_finite() {
            return Err(invalid("an offset label's double is not finite"));
        }
        labels.push(LabelGroupLabel {
            node: LabelNode {
                keys: vec![
                    position_key,
                    (BYTE_KEY, KeyValue::Byte(label.unknown_byte)),
                    (EXTRA_DOUBLE_KEY, KeyValue::Double(label.unknown_double)),
                ],
                head: (0, 1, 0x3000),
                ids: label.ids.clone(),
                nested: Vec::new(),
            },
            overrides: Vec::new(),
        });
    }
    let record = record_of(&group.settings, labels, &group.guid, &group.run, group.run_bits);
    write_group(
        doc,
        "AECC_SECTION_OFFSET_LABEL_GROUP",
        "AeccImpSectionOffsetLabeling",
        layer,
        per_label_pairs(section, style, view, record.labels.len()),
        record,
    )
}

/// Writes a section view minor offset label group for `view` over
/// `section`, naming `style`, on `layer` (see
/// [`add_section_offset_label_group`]). `offset_group` is the offset
/// label group of the same view the record's handle stream ends in
/// (the reader's trailing reference).
///
/// Refused, by name: the offset label group's refusals (see
/// [`add_section_offset_label_group`]) and an `offset_group` that is
/// not an `AECC_SECTION_OFFSET_LABEL_GROUP`.
pub fn add_section_minor_offset_label_group(
    doc: &mut CadDocument,
    view: Handle,
    section: Handle,
    style: Handle,
    offset_group: Handle,
    layer: Option<&str>,
    group: &SectionMinorOffsetLabelGroup,
) -> Result<Handle, DxfError> {
    qualify(doc, view, section, &group.settings, &group.run, group.run_bits)?;
    if arch_of(doc, offset_group).as_deref() != Some("AECC_SECTION_OFFSET_LABEL_GROUP") {
        return Err(invalid("the minor offset group's offset group is not an AECC_SECTION_OFFSET_LABEL_GROUP"));
    }
    let mut labels = Vec::new();
    for label in &group.labels {
        if label.ids != [OFFSET_KEY, BYTE_KEY] {
            return Err(invalid("a minor offset label's id list is not the reader's own form"));
        }
        if ![label.offset, label.unknown_double, label.unknown_double_2].iter().all(|d| d.is_finite()) {
            return Err(invalid("a minor offset label's double is not finite"));
        }
        labels.push(LabelGroupLabel {
            node: LabelNode {
                keys: vec![
                    (OFFSET_KEY, KeyValue::Double(label.offset)),
                    (MINOR_DOUBLE_KEY, KeyValue::Double(label.unknown_double)),
                    (BYTE_KEY, KeyValue::Byte(label.unknown_byte)),
                    (EXTRA_DOUBLE_KEY, KeyValue::Double(label.unknown_double_2)),
                ],
                head: (0, 1, 0x3000),
                ids: label.ids.clone(),
                nested: Vec::new(),
            },
            overrides: Vec::new(),
        });
    }
    let mut refs = per_label_pairs(section, style, view, labels.len());
    refs.push(hard_pointer(offset_group.value()));
    let record = record_of(&group.settings, labels, &group.guid, &group.run, group.run_bits);
    write_group(
        doc,
        "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP",
        "AeccImpSectionMinorOffsetLabeling",
        layer,
        refs,
        record,
    )
}

/// Writes a section view link label group for `view` over `section`,
/// naming `style`, on `layer` (see
/// [`add_section_offset_label_group`]): one label per labelled link of
/// the section, each with its position fraction and the link's index.
///
/// Refused, by name: the offset label group's refusals (see
/// [`add_section_offset_label_group`]), a link index past `i32::MAX`
/// (the key rides a `BL`) and an id list that is not the reader's own
/// form.
pub fn add_section_segment_label_group(
    doc: &mut CadDocument,
    view: Handle,
    section: Handle,
    style: Handle,
    layer: Option<&str>,
    group: &SectionSegmentLabelGroup,
) -> Result<Handle, DxfError> {
    qualify(doc, view, section, &group.settings, &group.run, group.run_bits)?;
    let mut labels = Vec::new();
    for label in &group.labels {
        if label.ids != [LINK_KEY, BYTE_KEY] {
            return Err(invalid("a link label's id list is not the reader's own form"));
        }
        if !label.position.is_finite() {
            return Err(invalid("a link label's position double is not finite"));
        }
        let Ok(link) = i32::try_from(label.link) else {
            return Err(invalid("a link label's link index is past i32::MAX"));
        };
        labels.push(LabelGroupLabel {
            node: LabelNode {
                keys: vec![
                    (POSITION_KEY, KeyValue::Double(label.position)),
                    (LINK_KEY, KeyValue::Long(link)),
                    (BYTE_KEY, KeyValue::Byte(label.unknown_byte)),
                ],
                head: (0, 1, 0x3001),
                ids: label.ids.clone(),
                nested: Vec::new(),
            },
            overrides: Vec::new(),
        });
    }
    let record = record_of(&group.settings, labels, &group.guid, &group.run, group.run_bits);
    write_group(
        doc,
        "AECC_SECTION_SEGMENT_LABEL_GROUP",
        "AeccImpSectionSegmentLabeling",
        layer,
        per_label_pairs(section, style, view, record.labels.len()),
        record,
    )
}

/// Writes a section view corridor point label group for `view` over
/// `section`, naming `style`, on `layer` (see
/// [`add_section_offset_label_group`]). The group stores either no
/// labels (the application generates them from the corridor's feature
/// points) or one per labelled point; `subassemblies` names, per
/// stored label, the subassembly the labelled point's shape belongs to
/// (the record's per-label reference triple).
///
/// Refused, by name: the offset label group's refusals (see
/// [`add_section_offset_label_group`]), a `subassemblies` count that
/// is not the stored labels' count, a subassembly that is not an
/// `AECC_SUBASSEMBLY` and an id list that is not the reader's own
/// form. The written label's key order is the capture's recorded
/// order; the capture's labels vary label to label in the order, and
/// the typed group does not carry it.
pub fn add_section_corridor_point_group(
    doc: &mut CadDocument,
    view: Handle,
    section: Handle,
    style: Handle,
    layer: Option<&str>,
    group: &SectionCorridorPointGroup,
    subassemblies: &[Handle],
) -> Result<Handle, DxfError> {
    qualify(doc, view, section, &group.settings, &group.run, group.run_bits)?;
    if subassemblies.len() != group.labels.len() {
        return Err(invalid("the subassembly handles are not one per stored corridor point label"));
    }
    for sub in subassemblies {
        if arch_of(doc, *sub).as_deref() != Some("AECC_SUBASSEMBLY") {
            return Err(invalid("a stored label's subassembly is not an AECC_SUBASSEMBLY"));
        }
    }
    let ids: Vec<u32> = [
        POINT_INDEX_KEY,
        POINT_LONG_KEY,
        POINT_LONG_KEY_2,
        POINT_LONG_KEY_3,
        POINT_BYTE_KEY,
        POINT_NONE_KEY,
        POINT_REF_KEY,
        BYTE_KEY,
    ]
    .into();
    let mut labels = Vec::new();
    for label in &group.labels {
        let SectionCorridorPointLabel {
            index,
            unknown_long,
            unknown_long_2,
            unknown_long_3,
            unknown_byte,
            unknown_byte_2,
            ids: label_ids,
        } = label;
        if label_ids != &ids {
            return Err(invalid("a stored corridor point label's id list is not the reader's own form"));
        }
        let Ok(index) = i32::try_from(*index) else {
            return Err(invalid("a stored corridor point label's index is past i32::MAX"));
        };
        let Ok(long) = i32::try_from(*unknown_long) else {
            return Err(invalid("a zero long key is past i32::MAX"));
        };
        let Ok(long_3) = i32::try_from(*unknown_long_3) else {
            return Err(invalid("a zero long key is past i32::MAX"));
        };
        let Ok(long_2) = i32::try_from(*unknown_long_2) else {
            return Err(invalid("a zero long key is past i32::MAX"));
        };
        labels.push(LabelGroupLabel {
            node: LabelNode {
                // The key order of the capture's majority form (29 of
                // 54 stored labels; 25 ride the index and the zero
                // byte key swapped — the typed group carries no order).
                keys: vec![
                    (POINT_LONG_KEY, KeyValue::Long(long)),
                    (POINT_BYTE_KEY, KeyValue::Byte(*unknown_byte)),
                    (POINT_INDEX_KEY, KeyValue::Long(index)),
                    (POINT_NONE_KEY, KeyValue::None),
                    (BYTE_KEY, KeyValue::Byte(*unknown_byte_2)),
                    (POINT_REF_KEY, KeyValue::None),
                    (POINT_LONG_KEY_3, KeyValue::Long(long_3)),
                    (POINT_LONG_KEY_2, KeyValue::Long(long_2)),
                ],
                head: (0, 1, 0x3003),
                ids: ids.clone(),
                nested: Vec::new(),
            },
            overrides: Vec::new(),
        });
    }
    let mut refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(section.value()),
        hard_pointer(style.value()),
        soft_pointer(view.value()),
    ];
    for sub in subassemblies {
        refs.push(soft_pointer(sub.value()));
        refs.push(hard_pointer(section.value()));
        refs.push(soft_pointer(view.value()));
    }
    let record = record_of(&group.settings, labels, &group.guid, &group.run, group.run_bits);
    write_group(
        doc,
        "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP",
        "AeccImpSectionCorridorPointLabeling",
        layer,
        refs,
        record,
    )
}

/// The shared qualification of the four writers (see
/// [`add_section_offset_label_group`]).
fn qualify(
    doc: &CadDocument,
    view: Handle,
    section: Handle,
    settings: &SectionLabelSettings,
    run: &[u8],
    run_bits: usize,
) -> Result<(), DxfError> {
    let is_view = arch_of(doc, view).is_some_and(|name| name == "AECC_GRAPH_SECTION_VIEW");
    if !is_view {
        return Err(invalid("the label group's view is not an AECC_GRAPH_SECTION_VIEW"));
    }
    let is_section = arch_of(doc, section).is_some_and(|name| {
        name == "AECC_SECTION" || name == "AECC_SECTION_CORRIDOR"
    });
    if !is_section {
        return Err(invalid(
            "the label group's section is neither an AECC_SECTION nor an AECC_SECTION_CORRIDOR",
        ));
    }
    if settings.style_key >> 24 != 0x0F {
        return Err(invalid("the label set's key is not a reference key (0x0F..)"));
    }
    if settings.doubles.iter().any(|d| !d.is_finite()) {
        return Err(invalid("a settings double is not finite"));
    }
    let bytes = run_bits.div_ceil(8);
    if run.len() != bytes {
        return Err(invalid(
            "the class run's bytes are not the reader's form (run.len() != run_bits.div_ceil(8))",
        ));
    }
    if let (Some(last), rem) = (run.last(), run_bits % 8) {
        if rem > 0 && last & ((1u8 << (8 - rem)) - 1) != 0 {
            return Err(invalid("the class run's last byte carries bits past run_bits"));
        }
    }
    Ok(())
}

/// The typed group's record over the shared grammar's fields (the
/// header the reader demands: the plain `0b010010` tag, the `0xFFFFFF`
/// word, the `0b010` bits, the `0x10025F04` class word, not closed
/// early; the settings' one reference key).
fn record_of(
    settings: &SectionLabelSettings,
    labels: Vec<LabelGroupLabel>,
    guid: &[u8; 16],
    run: &[u8],
    run_bits: usize,
) -> LabelGroupRecord {
    LabelGroupRecord {
        tag: 0b01_0010,
        tag_bits: None,
        guid: *guid,
        word: 0x00FF_FFFF,
        bits: 0b010,
        form_byte: None,
        class_word: 0x1002_5F04,
        labels,
        settings: LabelGroupSettings {
            keys: vec![(settings.style_key, KeyValue::None)],
            words: settings.words,
            doubles: settings.doubles,
            stagger: settings.stagger,
        },
        residual: run.to_vec(),
        residual_bits: run_bits,
        close: false,
    }
}

/// The leading five references (soft 0, soft 0, the section soft, the
/// style hard, the view soft) plus a (section hard, view soft) pair
/// per stored label.
fn per_label_pairs(section: Handle, style: Handle, view: Handle, labels: usize) -> Vec<Ref> {
    let mut refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(section.value()),
        hard_pointer(style.value()),
        soft_pointer(view.value()),
    ];
    for _ in 0..labels {
        refs.push(hard_pointer(section.value()));
        refs.push(soft_pointer(view.value()));
    }
    refs
}

/// Writes the entity: the layer, the owner, the class text and four
/// empty texts, the record and the references.
fn write_group(
    doc: &mut CadDocument,
    dxf: &str,
    class_text: &str,
    layer: Option<&str>,
    refs: Vec<Ref>,
    record: LabelGroupRecord,
) -> Result<Handle, DxfError> {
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
    let strings = vec![
        class_text.to_string(),
        String::new(),
        String::new(),
        String::new(),
        String::new(),
    ];
    put_entity(
        doc,
        dxf,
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{
        add_alignment, add_assembly, add_pkt_subassembly, add_sample_line, add_sample_line_group, add_section_view,
        add_sections, add_tin_surface,
    };
    use crate::classes::civil::bits::Bits;
    use crate::classes::civil::pkt::{PktSide, PktValue};
    use crate::classes::civil::PktSource;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2, Vector3};

    /// The capture drawing under `SECTIONLABELS_CAP_DIR`, opened.
    fn cap(name: &str) -> Option<CadDocument> {
        let dir = std::env::var_os("SECTIONLABELS_CAP_DIR").map(std::path::PathBuf::from)?;
        Some(DwgReader::from_file(dir.join(name)).unwrap().read().unwrap())
    }

    /// The arch entities of `doc` of one dxf name.
    fn arch_of<'a>(doc: &'a CadDocument, dxf: &str) -> Vec<&'a crate::classes::arch::ArchEntityData> {
        doc.entities()
            .filter_map(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Arch(a) if a.dxf_name == dxf => Some(a),
                    _ => None,
                },
                _ => None,
            })
            .collect()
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
        let path = std::env::temp_dir().join(format!("rt_sectionlabels_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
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

    /// The record's class body bit range of an arch entity (the crate's
    /// private accessor, mirrored for the test).
    fn main_stream(a: &crate::classes::arch::ArchEntityData) -> (&[u8], usize, usize) {
        let reader = crate::classes::arch::decode::open_entity(a).unwrap();
        let start = reader.position_in_bits().try_into().unwrap();
        let len: usize = reader.main_remaining_bits().try_into().unwrap();
        (a.raw_dwg_data.as_deref().unwrap(), start, start + len)
    }

    /// The written record's class body equals the source record's class
    /// body bit for bit (the class body holds no handles, so the
    /// written references — this drawing's section, style and view
    /// instead of the record's own — do not enter the compare).
    fn assert_bit_for_bit(source: &crate::classes::arch::ArchEntityData, written: &crate::classes::arch::ArchEntityData, what: &str) {
        let (oraw, ostart, oend) = main_stream(source);
        let (raw, start, end) = main_stream(written);
        let mut a = Bits::new(oraw, ostart, oend);
        let mut b = Bits::new(raw, start, end);
        assert_eq!(a.remaining(), b.remaining(), "bit length of rebuilt {what}");
        let mut byte = 0;
        while a.remaining() >= 8 {
            let (x, y) = (a.raw_short_byte(), b.raw_short_byte());
            assert_eq!(x, y, "rebuilt {what} differs at byte {byte}");
            byte += 1;
        }
        let last = a.remaining();
        assert_eq!(last, b.remaining(), "final bits of rebuilt {what}");
        assert_eq!(a.bits_value(last), b.bits_value(last), "final bits of rebuilt {what}");
    }

    /// The decoded typed offset group of one capture entity, by the
    /// class's reader (the test's input is the capture's own record,
    /// decoded through the shipped API).
    fn offset_group_of(a: &crate::classes::arch::ArchEntityData) -> SectionOffsetLabelGroup {
        a.section_offset_label_group().expect("the capture's offset group decodes")
    }

    /// The decoded typed corridor point group of one capture entity.
    fn corridor_group_of(a: &crate::classes::arch::ArchEntityData) -> SectionCorridorPointGroup {
        a.section_corridor_point_group().expect("the capture's corridor point group decodes")
    }

    #[test]
    fn the_offset_group_writes_and_rebuilds_bit_for_bit() {
        let Some(cap_doc) = cap("L3_section_labels_done.dwg") else { return };
        let source = arch_of(&cap_doc, "AECC_SECTION_OFFSET_LABEL_GROUP")[0].clone();
        let group = offset_group_of(&source);
        let (mut doc, section, view) = with_view("OFF");
        let style = Handle::new(0x1999);
        let h = add_section_offset_label_group(&mut doc, view, section, style, None, &group).unwrap();
        assert_eq!(entity(&doc, h).dxf_name, "AECC_SECTION_OFFSET_LABEL_GROUP");
        assert_eq!(entity(&doc, h).decode().strings[0], "AeccImpSectionOffsetLabeling");
        // The references: soft 0, soft 0, the section (soft), the style
        // (hard), the view (soft), then a (section hard, view soft)
        // pair per stored label.
        let refs: Vec<(u64, u8)> = entity(&doc, h).typed_handles().iter().map(|r| (r.0, r.1)).collect();
        let mut expected = vec![(0, 4), (0, 4), (section.value(), 4), (style.value(), 5), (view.value(), 4)];
        for _ in 0..group.labels.len() {
            expected.push((section.value(), 5));
            expected.push((view.value(), 4));
        }
        assert_eq!(refs, expected);
        // It survives a file round trip and reads back by its fields.
        let back = roundtrip(&doc, "offset");
        let written = entity(&back, h);
        assert_eq!(written.section_offset_label_group().unwrap(), group);
        // And the record rebuilds the capture's class body bit for bit.
        assert_bit_for_bit(&source, &written, "offset group");
    }

    #[test]
    fn the_minor_offset_group_writes_with_its_offset_group_reference() {
        let Some(cap_doc) = cap("L3_section_labels_done.dwg") else { return };
        let source = arch_of(&cap_doc, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP")[0].clone();
        let group = source.section_minor_offset_label_group().unwrap();
        let (mut doc, section, view) = with_view("MINOR");
        let style = Handle::new(0x1999);
        // The offset group the record's handle stream ends in: the
        // crate's own written offset group of the same view.
        let empty = SectionOffsetLabelGroup {
            settings: group.settings.clone(),
            labels: Vec::new(),
            guid: [0; 16],
            run: vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x20, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00],
            run_bits: 127,
        };
        let offset_group = add_section_offset_label_group(&mut doc, view, section, style, None, &empty).unwrap();
        let h = add_section_minor_offset_label_group(&mut doc, view, section, style, offset_group, None, &group).unwrap();
        assert_eq!(entity(&doc, h).dxf_name, "AECC_SECTION_MINOR_OFFSET_LABEL_GROUP");
        assert_eq!(entity(&doc, h).decode().strings[0], "AeccImpSectionMinorOffsetLabeling");
        // The references: the leading five, a (section hard, view soft)
        // pair per stored label, and the trailing hard reference to the
        // offset group of the same view.
        let refs: Vec<(u64, u8)> = entity(&doc, h).typed_handles().iter().map(|r| (r.0, r.1)).collect();
        let mut expected = vec![(0, 4), (0, 4), (section.value(), 4), (style.value(), 5), (view.value(), 4)];
        for _ in 0..group.labels.len() {
            expected.push((section.value(), 5));
            expected.push((view.value(), 4));
        }
        expected.push((offset_group.value(), 5));
        assert_eq!(refs, expected);
        let back = roundtrip(&doc, "minor");
        let written = entity(&back, h);
        assert_eq!(written.section_minor_offset_label_group().unwrap(), group);
        assert_bit_for_bit(&source, &written, "minor offset group");
    }

    #[test]
    fn the_segment_group_writes_and_rebuilds_bit_for_bit() {
        let Some(cap_doc) = cap("L3_section_labels_done.dwg") else { return };
        let source = arch_of(&cap_doc, "AECC_SECTION_SEGMENT_LABEL_GROUP")[0].clone();
        let group = source.section_segment_label_group().unwrap();
        let (mut doc, section, view) = with_view("SEG");
        let style = Handle::new(0x1999);
        let h = add_section_segment_label_group(&mut doc, view, section, style, None, &group).unwrap();
        assert_eq!(entity(&doc, h).decode().strings[0], "AeccImpSectionSegmentLabeling");
        let refs: Vec<(u64, u8)> = entity(&doc, h).typed_handles().iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(refs.len(), 5 + 2 * group.labels.len(), "the reference slots");
        assert_eq!(refs[2].1, 4, "the section slot is soft");
        assert_eq!(refs[3].1, 5, "the style slot is hard");
        assert_eq!(refs[4].1, 4, "the view slot is soft");
        let back = roundtrip(&doc, "segment");
        let written = entity(&back, h);
        assert_eq!(written.section_segment_label_group().unwrap(), group);
        assert_bit_for_bit(&source, &written, "segment group");
    }

    #[test]
    fn the_empty_corridor_point_group_writes_and_rebuilds_bit_for_bit() {
        // The first capture's corridor point group stores no labels:
        // the application generates them from the corridor's feature
        // points. Its record writes bit for bit.
        let Some(cap_doc) = cap("L3_section_labels_done.dwg") else { return };
        let source = arch_of(&cap_doc, "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP")[0].clone();
        let group = corridor_group_of(&source);
        assert!(group.labels.is_empty(), "the first capture's record stores no labels");
        let (mut doc, section, view) = with_view("CORR");
        let style = Handle::new(0x1999);
        let h = add_section_corridor_point_group(&mut doc, view, section, style, None, &group, &[]).unwrap();
        assert_eq!(entity(&doc, h).decode().strings[0], "AeccImpSectionCorridorPointLabeling");
        let refs: Vec<(u64, u8)> = entity(&doc, h).typed_handles().iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(refs, vec![(0, 4), (0, 4), (section.value(), 4), (style.value(), 5), (view.value(), 4)]);
        let back = roundtrip(&doc, "corr-empty");
        let written = entity(&back, h);
        assert_eq!(written.section_corridor_point_group().unwrap(), group);
        assert_bit_for_bit(&source, &written, "empty corridor point group");
    }

    /// The second capture's stored corridor point labels (54 labels
    /// over the view's corridor section) write and read back by their
    /// fields, one (subassembly soft, section hard, view soft) triple
    /// per label. The record is written from the recorded form, not
    /// rebuilt bit for bit: the capture's labels' key order varies
    /// label to label (two orders, 29 and 25 labels) and the typed
    /// group does not carry the order — the writer writes the
    /// majority form.
    #[test]
    fn the_stored_corridor_point_labels_write_and_read_back() {
        let Some(cap_doc) = cap("L3_section_labels_done2.dwg") else { return };
        let source = arch_of(&cap_doc, "AECC_SECTION_CORRIDOR_POINT_LABEL_GROUP")
            .into_iter()
            .find(|a| a.section_corridor_point_group().is_some_and(|g| !g.labels.is_empty()))
            .cloned()
            .expect("the second capture stores a labelled corridor point group");
        let group = corridor_group_of(&source);
        assert_eq!(group.labels.len(), 54, "the stored labels");
        let (mut doc, section, view) = with_view("CORR54");
        let style = Handle::new(0x1999);
        // Two subassemblies the labels' triples name (the capture's
        // 54 labels name 7, the labelled points' shapes' subassemblies;
        // the proof is the reference slots, not the count).
        let source_pkg = PktSource { library: "[ \"lane.pkt\" ]".into(), path: "lane.pkt".into() };
        let asm = add_assembly(&mut doc, "ASM", Vector3::new(0.0, 0.0, 0.0), None).unwrap();
        let pkt = crate::classes::civil::pkt::tests::lane();
        let wide = [("Width".to_string(), PktValue::Double(4.0)), ("Depth".to_string(), PktValue::Double(0.25)), ("Slope".to_string(), PktValue::Double(-0.03))];
        let sub_a = add_pkt_subassembly(&mut doc, asm, "LaneA", &source_pkg, &pkt, PktSide::Right, &wide, None).unwrap();
        let sub_b = add_pkt_subassembly(&mut doc, asm, "LaneB", &source_pkg, &pkt, PktSide::Left, &[], None).unwrap();
        let subassemblies: Vec<Handle> = group.labels.iter().enumerate().map(|(n, _)| if n % 2 == 0 { sub_a } else { sub_b }).collect();
        let h = add_section_corridor_point_group(&mut doc, view, section, style, None, &group, &subassemblies).unwrap();
        let refs: Vec<(u64, u8)> = entity(&doc, h).typed_handles().iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(refs.len(), 5 + 3 * group.labels.len(), "the reference slots");
        for triple in refs[5..].chunks(3) {
            assert_eq!(triple[0].1, 4, "the subassembly slot is soft");
            assert!(triple[0].0 == sub_a.value() || triple[0].0 == sub_b.value(), "the subassembly");
            assert_eq!(triple[1], (section.value(), 5), "the section slot is hard");
            assert_eq!(triple[2], (view.value(), 4), "the view slot is soft");
        }
        let back = roundtrip(&doc, "corr54");
        let written = entity(&back, h);
        assert_eq!(written.section_corridor_point_group().unwrap(), group);
    }

    #[test]
    fn unwritable_inputs_are_refused_by_name() {
        let (mut doc, section, view) = with_view("REFUSE");
        let style = Handle::new(0x1999);
        let run8 = |bits: usize| {
            let mut run = vec![0u8; bits.div_ceil(8)];
            run[0] = 0b1111_0100;
            run
        };
        let offset_group = SectionOffsetLabelGroup {
            settings: SectionLabelSettings { style_key: 0x0F00_B44F, words: (69, 1), doubles: [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0], stagger: 0 },
            labels: Vec::new(),
            guid: [0; 16],
            run: run8(61),
            run_bits: 61,
        };
        // The view must be a section view.
        add_section_offset_label_group(&mut doc, section, section, style, None, &offset_group).unwrap_err();
        // The section must be a section.
        add_section_offset_label_group(&mut doc, view, view, style, None, &offset_group).unwrap_err();
        // The style key must be a reference key.
        let wrong_key = SectionOffsetLabelGroup { settings: SectionLabelSettings { style_key: 0x0101_5013, ..offset_group.settings.clone() }, ..offset_group.clone() };
        add_section_offset_label_group(&mut doc, view, section, style, None, &wrong_key).unwrap_err();
        // A non-finite settings double is refused.
        let nan = SectionOffsetLabelGroup { settings: SectionLabelSettings { doubles: [0.125, f64::NAN, 1.0 / 12.0, 1.0 / 6.0], ..offset_group.settings.clone() }, ..offset_group.clone() };
        add_section_offset_label_group(&mut doc, view, section, style, None, &nan).unwrap_err();
        // A run that is not in the reader's own byte form is refused:
        // the wrong byte count, then bits past run_bits.
        let short = SectionOffsetLabelGroup { run: offset_group.run[..7].to_vec(), ..offset_group.clone() };
        add_section_offset_label_group(&mut doc, view, section, style, None, &short).unwrap_err();
        let mut padded_run = offset_group.run.clone();
        padded_run[7] = 0x01;
        let padded = SectionOffsetLabelGroup { run: padded_run, ..offset_group.clone() };
        add_section_offset_label_group(&mut doc, view, section, style, None, &padded).unwrap_err();
        // An unknown layer is refused.
        add_section_offset_label_group(&mut doc, view, section, style, Some("NO-SUCH"), &offset_group).unwrap_err();
        // The minor offset group's offset group must be an offset group.
        let minor_group = SectionMinorOffsetLabelGroup {
            settings: SectionLabelSettings { style_key: 0x0F00_B450, ..offset_group.settings.clone() },
            labels: Vec::new(),
            guid: [0; 16],
            run: run8(127),
            run_bits: 127,
        };
        add_section_minor_offset_label_group(&mut doc, view, section, style, section, None, &minor_group).unwrap_err();
        // The corridor point group's subassemblies must be one per
        // stored label, and each an AECC_SUBASSEMBLY.
        let corridor_group = SectionCorridorPointGroup {
            settings: SectionLabelSettings { style_key: 0x0F00_B599, ..offset_group.settings.clone() },
            labels: vec![SectionCorridorPointLabel {
                index: 0,
                unknown_long: 0,
                unknown_long_2: 0,
                unknown_long_3: 0,
                unknown_byte: 0,
                unknown_byte_2: 0,
                ids: [0x0102_C115, 0x0104_A608, 0x0104_A609, 0x0104_A61D, 0x0304_D216, 0x0404_D20A, 0x0F04_D215, 0x1A02_C10F].into(),
            }],
            guid: [0; 16],
            run: run8(61),
            run_bits: 61,
        };
        add_section_corridor_point_group(&mut doc, view, section, style, None, &corridor_group, &[]).unwrap_err();
        add_section_corridor_point_group(&mut doc, view, section, style, None, &corridor_group, &[section]).unwrap_err();
        // Nothing was written.
        assert_eq!(
            doc.entities()
                .filter(|e| matches!(e, crate::entities::EntityType::Extended(x) if matches!(&x.data, crate::entities::ExtendedEntityData::Arch(a) if a.dxf_name.ends_with("LABEL_GROUP"))))
                .count(),
            0
        );
    }
}
