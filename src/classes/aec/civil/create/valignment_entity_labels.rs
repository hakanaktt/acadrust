//! A standalone profile line or PVI label group, written from its fields.
//!
//! The line and PVI label groups (`AECC_VALIGNMENT_LINE_LABEL_GROUP`,
//! `AECC_VALIGNMENT_PVI_LABEL_GROUP`) are the vertical profile's keyed
//! label records for its tangents and grade breaks: a line group carries
//! one label per tangent, a PVI group labels the profile's start and end
//! PVIs (its first and last tangent) and, where recorded, the intermediate
//! grade breaks — a PVI label names the tangents on both sides of its
//! grade break (`label_entity_refs`). The record form is the station
//! groups' keyed-label grammar (see [`super::valignment_station_labels`]
//! and `super::super::labels`):
//!
//! ```text
//! header (the shared class header: 80, 0, 80, 80, 0, 0x10025F04, tag,
//!         16 bytes, 80, 80, 0x04BE0000, 0x00FFFFFF, 010)
//! BL n          (n keyed labels)
//! settings      (the label set's reference keys, two words, four
//!                doubles, the stagger)
//! class run     (the class's cached bits, carried verbatim — see
//!                [`ClassRun`])
//! B, BS 0x04BE  (close)
//! references: soft 0, soft 0, the profile (soft), the label style
//!   (hard), per label the view (hard) and the profile (soft)
//! texts: the class's `AeccImp*` name, four empty texts
//! ```
//!
//! The writer's constants are the corpus's create form (the #690/#708/
//! #724/#744 precedent): the Assembly-2a groups' settings (`69, 1`, the
//! per-kind label-set key, `0.125` / `0.0` / `100.0` anchor-and-weeding,
//! `1/12, 1/6` stagger line heights), the Assembly-2a header form
//! (`010110` + `010`, zero guid), and that drawing's recorded 125-bit
//! class run. The application recomputes the run's cached values on
//! edit; a group rebuilt from a recorded drawing carries the drawing's
//! own recorded header, labels and run instead (the round pin proves
//! [the whole record rides bit for bit](super::super::labels) — every
//! one of the corpus's 19 records re-encodes exactly from its decoded
//! fields, `oracle_entity_label_groups_round_trip_bit_exact`).

use super::support::*;
use super::valignment_labels::ClassRun;
use crate::classes::aec::civil::labels::{LabelGroupLabel, LabelGroupRecord};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Which tangent set a group labels.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum EntityLabelKind {
    /// Tangent (line) labels: `AECC_VALIGNMENT_LINE_LABEL_GROUP`.
    Line,
    /// Grade-break (PVI) labels: `AECC_VALIGNMENT_PVI_LABEL_GROUP`.
    Pvi,
}

impl EntityLabelKind {
    /// The record's dxf name.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::Line => "AECC_VALIGNMENT_LINE_LABEL_GROUP",
            Self::Pvi => "AECC_VALIGNMENT_PVI_LABEL_GROUP",
        }
    }

    /// The implementation class name the record's first text carries (the
    /// object enabler resolves it at load; the RX class name alone falls
    /// back to a zombie — the #713 lesson). Verified against the corpus
    /// records' own text sections.
    pub fn class_text(self) -> &'static str {
        match self {
            Self::Line => "AeccImpVAlignmentLineLabeling",
            Self::Pvi => "AeccImpVAlignmentPVILabeling",
        }
    }

    /// The label-set key the group's settings name (a bare key: type
    /// 0x0F carries no value). Pinned per class on the corpus's 19
    /// records.
    pub fn set_key(self) -> u32 {
        match self {
            Self::Line => 0x0F00_B412,
            Self::Pvi => 0x0F00_B414,
        }
    }

    /// The settings' four doubles: the default dimension anchor value,
    /// the weeding, and the two stagger line heights. A PVI group's
    /// weeding is 100.0 in every corpus record; a line group's is 0.0.
    fn doubles(self) -> [f64; 4] {
        match self {
            Self::Line => [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            Self::Pvi => [0.125, 100.0, 1.0 / 12.0, 1.0 / 6.0],
        }
    }

    /// The class run the created groups get: the Assembly-2a records'
    /// 125-bit run — the corpus's create form for both kinds (the
    /// Assembly-1 drawings' groups carry a shorter 61-bit recorded run;
    /// a group rebuilt from a recorded drawing carries that drawing's
    /// own run).
    fn default_run() -> ClassRun {
        ClassRun {
            bytes: vec![0xf0, 0x00, 0xd0, 0x60, 0x81, 0x03, 0xd5, 0x32, 0x80, 0xa8, 0x2a, 0x00, 0x00, 0x05, 0xf0, 0x20],
            bits: 125,
        }
    }
}

/// A standalone profile line or PVI label group, by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EntityLabelGroup {
    /// Which tangent set the group places labels for.
    pub kind: EntityLabelKind,
    /// The shared class header's 6-bit class tag (`0b010110` — the
    /// `010110` + 3 bits form — in the corpus's records; the plain
    /// `0b010010` form decodes too and a rebuilt record carries
    /// whichever the source carried).
    pub tag: u8,
    /// The 3 extra bits of the `0b010110` tag form.
    pub tag_bits: Option<u8>,
    /// The header's 16 bytes (the corpus's create-form records carry
    /// zeros; recorded records may carry UTF-16 fragments and heap
    /// addresses — carried, never interpreted).
    pub guid: [u8; 16],
    /// The long between the `0x04BE0000` word and the trailing 3 bits.
    pub word: u32,
    /// The header's trailing 3 bits.
    pub bits: u8,
    /// The shared class header's own long.
    pub class_word: u32,
    /// The labels, in order — one per labelled tangent or grade break,
    /// each label's keys, node head, ids and overrides exactly as the
    /// grammar stores them (typed; see [`LabelGroupLabel`]). The
    /// corpus's records carry no overrides and no nested labels; the
    /// writer refuses both (nothing beyond the recorded form can ship —
    /// #518).
    pub labels: Vec<LabelGroupLabel>,
    /// The settings' reference keys (the label set; the corpus records
    /// carry the one per-kind key [`EntityLabelKind::set_key`]).
    pub keys: Vec<(u32, crate::classes::aec::civil::KeyValue)>,
    /// The settings' two words (`69, 1` in the corpus records).
    pub words: (u32, u32),
    /// The settings' four doubles (see
    /// [`EntityLabelKind::doubles`]).
    pub doubles: [f64; 4],
    /// The label stagger (0 none, 1 both sides, 2 right, 3 left).
    pub stagger: u32,
    /// The class's own run (see [`ClassRun`]); created groups get the
    /// Assembly-2a create form, a group rebuilt from a recorded drawing
    /// the drawing's recorded run.
    pub class_run: ClassRun,
}

impl EntityLabelGroup {
    /// The corpus's create form: the Assembly-2a header form, the
    /// per-kind settings, no labels and the 125-bit recorded run.
    pub fn new(kind: EntityLabelKind) -> Self {
        Self {
            kind,
            tag: 0b01_0110,
            tag_bits: Some(0b010),
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            class_word: 0x1002_5F04,
            labels: Vec::new(),
            keys: vec![(kind.set_key(), crate::classes::aec::civil::KeyValue::None)],
            words: (69, 1),
            doubles: kind.doubles(),
            stagger: 0,
            class_run: EntityLabelKind::default_run(),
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
            form_byte: None,
            class_word: self.class_word,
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

/// Writes a standalone profile line or PVI label group for `profile`,
/// labeled with `style`, in `view`, on `layer` (the drawing's default
/// when `None`). The record is [`EntityLabelGroup`]; the references are
/// the corpus records': soft 0, soft 0, the profile (soft), the style
/// (hard), per label the view (hard) and the profile (soft).
///
/// Refuses an unknown layer, a profile that is not an `AECC_PROFILE`, a
/// class run wider than its bytes, and labels with overrides or nested
/// labels (no corpus record of these classes carries either).
pub fn add_valignment_entity_label_group(
    doc: &mut CadDocument,
    profile: Handle,
    style: Handle,
    view: Handle,
    layer: Option<&str>,
    group: &EntityLabelGroup,
) -> Result<Handle, DxfError> {
    let is_profile = aec_of(doc, profile).is_some_and(|name| crate::classes::aec::civil::kind_of(&name) == Some(crate::classes::aec::civil::CivilKind::Profile));
    if !is_profile {
        return Err(invalid("the line/PVI label group's profile is not an AECC_PROFILE"));
    }
    if !(aec_of(doc, style).is_some() || object(doc, style))
        || !(aec_of(doc, view).is_some() || object(doc, view))
    {
        return Err(invalid("the line/PVI label group's style and view must be civil records"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    if group.class_run.bits > group.class_run.bytes.len() * 8 {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    if group.labels.iter().any(|l| !l.overrides.is_empty() || !l.node.nested.is_empty()) {
        return Err(invalid("the line/PVI label group's labels carry overrides or nested labels — out of the recorded form"));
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
    for _ in &group.labels {
        refs.push(hard_pointer(view.value()));
        refs.push(soft_pointer(profile.value()));
    }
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

/// Whether `handle` resolves to a non-entity object (a style record).
fn object(doc: &CadDocument, handle: Handle) -> bool {
    doc.objects.contains_key(&handle)
}

/// Edits an EXISTING profile line or PVI label group's default dimension
/// anchor value in place, the application's typed Properties edit
/// (`ProfileLabelGroup.DefaultDimensionAnchorValue`, Civil 3D 2027,
/// captured 2026-12-12 on a scratch copy of the tutorial corpus's
/// Assembly-2a.dwg and saved by the application itself: the line group's
/// anchor value 0.125 → 0.25 — the capture's whole class-body delta is
/// ONE bit, the value's own; every other bit, reference and text is
/// carried, and the app-saved stage's record re-encodes exactly from its
/// decoded fields, so a record qualified by the round pin and re-encoded
/// with the new value IS the application's edited form where the value's
/// bit width is stable, and everywhere else the reader reads back what
/// the writer writes).
///
/// Accepts a handle to either class (`AECC_VALIGNMENT_LINE_LABEL_GROUP`
/// or `AECC_VALIGNMENT_PVI_LABEL_GROUP`; the capture's pair is a line
/// group — the PVI record shares the form, and the writer qualifies
/// either record bit for bit before anything is written). The record is
/// qualified first: it must decode by the shared grammar AND re-encode
/// bit for bit, then it is re-put with the new anchor value in its
/// settings; a failure propagates and nothing is written.
///
/// Refuses a handle that is not one of the two classes, a record that
/// does not decode or does not re-encode, and a non-finite value. Not
/// claimed: the anchor OPTION (`DefaultDimensionAnchorOption`, no
/// application-saved edit of it exists) and the other settings — the
/// capture's edit moves the value alone.
pub fn set_valignment_entity_label_group_anchor(doc: &mut CadDocument, group: Handle, value: f64) -> Result<(), DxfError> {
    if !value.is_finite() {
        return Err(invalid("a dimension anchor value is a finite number"));
    }
    let refused = || invalid("not a profile line or PVI label group this crate writes");
    let a = super::network::aec_entity(doc, group)
        .filter(|a| a.dxf_name == EntityLabelKind::Line.dxf() || a.dxf_name == EntityLabelKind::Pvi.dxf())
        .ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut record = crate::classes::aec::civil::labels::record_full(data, start, end).ok_or_else(refused)?;
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let out = record.encoded();
    if out.len() * 8 < end - start || (0..end - start).any(|i| out[i / 8] >> (7 - i % 8) & 1 != bits[i] as u8) {
        return Err(invalid("the label group's record does not re-encode as this crate writes it"));
    }
    record.settings.doubles[0] = value;
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(group).ok_or_else(refused)?.common().clone();
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(super::network::typed).collect();
    let strings = a.decode().strings;
    put_entity(doc, &dxf, common, |w| crate::classes::aec::civil::labels::write_record(w, &record), Body { refs, strings })?;
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::{add_profile, add_profile_view};
    use crate::classes::aec::civil::labels::record_full;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2};

    /// One oracle record's capture: the class-body bytes from the byte
    /// holding the body's first bit, the body's bit offset in that byte,
    /// its bit length, its label count, the class run's bit count and
    /// the number of corpus records carrying this body (the corpus's 19
    /// line and PVI records collapse to these 7 distinct bodies:
    /// Assembly-1c's four records are byte-for-byte equal to
    /// Assembly-1b's, and Assembly-2b/2c and Mass Haul-1/2's to
    /// Assembly-2a's — verified over the whole D013 corpus sweep).
    struct EntityCapture {
        file: &'static str,
        handle: &'static str,
        dxf: &'static str,
        labels: usize,
        records: usize,
        raw: &'static str,
        offset: usize,
        bits: usize,
        run_bits: usize,
    }

    const ENTITY_CAPTURES: &[EntityCapture] = &[
        EntityCapture { file: "Assembly-1b.dwg", handle: "0x49b9", records: 2, dxf: "AECC_VALIGNMENT_LINE_LABEL_GROUP", labels: 6, raw: concat!(
                "eaa12a0a84022f81082c800000000040000000000000004000001505400000be",
                "043fffffc0120c81835fe003400187e00010000000000001c07e18fe0000a020",
                "080440000081063f800020d7f800d52060d7f800d00061f80004000000000000",
                "701f863f80002810020110000020418fe0000835fe0035481835fe003400187e",
                "00010000000000001c07e18fe0000a080080440000081063f800020d7f800d52",
                "060d7f800d00061f80004000000000000701f863f80002830020110000020418",
                "fe0000835fe0035481835fe003400187e00010000000000001c07e18fe0000a1",
                "00080440000081063f800020d7f800d52060d7f800d00061f800040000000000",
                "00701f863f80002850020110000020418fe0000835fe003548082568001ea2a0",
                "24d4ccccccccce49fd1353333333333327e4d4cccccccccd49ffa5415000002f",
                "8105f0223a8200ca00c600c6009200da00e000ac008200d800d200ce00dc00da",
                "00ca00dc00e8009800d200dc00ca009800c200c400ca00d800d200dc00ce0155",
                "c4035203ce40404249b8522eb04249b75249b84249b75249b84249b75249b842",
                "49b75249b84249b75249b84249b75249b84249b7"
            ), offset: 5, bits: 2584, run_bits: 61 },
        EntityCapture { file: "Assembly-1b.dwg", handle: "0x49cc", records: 2, dxf: "AECC_VALIGNMENT_LINE_LABEL_GROUP", labels: 16, raw: concat!(
                "eaa12a0a84022f81082c80000000004000000b41e769000000001505400000be",
                "043fffffc0122081835fe003400187e00010000000000001c07e18fe0000a020",
                "080440000081063f800020d7f800d52060d7f800d00061f80004000000000000",
                "701f863f80002810020110000020418fe0000835fe0035481835fe003400187e",
                "00010000000000001c07e18fe0000a060080440000081063f800020d7f800d52",
                "060d7f800d00061f80004000000000000701f863f80002828020110000020418",
                "fe0000835fe0035481835fe003400187e00010000000000001c07e18fe0000a0",
                "c0080440000081063f800020d7f800d52060d7f800d00061f800040000000000",
                "00701f863f80002840020110000020418fe0000835fe0035481835fe00340018",
                "7e00010000000000001c07e18fe0000a140080440000081063f800020d7f800d",
                "52060d7f800d00061f80004000000000000701f863f800028580201100000204",
                "18fe0000835fe0035481835fe003400187e00010000000000001c07e18fe0000",
                "a1a0080440000081063f800020d7f800d52060d7f800d00061f8000400000000",
                "0000701f863f80002878020110000020418fe0000835fe0035481835fe003400",
                "187e00010000000000001c07e18fe0000a220080440000081063f800020d7f80",
                "0d52060d7f800d00061f80004000000000000701f863f8000289802011000002",
                "0418fe0000835fe0035481835fe003400187e00010000000000001c07e18fe00",
                "00a280080440000081063f800020d7f800d52060d7f800d00061f80004000000",
                "000000701f863f800028b0020110000020418fe0000835fe0035481835fe0034",
                "00187e00010000000000001c07e18fe0000a300080440000081063f800020d7f",
                "800d52060d7f800d00061f80004000000000000701f863f800028d0020110000",
                "020418fe0000835fe003548082568001ea2a024d4ccccccccce49fd135333333",
                "3333327e4d4cccccccccd49ffa5415000002f8105f0223a8200ca00c600c6009",
                "200da00e000ac008200d800d200ce00dc00da00ca00dc00e8009800d200dc00c",
                "a009800c200c400ca00d800d200dc00ce0155c4035203ce40404249cb522eb04",
                "249ca5249cb4249ca5249cb4249ca5249cb4249ca5249cb4249ca5249cb4249c",
                "a5249cb4249ca5249cb4249ca5249cb4249ca5249cb4249ca5249cb4249ca524",
                "9cb4249ca5249cb4249ca5249cb4249ca5249cb4249ca5249cb4249ca5249cb4",
                "249caf"
            ), offset: 5, bits: 5804, run_bits: 61 },
        EntityCapture { file: "Assembly-2a.dwg", handle: "0x1046", records: 5, dxf: "AECC_VALIGNMENT_LINE_LABEL_GROUP", labels: 5, raw: concat!(
                "eaa12a0a84022f81082c800000000000000000000000000000001505400000be",
                "043fffffc0120a81835fe003400187e00010000000000001c07e18fe0000a020",
                "080440000081063f800020d7f800d52060d7f800d00061f80004000000000000",
                "701f863f80002810020110000020418fe0000835fe0035481835fe003400187e",
                "00010000000000001c07e18fe0000a080080440000081063f800020d7f800d52",
                "060d7f800d00061f80004000000000000701f863f80002830020110000020418",
                "fe0000835fe0035481835fe003400187e00010000000000001c07e18fe0000a1",
                "00080440000081063f800020d7f800d5202095a0007a8a808000000000001807",
                "f42aaaaaaaaaaada9f8aaaaaaaaaaab8a7fe001a0c10207aa6501505400000be",
                "0417c088ea0803280318031802480368038002b0020803600348033803700368",
                "0328037003a00260034803700328026003080310032803600348037003380557",
                "100d48106d01010834c9481be10834614834c90834614834c90834614834c908",
                "34614834c90834614834c9083463"
            ), offset: 5, bits: 2326, run_bits: 125 },
        EntityCapture { file: "Intersection-Edit-Vertical.dwg", handle: "0x4f78", records: 1, dxf: "AECC_VALIGNMENT_LINE_LABEL_GROUP", labels: 7, raw: concat!(
                "eaa12a0a84022f81082555555501ffffff01dddddd01ffffff00a82a000005f0",
                "21fffffe0090740c1aff001a000c3f00008000000000000e03f0c7f000050200",
                "40220000040831fc000106bfc006a90306bfc00680030fc00020000000000003",
                "80fc31fc000141401008800001020c7f000041aff001aa40c1aff001a000c3f0",
                "0008000000000000e03f0c7f00005080040220000040831fc000106bfc006a90",
                "306bfc00680030fc0002000000000000380fc31fc000145401008800001020c7",
                "f000041aff001aa40c1aff001a000c3f00008000000000000e03f0c7f0000516",
                "0040220000040831fc000106bfc006a90306bfc00680030fc000200000000000",
                "0380fc31fc000146001008800001020c7f000041aff001aa40c1aff001a000c3",
                "f00008000000000000e03f0c7f00005190040220000040831fc000106bfc006a",
                "90104ad0003d45404dbf97e6abc74a33fa26a666666666664fc9a9999999999a",
                "93ff4a82a000005f020be04475040194018c018c012401b401c00158010401b0",
                "01a4019c01b801b4019401b801d0013001a401b80194013001840188019401b0",
                "01a401b8019c02ab8806a4079c8080849732a45d60849ac0a49732849ac0a497",
                "32849ac0a49732849ac0a49732849ac0a49732849ac0a49732849ac0a4973284",
                "9ac1"
            ), offset: 5, bits: 2903, run_bits: 61 },
        EntityCapture { file: "Assembly-1b.dwg", handle: "0x49ba", records: 2, dxf: "AECC_VALIGNMENT_PVI_LABEL_GROUP", labels: 2, raw: concat!(
                "eaa12a0a84022f81082c800000000040000008000c40004000001505400000be",
                "043fffffc0120481867f8000280835fe003400197e0000c0080640000081865f",
                "8000219fe0000835fe0035481867f80003035fe003400197e0000a1400806400",
                "00081865f8000219fe0000835fe003548082968001ea2a024d4ccccccccce49f",
                "8000000000000b2811353333333333327e4d4cccccccccd49ffa5415000002f8",
                "105f022388200ca00c600c6009200da00e000ac008200d800d200ce00dc00da0",
                "0ca00dc00e800a000ac0092009800c200c400ca00d800d200dc00ce0155a4035",
                "203ce40404249b8522ed34249b75249b84249b75249b84249b7f"
            ), offset: 5, bits: 1300, run_bits: 61 },
        EntityCapture { file: "Assembly-1b.dwg", handle: "0x49cd", records: 2, dxf: "AECC_VALIGNMENT_PVI_LABEL_GROUP", labels: 5, raw: concat!(
                "eaa12a0a84022f81082c800000000040000038318683004000001505400000be",
                "043fffffc0120a81867f8000280835fe003400197e0000c0080640000081865f",
                "8000219fe0000835fe0035481867f8000282835fe003400197e0000a06008064",
                "0000081865f8000219fe0000835fe0035481867f8000285035fe003400197e00",
                "00a100080640000081865f8000219fe0000835fe0035481867f8000289835fe0",
                "03400197e0000a220080640000081865f8000219fe0000835fe0035481867f80",
                "003035fe003400197e0000a340080640000081865f8000219fe0000835fe0035",
                "48082968001ea2a024d4ccccccccce49f8000000000000b28113533333333333",
                "27e4d4cccccccccd49ffa5415000002f8105f022388200ca00c600c6009200da",
                "00e000ac008200d800d200ce00dc00da00ca00dc00e800a000ac0092009800c2",
                "00c400ca00d800d200dc00ce0155a4035203ce40404249cb522ed34249ca5249",
                "cb4249ca5249cb4249ca5249cb4249ca5249cb4249ca5249cb4249ca"
            ), offset: 5, bits: 2200, run_bits: 61 },
        EntityCapture { file: "Assembly-2a.dwg", handle: "0x1047", records: 5, dxf: "AECC_VALIGNMENT_PVI_LABEL_GROUP", labels: 2, raw: concat!(
                "eaa12a0a84022f81082c800000000000000000000000000000001505400000be",
                "043fffffc0120481867f8000280835fe003400197e0000c0080640000081865f",
                "8000219fe0000835fe0035481867f80003035fe003400197e0000a1000806400",
                "00081865f8000219fe0000835fe003548082968001ea2a02000000000000601f",
                "8000000000000b2810aaaaaaaaaaab6a7e2aaaaaaaaaaae29ff80068304081ea",
                "99405415000002f8105f022388200ca00c600c6009200da00e000ac008200d80",
                "0d200ce00dc00da00ca00dc00e800a000ac0092009800c200c400ca00d800d20",
                "0dc00ce0155a40352041b4040420d325206f0420d18520d32420d18520d32420",
                "d18f"
            ), offset: 5, bits: 1364, run_bits: 125 },
    ];

    fn hex_bytes(hex: &str) -> Vec<u8> {
        (0..hex.len())
            .step_by(2)
            .map(|i| u8::from_str_radix(&hex[i..i + 2], 16).expect("hex byte"))
            .collect()
    }

    /// The 7 distinct corpus bodies decode, and each rebuilds through
    /// the writer from its decoded typed values bit for bit.
    #[test]
    fn oracle_entity_label_groups_round_trip_bit_exact() {
        assert_eq!(ENTITY_CAPTURES.len(), 7);
        let mut lines = 0usize;
        let mut pvis = 0usize;
        for cap in ENTITY_CAPTURES {
            let data = hex_bytes(cap.raw);
            let (start, end) = (cap.offset, cap.offset + cap.bits);
            let record = record_full(&data, start, end)
                .unwrap_or_else(|| panic!("{} {} {}: does not read", cap.file, cap.handle, cap.dxf));
            assert_eq!(record.labels.len(), cap.labels, "{} {}", cap.file, cap.handle);
            assert_eq!(record.residual_bits, cap.run_bits, "{} {}", cap.file, cap.handle);
            let kind = match cap.dxf {
                "AECC_VALIGNMENT_LINE_LABEL_GROUP" => EntityLabelKind::Line,
                _ => EntityLabelKind::Pvi,
            };
            let group = EntityLabelGroup {
                kind,
                tag: record.tag,
                tag_bits: record.tag_bits,
                guid: record.guid,
                word: record.word,
                bits: record.bits,
                class_word: record.class_word,
                labels: record.labels.clone(),
                keys: record.settings.keys.clone(),
                words: record.settings.words,
                doubles: record.settings.doubles,
                stagger: record.settings.stagger,
                class_run: ClassRun { bytes: record.residual.clone(), bits: record.residual_bits },
            };
            let out = group.encoded();
            let nbits = end - start;
            assert!(out.len() * 8 >= nbits, "{} {}: re-encode too short", cap.file, cap.handle);
            for i in 0..nbits {
                let got = (out[i / 8] >> (7 - (i % 8))) & 1;
                let want = (data[(start + i) / 8] >> (7 - ((start + i) % 8))) & 1;
                assert_eq!(got, want, "bit {i} of {} {}", cap.file, cap.handle);
            }
            if kind == EntityLabelKind::Line {
                lines += 1;
            } else {
                pvis += 1;
            }
        }
        assert_eq!(lines, 4, "4 distinct line bodies");
        assert_eq!(pvis, 3, "3 distinct PVI bodies");
        // The 7 distinct bodies carry the corpus's 19 records: 1b and 1c
        // two line + two PVI groups each, the four Assembly-2-family
        // drawings one pair each, Intersection-Edit-Vertical one line
        // group.
        let total: usize = ENTITY_CAPTURES.iter().map(|c| c.records).sum();
        assert_eq!(total, 19, "the corpus's line and PVI records");
    }

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_valign_entity_{tag}_{}.dwg", std::process::id()));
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

    fn stage() -> (CadDocument, Handle, Handle, Handle) {
        let mut doc = drawing();
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL-E", &[Vector2::new(0.0, 0.0), Vector2::new(2000.0, 0.0)], None).unwrap();
        let prof = add_profile(&mut doc, al, "PF-E", &[Vector2::new(0.0, 600.0), Vector2::new(200.0, 640.0), Vector2::new(2000.0, 636.0)], &[0.0], None).unwrap();
        let view = add_profile_view(&mut doc, al, "PV-E", Vector2::new(0.0, 0.0), None).unwrap();
        let style = crate::classes::aec::civil::add_point_label_style(&mut doc, "LINE LABEL", |_| {}).unwrap();
        (doc, prof, style, view)
    }

    fn rebuilt(cap: &EntityCapture) -> EntityLabelGroup {
        let data = hex_bytes(cap.raw);
        let (start, end) = (cap.offset, cap.offset + cap.bits);
        let record = record_full(&data, start, end).expect("the capture decodes");
        let kind = match cap.dxf {
            "AECC_VALIGNMENT_LINE_LABEL_GROUP" => EntityLabelKind::Line,
            _ => EntityLabelKind::Pvi,
        };
        EntityLabelGroup {
            kind,
            tag: record.tag,
            tag_bits: record.tag_bits,
            guid: record.guid,
            word: record.word,
            bits: record.bits,
            class_word: record.class_word,
            labels: record.labels.clone(),
            keys: record.settings.keys.clone(),
            words: record.settings.words,
            doubles: record.settings.doubles,
            stagger: record.settings.stagger,
            class_run: ClassRun { bytes: record.residual.clone(), bits: record.residual_bits },
        }
    }

    /// A line or PVI record written through the entity writer from its
    /// decoded values is written, re-read, and its class body equals the
    /// application record's bit for bit; the references are the corpus
    /// records' (soft profile, hard style, per label hard view + soft
    /// profile) and the first text the class's `AeccImp*` name.
    #[test]
    fn a_written_entity_label_group_reads_back_bit_for_bit() {
        for cap in ENTITY_CAPTURES {
            if cap.file != "Assembly-2a.dwg" {
                continue;
            }
            let group = rebuilt(cap);
            let (mut doc, prof, style, view) = stage();
            let h = add_valignment_entity_label_group(&mut doc, prof, style, view, None, &group).expect("the group writes");
            let back = roundtrip(&doc, cap.handle.trim_start_matches("0x"));
            let written = entity(&back, h);
            assert_eq!(written.dxf_name, cap.dxf);
            assert_eq!(written.decode().strings[0], group.kind.class_text());
            // The class body, bit for bit against the application record.
            let data = hex_bytes(cap.raw);
            let (start, end) = (cap.offset, cap.offset + cap.bits);
            let (_, bstart, bend) = written.label_group_record_at().expect("class body");
            let raw = written.raw_dwg_data.as_deref().expect("raw record");
            let nbits = end - start;
            assert_eq!(bend - bstart, nbits, "{} {}: written body's length", cap.file, cap.handle);
            for i in 0..nbits {
                let got = (raw[(bstart + i) / 8] >> (7 - ((bstart + i) % 8))) & 1;
                let want = (data[(start + i) / 8] >> (7 - ((start + i) % 8))) & 1;
                assert_eq!(got, want, "bit {i} of {} {}", cap.file, cap.handle);
            }
            // The references: soft 0, soft 0, profile (soft), style
            // (hard), then per label the view (hard) and profile (soft).
            let refs = written.typed_handles();
            assert_eq!(refs.len(), 4 + 2 * group.labels.len());
            assert_eq!(refs[0], (0, 4));
            assert_eq!(refs[1], (0, 4));
            assert_eq!(refs[2], (prof.value(), 4));
            assert_eq!(refs[3], (style.value(), 5));
            for (i, r) in refs[4..].iter().enumerate() {
                let want = if i % 2 == 0 { (view.value(), 5) } else { (prof.value(), 4) };
                assert_eq!(*r, want, "ref {i}");
            }
            // The record decodes again as the source record.
            let back_record = written.label_group_record().expect("the written group decodes");
            let source = record_full(&data, start, end).unwrap();
            assert_eq!(back_record, source, "{} {}: the written record differs", cap.file, cap.handle);
        }
    }

    /// A created (from-nothing) group carries the create form: the
    /// per-kind settings, the 125-bit Assembly-2a run, the per-kind
    /// class text — and round-trips a file write.
    #[test]
    fn a_created_entity_label_group_round_trips() {
        let (mut doc, prof, style, view) = stage();
        doc.layers.add(crate::tables::Layer::new("C-TOPO")).unwrap();
        let line = EntityLabelGroup::new(EntityLabelKind::Line);
        let lh = add_valignment_entity_label_group(&mut doc, prof, style, view, None, &line).unwrap();
        let pvi = EntityLabelGroup::new(EntityLabelKind::Pvi);
        let ph = add_valignment_entity_label_group(&mut doc, prof, style, view, Some("C-TOPO"), &pvi).unwrap();
        let back = roundtrip(&doc, "create");
        let le = entity(&back, lh);
        assert_eq!(le.dxf_name, "AECC_VALIGNMENT_LINE_LABEL_GROUP");
        let record = le.label_group_record().expect("decodes");
        assert!(record.labels.is_empty());
        assert_eq!(record.settings.words, (69, 1));
        assert_eq!(record.settings.keys, vec![(0x0F00_B412, crate::classes::aec::civil::KeyValue::None)]);
        assert_eq!(record.settings.doubles, [0.125, 0.0, 1.0 / 12.0, 1.0 / 6.0]);
        assert_eq!(record.residual_bits, 125);
        assert_eq!(record.residual, EntityLabelKind::default_run().bytes);
        assert_eq!(le.decode().strings[0], "AeccImpVAlignmentLineLabeling");
        let pe = entity(&back, ph);
        assert_eq!(pe.decode().strings[0], "AeccImpVAlignmentPVILabeling");
        let precord = pe.label_group_record().unwrap();
        assert_eq!(precord.settings.keys, vec![(0x0F00_B414, crate::classes::aec::civil::KeyValue::None)]);
        assert_eq!(precord.settings.doubles, [0.125, 100.0, 1.0 / 12.0, 1.0 / 6.0]);
        let common = match back.get_entity(ph) {
            Some(crate::entities::EntityType::Extended(e)) => e.common.clone(),
            _ => panic!("missing"),
        };
        assert_eq!(common.layer, "C-TOPO");
    }

    /// The writer refuses a non-profile, an unknown layer, an over-long
    /// class run and labels with overrides or nested labels (out of the
    /// recorded form).
    #[test]
    fn the_writer_refuses_out_of_form_groups() {
        let (mut doc, prof, style, view) = stage();
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL-R", &[Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)], None).unwrap();
        let group = EntityLabelGroup::new(EntityLabelKind::Line);
        // An alignment is not a profile.
        add_valignment_entity_label_group(&mut doc, al, style, view, None, &group).unwrap_err();
        add_valignment_entity_label_group(&mut doc, prof, style, view, Some("NO-SUCH"), &group).unwrap_err();
        let mut long = EntityLabelGroup::new(EntityLabelKind::Pvi);
        long.class_run.bits = long.class_run.bytes.len() * 8 + 1;
        add_valignment_entity_label_group(&mut doc, prof, style, view, None, &long).unwrap_err();
        // An overridden label: no corpus record of these classes carries
        // one, so the writer refuses.
        let mut overridden = EntityLabelGroup::new(EntityLabelKind::Line);
        overridden.labels.push(LabelGroupLabel {
            node: crate::classes::aec::civil::labels::LabelNode { keys: Vec::new(), head: (0, 0, 0), ids: Vec::new(), nested: Vec::new() },
            overrides: vec![crate::classes::aec::civil::labels::LabelOverride { blocks: Vec::new() }],
        });
        add_valignment_entity_label_group(&mut doc, prof, style, view, None, &overridden).unwrap_err();
    }

    /// The application's own anchor-value edit, captured against Civil 3D
    /// 2027 (2026-12-12, a scratch copy of Assembly-2a.dwg under
    /// C:\\Temp\\plabels, saved by the application itself): the writer's
    /// one-setting update of the baseline stage equals the application's
    /// edited stage's class body bit for bit, and the reader reads the
    /// edited value back. Runs under `PLABELS_CAP_DIR` (no capture byte
    /// ships in the tree).
    #[test]
    fn the_anchor_update_equals_the_application_edited_record() {
        let Some(dir) = std::env::var_os("PLABELS_CAP_DIR") else {
            println!("PLABELS_CAP_DIR not set — nothing to compare");
            return;
        };
        let stage = |name: &str| -> (Handle, crate::classes::ToolsetEntity) {
            let doc = DwgReader::from_file(std::path::Path::new(&dir).join(name)).unwrap().read().unwrap();
            let found = doc.entities().find_map(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_VALIGNMENT_LINE_LABEL_GROUP" => {
                        Some((x.common.handle, a.clone()))
                    }
                    _ => None,
                },
                _ => None,
            });
            found.expect("the stage carries the line label group")
        };
        let (base_handle, base) = stage("PL_BASE.dwg");
        let (edit_handle, edit) = stage("PL_ANCHOR.dwg");
        assert_eq!(base_handle, edit_handle, "the stages carry the group at the same handle");
        let base_record = base.label_group_record().expect("the baseline decodes");
        let edit_record = edit.label_group_record().expect("the edited stage decodes");
        assert_eq!(base_record.settings.doubles[0], 0.125);
        assert_eq!(edit_record.settings.doubles[0], 0.25);
        // The application's edit changed the anchor value alone (the rest
        // of the decoded record, and the class body, carried — the bit
        // delta is one bit, the value's own sign-of-exponent bit).
        let mut expected = base_record.clone();
        expected.settings.doubles[0] = 0.25;
        assert_eq!(expected, edit_record, "the app's edit moved the anchor value alone");
        // The writer's one-setting update of the baseline equals the
        // application's edited record bit for bit.
        let mut doc = DwgReader::from_file(std::path::Path::new(&dir).join("PL_BASE.dwg")).unwrap().read().unwrap();
        set_valignment_entity_label_group_anchor(&mut doc, base_handle, 0.25).expect("the update writes");
        let path = std::env::temp_dir().join(format!("pl_anchor_update_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let written = back
            .entities()
            .find_map(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_VALIGNMENT_LINE_LABEL_GROUP" => Some(a.clone()),
                    _ => None,
                },
                _ => None,
            })
            .expect("the updated group is missing");
        // Bit for bit against the application's edited class body.
        let (rec, bstart, bend) = written.label_group_record_at().expect("the written group decodes");
        assert_eq!(rec, edit_record, "the written record differs from the application's edited record");
        let raw = written.raw_dwg_data.as_deref().expect("raw record");
        let eraw = edit.raw_dwg_data.as_deref().expect("raw record");
        let (_, estart, eend) = edit.label_group_record_at().expect("the edited stage decodes");
        let nbits = bend - bstart;
        assert_eq!(nbits, eend - estart, "the written body's length");
        for i in 0..nbits {
            let got = (raw[(bstart + i) / 8] >> (7 - ((bstart + i) % 8))) & 1;
            let want = (eraw[(estart + i) / 8] >> (7 - ((estart + i) % 8))) & 1;
            assert_eq!(got, want, "bit {i}");
        }
    }

    /// The update writer on the crate's own created form: the anchor
    /// value reads back as written and survives a file round trip; the
    /// refusals name what is out of form.
    #[test]
    fn the_anchor_update_reads_back_and_refuses_out_of_form() {
        let (mut doc, prof, style, view) = stage();
        let line = EntityLabelGroup::new(EntityLabelKind::Line);
        let h = add_valignment_entity_label_group(&mut doc, prof, style, view, None, &line).unwrap();
        assert_eq!(entity(&doc, h).label_group_record().unwrap().settings.doubles[0], 0.125);
        set_valignment_entity_label_group_anchor(&mut doc, h, 0.25).unwrap();
        let record = entity(&doc, h).label_group_record().unwrap();
        assert_eq!(record.settings.doubles[0], 0.25);
        // The rest of the record carried.
        assert_eq!(record.settings.doubles[1..], [0.0, 1.0 / 12.0, 1.0 / 6.0]);
        assert_eq!(record.settings.words, (69, 1));
        let back = roundtrip(&doc, "anchor");
        let record = entity(&back, h).label_group_record().unwrap();
        assert_eq!(record.settings.doubles[0], 0.25);
        // Refusals: a non-finite value, a handle that is not one of the
        // two classes.
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL-A", &[Vector2::new(0.0, 0.0), Vector2::new(600.0, 0.0)], None).unwrap();
        set_valignment_entity_label_group_anchor(&mut doc, h, f64::NAN).unwrap_err();
        set_valignment_entity_label_group_anchor(&mut doc, al, 0.25).unwrap_err();
        set_valignment_entity_label_group_anchor(&mut doc, style, 0.25).unwrap_err();
    }
}
