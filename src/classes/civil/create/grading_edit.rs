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
use crate::classes::arch::ArchObject;
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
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

/// The value keys one named criteria field is stored under: the primary
/// id and the record's copy of the same value (the slopes only — the
/// captured cut and fill changes each flip two stored copies; the other
/// fields are stored once). See the gradingpairs lane's FIELDS.md.
const VALUE_KEYS: &[(u16, u16, fn(&GradingCriteriaUpdate) -> Option<f64>)] = &[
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
struct CriteriaBody {
    head: i32,
    /// The two id lists after the head (a criteria's derived ids and a
    /// second list), carried as read.
    first: Vec<i32>,
    second: Vec<i32>,
    /// The bit after the zero long that closes the lists.
    tail_bit: bool,
    /// The record's tail after the walked keys: 29 bits in every
    /// captured criteria record and stage (a bit-short word then an
    /// alternating filler run), byte-identical across every captured
    /// criteria edit — carried verbatim, never derived.
    tail: Vec<bool>,
    /// The keys: full key words (flags carried) with their values.
    keys: Vec<(u32, KeyValue)>,
}

impl CriteriaBody {
    fn parse(data: &[u8], start: usize, end: usize) -> Option<Self> {
        let mut b = Bits::new(data, start, end);
        let head = b.bit_long()?;
        let list = |b: &mut Bits| {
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

    fn write(&self, w: &mut DwgMergedWriter) {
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
    fn set_value_keys(&mut self, ids: &[u16], value: f64) -> usize {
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
fn qualified_criteria(doc: &CadDocument, handle: Handle) -> Result<(ArchObject, CriteriaBody), DxfError> {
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
    if update.target_surface.is_some() {
        // NAMED REFUSAL (until the gap closes): the application writes
        // the re-pointed surface reference of the grading's own
        // criteria copy in the shorter reference form the record
        // already carries (16 bits where re-encoding produces 24), and
        // no rule for choosing that form is shown by the captures. A
        // reference-changing write would not match the application, so
        // nothing is written; the value changes (cut, fill, distance,
        // elevation) stay writable.
        return Err(invalid("the target surface change is refused: the application writes the re-pointed reference in a shorter reference form whose rule no captured pair shows; the surface change is not written (the value changes stay writable)"));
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
#[expect(unreachable_code, reason = "the proven rename flow body is kept below the named refusal until the set record's main-data word rule is learned")]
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

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::ensure_civil;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::objects::ObjectType;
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
            Some(ObjectType::Arch(a)) => a.raw_dwg_data.clone().unwrap(),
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
                Some(ObjectType::Arch(a)) => a.typed_handles(),
                _ => panic!("record {h:X} missing"),
            };
            let stage_refs = match stage.objects.get(&Handle::from(*h)) {
                Some(ObjectType::Arch(a)) => a.typed_handles(),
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

    /// NAMED GAP (ignore reason): the application re-points the copy's
    /// surface reference AND writes it in the shorter reference form
    /// the record already carries (16 bits where re-encoding produces
    /// 24); no rule for that form is shown by the captures, so the
    /// surface change is refused and this stage is not reproduced yet.
    #[ignore = "named gap: the copy's re-pointed surface reference is written by the application in a shorter reference form whose rule no captured pair shows; the target surface change is refused until the rule is learned"]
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
        // The named refusals: the target surface change (the shorter
        // reference form) and the set rename (the unexplained main-data
        // word) write nothing until their rules are learned.
        let err = set_grading_criteria(&mut doc, Handle::from(0x999), &GradingCriteriaUpdate { target_surface: Some(Handle::from(0x1)), ..Default::default() }).unwrap_err();
        assert!(format!("{err}").contains("target surface change is refused"), "{err}");
        let err = rename_grading_criteria_set(&mut doc, Handle::from(0x999), "Any Name").unwrap_err();
        assert!(format!("{err}").contains("rename is refused"), "{err}");
    }

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        doc
    }
}
