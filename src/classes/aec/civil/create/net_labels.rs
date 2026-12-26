//! The pipe network's labels, written by their fields.
//!
//! Each writer writes the record the
//! [`net_labels.rs`](super::super::net_labels) reader reads (there for
//! the per-class grammar and the corpus's forms): the shared label
//! grammar's header with the label's 16 residual bytes, the one label
//! over the class's own keys, the settings with the label set's
//! reference key, the class's own run and the `B, BS 0x04BE` close.
//! The parts the label marks, its label style and — a profile label —
//! its profile view are the entity's references:
//!
//! ```text
//! pipe plan:            soft 0, soft 0, the pipe (soft), the style
//!                       (hard), the pipe (hard)
//! structure plan:       soft 0, soft 0, the structure (soft), the
//!                       style (hard), the structure (hard)
//! spanning pipe:        soft 0, soft 0, the pipe (soft), the style
//!                       (hard), the pipe (hard), the pipe again
//!                       (soft), each further member part (soft)
//! pipe profile:         soft 0, soft 0, the part (soft), the style
//!                       (hard), the view (soft), the part (hard),
//!                       soft 0, soft 0, the view (soft)
//! structure profile:    soft 0, soft 0, the part (soft), the style
//!                       (hard), the view (soft), the part (hard),
//!                       soft 0, soft 0, the view (soft)
//! ```
//!
//! The structure profile label's entity references are the pipe
//! profile label's (the application's own created record
//! `AECC_STRUCTURE_PROFILE_LABEL` carries the same nine-slot list —
//! the part a profile network part, the view a profile view); only
//! the application's create call takes its arguments the other way
//! round (`StructureProfileLabel.Create(viewId, partId)` — the view
//! FIRST, the application's 2027 page's recorded order), while this
//! crate's writer takes the part first, as every other label writer
//! here does.
//!
//! A label the reader refuses is not writable: the typed fields cannot
//! hold a second or nested label, a key beyond the class's own keys,
//! or a settings key block beyond the one reference key, and the
//! writer leaves such a label as a gap. The label node's ids list is
//! written as the typed label read it (`item_id_listed` — the
//! application's created pipe-shaped records list the part-item id's
//! key beside the anchor's; the corpus's records do not).

use super::support::*;
use crate::classes::aec::civil::net_labels::NetworkLabelKind;
use crate::classes::aec::civil::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode, NetworkPartLabel};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
use crate::types::Handle;
use crate::CadDocument;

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

/// The class table names and record texts of the five classes: the
/// entity's dxf name, its class text (`AeccImp*Label`) and how many
/// empty texts follow (four for the pipe plan, structure plan and
/// spanning pipe labels, five for the pipe profile and structure
/// profile labels — the corpus's and the application's created
/// records' forms; the structure profile's class text read from the
/// application's own created record).
fn class_of(kind: NetworkLabelKind) -> (&'static str, &'static str, usize) {
    match kind {
        NetworkLabelKind::Pipe => ("AECC_PIPE_LABEL", "AeccImpPipeLabel", 4),
        NetworkLabelKind::Structure => ("AECC_STRUCTURE_LABEL", "AeccImpStructureLabel", 4),
        NetworkLabelKind::PipeProfile => ("AECC_PIPE_PROFILE_LABEL", "AeccImpPipeProfileLabel", 5),
        NetworkLabelKind::StructureProfile => ("AECC_STRUCTURE_PROFILE_LABEL", "AeccImpStructureProfileLabel", 5),
        NetworkLabelKind::SpanningPipe => ("AECC_SPANNING_PIPE_LABEL", "AeccImpSpanningPipeLabel", 4),
    }
}

/// Writes a label of `kind` marking `part` (the class's own part: a
/// pipe, a structure, a profiled network part) with `extra` (the
/// further references a spanning pipe label's member parts and a pipe
/// profile label's profile view carry), on `layer` (the drawing's
/// default when `None`).
///
/// Refused, by name: a `part` (or member, or view) that is not the
/// class's own entity class, a style key that is not a reference key
/// (`0x0F..` — the reader reads the settings' one reference key only),
/// a non-finite settings double or anchor, an anchor ratio outside
/// [0, 1] (the part's length fraction), a pipe-shaped label without
/// its part-item id, a non-finite item id key form the reader does not
/// read (a value the record's key grammar does not carry is not
/// writable), and a class run that is not in the reader's own byte
/// form (a length other than `run_bits.div_ceil(8)` bytes, or padding
/// bits in the last byte — a run the reader would read back as
/// different bytes).
fn add(
    doc: &mut CadDocument,
    kind: NetworkLabelKind,
    part: Handle,
    extra: &[Handle],
    style: Handle,
    layer: Option<&str>,
    label: &NetworkPartLabel,
) -> Result<Handle, DxfError> {
    let (dxf, class_text, empties) = class_of(kind);
    let is_part = |doc: &CadDocument, h: Handle, want: &[&str]| {
        aec_of(doc, h).is_some_and(|name| want.contains(&name.as_str()))
    };
    let (part_classes, _): (&[&str], ()) = match kind {
        NetworkLabelKind::Pipe | NetworkLabelKind::SpanningPipe => (&["AECC_PIPE"], ()),
        NetworkLabelKind::Structure => (&["AECC_STRUCTURE"], ()),
        NetworkLabelKind::PipeProfile | NetworkLabelKind::StructureProfile => {
            (&["AECC_GRAPH_PROFILE_NETWORK_PART"], ())
        }
    };
    if !is_part(doc, part, part_classes) {
        return Err(invalid("the label's part is not the class's own entity class"));
    }
    if matches!(kind, NetworkLabelKind::SpanningPipe) {
        for member in extra {
            if !is_part(doc, *member, &["AECC_PIPE", "AECC_STRUCTURE"]) {
                return Err(invalid("a spanning label's member is not a network part"));
            }
        }
    }
    if matches!(
        kind,
        NetworkLabelKind::PipeProfile | NetworkLabelKind::StructureProfile
    ) {
        let is_view = is_part(doc, *extra.first().ok_or_else(|| invalid("a profile label needs its profile view"))?, &["AECC_PROFILE_VIEW"]);
        if !is_view {
            return Err(invalid("a profile label's view is not an AECC_PROFILE_VIEW"));
        }
    }
    if label.style_key >> 24 != 0x0F {
        return Err(invalid("the label set's key is not a reference key (0x0F..)"));
    }
    if label.doubles.iter().any(|d| !d.is_finite())
        || !label.anchor_ratio.is_finite()
        || !(0.0..=1.0).contains(&label.anchor_ratio)
        || label.structure_anchor.is_some_and(|p| p.iter().any(|v| !v.is_finite()))
    {
        return Err(invalid("a settings double or the anchor is not finite, or the anchor ratio is not a fraction of the part"));
    }
    // The per-class key presence the reader reads (see
    // `net_labels::of_record`): the pipe-shaped classes carry the
    // part-item id key and neither the structure anchor nor the view
    // flag; the structure-shaped classes carry no item id key — the
    // part is the entity's reference only — and the structure-relative
    // anchor, the profile classes beside the view flag.
    let (wants_item_id, wants_anchor, wants_view_flag) = match kind {
        NetworkLabelKind::Pipe | NetworkLabelKind::SpanningPipe => (true, false, false),
        NetworkLabelKind::Structure => (false, true, false),
        NetworkLabelKind::PipeProfile => (true, false, true),
        NetworkLabelKind::StructureProfile => (false, true, true),
    };
    if (wants_item_id != label.item_id.is_some())
        || (wants_anchor != label.structure_anchor.is_some())
        || (wants_view_flag != label.view_flag.is_some())
    {
        return Err(invalid(
            "the label's keys are not the class's own set (a form the reader does not read)",
        ));
    }
    let bytes = label.run_bits.div_ceil(8);
    if label.run.len() != bytes {
        return Err(invalid(
            "the class run's bytes are not the reader's form (run.len() != run_bits.div_ceil(8))",
        ));
    }
    if let (Some(last), rem) = (label.run.last(), label.run_bits % 8) {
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
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let mut refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(part.value()),
        hard_pointer(style.value()),
    ];
    match kind {
        NetworkLabelKind::Pipe | NetworkLabelKind::Structure => {
            refs.push(hard_pointer(part.value()));
        }
        NetworkLabelKind::SpanningPipe => {
            refs.push(hard_pointer(part.value()));
            // The anchor names itself again as the record's first soft
            // member (the application's own created `1B78` and the
            // corpus's `0x106B`: the soft members are the anchor, then
            // each further member part).
            refs.push(soft_pointer(part.value()));
            refs.extend(extra.iter().map(|m| soft_pointer(m.value())));
        }
        NetworkLabelKind::PipeProfile | NetworkLabelKind::StructureProfile => {
            let view = *extra.first().ok_or_else(|| invalid("a profile label needs its profile view"))?;
            refs.push(soft_pointer(view.value()));
            refs.push(hard_pointer(part.value()));
            refs.push(soft_pointer(0));
            refs.push(soft_pointer(0));
            refs.push(soft_pointer(view.value()));
        }
    }
    let strings: Vec<String> = std::iter::once(class_text.to_string())
        .chain(std::iter::repeat_n(String::new(), empties))
        .collect();
    let handle = common.handle;
    put_entity(doc, dxf, common, |w| put_record(w, kind, label), Body { refs, strings })?;
    Ok(handle)
}

/// Writes a pipe plan label marking `pipe` (the `AECC_PIPE` the label
/// names soft and hard) with `style` (the label's label style, the
/// record's hard reference), on `layer` (the drawing's default when
/// `None`). See [`add`] for the refusals.
pub fn add_pipe_label(
    doc: &mut CadDocument,
    pipe: Handle,
    style: Handle,
    layer: Option<&str>,
    label: &NetworkPartLabel,
) -> Result<Handle, DxfError> {
    add(doc, NetworkLabelKind::Pipe, pipe, &[], style, layer, label)
}

/// Writes a structure plan label marking `structure` (the
/// `AECC_STRUCTURE` the label names soft and hard) with `style` (the
/// label's label style, the record's hard reference), on `layer` (the
/// drawing's default when `None`). See [`add`] for the refusals.
pub fn add_structure_label(
    doc: &mut CadDocument,
    structure: Handle,
    style: Handle,
    layer: Option<&str>,
    label: &NetworkPartLabel,
) -> Result<Handle, DxfError> {
    add(doc, NetworkLabelKind::Structure, structure, &[], style, layer, label)
}

/// Writes a spanning pipe label over `pipe` (the `AECC_PIPE` the
/// spanning label names soft, hard, and again soft as the first of the
/// record's soft members) and its `members` (the further pipes, and
/// the structure they span into, the record's soft references after
/// the anchor's) with `style` (the label's label style, the record's
/// hard reference), on `layer` (the drawing's default when `None`).
/// See [`add`] for the refusals.
pub fn add_spanning_pipe_label(
    doc: &mut CadDocument,
    pipe: Handle,
    members: &[Handle],
    style: Handle,
    layer: Option<&str>,
    label: &NetworkPartLabel,
) -> Result<Handle, DxfError> {
    add(doc, NetworkLabelKind::SpanningPipe, pipe, members, style, layer, label)
}

/// Writes a pipe profile label over `part` (the
/// `AECC_GRAPH_PROFILE_NETWORK_PART` the label names soft and hard)
/// shown in `view` (the `AECC_PROFILE_VIEW` the label reads, the
/// record's soft reference) with `style` (the label's label style, the
/// record's hard reference), on `layer` (the drawing's default when
/// `None`). See [`add`] for the refusals.
pub fn add_pipe_profile_label(
    doc: &mut CadDocument,
    part: Handle,
    view: Handle,
    style: Handle,
    layer: Option<&str>,
    label: &NetworkPartLabel,
) -> Result<Handle, DxfError> {
    add(doc, NetworkLabelKind::PipeProfile, part, &[view], style, layer, label)
}

/// Writes a structure profile label over `part` (the
/// `AECC_GRAPH_PROFILE_NETWORK_PART` the label names soft and hard)
/// shown in `view` (the `AECC_PROFILE_VIEW` the label reads, the
/// record's soft reference) with `style` (the label's label style, the
/// record's hard reference), on `layer` (the drawing's default when
/// `None`). See [`add`] for the refusals.
///
/// The arguments are in this crate's order of the sibling writer
/// [`add_pipe_profile_label`]: the part first. The application's own
/// create call is reversed (`StructureProfileLabel.Create(viewId,
/// partId)` — the view first, then the part; the netlabelapis
/// document).
pub fn add_structure_profile_label(
    doc: &mut CadDocument,
    part: Handle,
    view: Handle,
    style: Handle,
    layer: Option<&str>,
    label: &NetworkPartLabel,
) -> Result<Handle, DxfError> {
    add(doc, NetworkLabelKind::StructureProfile, part, &[view], style, layer, label)
}

/// The record's body, by the typed label's fields (see the reader's
/// module docs for the per-class key sets).
fn put_record(w: &mut DwgMergedWriter, kind: NetworkLabelKind, label: &NetworkPartLabel) {
    type Keys = Vec<(u32, crate::classes::aec::civil::KeyValue)>;
    let (keys, head, mut ids): (Keys, (u8, u8, u32), Vec<u32>) = match kind {
        NetworkLabelKind::Pipe | NetworkLabelKind::SpanningPipe => (
            vec![
                (0x0D00_B038, crate::classes::aec::civil::KeyValue::Long(label.item_id.unwrap_or(0))),
                (0x0200_1026, crate::classes::aec::civil::KeyValue::Double(label.anchor_ratio)),
            ],
            (0, 1, 0x5000),
            vec![0x0200_1026],
        ),
        NetworkLabelKind::Structure => (
            vec![
                (0x0900_1055, crate::classes::aec::civil::KeyValue::Vector(label.structure_anchor.unwrap_or([0.0; 3]))),
                (0x0200_1026, crate::classes::aec::civil::KeyValue::Double(label.anchor_ratio)),
            ],
            (0, 1, 0x6000),
            vec![0x0200_1026, 0x0900_1055],
        ),
        NetworkLabelKind::PipeProfile => (
            vec![
                (0x1A00_1063, crate::classes::aec::civil::KeyValue::Byte(label.view_flag.unwrap_or(0))),
                (0x0D00_B038, crate::classes::aec::civil::KeyValue::Long(label.item_id.unwrap_or(0))),
                (0x0200_1026, crate::classes::aec::civil::KeyValue::Double(label.anchor_ratio)),
            ],
            (0, 1, 0x7000),
            vec![0x0200_1026, 0x1A00_1063],
        ),
        // Typed from the application's own created record (the
        // `appcheck3` stage's 1B77): the structure anchor beside the
        // view flag — no part-item id key, the part is the entity's
        // reference only — under the flag head with its low bit set.
        NetworkLabelKind::StructureProfile => (
            vec![
                (0x1A00_1063, crate::classes::aec::civil::KeyValue::Byte(label.view_flag.unwrap_or(0))),
                (0x0900_1055, crate::classes::aec::civil::KeyValue::Vector(label.structure_anchor.unwrap_or([0.0; 3]))),
                (0x0200_1026, crate::classes::aec::civil::KeyValue::Double(label.anchor_ratio)),
            ],
            (0, 1, 0x7001),
            vec![0x0200_1026, 0x0900_1055, 0x1A00_1063],
        ),
    };
    // The ids list as the typed label read it: the application's
    // created pipe-shaped records list the part-item id's key directly
    // after the anchor's id (the reader's `item_id_listed`; the
    // structure-shaped classes never list it).
    if label.item_id_listed && matches!(kind, NetworkLabelKind::Pipe | NetworkLabelKind::SpanningPipe | NetworkLabelKind::PipeProfile) {
        let at = ids.iter().position(|id| *id == 0x0200_1026).map(|at| at + 1).unwrap_or(ids.len());
        ids.insert(at, 0x0D00_B038);
    }
    let record = LabelGroupRecord {
        tag: 0b01_0010,
        tag_bits: None,
        guid: label.guid,
        word: match kind {
            NetworkLabelKind::Structure | NetworkLabelKind::StructureProfile => 0x00FF_FFFF,
            _ => 0x0800_B174,
        },
        bits: 0b010,
        form_byte: None,
        class_word: 0x1002_5F04,
        labels: vec![LabelGroupLabel { node: LabelNode { keys, head, ids, nested: Vec::new() }, overrides: label.overrides.clone() }],
        settings: LabelGroupSettings {
            keys: vec![(label.style_key, crate::classes::aec::civil::KeyValue::None)],
            words: label.words,
            doubles: label.doubles,
            stagger: label.stagger,
        },
        residual: label.run.clone(),
        residual_bits: label.run_bits,
        close: false,
    };
    crate::classes::aec::civil::labels::write_record(w, &record);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::bits::Bits;
    use crate::classes::aec::civil::{
        add_alignment, add_pipe, add_pipe_network, add_structure,
    };
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector3};

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    /// The corpus's pipe plan label form, as a typed label.
    fn corpus_label() -> NetworkPartLabel {
        NetworkPartLabel {
            kind: NetworkLabelKind::Pipe,
            item_id: Some(0x0800_B174),
            item_id_listed: false,
            anchor_ratio: 0.5,
            structure_anchor: None,
            view_flag: None,
            overrides: Vec::new(),
            style_key: 0x0F00_B43B,
            words: (71, 1),
            doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            guid: [0; 16],
            run: vec![0x08, 0x38, 0xB0, 0x00, 0x02, 0x0E],
            run_bits: 45,
        }
    }

    #[test]
    fn refused_inputs_are_named() {
        let mut doc = drawing();
        let network = add_pipe_network(&mut doc, "N1", None).unwrap();
        let pipe = add_pipe(&mut doc, network, Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 0.0)).unwrap();
        let structure = add_structure(&mut doc, network, Vector3::new(20.0, 0.0, 0.0), 0.0).unwrap();
        let style = Handle::new(0x1999);
        let label = corpus_label();
        // A pipe label on a structure is not the class's part.
        assert!(matches!(
            add_pipe_label(&mut doc, structure, style, None, &label),
            Err(DxfError::Parse(_))
        ));
        // A style key that is not a reference key.
        let bad_style = NetworkPartLabel { style_key: 0x0101_5013, ..label.clone() };
        assert!(matches!(
            add_pipe_label(&mut doc, pipe, style, None, &bad_style),
            Err(DxfError::Parse(_))
        ));
        // An anchor ratio that is not a fraction of the part.
        let bad_ratio = NetworkPartLabel { anchor_ratio: 1.5, ..label.clone() };
        assert!(matches!(
            add_pipe_label(&mut doc, pipe, style, None, &bad_ratio),
            Err(DxfError::Parse(_))
        ));
        // A class run whose bytes are not the reader's form.
        let short = NetworkPartLabel { run: label.run[..5].to_vec(), ..label.clone() };
        assert!(matches!(
            add_pipe_label(&mut doc, pipe, style, None, &short),
            Err(DxfError::Parse(_))
        ));
        // A run whose last byte carries bits past run_bits.
        let padded = NetworkPartLabel { run: vec![0xFF, 0xFF], run_bits: 12, ..label.clone() };
        assert!(matches!(
            add_pipe_label(&mut doc, pipe, style, None, &padded),
            Err(DxfError::Parse(_))
        ));
        // A pipe-shaped label without its part-item id key.
        let no_id = NetworkPartLabel { item_id: None, ..label.clone() };
        assert!(matches!(
            add_pipe_label(&mut doc, pipe, style, None, &no_id),
            Err(DxfError::Parse(_))
        ));
        // A structure label on a pipe is not the class's part either.
        let structure_label = NetworkPartLabel {
            kind: NetworkLabelKind::Structure,
            structure_anchor: Some([0.0; 3]),
            anchor_ratio: 0.0,
            style_key: 0x0F00_B43C,
            words: (77, 1),
            ..label.clone()
        };
        assert!(matches!(
            add_structure_label(&mut doc, pipe, style, None, &structure_label),
            Err(DxfError::Parse(_))
        ));
        // A spanning label's member that is not a network part.
        assert!(matches!(
            add_spanning_pipe_label(&mut doc, pipe, &[style], style, None, &label),
            Err(DxfError::Parse(_))
        ));
        // An unknown layer.
        assert!(matches!(
            add_pipe_label(&mut doc, pipe, style, Some("NOPE"), &label),
            Err(DxfError::Parse(_))
        ));
    }

    /// The record's class body bit range of an arch entity.
    fn main_stream(a: &crate::classes::ToolsetEntity) -> (&[u8], usize, usize) {
        let reader = crate::classes::aec::decode::open_entity(a).unwrap();
        let start = reader.position_in_bits().try_into().unwrap();
        let len: usize = reader.main_remaining_bits().try_into().unwrap();
        (a.raw_dwg_data.as_deref().unwrap(), start, start + len)
    }

    /// The corpus's records, rebuilt in a drawing of this crate, come
    /// back bit for bit: the class body of every written record equals
    /// the source record's class body, residual run included. (The
    /// class body holds no handles, so the written records' references
    /// — this drawing's parts instead of the records' own — do not
    /// enter the compare.)
    #[test]
    fn the_corpus_labels_rebuild_bit_for_bit() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let mut sources: Vec<(String, NetworkLabelKind, NetworkPartLabel, Vec<u8>, usize, usize)> = Vec::new();
        for file in ["Pipe Networks-3B.dwg", "Pipe Networks-3C.dwg"] {
            let path = std::path::Path::new(&dir).join(file);
            if !path.exists() {
                return;
            }
            let doc = DwgReader::from_file(&path).unwrap().read().unwrap();
            for e in doc.entities() {
                let crate::entities::EntityType::Extended(x) = e else { continue };
                let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
                let Some(kind) = NetworkLabelKind::of_dxf_name(&a.dxf_name) else { continue };
                let label = a.network_part_label().unwrap_or_else(|| panic!("{file} {} decodes", a.dxf_name));
                let (raw, start, end) = main_stream(a);
                sources.push((file.to_string(), kind, label, raw.to_vec(), start, end));
            }
        }
        assert_eq!(sources.len(), 52);
        // The scratch drawing carries the parts the labels name (the
        // corpus's class bodies hold no handles, so the rebuilt
        // records' own references do not enter the compare).
        let mut doc = drawing();
        let network = add_pipe_network(&mut doc, "N1", None).unwrap();
        let pipe1 = add_pipe(&mut doc, network, Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 0.0)).unwrap();
        let pipe2 = add_pipe(&mut doc, network, Vector3::new(10.0, 0.0, 0.0), Vector3::new(20.0, 0.0, 0.0)).unwrap();
        let structure = add_structure(&mut doc, network, Vector3::new(20.0, 0.0, 0.0), 0.0).unwrap();
        // A drawn network part in a profile view for the pipe profile
        // labels (the crate's own created forms of both).
        let alignment = add_alignment(&mut doc, "AL", &[crate::types::Vector2::new(0.0, 0.0), crate::types::Vector2::new(100.0, 0.0)], None).unwrap();
        super::super::profile::add_profile(&mut doc, alignment, "PF", &[crate::types::Vector2::new(0.0, 100.0), crate::types::Vector2::new(100.0, 100.0)], &[], None).unwrap();
        let view = super::super::profile_view::add_profile_view(&mut doc, alignment, "PV", crate::types::Vector2::new(500.0, 0.0), None).unwrap();
        let part_common = EntityCommon {
            handle: doc.allocate_handle(),
            owner_handle: doc.header.model_space_block_handle,
            ..EntityCommon::default()
        };
        let drawn = super::super::profile_view::write_drawn_part(&mut doc, part_common, pipe1.value()).unwrap();
        let style = Handle::new(0x1999);
        for (n, (file, kind, label, ..)) in sources.iter().enumerate() {
            let written = match kind {
                NetworkLabelKind::Pipe => add_pipe_label(&mut doc, pipe1, style, None, label),
                NetworkLabelKind::Structure => add_structure_label(&mut doc, structure, style, None, label),
                NetworkLabelKind::SpanningPipe => add_spanning_pipe_label(&mut doc, pipe1, &[pipe2, structure], style, None, label),
                NetworkLabelKind::PipeProfile => add_pipe_profile_label(&mut doc, drawn, view, style, None, label),
                // The corpus stores no structure profile records; the
                // class's own create is the crate's
                // `add_structure_profile_label` (Part 2 of the lane).
                NetworkLabelKind::StructureProfile => {
                    panic!("{file} label {n}: no corpus writer for the structure profile label yet")
                }
            };
            written.unwrap_or_else(|e| panic!("{file} label {n}: {e}"));
        }
        // Save, re-read, compare class bodies bit for bit.
        let path = std::env::temp_dir().join(format!("rt_netlabels_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        if let Err(e) = std::fs::remove_file(&path) {
            eprintln!("the round-trip scratch file stayed: {e}");
        }
        let mut written = Vec::new();
        for e in back.entities() {
            let crate::entities::EntityType::Extended(x) = e else { continue };
            let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
            if NetworkLabelKind::of_dxf_name(&a.dxf_name).is_some() {
                let (raw, start, end) = main_stream(a);
                written.push((raw.to_vec(), start, end));
            }
        }
        assert_eq!(written.len(), 52);
        for (n, ((file, _, _, oraw, ostart, oend), (raw, start, end))) in sources.iter().zip(&written).enumerate() {
            let mut a = Bits::new(oraw, *ostart, *oend);
            let mut b = Bits::new(raw, *start, *end);
            assert_eq!(a.remaining(), b.remaining(), "bit length of rebuilt {file} label {n}");
            let mut byte = 0;
            while a.remaining() >= 8 {
                let (x, y) = (a.raw_short_byte(), b.raw_short_byte());
                assert_eq!(x, y, "rebuilt {file} label {n} differs at byte {byte}");
                byte += 1;
            }
            let last = a.remaining();
            assert_eq!(a.bits_value(last), b.bits_value(last), "a rebuilt label's final bits");
        }
        // Every written record reads back through the reader with the
        // typed values it was written from (the read-back rule): the
        // written labels' typed values are the source labels' set.
        let mut used = [false; 52];
        let mut read_back: Vec<NetworkPartLabel> = Vec::new();
        for e in back.entities() {
            let crate::entities::EntityType::Extended(x) = e else { continue };
            let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
            if NetworkLabelKind::of_dxf_name(&a.dxf_name).is_some() {
                read_back.push(a.network_part_label().expect("every written label reads back"));
            }
        }
        assert_eq!(read_back.len(), 52);
        for label in &read_back {
            let at = (0..sources.len()).find(|&i| !used[i] && sources[i].2 == *label);
            assert!(at.is_some(), "a written label equals a source label");
            used[at.unwrap()] = true;
        }
        assert!(used.iter().all(|u| *u), "every source label is rebuilt exactly once");
    }
}
