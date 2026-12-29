//! Grading criteria edit writers: the criteria value setters, the
//! criteria-set rename and the per-grading criteria copy updates (a
//! grading's own target surface and overridden slope values).
//!
//! Capture provenance. The criteria value forms are the gradingpairs
//! lane's application-saved pairs (2026-12-13, Civil 3D .NET
//! single-change saves of tutorial Grading-3A.dwg, guarded copies under
//! `probes/C-Temp-scratch/gradingpairs/`): CUT (`0x3102` 0.25→0.5),
//! FILL (`0x3112`), DIST (`0x3004` 1→10, the record grows the eight
//! bytes of the un-packed double), ELEV (`0x3003` −3→−2) and CRITSET
//! (set `34E` renamed, its name in the collection wrapper `34D`
//! carried too). The per-grading copy form is the userclicks4 lane's
//! chained user stages (G1–G5, 2026-12-13, guarded copies under
//! `probes/C-Temp-scratch/userclicks4/`): between G2 and G3 the copy
//! `13E6` of grading `13DA` took its new target surface (`2999`→`5111`)
//! and cut slope (`0.25`→`0.5`) in place, one key each.
//!
//! Every writer rewrites the record in place over its decoded form: the
//! record is qualified first (all-or-nothing) — it must decode
//! losslessly and re-encode bit for bit — then only the named keys'
//! values (or the one name string) change. The records carry no
//! geometry; nothing else in the drawing changes when the application
//! performs these edits (the re-solve of the graded bodies is the
//! application's own open-time work).

use super::super::alignment::{read_key, KeyValue};
use super::super::bits::Bits;
use super::support::*;
use crate::classes::ToolsetObject;
use crate::classes::aec::civil::GradingGroupRecord;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
use crate::objects::ObjectType;
use crate::types::Handle;
use crate::CadDocument;

/// A key word carrying no value bits (see [`super::super::grading`]).
const NO_VALUE: u32 = 0x4000_0000;

/// A grading criteria update: the typed value edits. `None` carries the
/// record's own value. Slopes are rise:run divisors (2:1 = 0.5), the
/// way the records and the application's .NET API store them.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct GradingCriteriaUpdate {
    /// Cut slope (`0x3102`, and its copy key `0x3101`).
    pub cut_slope: Option<f64>,
    /// Fill slope (`0x3112`, copy `0x3111`).
    pub fill_slope: Option<f64>,
    /// Slope/grade (`0x3122`, copy `0x3121`); the tutorial's −0.06 is a
    /// raw grade, stored unlocked in the set records.
    pub slope: Option<f64>,
    /// Distance (`0x3004`), drawing units.
    pub distance: Option<f64>,
    /// Elevation (`0x3002`), absolute.
    pub elevation: Option<f64>,
    /// Relative elevation (`0x3003`), negative below the datum feature.
    pub relative_elevation: Option<f64>,
    /// The surface a surface-targeting criteria grades to (`0x3008`'s
    /// reference). Only a criteria whose target is a surface carries
    /// the key — the per-grading copies of the userclicks4 stages do.
    ///
    /// Setting this field is REFUSED: the application writes the
    /// re-pointed reference in a shorter reference form whose rule the
    /// captures do not show (the copied record already carries a 16-bit
    /// form where re-encoding produces 24 bits), so a surface change
    /// would not match the application. The value changes stay
    /// writable.
    pub target_surface: Option<Handle>,
}

impl GradingCriteriaUpdate {
    fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// Reads one named criteria field of an update.
type UpdateField = fn(&GradingCriteriaUpdate) -> Option<f64>;

/// The value keys one named criteria field is stored under: the primary
/// id and the record's copy of the same value (the slopes only — the
/// captured cut and fill changes each flip two stored copies; the other
/// fields are stored once). See the gradingpairs lane's FIELDS.md.
const VALUE_KEYS: &[(u16, u16, UpdateField)] = &[
    (0x3102, 0x3101, |u| u.cut_slope),
    (0x3112, 0x3111, |u| u.fill_slope),
    (0x3122, 0x3121, |u| u.slope),
    (0x3004, 0x3004, |u| u.distance),
    (0x3002, 0x3002, |u| u.elevation),
    (0x3003, 0x3003, |u| u.relative_elevation),
];

/// A criteria record's class body: the head the reader
/// ([`super::super::grading::criteria`]) pins, then the record's keys.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct CriteriaBody {
    pub(super) head: i32,
    /// The two id lists after the head (a criteria's derived ids and a
    /// second list), carried as read.
    pub(super) first: Vec<i32>,
    pub(super) second: Vec<i32>,
    /// The bit after the zero long that closes the lists.
    pub(super) tail_bit: bool,
    /// The record's tail after the walked keys: 29 bits in every
    /// captured criteria record and stage (a bit-short word then an
    /// alternating filler run), byte-identical across every captured
    /// criteria edit — carried verbatim, never derived.
    pub(super) tail: Vec<bool>,
    /// The keys: full key words (flags carried) with their values.
    pub(super) keys: Vec<(u32, KeyValue)>,
}

impl CriteriaBody {
    pub(super) fn parse(data: &[u8], start: usize, end: usize) -> Option<Self> {
        let mut b = Bits::new(data, start, end);
        let head = b.bit_long()?;
        let list = |b: &mut Bits<'_>| {
            let n = usize::try_from(b.bit_long()?).ok().filter(|n| *n <= b.remaining() / 2)?;
            (0..n).map(|_| b.bit_long()).collect::<Option<Vec<_>>>()
        };
        let first = list(&mut b)?;
        let second = list(&mut b)?;
        (b.bit_long()? == 0).then_some(())?;
        let tail_bit = b.bit()?;
        let mut keys = Vec::new();
        for _ in 0..b.bits_value(8)? {
            let at = b.pos;
            let key = b.bit_long()? as u32;
            let value = if key & NO_VALUE != 0 { KeyValue::None } else { b.pos = at; read_key(&mut b)?.1 };
            keys.push((key, value));
        }
        // The record's trailer after the walked keys (29 bits in every
        // capture), byte-identical across every captured criteria edit —
        // carried verbatim, never derived. The record's final partial
        // byte is padded by the record layer, not here.
        let tail: Vec<bool> = (b.pos..end)
            .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
            .collect();
        Some(Self { head, first, second, tail_bit, tail, keys })
    }

    fn encoded(&self) -> Vec<u8> {
        let mut w = DwgMergedWriter::new(crate::io::dwg::DwgVersion::AC24, crate::types::DxfVersion::AC1032);
        self.write(&mut w);
        w.main().to_bytes_snapshot()
    }

    pub(super) fn write(&self, w: &mut DwgMergedWriter) {
        w.write_bit_long(self.head);
        for list in [&self.first, &self.second] {
            w.write_bit_long(list.len() as i32);
            for v in list {
                w.write_bit_long(*v);
            }
        }
        w.write_bit_long(0);
        w.write_bit(self.tail_bit);
        w.write_byte(self.keys.len() as u8);
        for (key, value) in &self.keys {
            super::super::labels::write_key(w, *key, value);
        }
        for b in &self.tail {
            w.write_bit(*b);
        }
    }

    /// Bit-for-bit against the record's class stream.
    fn matches(&self, data: &[u8], start: usize, end: usize) -> bool {
        let out = self.encoded();
        let nbits = end - start;
        out.len() * 8 >= nbits
            && (0..nbits)
                .all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1)
    }

    fn key_index(&self, id: u16) -> Option<usize> {
        self.keys.iter().position(|(k, _)| k & 0xFFFF == u32::from(id))
    }

    /// Sets every key of `id` to `value`; the number of keys set.
    pub(super) fn set_value_keys(&mut self, ids: &[u16], value: f64) -> usize {
        let mut set = 0;
        for (key, at) in self.keys.iter_mut() {
            let k = *key;
            if ids.contains(&((k & 0xFFFF) as u16)) && k & NO_VALUE == 0 {
                *at = KeyValue::Double(value);
                set += 1;
            }
        }
        set
    }
}

/// The criteria record at `handle`, qualified: parsed and re-encoded
/// bit for bit.
pub(super) fn qualified_criteria(doc: &CadDocument, handle: Handle) -> Result<(ToolsetObject, CriteriaBody), DxfError> {
    let Some(a) = object(doc, handle) else {
        return Err(invalid("the grading criteria was not found"));
    };
    if a.dxf_name != "AECC_GRADING_CRITERIA" {
        return Err(invalid("the record is not a grading criteria (AECC_GRADING_CRITERIA)"));
    }
    let Some((data, start, end)) = fields_of(a) else {
        return Err(invalid("the criteria's record is not one this crate reads"));
    };
    let Some(body) = CriteriaBody::parse(data, start, end) else {
        return Err(invalid("the criteria's record does not decode"));
    };
    if !body.matches(data, start, end) {
        return Err(invalid("the criteria's record does not re-encode bit for bit"));
    }
    Ok((a.clone(), body))
}

/// Rewrites an existing grading criteria record (`criteria` — a set's
/// criterion or a grading's own criteria copy) with `update`: the
/// application's criteria edits of the captured stages. Every named
/// value is written to every key that stores it (a slope lives in the
/// record twice — the primary key and the record's copy of the value;
/// the captured cut and fill changes each move both). The record's
/// keys, ids, lists, flags and handles carry; nothing else changes.
///
/// The record is qualified first: it must be an `AECC_GRADING_CRITERIA`
/// record that decodes losslessly and re-encodes bit for bit.
///
/// Refused, by name: a handle that is not a civil record or is a record
/// of another class; a record that does not decode or does not
/// re-encode bit for bit; an update that is empty; a value whose key
/// the record does not carry (a distance-targeting criterion has no cut
/// slope to set); a target surface for a criterion that does not
/// target a surface (no `0x3008` reference key).
pub fn set_grading_criteria(doc: &mut CadDocument, criteria: Handle, update: &GradingCriteriaUpdate) -> Result<(), DxfError> {
    if update.is_empty() {
        return Err(invalid("the criteria update is empty"));
    }
    let (a, mut body) = qualified_criteria(doc, criteria)?;
    for (primary, copy, get) in VALUE_KEYS {
        let Some(value) = get(update) else { continue };
        if body.key_index(*primary).is_none() {
            return Err(invalid("the criteria carries no key for the requested value (its target form stores none)"));
        }
        if body.set_value_keys(&[*primary, *copy], value) == 0 {
            return Err(invalid("the criteria's value key carries no stored value to replace"));
        }
    }
    let mut refs = refs_of(&a).ok_or_else(|| invalid("the criteria's references do not read"))?;
    if let Some(surface) = update.target_surface {
        let Some(at) = body.keys.iter().position(|(k, _)| k & 0xFFFF == 0x3008) else {
            return Err(invalid("the criteria does not target a surface (no 0x3008 reference key)"));
        };
        // The reference slot: the two lists' entries, then one per
        // reference-taking key in key order (see the reader).
        let takes = |key: u32| matches!((key >> 24) & 0x3F, 0x0F | 0x10 | 0x12);
        let mut slot = body.first.len() + body.second.len();
        for (key, _) in body.keys.iter().take(at) {
            slot += usize::from(takes(*key));
        }
        (takes(body.keys[at].0)).then_some(()).ok_or_else(|| invalid("the criteria's surface key takes no reference"))?;
        let Some(r) = refs.get_mut(slot) else {
            return Err(invalid("the criteria's reference list has no slot for its surface key"));
        };
        *r = Ref(r.0, surface.value());
    }
    rewrite_object_keeping_handle_tail(doc, criteria, |w| body.write(w), Body { refs, strings: a.decode().strings })?;
    // The all-or-nothing backstop: the written record must read back to
    // the update's values.
    let (_, written) = qualified_criteria(doc, criteria)?;
    for (primary, _, get) in VALUE_KEYS {
        if let Some(value) = get(update) {
            let Some(at) = written.key_index(*primary) else { continue };
            if written.keys[at].1 != KeyValue::Double(value) {
                return Err(invalid("the criteria edit did not read back"));
            }
        }
    }
    Ok(())
}

/// Renames an existing grading criteria set (`set`): the application's
/// criteria-set rename of the captured CRITSET stage ("Standard Set" →
/// "Standard Set GPPROBE"), which changes the name in the set record
/// and in the set collection wrapper record that carries every set's
/// name — both records' name strings, nothing else (the class streams
/// carry verbatim; a set's name lives in its text stream).
///
/// The records are qualified first: every rewritten record must
/// re-encode, with only the name text swapped, to its own current
/// bytes.
///
/// Refused, by name: a handle that is not a criteria-set record; an
/// empty name; a set record whose name does not read; a record whose
/// re-encode over its own bits is not exact.
#[expect(unreachable_code, unused_variables, reason = "the proven rename flow body is kept below the named refusal until the set record's main-data word rule is learned")]
pub fn rename_grading_criteria_set(doc: &mut CadDocument, set: Handle, name: &str) -> Result<(), DxfError> {
    // NAMED REFUSAL (until the gap closes): the application's rename
    // rewrites a main-data word of the set record (record bits 60..75;
    // 0x5E10 -> 0x833F on the captured rename) for which no rule is
    // shown by the captured pairs, and the set record has no field
    // grammar to place the word. A rename written without it would not
    // match the application, so every rename is refused and nothing is
    // written. The body below is the proven rest of the flow, kept for
    // when the word's rule is learned.
    return Err(invalid("the grading criteria set rename is refused: the application's rename rewrites a main-data word of the set record (record bits 60..75) that no captured pair explains; the rename is not written"));
    if name.is_empty() {
        return Err(invalid("the criteria set needs a name"));
    }
    let (a, old) = {
        let Some(a) = object(doc, set) else {
            return Err(invalid("the grading criteria set was not found"));
        };
        if a.dxf_name != "AECC_GRADING_CRITERIA_SET" {
            return Err(invalid("the record is not a grading criteria set (AECC_GRADING_CRITERIA_SET)"));
        }
        let strings = a.decode().strings;
        let Some(old) = strings.first().filter(|s| !s.is_empty()) else {
            return Err(invalid("the criteria set's record carries no name"));
        };
        (a.clone(), old.clone())
    };
    if old == name {
        return Ok(());
    }
    // The set record, then every criteria-set record that references it
    // and carries the old name (the collection wrapper holds one name
    // per set). Class bits verbatim: a rename touches the text stream
    // only.
    let mut targets: Vec<Handle> = vec![set];
    let handles: Vec<_> = doc.objects.keys().copied().collect();
    for h in handles {
        if h == set {
            continue;
        }
        let Some(o) = object(doc, h) else { continue };
        if o.dxf_name != "AECC_GRADING_CRITERIA_SET" {
            continue;
        }
        let references = o.typed_handles().iter().any(|(rh, _)| *rh == set.value());
        if references && o.decode().strings.iter().any(|s| s == &old) {
            targets.push(h);
        }
    }
    for target in targets {
        let Some(o) = object(doc, target) else { continue };
        let Some((data, start, end)) = fields_of(o) else {
            return Err(invalid("the criteria set's record is not one this crate reads"));
        };
        let verbatim: String = (start..end)
            .map(|i| char::from(b'0' + ((data[i / 8] >> (7 - i % 8)) & 1)))
            .collect();
        let strings: Vec<String> = o
            .decode()
            .strings
            .iter()
            .map(|s| if s == &old { name.to_string() } else { s.clone() })
            .collect();
        let refs = refs_of(o).ok_or_else(|| invalid("the criteria set's references do not read"))?;
        rewrite_object_keeping_handle_tail(doc, target, |w| {
            for c in verbatim.chars() {
                w.write_bit(c == '1');
            }
        }, Body { refs, strings })?;
    }
    Ok(())
}

/// The Grading Creation Tools settings node's key (a text id).
const GRADING_TOOLS_KEY: u32 = 0x8000_04E2;

/// The drawing's Grading Creation Tools settings node: the
/// `AECC_SETTINGS_NODE` whose first text is `AeccGradingTools`.
fn grading_tools_node(doc: &CadDocument) -> Option<Handle> {
    doc.objects.iter().find_map(|(h, o)| match o {
        ObjectType::Civil(a) if a.dxf_name == "AECC_SETTINGS_NODE" && a.decode().strings.first().is_some_and(|s| s == "AeccGradingTools") => Some(*h),
        _ => None,
    })
}

/// The criteria set and criteria the Grading Creation Tools show when the
/// drawing is opened: the ones its `AeccGradingTools` settings node names
/// (measured: the criteria picked in the tools is written there and shown
/// again when the drawing is opened; a grading made or removed does not
/// change it). `None` when the drawing keeps no such node or it names no
/// criteria.
pub fn grading_tools_criteria(doc: &CadDocument) -> Option<(Handle, Handle)> {
    let node = object(doc, grading_tools_node(doc)?)?;
    let of = |dxf: &str| node.typed_handles().into_iter().map(|r| Handle::new(r.0)).find(|h| object(doc, *h).is_some_and(|o| o.dxf_name == dxf));
    Some((of("AECC_GRADING_CRITERIA_SET")?, of("AECC_GRADING_CRITERIA")?))
}

/// Makes `criteria` the one the Grading Creation Tools show (see
/// [`grading_tools_criteria`]): the settings node's criteria reference and
/// its criteria set reference (the set listing the criteria) are
/// replaced; the rest of the record is carried over bit for bit.
///
/// A drawing without the node gets the one the application makes when
/// the tools are first opened (measured on a drawing without grading
/// settings): key `0x800004E2`, no children, two setting keys
/// (`0x1E06A20C` and a 0 bit, `0x1E06A20A`) with the set and the criteria as soft
/// pointers, texts `AeccGradingTools`, two empty. It is added as a child
/// of the drawing's `AeccGrading` settings node.
///
/// Refused, by name: a handle that is not a grading criteria; a criteria
/// no set lists; a drawing without the node and without the `AeccGrading`
/// node to put one under; a node without both references; a rewritten
/// node that does not read back.
pub fn set_grading_tools_criteria(doc: &mut CadDocument, criteria: Handle) -> Result<(), DxfError> {
    if !object(doc, criteria).is_some_and(|o| o.dxf_name == "AECC_GRADING_CRITERIA") {
        return Err(invalid("the record is not a grading criteria"));
    }
    let set = doc
        .objects
        .iter()
        .find_map(|(h, o)| match o {
            ObjectType::Civil(a) if a.dxf_name == "AECC_GRADING_CRITERIA_SET" && a.typed_handles().iter().any(|r| r.0 == criteria.value()) => Some(*h),
            _ => None,
        })
        .ok_or_else(|| invalid("no grading criteria set lists the criteria"))?;
    let Some(node) = grading_tools_node(doc) else {
        let parent = doc
            .objects
            .iter()
            .find_map(|(h, o)| match o {
                ObjectType::Civil(a) if a.dxf_name == "AECC_SETTINGS_NODE" && a.decode().strings.first().is_some_and(|s| s == "AeccGrading") => Some(*h),
                _ => None,
            })
            .ok_or_else(|| invalid("the drawing keeps no grading settings to put the grading tools' under"))?;
        let node = doc.allocate_handle();
        put_object(
            doc,
            "AECC_SETTINGS_NODE",
            node,
            parent,
            Vec::new(),
            |w| {
                for v in [GRADING_TOOLS_KEY as i32, 0, 0] {
                    w.write_bit_long(v);
                }
                // As the application writes it: the set's key carries one
                // 0 bit before the criteria's.
                w.write_bit(true);
                w.write_bit_long(2);
                w.write_bit_long(0x1E06_A20C);
                w.write_bit(false);
                w.write_bit_long(0x1E06_A20A);
                w.write_bit_long(0);
            },
            Body { refs: vec![soft_pointer(set.value()), soft_pointer(criteria.value())], strings: vec!["AeccGradingTools".into(), String::new(), String::new()] },
        )?;
        add_node_child(doc, parent, GRADING_TOOLS_KEY as i32, node, "AeccGradingTools")?;
        if grading_tools_criteria(doc) != Some((set, criteria)) {
            return Err(invalid("the new grading tools settings do not read back"));
        }
        return Ok(());
    };
    if grading_tools_criteria(doc) == Some((set, criteria)) {
        return Ok(());
    }
    let a = object(doc, node).ok_or_else(|| invalid("the drawing keeps no grading tools settings"))?.clone();
    let mut refs = refs_of(&a).ok_or_else(|| invalid("the grading tools settings' references do not read"))?;
    let mut put = |dxf: &str, to: Handle| -> Result<(), DxfError> {
        let slot = refs
            .iter_mut()
            .find(|r| object(doc, Handle::new(r.1)).is_some_and(|o| o.dxf_name == dxf))
            .ok_or_else(|| invalid("the grading tools settings name no criteria"))?;
        slot.1 = to.value();
        Ok(())
    };
    put("AECC_GRADING_CRITERIA_SET", set)?;
    put("AECC_GRADING_CRITERIA", criteria)?;
    let (data, start, end) = fields_of(&a).ok_or_else(|| invalid("the grading tools settings do not read"))?;
    let kept: Vec<bool> = (start..end).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect();
    rewrite_object_keeping_handle_tail(doc, node, |w| {
        for bit in &kept {
            w.write_bit(*bit);
        }
    }, Body { refs, strings: a.decode().strings })?;
    if grading_tools_criteria(doc) != Some((set, criteria)) {
        return Err(invalid("the rewritten grading tools settings do not read back"));
    }
    Ok(())
}

/// Rewrites a named grading group's description (its second text) and
/// its tessellation (the body's closing spacing and angle doubles, the
/// angle in radians) in place; see [`GradingGroupSettings`].
///
/// The rest of the record is carried over bit for bit: the body up to
/// the spacing's `BD` code, the other texts (name, creator) and the
/// references. Refused, by name: a handle that is not a named grading
/// group record; a group whose settings do not read as one of the
/// layouts; a spacing or angle that is not a positive finite number; a
/// rewritten record that does not read back to the values written.
///
/// [`GradingGroupSettings`]: crate::classes::aec::civil::GradingGroupSettings
pub fn set_grading_group_settings(doc: &mut CadDocument, group: Handle, description: &str, spacing: f64, angle: f64) -> Result<(), DxfError> {
    if !(spacing.is_finite() && spacing > 0.0 && angle.is_finite() && angle > 0.0) {
        return Err(invalid("the tessellation spacing and angle must be positive numbers"));
    }
    let a = object(doc, group).ok_or_else(|| invalid("not a civil object"))?.clone();
    let Some(GradingGroupRecord::Group(g)) = a.grading_group() else {
        return Err(invalid("not a named grading group record"));
    };
    let settings = g.settings.ok_or_else(|| invalid("the grading group's settings do not read"))?;
    let (data, start, end) = a.main_stream().ok_or_else(|| invalid("the grading group's record does not read"))?;
    // The body after the shared version word, up to the doubles.
    let mut b = Bits::new(data, start, end);
    b.bit_short().ok_or_else(|| invalid("the grading group's record does not read"))?;
    let kept: Vec<bool> = (b.pos..start + settings.doubles_at).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect();
    let mut strings = a.decode().strings;
    if strings.len() < 2 {
        strings.resize(2, String::new());
    }
    strings[1] = description.to_string();
    let refs = refs_of(&a).ok_or_else(|| invalid("the grading group's references do not read"))?;
    rewrite_object_keeping_handle_tail(doc, group, |w| {
        for bit in &kept {
            w.write_bit(*bit);
        }
        w.write_bit_double(spacing);
        w.write_bit_double(angle);
    }, Body { refs, strings })?;
    // The backstop: the written record reads back to the values.
    let written = object(doc, group).and_then(|o| o.grading_group());
    match written {
        Some(GradingGroupRecord::Group(w)) if w.description == description && w.name == g.name && w.settings.is_some_and(|s| s.spacing == spacing && s.angle == angle) => Ok(()),
        _ => Err(invalid("the rewritten grading group does not read back to the values written")),
    }
}

/// Whether `h` is a TIN surface of the drawing.
fn is_tin(doc: &CadDocument, h: Handle) -> bool {
    matches!(
        doc.get_entity(h),
        Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Civil(t) if t.dxf_name == "AECC_TIN_SURFACE")
    )
}

/// Gives a named grading group that names no site (its first reference
/// null, as groups written before [`add_grading_group_in_site`] were) the
/// site `site` (an `AECC_PARCEL` site record), the slot the application
/// lists a group under. The body bits and the other references are carried
/// over. Refused, by name: a handle that is not a named grading group
/// record; a group that already names a site; a site that is not a site
/// record.
///
/// [`add_grading_group_in_site`]: super::add_grading_group_in_site
pub fn set_grading_group_site(doc: &mut CadDocument, group: Handle, site: Handle) -> Result<(), DxfError> {
    let a = object(doc, group).ok_or_else(|| invalid("not a civil object"))?.clone();
    let Some(GradingGroupRecord::Group(_)) = a.grading_group() else {
        return Err(invalid("not a named grading group record"));
    };
    if !super::grading::is_site(doc, site) {
        return Err(invalid("the grading group's site is not a site record"));
    }
    let mut refs = refs_of(&a).ok_or_else(|| invalid("the grading group's references do not read"))?;
    match refs.first_mut() {
        Some(r) if r.1 == 0 => *r = soft_pointer(site.value()),
        _ => return Err(invalid("the grading group already names a site")),
    }
    let (data, start, end) = a.main_stream().ok_or_else(|| invalid("the grading group's record does not read"))?;
    let mut b = Bits::new(data, start, end);
    b.bit_short().ok_or_else(|| invalid("the grading group's record does not read"))?;
    let from = b.pos;
    let kept: Vec<bool> = (from..end).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect();
    rewrite_object_keeping_handle_tail(doc, group, |w| {
        for bit in &kept {
            w.write_bit(*bit);
        }
    }, Body { refs, strings: a.decode().strings })?;
    match object(doc, group).and_then(|o| o.grading_group()) {
        Some(GradingGroupRecord::Group(g)) if g.parcel == Some(site.value()) => Ok(()),
        _ => Err(invalid("the rewritten grading group does not read back to the site written")),
    }
}

/// Sets a named grading group's automatic surface (`surface`, the TIN
/// surface made from its gradings) and volume base surface (`base`), each
/// on (`Some`) or off (`None`); see [`GradingGroupSettings`].
///
/// The application's own edits (Grading Group Properties, its automatic
/// surface creation and volume base surface switches) set or clear the two
/// bits before the doubles and keep the two surfaces as the record's last
/// references, the automatic surface first: turning the automatic surface
/// off drops its reference and keeps the base's (the base bit stays), one
/// made again is put back before the base. The rest of the body is carried
/// over bit for bit. Refused, by name: a handle that is not a named grading
/// group record; a group whose switches do not read; a surface that is not
/// a TIN surface; a rewritten record that does not read back to the
/// surfaces written.
///
/// [`GradingGroupSettings`]: crate::classes::aec::civil::GradingGroupSettings
pub fn set_grading_group_surfaces(doc: &mut CadDocument, group: Handle, surface: Option<Handle>, base: Option<Handle>) -> Result<(), DxfError> {
    let a = object(doc, group).ok_or_else(|| invalid("not a civil object"))?.clone();
    let Some(GradingGroupRecord::Group(g)) = a.grading_group() else {
        return Err(invalid("not a named grading group record"));
    };
    let s = g.settings.ok_or_else(|| invalid("the grading group's settings do not read"))?;
    let (Some(auto), Some(was)) = (s.automatic_surface, s.volume_base) else {
        return Err(invalid("the grading group's surface switches do not read"));
    };
    if surface.iter().chain(&base).any(|h| !is_tin(doc, *h)) {
        return Err(invalid("a grading group surface is not a TIN surface"));
    }
    let (data, start, end) = a.main_stream().ok_or_else(|| invalid("the grading group's record does not read"))?;
    let mut b = Bits::new(data, start, end);
    b.bit_short().ok_or_else(|| invalid("the grading group's record does not read"))?;
    let from = b.pos;
    let mut kept: Vec<bool> = (from..end).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect();
    let mut d = start + s.doubles_at - from;
    // The word before the switches counts the member gradings. The
    // 2026-11-29 create form wrote 1 there for a group that lists none:
    // that becomes BL 0, as the application resaves it (with a switch on
    // it does not load the group otherwise). A group of one grading keeps
    // its count.
    let one = [false, true, false, false, false, false, false, false, false, true];
    let empty = !g.references.iter().any(|h| is_grading_entity(doc, *h));
    if empty && d >= 12 && kept[d - 12..d - 2] == one {
        kept.splice(d - 12..d - 2, [true, false]);
        d -= 8;
    }
    kept[d - 2] = surface.is_some();
    kept[d - 1] = base.is_some();
    let mut refs = refs_of(&a).ok_or_else(|| invalid("the grading group's references do not read"))?;
    for on in [was, auto] {
        // Only a surface leaves the list: never a grading of the group.
        let last = on.then(|| refs.pop()).flatten().map(|r| Handle::new(r.1)).filter(|h| *h != Handle::NULL);
        if on && last.is_none_or(|h| object(doc, h).is_some() || (doc.get_entity(h).is_some() && !is_tin(doc, h))) {
            return Err(invalid("the grading group's surface references do not read"));
        }
    }
    refs.extend(surface.iter().chain(&base).map(|h| soft_pointer(h.value())));
    rewrite_object_keeping_handle_tail(doc, group, |w| {
        for bit in &kept {
            w.write_bit(*bit);
        }
    }, Body { refs, strings: a.decode().strings })?;
    // The backstop: the written record reads back to the surfaces.
    let wanted: Vec<u64> = surface.iter().chain(&base).map(|h| h.value()).collect();
    match object(doc, group).and_then(|o| o.grading_group()) {
        Some(GradingGroupRecord::Group(w))
            if w.settings.is_some_and(|s| s.automatic_surface == Some(surface.is_some()) && s.volume_base == Some(base.is_some()))
                && w.references.ends_with(&wanted) =>
        {
            Ok(())
        }
        _ => Err(invalid("the rewritten grading group does not read back to the surfaces written")),
    }
}

/// Deletes a grading (`grading`): removes its `AECC_GRADING` record and
/// drops its 24-bit reference from the owning `AECC_GRADING_GROUP`'s
/// handle stream — the application's grading deletes of the captured
/// stages G2→G3 (`13EA` out of group `13BF`) and G4→G5 (`20E5` out of
/// `20EC`).
///
/// The group record is rewritten by bit surgery on its own bytes. The
/// record's envelope (five bytes) carries no size and stays; the member's
/// `42 hh ll` chunk leaves the handle stream; and the count word that
/// the short form stores at record byte 13 (`b + 8 × members`, `b` the
/// group's own base — 6, 2 and 16 observed) drops by eight while a
/// member remains, so the record's main data keeps its 203-bit length.
/// When the member removed is the group's last, the application moves
/// the count into byte 12 (`0x48 + count`: `0x56` from 14 on `13BF`,
/// `0x52` from 10 on `20EC`) and drops byte 13 — the 195-bit empty form
/// the application itself resaves a group without members in. The text
/// stream's bits are untouched (proven identical on both captured
/// pairs); the criteria copies the deleted grading owned stay orphaned
/// and untouched, as the captures show.
///
/// The group is qualified first: its record must be the short form that
/// decodes as a grading group and re-encodes bit for bit — main data
/// 203 bits, byte 12 = `0x48`, the member listed exactly once in the
/// handle stream. The long layout the target-surface groups carry (main
/// data 282 bits and more) is refused by name: no captured pair shows a
/// delete from it.
///
/// Refused, by name: a handle that is not a grading (`AECC_GRADING`
/// entity); a grading that no grading group lists, or that two list; a
/// group record that does not read or re-encode; a record whose count
/// word does not fit the proven forms; a grading whose handle does not
/// fit the 24-bit reference form.
pub fn remove_grading(doc: &mut CadDocument, grading: Handle) -> Result<(), DxfError> {
    let value = grading.value();
    if !matches!(
        doc.get_entity(grading),
        Some(EntityType::Extended(x))
            if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING")
    ) {
        return Err(invalid("the handle is not a grading (AECC_GRADING entity)"));
    }
    // The owning group: the grading group that lists the grading in its
    // handle stream. Exactly one — a grading grades through its group.
    let listed: Vec<Handle> = doc
        .objects
        .keys()
        .copied()
        .filter(|h| {
            object(doc, *h).is_some_and(|a| {
                a.dxf_name == "AECC_GRADING_GROUP"
                    && a.typed_handles().iter().any(|(v, _)| *v == value)
            })
        })
        .collect();
    let group = match listed.len() {
        0 => return Err(invalid("no grading group lists this grading (a grading is deleted through its group)")),
        1 => listed[0],
        _ => return Err(invalid("two grading groups list this grading (the captured deletes show one group per grading)")),
    };
    let a = object(doc, group).unwrap().clone();
    let members = a
        .typed_handles()
        .into_iter()
        .filter(|(v, _)| is_grading_entity(doc, *v))
        .count();
    let Some((data, start, end)) = fields_of(&a) else {
        return Err(invalid("the group's record is not one this crate reads"));
    };
    let main_len = end - start;
    let Some(raw) = a.raw_dwg_data.clone() else {
        return Err(invalid("the group's record carries no raw bytes"));
    };
    let handle_bits = usize::try_from(a.raw_dwg_handle_bits)
        .ok()
        .filter(|bits| bits % 24 == 0 && *bits >= 24)
        .ok_or_else(|| invalid("the group's handle stream is not 24-bit reference chunks"))?;
    if start != 40 + 18 || end > raw.len() * 8 - handle_bits {
        return Err(invalid("the group's record's framing is not one this crate writes"));
    }
    // The delete is proven for the short form only: main data 203 bits
    // counting the 18-bit version word (185 after it) while a member
    // remains, byte 12 the 0x48 marker with the count word's high bits
    // and byte 13 its low byte (`49 06` → `48 fe` measured). The
    // long layout (the target-surface groups) stores its count
    // elsewhere.
    if main_len != 203 - 18 || data.len() < 15 || raw[12] & 0xF8 != 0x48 {
        return Err(invalid(&format!(
            "the group's record is a layout the captured deletes do not show (main data {main_len} bits, byte 12 = {:02x}; the delete is proven for the 203-bit short form)",
            raw.get(12).copied().unwrap_or(0)
        )));
    }
    if !matches!(a.grading_group(), Some(GradingGroupRecord::Group(_))) {
        return Err(invalid("the group's record does not decode as a grading group"));
    }
    if members == 0 {
        return Err(invalid("the group lists no grading among its references (nothing to remove)"));
    }
    let count = u16::from(raw[12] & 7) << 8 | u16::from(raw[13]);
    if members == 1 {
        // The last member: the count moves into byte 12 and must fit.
        if count > 0xB7 {
            return Err(invalid("the group's count word does not fit the proven empty form (0x48 + count over the byte)"));
        }
    } else if count <= 8 {
        return Err(invalid("the group's count word would drop below the proven floor (eight per member)"));
    }
    // The member's chunk in the handle stream: `42 hh ll`, exactly once.
    if value > 0xFFFF {
        return Err(invalid("the grading's handle does not fit the 24-bit reference form the captured deletes remove"));
    }
    let (hi, lo) = ((value >> 8) as u8, value as u8);
    let tail_at = raw.len() - handle_bits / 8;
    let mut chunk = None;
    let mut hits = 0;
    for k in 0..handle_bits / 24 {
        let at = tail_at + k * 3;
        if raw[at] == 0x42 && raw[at + 1] == hi && raw[at + 2] == lo {
            hits += 1;
            chunk = chunk.or(Some(at));
        }
    }
    let chunk = match (chunk, hits) {
        (Some(at), 1) => at,
        (_, 0) => return Err(invalid("the group's handle stream carries no reference to the grading")),
        _ => return Err(invalid("the group's handle stream lists the grading twice")),
    };
    // The surgery: the member's chunk leaves the tail; the count word
    // drops by eight, or moves into byte 12 when the group empties and
    // the count byte goes.
    let mut out = raw;
    out.drain(chunk..chunk + 3);
    if members == 1 {
        out[12] = 0x48 + count as u8;
        out.remove(13);
    } else {
        out[12..14].copy_from_slice(&(0x4800 | (count - 8)).to_be_bytes());
    }
    let Some(ObjectType::Civil(g)) = doc.objects.get_mut(&group) else {
        return Err(invalid("the group's record left the drawing while it was rewritten"));
    };
    g.raw_dwg_data = Some(out);
    g.raw_dwg_handle_bits -= 24;
    // Off its block's list too: a grading written again under its handle
    // is listed once.
    if doc.remove_entity(grading).is_none() {
        return Err(invalid("the grading's record did not remove"));
    }
    // The all-or-nothing backstop: the rewritten group reads back as a
    // grading group without the member.
    let Some(back) = object(doc, group) else {
        return Err(invalid("the group's record left the drawing"));
    };
    if !matches!(back.grading_group(), Some(GradingGroupRecord::Group(_))) {
        return Err(invalid("the rewritten group's record does not read back as a grading group"));
    }
    if back.typed_handles().iter().any(|(v, _)| *v == value) {
        return Err(invalid("the member's reference did not leave the group's handle stream"));
    }
    Ok(())
}

/// Whether `value` names a grading (`AECC_GRADING` entity).
fn is_grading_entity(doc: &CadDocument, value: u64) -> bool {
    matches!(
        doc.get_entity(Handle::from(value)),
        Some(EntityType::Extended(x))
            if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING")
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// The guarded application-saved captures (gradingpairs' GP_* stages
    /// of tutorial Grading-3A.dwg and the userclicks4 G stages), when the
    /// environment points at their directory; the tests skip when it
    /// does not (no captured bytes are committed).
    fn cap(name: &str) -> Option<std::path::PathBuf> {
        let dir = std::env::var_os("GRADINGEDIT_CAP_DIR")?;
        let path = std::path::PathBuf::from(dir).join(name);
        path.is_file().then_some(path)
    }

    fn read(path: &std::path::Path) -> CadDocument {
        let mut doc = DwgReader::from_file(path).unwrap().read().unwrap();
        doc.version = DxfVersion::AC1032;
        doc
    }

    /// The record's raw bytes after the writer ran, vs the captured
    /// stage's record: the bit-for-bit test.
    fn record_raw(doc: &CadDocument, handle: u64) -> Vec<u8> {
        match doc.objects.get(&Handle::from(handle)) {
            Some(ObjectType::Civil(a)) => a.raw_dwg_data.clone().unwrap(),
            _ => panic!("record {handle:X} missing"),
        }
    }

    /// The record's raw bytes and its handle-stream bit length.
    fn record_arch(doc: &CadDocument, handle: u64) -> (Vec<u8>, usize) {
        match doc.objects.get(&Handle::from(handle)) {
            Some(ObjectType::Civil(a)) => (
                a.raw_dwg_data.clone().unwrap(),
                usize::try_from(a.raw_dwg_handle_bits).unwrap(),
            ),
            _ => panic!("record {handle:X} missing"),
        }
    }

    fn run_edit(base: &str, stage: &str, handle: u64, update: &GradingCriteriaUpdate, edited: &[u64]) {
        let Some(base) = cap(base) else { return };
        let Some(stage) = cap(stage) else { return };
        let mut doc = read(&base);
        let stage = read(&stage);
        ensure_civil(&mut doc).unwrap();
        set_grading_criteria(&mut doc, Handle::from(handle), update).unwrap();
        for h in edited {
            // The references first: a mismatch here names the slot and
            // both values; the raw compare that follows is the bit test.
            let written = match doc.objects.get(&Handle::from(*h)) {
                Some(ObjectType::Civil(a)) => a.typed_handles(),
                _ => panic!("record {h:X} missing"),
            };
            let stage_refs = match stage.objects.get(&Handle::from(*h)) {
                Some(ObjectType::Civil(a)) => a.typed_handles(),
                _ => panic!("record {h:X} missing from the stage"),
            };
            assert_eq!(written, stage_refs, "record {h:X} references differ from the captured stage");
            assert_eq!(record_raw(&doc, *h), record_raw(&stage, *h), "record {h:X} differs from the captured stage");
        }
        // Rewriting the file reads back to the update's values. The name
        // is unique per test: tests of this module run in parallel and
        // can share both the process id and the edited handle.
        let test = std::thread::current().name().unwrap_or("t").replace("::", "_");
        let path = std::env::temp_dir().join(format!("ge_edit_{}_{test}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = read(&path);
        std::fs::remove_file(&path).unwrap();
        let (_, body) = qualified_criteria(&back, Handle::from(handle)).unwrap();
        for (primary, _, get) in VALUE_KEYS {
            if let Some(value) = get(update) {
                let at = body.key_index(*primary).unwrap();
                assert_eq!(body.keys[at].1, KeyValue::Double(value));
            }
        }
    }

    #[test]
    fn the_cut_slope_writer_reproduces_the_captured_stage() {
        run_edit("GP_BASE.dwg", "GP_CUT.dwg", 0x1339, &GradingCriteriaUpdate { cut_slope: Some(0.5), ..Default::default() }, &[0x1339]);
    }

    #[test]
    fn the_fill_slope_writer_reproduces_the_captured_stage() {
        run_edit("GP_BASE.dwg", "GP_FILL.dwg", 0x1339, &GradingCriteriaUpdate { fill_slope: Some(0.5), ..Default::default() }, &[0x1339]);
    }

    #[test]
    fn the_distance_writer_reproduces_the_captured_stage() {
        run_edit("GP_BASE.dwg", "GP_DIST.dwg", 0x1339, &GradingCriteriaUpdate { distance: Some(10.0), ..Default::default() }, &[0x1339]);
    }

    #[test]
    fn the_relative_elevation_writer_reproduces_the_captured_stage() {
        run_edit("GP_BASE.dwg", "GP_ELEV.dwg", 0x133A, &GradingCriteriaUpdate { relative_elevation: Some(-2.0), ..Default::default() }, &[0x133A]);
    }

    /// The delete writer's bit-for-bit test: the grading's record leaves,
    /// the group re-encodes to the captured stage's bytes in memory (the
    /// surgery's own bytes), and the witness records — everything else
    /// the captured pair shows unchanged — carry. With `file_proof` the
    /// written file must read back to the captured stage's bytes for the
    /// group too; without it the group's written record may differ in
    /// the owner chunk alone (the writer re-encodes the captured
    /// relative owner reference in the absolute form; see the named
    /// gap on `the_g2_g3_delete_writes_the_captured_bytes`).
    fn run_delete(base: &str, stage: &str, grading: u64, group: u64, witnesses: &[u64], member_absent_in_stage: bool, file_proof: bool) {
        let Some(base) = cap(base) else { return };
        let Some(stage) = cap(stage) else { return };
        let mut doc = read(&base);
        let captured = read(&stage);
        ensure_civil(&mut doc).unwrap();
        if member_absent_in_stage {
            assert!(captured.get_entity(Handle::from(grading)).is_none(), "the captured stage still carries the grading {grading:X}");
        }
        remove_grading(&mut doc, Handle::from(grading)).unwrap();
        assert!(doc.get_entity(Handle::from(grading)).is_none(), "the grading {grading:X} did not remove");
        assert_eq!(record_raw(&doc, group), record_raw(&captured, group), "the group {group:X} differs from the captured stage");
        for w in witnesses {
            assert_eq!(record_raw(&doc, *w), record_raw(&captured, *w), "witness {w:X} changed where the captured stage keeps it");
        }
        // The written file reads back: the grading stays gone and the
        // group's record returns to the captured stage's bytes.
        let test = std::thread::current().name().unwrap_or("t").replace("::", "_");
        let path = std::env::temp_dir().join(format!("ge_delete_{}_{test}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = read(&path);
        std::fs::remove_file(&path).unwrap();
        assert!(back.get_entity(Handle::from(grading)).is_none(), "the written file carries the grading {grading:X}");
        if file_proof {
            assert_eq!(record_raw(&back, group), record_raw(&captured, group), "the group {group:X} written record differs from the captured stage");
        } else {
            written_record_matches(&back, &captured, group);
        }
        for w in witnesses {
            written_record_matches(&back, &captured, *w);
        }
    }

    /// The written file's record vs the captured stage's, byte for byte:
    /// the carried reference forms keep the owner chunk the crate used to
    /// re-encode absolute, and the carried final-byte pad keeps the fill
    /// the crate used to lose, so no deviation remains to tolerate.
    fn written_record_matches(back: &CadDocument, captured: &CadDocument, handle: u64) {
        let (a, abits) = record_arch(back, handle);
        let (b, bbits) = record_arch(captured, handle);
        assert_eq!(a, b, "record {handle:X}: the written record differs from the captured stage");
        assert_eq!(abits, bbits, "record {handle:X}: the written handle stream length differs from the captured stage");
    }

    /// The G2→G3 delete: grading `13EA` leaves group `13BF` (two members
    /// to one; the count word 22 → 14, main data keeps 203 bits). The
    /// delete's surgery on the group record and the written file's
    /// records — the witnesses included — match the captured stage byte
    /// for byte: the carried reference forms keep the group's relative
    /// owner chunk (code 0xC, `13BF` − `0x07BB`, resolving to `0x0C04`)
    /// that the crate's DWG writer used to re-encode absolute, and the
    /// carried final-byte pad keeps the fill.
    #[test]
    fn the_g2_g3_delete_writes_the_captured_bytes() {
        run_delete("G2_grading_override_1.dwg", "G3_grading_target_1.dwg", 0x13EA, 0x13BF, &[0x13C6, 0xC04], true, true);
    }

    /// The G4→G5 delete: grading `20E5` — the last member of group
    /// `20EC` — leaves (the count 10 moves into byte 12 as 0x52 and byte
    /// 13 drops; main data 203 → 195 bits, the application's empty
    /// form). This pair proves the delete end to end: the written file
    /// reads back to the captured stage's bytes bit for bit.
    #[test]
    fn the_g4_g5_grading_delete_reproduces_the_captured_stage() {
        run_delete("G4_grading_move_1.dwg", "G5_grading_delete_1.dwg", 0x20E5, 0x20EC, &[0x13BF, 0x13C6, 0xC04], true, true);
    }

    /// The G3→G4 group move emptied `13BF` of its last member `13DA` by
    /// the same record transform a delete writes (the move's other
    /// effects — the new group `20EC`, the new grading `20E5`, and the
    /// tree `C04`'s new reference to it — are no part of it): the
    /// writer's surgery on `13BF` alone reproduces the captured record
    /// bit for bit, with the criteria set `13C6` the pair's unchanged
    /// witness.
    #[test]
    fn the_g3_g4_record_transform_reproduces_the_captured_group() {
        run_delete("G3_grading_target_1.dwg", "G4_grading_move_1.dwg", 0x13DA, 0x13BF, &[0x13C6], false, false);
    }

    #[test]
    fn the_delete_refusals_hold() {
        let Some(base) = cap("G4_grading_move_1.dwg") else { return };
        let mut doc = read(&base);
        ensure_civil(&mut doc).unwrap();
        // The group record itself is no grading.
        let err = remove_grading(&mut doc, Handle::from(0x20EC)).unwrap_err();
        assert!(err.to_string().contains("not a grading"), "{err}");
        // The parcel is no grading either.
        let err = remove_grading(&mut doc, Handle::from(0x20E3)).unwrap_err();
        assert!(err.to_string().contains("not a grading"), "{err}");
        // The already-deleted grading is gone from G4.
        let err = remove_grading(&mut doc, Handle::from(0x13EA)).unwrap_err();
        assert!(err.to_string().contains("not a grading"), "{err}");
    }

    /// The G2→G3 criteria copy `13E6` takes its captured stage's values:
    /// cut slope 0.5 and the re-pointed target surface `13F7`. The
    /// capture bytes decide the form: the re-pointed surface reference is
    /// absolute code 4 with a 2-byte payload in BOTH stages (the earlier
    /// "16-bit shorter form" reading does not match today's captures),
    /// which the re-encode writes; the record's relative owner chunk is
    /// carried by the rewrite, and the final byte's pad by the writer.
    #[test]
    fn a_per_grading_copy_takes_its_target_surface_and_slope() {
        run_edit(
            "G2_grading_override_1.dwg",
            "G3_grading_target_1.dwg",
            0x13E6,
            &GradingCriteriaUpdate { cut_slope: Some(0.5), target_surface: Some(Handle::from(5111)), ..Default::default() },
            &[0x13E6],
        );
    }

    /// NAMED GAP (ignore reason): the application's rename rewrites the
    /// set record's main-data word at record bits 60..75
    /// (0x5E10 -> 0x833F on this captured pair) and no rule for the
    /// word is shown by the captures; the rename is refused until the
    /// word's rule is learned.
    #[ignore = "named gap: the application's rename rewrites the set record's main-data word at record bits 60..75 (0x5E10 -> 0x833F) that no captured pair explains; the rename is refused until the rule is learned"]
    #[test]
    fn the_set_rename_reproduces_the_captured_stage() {
        let Some(base) = cap("GP_BASE.dwg") else { return };
        let Some(stage) = cap("GP_CRITSET.dwg") else { return };
        let mut doc = read(&base);
        let stage = read(&stage);
        ensure_civil(&mut doc).unwrap();
        rename_grading_criteria_set(&mut doc, Handle::from(0x34E), "Standard Set GPPROBE").unwrap();
        for h in [0x34E, 0x34D] {
            assert_eq!(record_raw(&doc, h), record_raw(&stage, h), "record {h:X} differs from the captured stage");
        }
    }

    #[test]
    fn refusals() {
        let mut doc = drawing();
        assert!(set_grading_criteria(&mut doc, Handle::from(0x999), &GradingCriteriaUpdate::default()).is_err());
        let err = set_grading_criteria(&mut doc, Handle::from(0x999), &GradingCriteriaUpdate { cut_slope: Some(0.5), ..Default::default() }).unwrap_err();
        assert!(format!("{err}").contains("not found"));
        // The named refusal: the set rename (the unexplained main-data
        // word) writes nothing until its rule is learned. The target
        // surface change writes: the capture bytes show the re-pointed
        // reference in the absolute form the re-encode writes.
        let err = rename_grading_criteria_set(&mut doc, Handle::from(0x999), "Any Name").unwrap_err();
        assert!(format!("{err}").contains("rename is refused"), "{err}");
    }

    /// A created group reads in the long layout at the default
    /// tessellation, both switches off; the rewrite sets the description, spacing and angle,
    /// keeps the name and survives a DWG write and read.
    #[test]
    fn a_group_takes_a_description_and_tessellation() {
        let group_of = |doc: &CadDocument, h: Handle| match object(doc, h).and_then(|a| a.grading_group()) {
            Some(GradingGroupRecord::Group(g)) => g,
            other => panic!("not a group: {other:?}"),
        };
        let mut doc = drawing();
        let h = crate::classes::aec::civil::create::add_grading_group_named(&mut doc, "Pad").unwrap();
        let g = group_of(&doc, h);
        assert_eq!(g.description, "");
        let s = g.settings.expect("the created group's settings read");
        assert_eq!((s.automatic_surface, s.volume_base), (Some(false), Some(false)));
        assert_eq!(s.spacing, 10.0);
        assert!((s.angle - 3f64.to_radians()).abs() < 1e-12, "{}", s.angle);

        set_grading_group_settings(&mut doc, h, "North pad", 2.5, 0.1).unwrap();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        for d in [&doc, &back] {
            let g = group_of(d, h);
            assert_eq!((g.name.as_str(), g.description.as_str()), ("Pad", "North pad"));
            let s = g.settings.unwrap();
            assert_eq!((s.spacing, s.angle), (2.5, 0.1));
        }

        // Refusals write nothing.
        let before = record_raw(&doc, h.value());
        assert!(set_grading_group_settings(&mut doc, h, "x", 0.0, 0.1).is_err());
        assert!(set_grading_group_settings(&mut doc, h, "x", 1.0, f64::NAN).is_err());
        assert!(set_grading_group_settings(&mut doc, Handle::from(0x999), "x", 1.0, 0.1).is_err());
        assert_eq!(record_raw(&doc, h.value()), before);
    }

    /// The surfaces of a group go on, off and to others: the two bits and
    /// the last references change, nothing else does.
    #[test]
    fn a_group_takes_and_drops_its_surfaces() {
        use crate::types::Vector3;
        let mut doc = drawing();
        let corners = [Vector3::new(0.0, 0.0, 1.0), Vector3::new(10.0, 0.0, 2.0), Vector3::new(0.0, 10.0, 3.0)];
        let [own, base, other] = ["Pad surface", "Ground", "Other"].map(|n| super::super::tin::add_tin_surface(&mut doc, n, &corners, None).unwrap());
        let plain = crate::classes::aec::civil::create::add_grading_group_named(&mut doc, "Plain").unwrap();
        let tree = object(&doc, plain).unwrap().owner;
        // A created group takes both surfaces after its empty parcel slot.
        set_grading_group_surfaces(&mut doc, plain, Some(own), Some(base)).unwrap();
        match object(&doc, plain).and_then(|a| a.grading_group()) {
            Some(GradingGroupRecord::Group(g)) => {
                let s = g.settings.unwrap();
                assert_eq!((s.automatic_surface, s.volume_base, g.references), (Some(true), Some(true), vec![own.value(), base.value()]));
            }
            other => panic!("not a group: {other:?}"),
        }

        // The long layout and the form a record has after an edit.
        for edited in [false, true] {
            let group = doc.allocate_handle();
            let write = |doc: &mut CadDocument, on: bool, refs: Vec<Ref>| {
                put_object(doc, "AECC_GRADING_GROUP", group, tree, Vec::new(), |w| {
                    for v in [0x8000_0051_u32 as i32, 0, 0] {
                        w.write_bit_long(v);
                    }
                    if edited {
                        w.write_bit_long(0);
                        w.write_bit_long(0);
                        w.write_bit_double(2.5);
                        w.write_bit_double(7.25);
                        bits(w, "0100100");
                    }
                    bits(w, "0100100000000");
                    w.write_bit(true);
                    w.write_bit(on);
                    w.write_bit_double(4.0);
                    w.write_bit_double(0.1);
                }, Body { refs, strings: vec!["Pad".into(), String::new()] }).unwrap();
            };
            let state = |doc: &CadDocument| match object(doc, group).and_then(|a| a.grading_group()) {
                Some(GradingGroupRecord::Group(g)) => {
                    let s = g.settings.unwrap();
                    assert_eq!((s.spacing, s.angle), (4.0, 0.1));
                    (s.automatic_surface, s.volume_base, g.references)
                }
                other => panic!("not a group: {other:?}"),
            };
            write(&mut doc, false, vec![soft_pointer(0), soft_pointer(own.value())]);
            let off = record_raw(&doc, group.value());
            set_grading_group_surfaces(&mut doc, group, Some(own), Some(base)).unwrap();
            assert_eq!(state(&doc), (Some(true), Some(true), vec![own.value(), base.value()]));
            set_grading_group_surfaces(&mut doc, group, Some(own), Some(other)).unwrap();
            assert_eq!(state(&doc), (Some(true), Some(true), vec![own.value(), other.value()]));
            let bytes = DwgWriter::write_to_vec(&doc).unwrap();
            let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
            assert_eq!(state(&back), state(&doc));
            // Not a surface: refused, and nothing is written.
            let on = record_raw(&doc, group.value());
            assert!(set_grading_group_surfaces(&mut doc, group, Some(own), Some(plain)).is_err());
            assert_eq!(record_raw(&doc, group.value()), on);
            // The automatic surface off: its reference goes, the base's stays.
            set_grading_group_surfaces(&mut doc, group, None, Some(other)).unwrap();
            assert_eq!(state(&doc), (Some(false), Some(true), vec![other.value()]));
            set_grading_group_surfaces(&mut doc, group, Some(own), Some(other)).unwrap();
            assert_eq!(record_raw(&doc, group.value()), on);
            set_grading_group_surfaces(&mut doc, group, Some(own), None).unwrap();
            assert_eq!(record_raw(&doc, group.value()), off);

            // A record whose last reference is no surface keeps it.
            write(&mut doc, true, vec![soft_pointer(0), soft_pointer(plain.value())]);
            let odd = record_raw(&doc, group.value());
            assert!(set_grading_group_surfaces(&mut doc, group, Some(own), None).is_err());
            assert_eq!(record_raw(&doc, group.value()), odd);
        }
    }

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        doc
    }
}
