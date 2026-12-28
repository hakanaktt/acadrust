//! The minimal grading-entity writer: a record whose unmapped parts are
//! taken verbatim from a record the application wrote (the adopt-test
//! design, artifact 2026-11-26T06-dawn/gradtail/).
//!
//! ```text
//! the constant 132-bit schema head (the six words below, the lot lines'
//!   schema word 0x10025F04, three more words — the reader's class body
//!   of an AEC entity opens with it, no version word),
//! 137 verbatim bits of a source record (its head word and header body),
//! BS 0, BS 0, BD x, y, z (the anchor), BS 16, BS k, BD x, y, z (the
//!   record's bit-verbatim copy of the anchor),
//! k × (BS 1, BS 1, BS v_i; between the sections of a k = 2 record: the
//!   second point), BS 0,
//! the run (BS 0, BS 0 for the 744-bit form; BS flag, BS a, BS b with
//!   flag 2 ⇒ a == b otherwise),
//! '00' + 607 (0x25F), one 0 pad bit
//! handles: soft pointer 0, hard pointer parcel, hard ownership 0, hard
//!   pointer 0, hard pointer label style, soft pointer 0
//! ```
//!
//! The 137 opening bits, the section counters and the run have no
//! derivation from typed fields (the header body is not BS/BD-parseable;
//! the counters behave as creation/save-order counters) — so they go in
//! verbatim from [`GradingSkeleton`], the way the application's own clone
//! path keeps them, and the app is expected to recompute them on save
//! (it rewrote exactly these regions and kept the skeleton in the
//! recorded #602 clone experiment). The anchor and its copy are typed.

use super::super::parcel_segments::SCHEMA;
use super::support::*;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;
use std::fmt::Write as _;

/// The verbatim parts of a source grading record: everything the writer
/// cannot derive. Extracted from a record the application wrote (the
/// class stream after the constant 132-bit schema head, bits [0, 137),
/// then the counters and the run).
#[derive(Debug, Clone, PartialEq)]
pub struct GradingSkeleton {
    /// The source record's 137 unmapped opening bits: its per-record head
    /// word ('00' + a 16-bit value) and its header body — the region the
    /// application rewrites on save. `'0'`/`'1'` characters, MSB first.
    pub head_bits: String,
    /// The record's section count (1, or 2 in the four 998-bit records).
    pub k: i16,
    /// One counter per section, in order.
    pub section_counters: Vec<i16>,
    /// The second point of a k = 2 record (differs from the anchor there).
    pub second_point: Option<[f64; 3]>,
    /// The run: `[0, 0, 0]` writes the 744-bit form (two 0 shorts after
    /// the terminator); otherwise flag, a, b with flag 1 or 2 and a == b
    /// when flag is 2, as every observed record stores.
    pub run: [i16; 3],
    /// The record's text stream, verbatim from the source record (two
    /// empty strings and one label-template string in every observed
    /// record; the application reads it after the fields).
    pub texts: Vec<String>,
}

impl GradingSkeleton {
    fn validate(&self) -> Result<(), DxfError> {
        if self.head_bits.len() != 137 || !self.head_bits.bytes().all(|b| b == b'0' || b == b'1') {
            return Err(invalid("the skeleton's head is not 137 bits"));
        }
        if !matches!(self.k, 1 | 2) || self.section_counters.len() != self.k as usize {
            return Err(invalid("a grading skeleton needs one counter per section (k = 1 or 2)"));
        }
        if (self.k == 2) != self.second_point.is_some() {
            return Err(invalid("a two-section grading skeleton needs its second point"));
        }
        let [flag, a, b] = self.run;
        if (flag, a, b) != (0, 0, 0)
            && (!matches!(flag, 1 | 2) || (flag == 2 && a != b)) {
                return Err(invalid("the run is neither the 744-bit form nor flag a b with flag 1 or 2 (a == b when flag is 2)"));
            }
        Ok(())
    }
}

/// The grading head-pool constant: the record's four (4-bit tag :
/// 28-bit value) slots at class bits [132, 269) — the head of
/// Grading-3A.dwg's 13DA record as the application wrote it (744/770-bit
/// corpus, framing-ok `'0001' + 4×(4:28) + '01010'` form).
///
/// Why a constant and why this tuple: the corpus census (94
/// `AECC_GRADING` records, 2026-11-30) shows the head slots form a small
/// repeating pool (26/26/28/31 distinct values per slot, 36 distinct
/// whole heads), and the application accept-test (2026-11-30) adopted
/// emissions carrying this head — and heads from three unrelated
/// lineages — as managed `AeccDbGrading` records (4/4: open without a
/// message, audit 0, save first-try, fresh reload managed) while keeping
/// every head bit-identical through the adopt-save: the application
/// rewrites only the app-owned tail (the `BS 16` word, the section
/// counter, the run) and never the head. This tuple is the head of the
/// recorded 3/3-adopted emission (docs/civil-write.md §3p), so an
/// emission built on it reproduces a record the application has adopted
/// bit for bit. The other pool heads stay unshipped: they are recorded
/// donor evidence, not forms with a direct adopt verdict of their own.
pub const GRADING_POOL_HEAD: [(u8, u32); 4] = [(0, 0), (0, 0), (4, 0x0600_0000), (1, 0x0246_9E3C)];

/// The framing around the pool slots: the corpus' framing-ok form
/// (`'0001'` before the four slots, `'01010'` after — 15 of the 94
/// census records carry other trailing bits and are not emitted).
const POOL_HEAD_PREFIX: &str = "0001";
const POOL_HEAD_SUFFIX: &str = "01010";

fn pool_head_bits(head: &[(u8, u32); 4]) -> String {
    let mut b = String::with_capacity(137);
    b.push_str(POOL_HEAD_PREFIX);
    for (tag, value) in head {
        write!(b, "{tag:04b}{value:028b}").unwrap();
    }
    b.push_str(POOL_HEAD_SUFFIX);
    b
}

impl GradingSkeleton {
    /// The source-free skeleton: the documented pool head
    /// ([`GRADING_POOL_HEAD`]) plus the recorded adopted emission's
    /// constants — one section, its counter 139, the run (1, 1, 12), the
    /// recorded three texts. Everything the application rewrites on
    /// adopt (the counter, the run, the `BS 16` word) keeps its recorded
    /// emitted value; the anchor is the caller's typed input (pass the
    /// skeleton to [`add_grading_minimal`], or use
    /// [`add_grading_pool_head`]).
    pub fn pool() -> GradingSkeleton {
        GradingSkeleton {
            head_bits: pool_head_bits(&GRADING_POOL_HEAD),
            k: 1,
            section_counters: vec![139],
            second_point: None,
            run: [1, 1, 12],
            texts: vec![String::new(), String::new(), "<[67326721(2449)]> : <[67112990(2449)]>".into()],
        }
    }
}

/// Adds a minimal grading entity whose head is the documented pool
/// constant ([`GRADING_POOL_HEAD`]) — the source-free form of
/// [`add_grading_minimal`]: no per-record data to copy, the anchor and
/// layer are the only inputs, and both references are null (the
/// verified form; the application re-points them on save). The
/// application rewrites the app-owned tail on its first save (the
/// recorded 770 → 744-bit normalization) and keeps the head and the
/// mapped skeleton bit for bit; the record's solution state stays
/// app-owned — this writer does not synthesize it.
pub fn add_grading_pool_head(doc: &mut CadDocument, anchor: [f64; 3], layer: Option<&str>) -> Result<Handle, DxfError> {
    add_grading_minimal(doc, Handle::NULL, Handle::NULL, &GradingSkeleton::pool(), anchor, layer)
}

/// Adds the grading the application gives a face of a site that a
/// feature line closes outside every parcel (FX04, FX07; acadrust#1012),
/// at `anchor` (the face's label point, at the mean elevation of the
/// nodes round it). The skeleton is the record the application wrote for
/// the lens in acadrust#1012's `parcel-free-double-crossing.dwg`: the
/// pool head with every slot 0, one section with counter 2, the 744-bit
/// run, on layer 0; the references are null, as [`add_grading_minimal`]
/// writes them.
pub(super) fn add_face_grading(doc: &mut CadDocument, anchor: [f64; 3]) -> Result<Handle, DxfError> {
    add_grading_minimal(doc, Handle::NULL, Handle::NULL, &face_skeleton(), anchor, None)
}

pub(super) fn face_skeleton() -> GradingSkeleton {
    GradingSkeleton { head_bits: pool_head_bits(&[(0, 0); 4]), section_counters: vec![2], run: [0, 0, 0], ..GradingSkeleton::pool() }
}

/// Moves the grading of a face to `anchor` (the label of the part of the
/// face it stays with, at the mean elevation of the part's nodes), keeping
/// its record's references: the application rewrites the grading of a
/// face a feature line splits so (measured: (1025, 45, 2.5) to
/// (1025, 42.5, 0), the site and label style kept).
pub(super) fn move_face_grading(doc: &mut CadDocument, grading: Handle, anchor: [f64; 3]) -> Result<(), DxfError> {
    let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(grading) else { return Err(invalid("the face's grading is missing")) };
    let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("the face's grading is not a grading")) };
    if a.dxf_name != "AECC_GRADING" {
        return Err(invalid("the face's grading is not a grading"));
    }
    let refs = a.typed_handles();
    let (site, label_style) = (refs.get(1).map_or(0, |r| r.0), refs.get(4).map_or(0, |r| r.0));
    let common = x.common.clone();
    write_grading(doc, common, Handle::new(site), Handle::new(label_style), &face_skeleton(), anchor)?;
    Ok(())
}

/// The anchor a grading record holds, read by the record's grammar (see
/// [`write_grading`]): the six head shorts, the schema long, three
/// shorts, the 137-bit pool head, two shorts, the anchor, the `16, k`
/// shorts (16, or 17 once the application saved it) and the anchor again.
/// A record whose fields do not check out gives `None`. The anchor is
/// where the grading's center marker and label stand.
pub fn grading_anchor(doc: &CadDocument, grading: Handle) -> Option<[f64; 3]> {
    let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(grading) else { return None };
    let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { return None };
    let (data, start, end) = a.main_stream()?;
    read_to_sections(&mut super::super::bits::Bits::new(data, start, end)).map(|x| x.0)
}

/// The second point of a grading record of two sections (a grading parted
/// in two faces where its footprint crosses its target: the second face's
/// marker); `None` for one of one section.
pub fn grading_second_anchor(doc: &CadDocument, grading: Handle) -> Option<[f64; 3]> {
    let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(grading) else { return None };
    let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { return None };
    let (data, start, end) = a.main_stream()?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    let (_, k, _) = read_to_sections(&mut b)?;
    (k == 2).then_some(())?;
    for _ in 0..3 {
        b.bit_short()?;
    }
    Some([b.bit_double()?, b.bit_double()?, b.bit_double()?])
}

/// A grading record's fields up to its sections (see [`grading_anchor`]):
/// its anchor, section count and where the anchor's two copies' doubles
/// start, the cursor at the first section.
fn read_to_sections(b: &mut super::super::bits::Bits<'_>) -> Option<([f64; 3], i16, [usize; 6])> {
    for _ in 0..6 {
        b.bit_short()?;
    }
    b.bit_long()?;
    for _ in 0..3 {
        b.bit_short()?;
    }
    b.skip(137)?;
    b.bit_short()?;
    b.bit_short()?;
    let point = |b: &mut super::super::bits::Bits<'_>, at: &mut [usize]| -> Option<[f64; 3]> {
        let mut p = [0.0; 3];
        for (v, a) in p.iter_mut().zip(at) {
            *a = b.pos;
            *v = b.bit_double()?;
        }
        Some(p)
    };
    let mut at = [0; 6];
    let p = point(b, &mut at[..3])?;
    matches!(b.bit_short()?, 16 | 17).then_some(())?;
    let k = b.bit_short().filter(|k| (1..=8).contains(k))?;
    let q = point(b, &mut at[3..])?;
    (p == q && p.iter().all(|v| v.is_finite())).then_some((p, k, at))
}

/// The graph faces a grading record's sections name (their counters).
pub(super) fn grading_faces(doc: &CadDocument, grading: Handle) -> Option<Vec<i16>> {
    sections_and_run(doc, grading).map(|x| x.0)
}

/// A grading record's run: flag, a, b (`[0, 0, 0]` for the 744-bit form).
pub(super) fn grading_run(doc: &CadDocument, grading: Handle) -> Option<[i16; 3]> {
    sections_and_run(doc, grading).map(|x| x.1)
}

fn sections_and_run(doc: &CadDocument, grading: Handle) -> Option<(Vec<i16>, [i16; 3])> {
    let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity(grading) else { return None };
    let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { return None };
    (a.dxf_name == "AECC_GRADING").then_some(())?;
    let (data, start, end) = a.main_stream()?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    let (_, k, _) = read_to_sections(&mut b)?;
    let mut faces = Vec::new();
    for i in 0..k {
        b.bit_short()?;
        b.bit_short()?;
        faces.push(b.bit_short()?);
        if i + 1 < k {
            for _ in 0..3 {
                b.bit_double()?;
            }
        }
    }
    (b.bit_short()? == 0).then_some(())?;
    let (flag, a1) = (b.bit_short()?, b.bit_short()?);
    let run = if flag == 0 && a1 == 0 { [0, 0, 0] } else { [flag, a1, b.bit_short()?] };
    Some((faces, run))
}

/// What a face's grading keeps of the face once a closed footprint's
/// grading changes it: the new face's label point, extents (min x, min y,
/// max x, max y) and elevation.
pub(super) struct FaceShape {
    pub label: [f64; 2],
    pub extents: [f64; 4],
    pub z: f64,
}

/// Points the section of grading record `grading` that names graph face
/// `from` at `to` instead (a closed footprint's grading gives the face
/// inside it a new id; measured, the face's own grading follows it), and,
/// with `shape`, fits the record to the face's new shape. Patched in place:
/// both ids take the counter's one-byte form, every double its full one.
///
/// The region record (507 bytes, the application's grading of a closed
/// feature line's inside face) keeps, measured (2026-12-24, three records
/// and one rewritten), all at the face's elevation: its anchor at the
/// face's label point, and in its head, as raw doubles, a point at the
/// face's lower left extent plus 0.1 each way (byte 24) and a five-point
/// ring round the face's extents (after a count of 5, byte 188).
/// `from` names the section that holds the face; `None`, the record's
/// one section (a holder an erased grading let go of keeps a stale id).
pub(super) fn refit_face_grading(doc: &mut CadDocument, grading: Handle, from: Option<i32>, to: i32, shape: Option<&FaceShape>) -> Result<(), DxfError> {
    let (Ok(from), Ok(to)) = (from.map(u8::try_from).transpose(), u8::try_from(to)) else {
        return Err(invalid("a graph face id past 255 would change the width of the grading that holds the face"));
    };
    let unread = || invalid("the grading that holds the footprint's inside face is not one this crate reads");
    let Some(crate::entities::EntityType::Extended(x)) = doc.get_entity_mut(grading) else { return Err(unread()) };
    let crate::entities::ExtendedEntityData::Civil(a) = &mut x.data else { return Err(unread()) };
    let (counter, anchor_at) = {
        let (data, start, end) = a.main_stream().ok_or_else(unread)?;
        let mut b = super::super::bits::Bits::new(data, start, end);
        let (_, k, anchor_at) = read_to_sections(&mut b).ok_or_else(unread)?;
        let mut found = None;
        for i in 0..k {
            (b.bit_short() == Some(1) && b.bit_short() == Some(1)).then_some(()).ok_or_else(unread)?;
            let at = b.pos;
            let v = b.bit_short().ok_or_else(unread)?;
            // The one-byte form: '01' and the byte.
            if (from.is_none() && k == 1 || from.is_some_and(|f| v == i16::from(f))) && super::super::bits::Bits::new(data, at, end).bits(2) == Some(0b01) {
                found = Some(at + 2);
            }
            if i + 1 < k {
                for _ in 0..3 {
                    b.bit_double().ok_or_else(unread)?;
                }
            }
        }
        (found.ok_or_else(|| invalid("the grading that holds the footprint's inside face names no section of it"))?, anchor_at)
    };
    let raw = a.raw_dwg_data.as_mut().ok_or_else(unread)?;
    put(raw, counter, &bits_of(&[to]));
    let Some(shape) = shape else { return Ok(()) };
    // The record's anchor (both copies) is the face's label point; its
    // head keeps the corner point and the ring as raw doubles.
    const CORNER: usize = 24;
    const RING: usize = 188;
    let raw_at = |raw: &[u8], i: usize| raw.get(i..i + 8).map(|b| f64::from_le_bytes(b.try_into().unwrap()));
    let full = |raw: &[u8], at: usize| super::super::bits::Bits::new(raw, at, raw.len() * 8).bits(2) == Some(0);
    let region = raw.len() == 507
        && raw[RING - 4..RING] == 5u32.to_le_bytes()
        && (0..3).all(|i| raw_at(raw, RING + 8 * i) == raw_at(raw, RING + 96 + 8 * i))
        && raw_at(raw, CORNER + 16) == raw_at(raw, RING + 16)
        && anchor_at.iter().all(|at| full(raw, *at));
    if !region {
        return Err(invalid("the grading of a closed footprint's inside face is not the region record this writer fits to the face"));
    }
    let [x0, y0, x1, y1] = shape.extents;
    let z = shape.z;
    let label = [shape.label[0], shape.label[1], z];
    if label.iter().any(|v| v.to_bits() == 0 || *v == 1.0 || !v.is_finite()) {
        return Err(invalid("the face's label point takes a double of another width (0 or 1)"));
    }
    for (at, v) in anchor_at.iter().zip(label.iter().chain(&label)) {
        put(raw, *at, &[false, false].into_iter().chain(bits_of(&v.to_le_bytes())).collect::<Vec<_>>());
    }
    // The head's doubles are the record's graphics (its corner point and
    // the ring round it): patched there and in the record's own copy.
    let doubles = |p: &[[f64; 3]]| -> Vec<u8> { p.iter().flatten().flat_map(|v| v.to_le_bytes()).collect() };
    let ring = [[x0, y0], [x1, y0], [x1, y1], [x0, y1], [x0, y0]].map(|p| [p[0], p[1], z]);
    let swaps = [(CORNER, doubles(&[[x0 + 0.1, y0 + 0.1, z]])), (RING, doubles(&ring))].map(|(at, new)| (raw[at..at + new.len()].to_vec(), new, at));
    for (_, new, at) in &swaps {
        raw[*at..*at + new.len()].copy_from_slice(new);
    }
    let graphics = x.common.graphic_data.as_mut().ok_or_else(|| invalid("the region record keeps no graphics"))?;
    if !swaps.iter().all(|(old, new, _)| swap(graphics, old, new)) {
        return Err(invalid("the region record's graphics do not hold its ring as read"));
    }
    Ok(())
}

/// Puts `new` for every `old` in `bytes` (the same length); whether any.
fn swap(bytes: &mut [u8], old: &[u8], new: &[u8]) -> bool {
    let mut any = false;
    let mut i = 0;
    while i + old.len() <= bytes.len() {
        if bytes[i..i + old.len()] == *old {
            bytes[i..i + old.len()].copy_from_slice(new);
            any = true;
            i += old.len();
        } else {
            i += 1;
        }
    }
    any
}

/// The bits of `bytes`, each byte MSB first.
fn bits_of(bytes: &[u8]) -> Vec<bool> {
    bytes.iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1)).collect()
}

/// Writes `bits` into `raw` from bit `at`.
fn put(raw: &mut [u8], at: usize, bits: &[bool]) {
    for (k, bit) in bits.iter().enumerate() {
        let (i, mask) = ((at + k) / 8, 1u8 << (7 - (at + k) % 8));
        if *bit {
            raw[i] |= mask;
        } else {
            raw[i] &= !mask;
        }
    }
}

/// Adds a minimal grading entity: `skeleton` (verbatim from a source
/// record the application wrote) around the typed `anchor`. This is the
/// adopt-test writer, verified against the reference application end to
/// end (docs/civil-write.md §3p): opened read-only the record resolves as
/// a first-class `AeccDbGrading`; one application save rewrites exactly
/// the unnamed regions (the `BS 16` word 16→17, the second section
/// header 1→0, the counter, the run — 770 → 744 bits here) and keeps the
/// mapped skeleton bit for bit, re-pointing the record's null references
/// into its own tree.
///
/// Both references are therefore written null — `parcel` and
/// `label_style` must be [`Handle::NULL`]. Hard-pointing a fresh
/// drawing's objects has not been verified and wedged the reference
/// application once (2026-11-26: an open that never completed, the
/// session lost to it); the verified emission is the null-reference one.
///
/// The record carries no geometry (the solution lives in the site's
/// topology) and no graphic image; the application adds one on save.
/// `layer` defaults to `"0"`.
pub fn add_grading_minimal(doc: &mut CadDocument, parcel: Handle, label_style: Handle, skeleton: &GradingSkeleton, anchor: [f64; 3], layer: Option<&str>) -> Result<Handle, DxfError> {
    skeleton.validate()?;
    if parcel != Handle::NULL || label_style != Handle::NULL {
        return Err(invalid("the adopt-test writer writes null references (the application re-points them on save); non-null references are not verified"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = crate::entities::EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..crate::entities::EntityCommon::default()
    };
    write_grading(doc, common, parcel, label_style, skeleton, anchor)
}

pub(super) fn write_grading(doc: &mut CadDocument, common: crate::entities::EntityCommon, parcel: Handle, label_style: Handle, skeleton: &GradingSkeleton, anchor: [f64; 3]) -> Result<Handle, DxfError> {
    write_grading_refs(doc, common, parcel, label_style, skeleton, anchor, true)
}

/// [`write_grading`], the trailing null reference left out without
/// `trailing` (a face's grading the application wrote keeps five, and an
/// infill made of it too).
pub(super) fn write_grading_refs(doc: &mut CadDocument, common: crate::entities::EntityCommon, parcel: Handle, label_style: Handle, skeleton: &GradingSkeleton, anchor: [f64; 3], trailing: bool) -> Result<Handle, DxfError> {
    if !anchor.iter().all(|v| v.is_finite()) {
        return Err(invalid("the grading anchor needs finite coordinates"));
    }
    let head_bits = skeleton.head_bits.clone();
    let k = skeleton.k;
    let counters = skeleton.section_counters.clone();
    let second = skeleton.second_point;
    let run = skeleton.run;
    let texts = skeleton.texts.clone();
    put_entity(doc, "AECC_GRADING", common, |w| {
        for word in [80i16, 256, 0xC76Au16 as i16, 80, 80, 0] {
            w.write_bit_short(word);
        }
        w.write_bit_long(SCHEMA as i32);
        for word in [80i16, 0x1540, 0xC1C0u16 as i16] {
            w.write_bit_short(word);
        }
        bits(w, &head_bits);
        w.write_bit_short(0);
        w.write_bit_short(0);
        for v in anchor {
            w.write_bit_double(v);
        }
        w.write_bit_short(16);
        w.write_bit_short(k);
        for v in anchor {
            w.write_bit_double(v);
        }
        for i in 0..k {
            w.write_bit_short(1);
            w.write_bit_short(1);
            w.write_bit_short(counters[i as usize]);
            if i + 1 < k {
                for v in second.unwrap_or(anchor) {
                    w.write_bit_double(v);
                }
            }
        }
        w.write_bit_short(0);
        // The run: the 744-bit form keeps two 0 shorts; otherwise flag, a, b.
        if run == [0, 0, 0] {
            w.write_bit_short(run[0]);
            w.write_bit_short(run[1]);
        } else {
            for v in run {
                w.write_bit_short(v);
            }
        }
        // The terminator: '00' + 607 (0x25F) little-endian, one 0 pad bit.
        w.write_2bits(0);
        w.write_byte(0x5F);
        w.write_byte(0x02);
        w.write_bit(false);
    }, Body {
        refs: vec![
            soft_pointer(0),
            hard_pointer(parcel.value()),
            Ref(crate::io::dwg::dwg_reference_type::DwgReferenceType::HardOwnership, 0),
            hard_pointer(0),
            hard_pointer(label_style.value()),
        ]
        .into_iter()
        .chain(trailing.then(|| soft_pointer(0)))
        .collect(),
        strings: texts,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn skeleton(head_bits: &str, k: i16, counters: &[i16], second: Option<[f64; 3]>, run: [i16; 3]) -> GradingSkeleton {
        GradingSkeleton {
            head_bits: head_bits.into(),
            k,
            section_counters: counters.to_vec(),
            second_point: second,
            run,
            texts: vec![String::new(), String::new(), "<[67326721(2449)]> : <[67112990(2449)]>".into()],
        }
    }

    #[test]
    fn rejects_a_bad_skeleton() {
        let bits = "0".repeat(137);
        assert!(skeleton("01", 1, &[139], None, [1, 1, 12]).validate().is_err());
        assert!(skeleton(&bits, 3, &[1, 2, 3], None, [1, 1, 12]).validate().is_err());
        assert!(skeleton(&bits, 1, &[], None, [1, 1, 12]).validate().is_err());
        assert!(skeleton(&bits, 2, &[1, 2], None, [1, 1, 12]).validate().is_err());
        skeleton(&bits, 1, &[1], None, [2, 1, 1]).validate().unwrap();
        assert!(skeleton(&bits, 1, &[1], None, [2, 1, 2]).validate().is_err());
        assert!(skeleton(&bits, 1, &[1], None, [2, 1, 3]).validate().is_err());
        assert!(skeleton(&bits, 1, &[1], None, [3, 1, 1]).validate().is_err());
    }

    #[test]
    fn refuses_non_null_references() {
        let mut doc = CadDocument::new();
        doc.version = crate::types::DxfVersion::AC1032;
        let skel = skeleton(
            "00010000000000000000000000000000000000000000000000000000000000000000010001100000000000000000000000000001001001000110100111100011110001010",
            1, &[139], None, [1, 1, 12],
        );
        let made = add_grading_minimal(&mut doc, Handle::new(0x78), Handle::NULL, &skel, [0.0; 3], None);
        made.unwrap_err();
    }

    /// The pool head is the recorded census constant: the framing-ok
    /// 137-bit form carrying exactly Grading-3A.dwg's 13DA slots
    /// (0,0)(0,0)(4,0x6000000)(1,0x2469E3C) — the head of the recorded
    /// 3/3-adopted emission — and the rest of the skeleton is the
    /// recorded adopted emission's constants.
    #[test]
    fn pool_head_is_the_recorded_constant() {
        let skel = GradingSkeleton::pool();
        skel.validate().unwrap();
        assert_eq!(skel.head_bits.len(), 137);
        assert_eq!(&skel.head_bits[..4], POOL_HEAD_PREFIX);
        assert_eq!(&skel.head_bits[132..], POOL_HEAD_SUFFIX);
        let slots: Vec<(u32, u32)> = (0..4)
            .map(|i| {
                let s = &skel.head_bits[4 + 32 * i..36 + 32 * i];
                (
                    u32::from_str_radix(&s[..4], 2).unwrap(),
                    u32::from_str_radix(&s[4..], 2).unwrap(),
                )
            })
            .collect();
        assert_eq!(slots, GRADING_POOL_HEAD.iter().map(|(t, v)| (u32::from(*t), *v)).collect::<Vec<_>>());
        // The exact recorded head bits (census record Grading-3A 13DA,
        // 770-bit form): '0001' + 4×(4:28) + '01010'.
        assert_eq!(
            skel.head_bits,
            "00010000000000000000000000000000000000000000000000000000000000000000010001100000000000000000000000000001001001000110100111100011110001010"
        );
        assert_eq!(skel.head_bits, pool_head_bits(&GRADING_POOL_HEAD));
        // The recorded emission's constants (13DA skeleton).
        assert_eq!(skel.k, 1);
        assert_eq!(skel.section_counters, vec![139]);
        assert_eq!(skel.second_point, None);
        assert_eq!(skel.run, [1, 1, 12]);
        assert_eq!(skel.texts.len(), 3);
    }

    /// The pool-head emission round-trips: the written record's class
    /// stream decodes with the head region (class bits [132, 269)) bit
    /// exact against [`GRADING_POOL_HEAD`], and with the recorded 13DA
    /// anchor the whole stream is bit-identical to the recorded
    /// 3/3-adopted emission. The tail (the `BS 16` word, the counter,
    /// the run) is emitted in its recorded form and stays app-owned: the
    /// application rewrites it on adopt.
    #[test]
    fn pool_head_emission_round_trips_bit_exact() {
        let mut doc = CadDocument::new();
        doc.version = crate::types::DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        let anchor = [4233.012378452553, 3646.866181775694, 650.6339697023699];
        let made = add_grading_pool_head(&mut doc, anchor, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-grading-pool-{}.dwg", std::process::id()));
        crate::io::dwg::DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = crate::io::dwg::DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let mut found = 0;
        for e in back.entities() {
            if let crate::entities::EntityType::Extended(x) = e {
                if let crate::entities::ExtendedEntityData::Civil(a) = &x.data {
                    if a.dxf_name == "AECC_GRADING" {
                        found += 1;
                        assert_eq!(x.common.handle, made);
                        // Null references: the reader's grading decode
                        // needs non-null ones, so it is None.
                        assert!(a.grading().is_none());
                        let bits = main_bits(a);
                        assert_eq!(bits.len(), 770);
                        // The head region is the pool constant, bit exact.
                        assert_eq!(&bits[132..269], &pool_head_bits(&GRADING_POOL_HEAD)[..]);
                        // The whole stream is the recorded adopted
                        // emission's bit for bit.
                        assert_eq!(bits, expected_stream(&GradingSkeleton::pool().head_bits, anchor));
                    }
                }
            }
        }
        assert_eq!(found, 1);
    }

    /// The pool form inherits the restricted contract: a non-null
    /// reference is refused on the pool path too.
    #[test]
    fn pool_writer_inherits_the_null_reference_gate() {
        let mut doc = CadDocument::new();
        doc.version = crate::types::DxfVersion::AC1032;
        let made = add_grading_minimal(&mut doc, Handle::new(0x78), Handle::NULL, &GradingSkeleton::pool(), [0.0; 3], None);
        made.unwrap_err();
    }

    /// A written grading round-trips, decodes, and its class stream is
    /// the source record's bit for bit (the 13da record of Grading-3A.dwg:
    /// verbatim opening bits and counters, the record's own anchor).
    #[test]
    fn written_grading_round_trips() {
        let mut doc = CadDocument::new();
        doc.version = crate::types::DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        let head_bits = "00010000000000000000000000000000000000000000000000000000000000000000010001100000000000000000000000000001001001000110100111100011110001010";
        let skel = skeleton(head_bits, 1, &[139], None, [1, 1, 12]);
        let anchor = [4233.012378452553, 3646.866181775694, 650.6339697023699];
        let made = add_grading_minimal(&mut doc, Handle::NULL, Handle::NULL, &skel, anchor, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-grading-min-{}.dwg", std::process::id()));
        crate::io::dwg::DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = crate::io::dwg::DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let mut found = 0;
        for e in back.entities() {
            if let crate::entities::EntityType::Extended(x) = e {
                if let crate::entities::ExtendedEntityData::Civil(a) = &x.data {
                    if a.dxf_name == "AECC_GRADING" {
                        found += 1;
                        assert_eq!(x.common.handle, made);
                        // The references are null; the reader's grading
                        // decode needs non-null ones, so it is None.
                        assert!(a.grading().is_none());
                        // The class stream is the source record's bit for bit.
                        let bits = main_bits(a);
                        assert_eq!(bits.len(), 770);
                        assert_eq!(&bits[..269], &expected_stream(head_bits, anchor)[..269]);
                        assert_eq!(bits, expected_stream(head_bits, anchor));
                    }
                }
            }
        }
        assert_eq!(found, 1);
    }

    /// The class stream of an entity record as bits (the constant head
    /// search the round's probe uses).
    fn main_bits(data: &crate::classes::ToolsetEntity) -> String {
        let raw = data.raw_dwg_data.as_deref().unwrap();
        let blob: String = raw.iter().map(|b| format!("{b:08b}")).collect();
        let head = {
            let mut b = String::new();
            let bs = |v: i16, b: &mut String| match v {
                0 => b.push_str("10"),
                256 => b.push_str("11"),
                _ if v > 0 && v < 256 => write!(b, "01{v:08b}").unwrap(),
                _ => {
                    b.push_str("00");
                    for x in v.to_le_bytes() {
                        write!(b, "{x:08b}").unwrap();
                    }
                }
            };
            for v in [80i16, 256, 0xC76Au16 as i16, 80, 80, 0] {
                bs(v, &mut b);
            }
            b.push_str("00");
            for x in SCHEMA.to_le_bytes() {
                write!(b, "{x:08b}").unwrap();
            }
            for v in [80i16, 0x1540, 0xC1C0u16 as i16] {
                bs(v, &mut b);
            }
            b
        };
        let at = blob.find(&head).unwrap();
        blob[at..at + 770].to_string()
    }

    /// The expected 770-bit class stream: the constant head, the 137
    /// verbatim bits, the grammar around the anchor.
    fn expected_stream(head_bits: &str, anchor: [f64; 3]) -> String {
        let mut b = String::new();
        let bs = |v: i16, b: &mut String| match v {
            0 => b.push_str("10"),
            256 => b.push_str("11"),
            _ if v > 0 && v < 256 => write!(b, "01{v:08b}").unwrap(),
            _ => {
                b.push_str("00");
                for x in v.to_le_bytes() {
                    write!(b, "{x:08b}").unwrap();
                }
            }
        };
        let bd = |v: f64, b: &mut String| {
            b.push_str("00");
            for x in v.to_le_bytes() {
                write!(b, "{x:08b}").unwrap();
            }
        };
        for v in [80i16, 256, 0xC76Au16 as i16, 80, 80, 0] {
            bs(v, &mut b);
        }
        b.push_str("00");
        for x in SCHEMA.to_le_bytes() {
            write!(b, "{x:08b}").unwrap();
        }
        for v in [80i16, 0x1540, 0xC1C0u16 as i16] {
            bs(v, &mut b);
        }
        b.push_str(head_bits);
        bs(0, &mut b);
        bs(0, &mut b);
        for v in anchor {
            bd(v, &mut b);
        }
        bs(16, &mut b);
        bs(1, &mut b);
        for v in anchor {
            bd(v, &mut b);
        }
        bs(1, &mut b);
        bs(1, &mut b);
        bs(139, &mut b);
        bs(0, &mut b);
        bs(1, &mut b);
        bs(1, &mut b);
        bs(12, &mut b);
        // The terminator: '00' + 607 (0x25F) little-endian, one 0 pad bit.
        b.push_str("0001011111000000100");
        b
    }
}
