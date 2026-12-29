//! Mass haul lines (`AECC_MASSHAULLINE`), written in the record form the
//! wizard's create path stores (mh_third.dwg, handle 0x6657; 2026-11-27):
//! the balance curve, its vertex tables and the head's free-haul distance —
//! with the derived display data EMPTY (polyline #2 holds 0 vertices; the
//! application draws the 166-vertex free-haul construction only when it
//! regenerates the display, which is the update path and is not written
//! here).
//!
//! # The free-haul display's derivable pieces
//!
//! When the application regenerates the display (Mass Haul-2.dwg, handle
//! 0x5D28, update-path capture; 2026-11-30 analysis round), the record's
//! derived doubles decompose as follows (16 distinct values; bit-exactness
//! measured against the stored record, artifacts
//! `2026-11-30T22-5x_res_mh`, runlog + evaluation tables):
//!
//! 1. **Free-haul shifts** — each shifted display value is the exact `f64`
//!    add/sub of the unshifted value with the free-haul distance BD
//!    (300.0 in the capture): all six recorded shift doubles reproduce
//!    bit-exactly ([`free_haul_shifted`]).
//! 2. **Min-line crossings** — a horizontal level (the capture's minimum
//!    line sits at the stored curve ordinate of point 99, 271308.3549908486)
//!    crossed with the curve's natural `f64` linear interpolation:
//!    both recorded stations reproduce bit-exactly
//!    ([`min_line_crossing`]); the 2⁻⁴⁰ rule below cancels for this form
//!    (both endpoints and the level shift together).
//! 3. **Zero crossings** — the stations where the curve volume crosses 0:
//!    bit-exact under the **2⁻⁴⁰ internal-volume rule** — the application's
//!    internal left-endpoint volume is the stored double plus exactly one
//!    2⁻⁴⁰ ([`INTERNAL_VOLUME_STEP`]); k = +1 is the unique integer
//!    solution on the k·2⁻⁴⁰ grid in k ∈ [−200, 200], on either endpoint
//!    ([`zero_crossing`]).
//!
//! That closes 10 of the 16 distinct captured doubles (4 zero crossings +
//! 2 min-line crossings + 4 shifts whose inputs are themselves derivable).
//!
//! # The honest boundary
//!
//! The remaining 6 doubles — the two curve-vs-shift crossing stations
//! (214.93621353005835 in segment (210, 220) vs (510, 520) and
//! 605.9530714557105 in (600, 610) vs (900, 910)), their two ordinates
//! (23901.096643747864, −3134.242489354978) and the two recorded +300
//! shifts of the stations — are **not** derivable from the record: the
//! application's curve-vs-shift pipeline consumes internal volume data
//! that is an independent accumulation, not a global 2⁻⁴⁰ offset (which
//! cancels in the volume difference). No natural interpolation of the
//! stored curve reproduces them: the exhaustive exact-arithmetic scan over
//! all 131×131 base×shifted segment pairs and shifts {±300, ±600} leaves
//! the captured stations 12 and 2081 ULP away (falsified forms 1–11 in the
//! runlog: all 20 natural `f64` zero-crossing forms, exact-rational
//! evaluation, ±BD display-frame roundtrips, `f32` intermediates,
//! weighted-average forms, d-based solves, exhaustive pair scans, global
//! and per-point 2⁻⁴⁰ offsets, station perturbations, station-accumulation
//! parameterizations, and all ordinate evaluation orders). A writer can
//! therefore emit the derivable pieces above; the curve-vs-shift
//! construction stays a named, isolated residue.
//!
//! # The balance words (the Mass Haul Balancing save, 2026-12-08 capture)
//!
//! The application's Mass Haul Balancing editor writes the move of one
//! balance point into the LINE record (the view record stays
//! byte-identical), and the record form it saves differs from the create
//! path in four named classes (mhl_view1/view2 capture pair; full offset
//! map in `docs/civil-write.md` §3q"):
//!
//! - a **head stamp** the balancing save inserts after the per-record word:
//!   `[2 bits 01][BL 2][135 opaque bits]`, shifting GUID 1 by 143 bits. The
//!   135-bit span has no token decomposition and no structural bound (one
//!   capture; the application's own resave of the same record carries no
//!   stamp) — app-private, not derivable, and the reason no balance writer
//!   ships: an emission without the stamp would be a record form no release
//!   writes.
//! - a **balance entry list** in the free-haul section: the create path's
//!   `BL 0` count becomes `[BL count][count × {BL 1, BD station,
//!   BD adjustment}]` (the capture: one entry, station 861.325…,
//!   adjustment 27000.0).
//! - the **rebalanced display curve** (the list after vertex table 1):
//!   [`balance_display_curve`] below — bit-exact on the whole captured
//!   curve.
//! - vertex tables 1/2 and the volume extrema follow the display curve's
//!   count (the stored curve, first list, is untouched), and the save also
//!   stamps the record's text stream with the login name (user data, never
//!   emitted).

use super::intersection::qualify_civil_removal;
use super::label_group_edit::same_record_bits;
use super::sample_lines::arch;
use super::support::*;
use crate::classes::ToolsetEntity;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::types::Handle;
use crate::CadDocument;

/// The head word after `u1`: the application's create-path value (0x40809313;
/// the original and resaved records read 0x40008337 and 0x40800730 — the
/// word is per-record, unnamed, and not derivable from the curve, the free
/// haul or the display data, which are identical across the three). A
/// written line carries the create-path word; the application rewrites the
/// field on its first save (2026-11-27 adopt test).
const WORD_LINE: i32 = 0x4080_9313;
/// The run that closes the record before its texts (the same in the section
/// and sample line records).
const TAIL: &str = "0001011111000000100";
/// The record's first text (the class's import name).
const IMPS: &str = "AeccImpMassHaulLine";

fn head(w: &mut DwgMergedWriter, u2: i32) {
    for v in [80, 0, 80, 80, 0, 0x1002_5F04, u2] {
        w.write_bit_long(v);
    }
}

/// Writes the curve points and the vertex tables of the two display
/// polylines: polyline #1 is the curve itself (its table maps row `i` to
/// point `i`, the last row to point `n`), polyline #2 is empty (its table's
/// last row points at 0).
fn curve_and_tables(w: &mut DwgMergedWriter, curve: &[(f64, f64)]) {
    let n = curve.len();
    let points = |w: &mut DwgMergedWriter| {
        for (st, v) in curve {
            w.write_bit_double(*st);
            w.write_bit_double(*v);
            w.write_bit_double(0.0);
        }
    };
    points(w);
    // Table of polyline #1.
    w.write_bit_long(n as i32 - 1);
    w.write_bit_double(0.0);
    for j in 1..n as i32 - 1 {
        w.write_bit_long(j);
        w.write_bit_long(j);
    }
    w.write_bit_long(n as i32 - 1);
    w.write_bit_long(n as i32);
    // Polyline #1: the curve again.
    points(w);
    // Table of the (empty) polyline #2.
    w.write_bit_long(n as i32 - 1);
    w.write_bit_double(0.0);
    for j in 1..n as i32 - 1 {
        w.write_bit_long(j);
        w.write_bit_long(j);
    }
    w.write_bit_long(n as i32 - 1);
    w.write_bit_long(0);
}

/// The application's internal-volume step: the 2⁻⁴⁰ offset between the
/// stored left-endpoint volume and the volume the application's display
/// regeneration consumes internally (Mass Haul-2.dwg update-path capture,
/// 2026-11-30 round: k = +1 is the unique solution on the k·2⁻⁴⁰ grid in
/// k ∈ [−200, 200] for the captured zero crossings, on either endpoint).
pub const INTERNAL_VOLUME_STEP: f64 = f64::from_bits(0x3D70_0000_0000_0000); // 2^-40

/// The zero crossing of the curve's volume inside one segment: the station
/// where the straight line from `left` to `right` (station, cumulative
/// volume; `left.0 < right.0`) crosses volume 0.
///
/// Under the application's 2⁻⁴⁰ internal-volume rule: the crossing solves
/// with the **internal** left-endpoint volume — the stored `left.1` plus
/// exactly one [`INTERNAL_VOLUME_STEP`] — which is what reproduces the
/// captured update-path stations bit-exactly (all four captured zero
/// crossings; the stored data alone misses the first, at station 38.59…,
/// by exactly 1 ULP — the stored double is provably not the correctly
/// rounded crossing of the stored pair). The solve is the natural `f64`
/// form `x1 + (x2 − x1)·y1 / (y1 − y2)`; exact-rational evaluation of the
/// same data misses two of the four captures, so the `f64` order is part
/// of the derivation. Returns `None` for a non-increasing segment or a
/// horizontal one (`y1 = y2` after the rule).
pub fn zero_crossing(left: (f64, f64), right: (f64, f64)) -> Option<f64> {
    let (x1, y1) = left;
    let (x2, y2) = right;
    if x1 >= x2 || !x1.is_finite() || !x2.is_finite() || !y1.is_finite() || !y2.is_finite() {
        return None;
    }
    let y1 = y1 + INTERNAL_VOLUME_STEP;
    let dy = y1 - y2;
    if dy == 0.0 || !dy.is_finite() {
        return None;
    }
    Some(x1 + (x2 - x1) * y1 / dy)
}

/// The station where the curve's volume inside one segment crosses the
/// horizontal line at `level`: the natural `f64` linear interpolation
/// `x1 + (x2 − x1)·(level − y1) / (y2 − y1)`.
///
/// This reproduces the captured minimum-line crossings bit-exactly with
/// no correction (the capture's minimum line sits at a stored curve
/// ordinate — 271308.3549908486, curve point 99 — and the 2⁻⁴⁰
/// internal-volume rule cancels here: both endpoints and the level carry
/// it together). Returns `None` for a non-increasing or horizontal
/// segment.
pub fn min_line_crossing(left: (f64, f64), right: (f64, f64), level: f64) -> Option<f64> {
    let (x1, y1) = left;
    let (x2, y2) = right;
    if x1 >= x2 || !x1.is_finite() || !x2.is_finite() || !y1.is_finite() || !y2.is_finite() || !level.is_finite() {
        return None;
    }
    let dy = y2 - y1;
    if dy == 0.0 || !dy.is_finite() {
        return None;
    }
    Some(x1 + (x2 - x1) * (level - y1) / dy)
}

/// A shifted free-haul display value: the unshifted quantity plus the
/// free-haul distance BD (the display shows balance lines shifted by
/// ±BD; the capture's distance is 300.0).
///
/// Every recorded shift double in the update-path capture is the exact
/// `f64` add (or subtract, i.e. `free_haul_shifted(v, -bd)`) — 0 ULP on
/// all six. Note the inputs matter: shifts of derivable quantities (the
/// zero/min-line crossings above) are derivable with them; the capture's
/// two shifted curve-vs-shift stations are exact shifts of quantities
/// that are themselves not derivable from the record (the module's
/// honest boundary).
pub fn free_haul_shifted(value: f64, free_haul: f64) -> f64 {
    value + free_haul
}

/// The stored curve's volume at `station` inside one segment: the natural
/// `f64` interpolation `y1 + (station − x1)/(x2 − x1)·(y2 − y1)` over the
/// segment's stored (station, volume) endpoints (`left.0 < right.0`).
///
/// This is the ordinate the application's balance-point move stores for the
/// moved point: on the 2026-12-08 capture (the balancing save of a wizard
/// line, handle 0x664E) the moved point's unshifted ordinate
/// −65535.689632698806 in the stored segment (860, −66891.76209500416) →
/// (870, −56660.22542926046) reproduces bit-exactly in this form.
/// Returns `None` for a non-increasing or non-finite segment or a `station`
/// outside `[left.0, right.0]`.
pub fn curve_interpolation(left: (f64, f64), right: (f64, f64), station: f64) -> Option<f64> {
    let (x1, y1) = left;
    let (x2, y2) = right;
    if x1 >= x2
        || !x1.is_finite()
        || !x2.is_finite()
        || !y1.is_finite()
        || !y2.is_finite()
        || !station.is_finite()
        || station < x1
        || station > x2
    {
        return None;
    }
    Some(y1 + (station - x1) / (x2 - x1) * (y2 - y1))
}

/// The balance display curve the application's Mass Haul Balancing save
/// stores as the record's drawn curve (the list after vertex table 1) when
/// one balance point moves to `station` with the adjustment volume
/// `adjustment`: the stored balance curve with
///
/// - two points INSERTED at `station` — `(station, curve_interpolation(…))`
///   then `(station, that + adjustment)` — the capture's two points at
///   861.325384941292 (−65535.689632698806, −38535.689632698806), and
/// - every point right of `station` shifted by the exact `f64` add
///   `y + adjustment` (bit-exact on all 132 captured points; the points at
///   or left of `station` are stored verbatim).
///
/// The record's stored curve (its first point list) is NOT touched by the
/// move — only this display curve is rebalanced. Returns `None` for a curve
/// this crate's grammar does not store (fewer than two points, non-finite
/// values, stations not strictly increasing), a `station` outside the
/// curve's station range or ON a stored station (the inserted pair would
/// collide with a stored point; the capture has no such move), or a
/// non-finite `adjustment`.
pub fn balance_display_curve(
    curve: &[(f64, f64)],
    station: f64,
    adjustment: f64,
) -> Option<Vec<(f64, f64)>> {
    let n = curve.len();
    let sorted = curve.windows(2).all(|w| w[0].0 < w[1].0);
    let finite = curve.iter().all(|p| p.0.is_finite() && p.1.is_finite());
    if n < 2
        || !sorted
        || !finite
        || !station.is_finite()
        || !adjustment.is_finite()
        || station <= curve[0].0
        || station >= curve[n - 1].0
        || curve.iter().any(|p| p.0 == station)
    {
        return None;
    }
    let at = curve.partition_point(|p| p.0 < station);
    let (left, right) = (curve[at - 1], curve[at]);
    let ordinate = curve_interpolation(left, right, station)?;
    let mut out = Vec::with_capacity(n + 2);
    for &(x, y) in &curve[..at] {
        out.push((x, y));
    }
    out.push((station, ordinate));
    out.push((station, ordinate + adjustment));
    for &(x, y) in &curve[at..] {
        out.push((x, y + adjustment));
    }
    Some(out)
}

/// Adds a mass haul line `name` over `curve` (station, cumulative volume;
/// stations strictly increasing, two or more points) to the sample line
/// group `group`, with the line style `style`, the free-haul distance
/// `free_haul` and the record GUID `guid` (the application assigns
/// sequential GUIDs; a caller passes one, say from its own counter). The
/// record is the create-path form: the free-haul display construction is
/// not written, the application draws it when it regenerates the display.
/// `group` must be a sample line group and `style` a mass haul line style
/// this crate reads; `layer` (layer "0" when `None`) must exist.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_mass_haul_line(
    doc: &mut CadDocument,
    group: Handle,
    style: Handle,
    name: &str,
    free_haul: f64,
    curve: &[(f64, f64)],
    guid: [u8; 16],
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    let n = curve.len();
    let sorted = curve.windows(2).all(|w| w[0].0 < w[1].0);
    let finite = curve.iter().all(|p| p.0.is_finite() && p.1.is_finite());
    if name.is_empty() || n < 2 || !sorted || !finite || !free_haul.is_finite() || free_haul < 0.0 {
        return Err(invalid("a mass haul line needs a name, a free haul of at least 0 and two or more points over increasing stations"));
    }
    let group = arch(doc, group).filter(|a| a.dxf_name == "AECC_SAMPLE_LINE_GROUP").map(|_| group).ok_or_else(|| invalid("the group is not a sample line group"))?;
    object(doc, style).filter(|o| o.dxf_name == "AECC_MASS_HAUL_LINE_STYLE").ok_or_else(|| invalid("the style is not a mass haul line style"))?;
    let handle = doc.allocate_handle();
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon {
        handle,
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let (lo, hi) = curve.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.1), b.max(p.1)));
    put_entity(
        doc,
        "AECC_MASSHAULLINE",
        common,
        |w| {
            head(w, WORD_LINE);
            bits(w, "00");
            w.write_bit_long(0);
            bits(w, &"0".repeat(128)); // GUID 1: the create path's all-zero form
            bits(w, "11");
            for byte in guid {
                w.write_byte(byte); // GUID 2
            }
            bits(w, &"0".repeat(127));
            w.write_bit_double(free_haul);
            w.write_bit_long(1);
            w.write_bit_long(0);
            w.write_bit_long(n as i32);
            curve_and_tables(w, curve);
            for _ in 0..13 {
                w.write_bit_double(0.0);
            }
            w.write_bit_double(lo);
            w.write_bit_double(hi);
            bits(w, TAIL);
        },
        Body {
            refs: vec![soft_pointer(0), soft_pointer(group.value()), soft_pointer(style.value())],
            strings: vec![IMPS.to_string(), String::new(), name.to_string(), String::new()],
        },
    )
}

/// The balance points (station, adjustment) an existing mass haul line's
/// record holds: the entries of its balance list, in record order. Empty
/// for the create-path form (no balance edit yet).
pub fn mass_haul_balance_points(doc: &CadDocument, handle: Handle) -> Vec<(f64, f64)> {
    super::network::aec_entity(doc, handle)
        .filter(|a| a.dxf_name == "AECC_MASSHAULLINE")
        .and_then(|a| a.main_stream())
        .and_then(|(data, start, end)| qualify_line(data, start, end).ok())
        .map(|q| q.entries)
        .unwrap_or_default()
}

/// A mass haul line record that qualified as the stamp-less form this
/// crate writes: the carried words and the typed data an update writer
/// needs.
struct QualifiedLine {
    /// The record's unnamed per-save word (bits 68..102): carried, never
    /// derived.
    word1: i32,
    guid2: [u8; 16],
    free_haul: f64,
    /// The record's balance entries (station, adjustment), record order.
    entries: Vec<(f64, f64)>,
    /// The stored curve (the record's first list), as parsed.
    curve: Vec<(f64, f64)>,
}

/// Reads and qualifies a stamp-less mass haul line record: the whole
/// class body must decode to the documented create-path grammar (§3q)
/// with the record's own carried words, and — when a balance point is
/// present — the stored display section must be exactly
/// [`balance_display_curve`] over the record's own curve and entry.
///
/// Refused, by name: the application's balancing stamp (the head flag
/// `01` with `BL 2` and the 135-bit span the crate cannot derive or
/// bound), two or more balance entries (that form is only captured
/// stamped), a nonzero GUID 1 or mid-run, a stored display that is not
/// the record's own balance display, volume extrema that are not the
/// display curve's, and every field that does not decode.
fn qualify_line(data: &[u8], start: usize, end: usize) -> Result<QualifiedLine, DxfError> {
    const BAD: &str = "the mass haul line's record does not read as the stamp-less form this crate writes";
    fn r<T>(v: Option<T>) -> Result<T, DxfError> {
        v.ok_or_else(|| invalid(BAD))
    }
    let refuse = |what: &str| invalid(&format!("the mass haul line's record is not the stamp-less form this crate writes: {what}"));
    let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
    for want in [80, 0, 80, 80, 0] {
        if r(b.bit_long())? != want {
            return Err(refuse("the record head words do not read"));
        }
    }
    if r(b.bit_long())? != 0x1002_5F04 {
        return Err(refuse("the class word does not read"));
    }
    let word1 = r(b.bit_long())?;
    match r(b.bits_value(2))? {
        0 => {
            if r(b.bit_long())? != 0 {
                return Err(refuse("the head flag's word does not read"));
            }
        }
        1 => {
            if r(b.bit_long())? != 2 {
                return Err(refuse("the head flag does not read"));
            }
            return Err(invalid(
                "the mass haul line's record carries the application's balancing stamp (the head flag 01 with 135 opaque bits); \
                 what the application keeps of a carried stamp on a later save is not captured, so the writer refuses rather than guess",
            ));
        }
        _ => return Err(refuse("the head flag is not the create path's 00 form")),
    }
    for _ in 0..128 {
        if r(b.bit())? {
            return Err(refuse("GUID 1 is not the all-zero form"));
        }
    }
    if r(b.bits_value(2))? != 3 {
        return Err(refuse("the flag after GUID 1 does not read"));
    }
    let mut guid2 = [0u8; 16];
    for byte in &mut guid2 {
        *byte = r(b.bits_value(8))?;
    }
    for _ in 0..127 {
        if r(b.bit())? {
            return Err(refuse("the 127-bit run after GUID 2 is not zero"));
        }
    }
    let free_haul = r(b.bit_double())?;
    if !free_haul.is_finite() || free_haul < 0.0 {
        return Err(refuse("the free haul does not read"));
    }
    if r(b.bit_long())? != 1 {
        return Err(refuse("the balance list's flag word does not read"));
    }
    let count = r(b.bit_long())?;
    if count > 1 {
        return Err(invalid(
            "the mass haul line's record holds two or more balance entries; that form is only captured stamped, so the writer refuses",
        ));
    }
    let mut entries = Vec::new();
    for i in 0..count {
        if i > 0 && r(b.bit_long())? != count {
            return Err(refuse("a balance entry's echo word does not read"));
        }
        let st = r(b.bit_double())?;
        let adj = r(b.bit_double())?;
        if !st.is_finite() || !adj.is_finite() {
            return Err(refuse("a balance entry does not read"));
        }
        entries.push((st, adj));
    }
    if count > 0 && r(b.bit_long())? != 1 {
        return Err(refuse("the balance list's closing word does not read"));
    }
    let n = r(usize::try_from(r(b.bit_long())?).ok())?;
    if n < 2 || n * 6 > b.remaining() {
        return Err(refuse("the curve count does not fit the record"));
    }
    let mut curve = Vec::with_capacity(n);
    for _ in 0..n {
        let st = r(b.bit_double())?;
        let v = r(b.bit_double())?;
        if r(b.bit_double())? != 0.0 {
            return Err(refuse("a curve point's closing double does not read"));
        }
        if !st.is_finite() || !v.is_finite() {
            return Err(refuse("a curve point does not read"));
        }
        curve.push((st, v));
    }
    if !curve.windows(2).all(|w| w[0].0 < w[1].0) {
        return Err(refuse("the stored curve's stations are not increasing"));
    }
    if r(b.bit_long())? != n as i32 - 1 || r(b.bit_double())? != 0.0 {
        return Err(refuse("vertex table 1 does not read"));
    }
    for i in 1..=n as i32 - 2 {
        if r(b.bit_long())? != i || r(b.bit_long())? != i {
            return Err(refuse("vertex table 1's rows do not read"));
        }
    }
    if r(b.bit_long())? != n as i32 - 1 {
        return Err(refuse("vertex table 1's closing row does not read"));
    }
    let display_n = r(usize::try_from(r(b.bit_long())?).ok())?;
    if display_n < n || display_n > n + 2 || display_n > b.remaining() {
        return Err(refuse("the display curve's count does not fit the record"));
    }
    let mut display = Vec::with_capacity(display_n);
    for _ in 0..display_n {
        let st = r(b.bit_double())?;
        let v = r(b.bit_double())?;
        if r(b.bit_double())? != 0.0 {
            return Err(refuse("a display point's closing double does not read"));
        }
        if !st.is_finite() || !v.is_finite() {
            return Err(refuse("a display point does not read"));
        }
        display.push((st, v));
    }
    let expected = match entries.as_slice() {
        [] => curve.clone(),
        [(st, adj)] => balance_display_curve(&curve, *st, *adj).ok_or_else(|| refuse("the record's display does not read"))?,
        _ => return Err(refuse("the balance entry count does not read")),
    };
    if display.len() != expected.len()
        || display.iter().zip(&expected).any(|(a, e)| a.0.to_bits() != e.0.to_bits() || a.1.to_bits() != e.1.to_bits())
    {
        return Err(refuse("the stored display curve is not the record's own balance display"));
    }
    if r(b.bit_long())? != display_n as i32 - 1 || r(b.bit_double())? != 0.0 {
        return Err(refuse("vertex table 2 does not read"));
    }
    for i in 1..=display_n as i32 - 2 {
        if r(b.bit_long())? != i || r(b.bit_long())? != i {
            return Err(refuse("vertex table 2's rows do not read"));
        }
    }
    if r(b.bit_long())? != display_n as i32 - 1 || r(b.bit_long())? != 0 {
        return Err(refuse("vertex table 2's closing rows do not read"));
    }
    for _ in 0..13 {
        if r(b.bit_double())? != 0.0 {
            return Err(refuse("the 13 zero doubles do not read"));
        }
    }
    let min = r(b.bit_double())?;
    let max = r(b.bit_double())?;
    let (lo, hi) = display.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.1), b.max(p.1)));
    if min.to_bits() != lo.to_bits() || max.to_bits() != hi.to_bits() {
        return Err(refuse("the record's volume extrema are not the display curve's"));
    }
    for expect in TAIL.bytes() {
        if r(b.bit())? != (expect == b'1') {
            return Err(refuse("the closing run does not read"));
        }
    }
    if b.pos != end {
        return Err(refuse("the record holds bits past its closing run"));
    }
    Ok(QualifiedLine { word1, guid2, free_haul, entries, curve })
}

/// Sets the balance point of an existing mass haul line the way the
/// application's Mass Haul Balancing editor stores the move — in the
/// stamp-less form a balancing save writes (the 2026-12-11 repeat
/// capture: one balance entry `{station, adjustment}` in the record's
/// balance list and the rebalanced display curve, under the create
/// path's head flag `[00][BL 0]`, with the stored curve, free haul,
/// GUIDs and texts untouched). `points` holds exactly one
/// `(station, adjustment)` pair; the station must lie on the stored
/// curve.
///
/// The record qualifies first (every field must decode to the documented
/// create-path grammar with the record's own carried words — the
/// all-or-nothing rule: any mismatch leaves the drawing as it was). The
/// writer then re-puts the record with its own per-save word (bits
/// 68..102) carried unchanged — the word is the application's per-save
/// stamp and is not derivable, following the site-name writer's carried
/// per-save stamps — so an edited record equals the application's edited
/// record bit for bit except that word, which the capture rewrote.
///
/// Refused, by name: a record that carries the application's balancing
/// stamp (no capture shows what a later save keeps of a carried stamp, so
/// the writer does not guess), a record with two or more balance entries
/// (that form is only captured stamped), an argument that is not exactly
/// one finite pair, a balance station outside the stored curve, a record
/// whose texts are not the create path's four slots, and every
/// qualification mismatch above.
pub fn set_mass_haul_balance_points(doc: &mut CadDocument, handle: Handle, points: &[(f64, f64)]) -> Result<(), DxfError> {
    (points.len() == 1)
        .then_some(())
        .ok_or_else(|| invalid("set_mass_haul_balance_points writes exactly one balance point (station, adjustment); the zero- and multi-point forms are not captured as stamp-less edits"))?;
    let (station, adjustment) = points[0];
    (station.is_finite() && adjustment.is_finite())
        .then_some(())
        .ok_or_else(|| invalid("the balance point's station and adjustment must be finite"))?;
    let a = super::network::aec_entity(doc, handle)
        .filter(|a| a.dxf_name == "AECC_MASSHAULLINE")
        .ok_or_else(|| invalid("the handle is not a mass haul line this crate reads"))?;
    let strings = a.decode().strings;
    (strings.len() == 4 && strings[0] == IMPS)
        .then_some(())
        .ok_or_else(|| invalid("the mass haul line's texts are not the create path's four slots"))?;
    let (data, start, end) = a.main_stream().ok_or_else(|| invalid("the mass haul line's record does not read"))?;
    let q = qualify_line(data, start, end)?;
    let display = balance_display_curve(&q.curve, station, adjustment)
        .ok_or_else(|| invalid("the balance station is outside the stored curve"))?;
    let n = q.curve.len();
    let display_n = display.len();
    let (lo, hi) = display.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| (a.min(p.1), b.max(p.1)));
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(handle).ok_or_else(|| invalid("the mass haul line's handle does not read"))?.common().clone();
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(super::network::typed).collect();
    put_entity(
        doc,
        &dxf,
        common,
        |w| {
            head(w, q.word1);
            bits(w, "00");
            w.write_bit_long(0);
            bits(w, &"0".repeat(128));
            bits(w, "11");
            for byte in q.guid2 {
                w.write_byte(byte);
            }
            bits(w, &"0".repeat(127));
            w.write_bit_double(q.free_haul);
            // The balance list: flag, count, the entry, and — when further
            // entries would follow — each later entry behind a `BL count`
            // echo, then `BL 1` before the curve count (the count-echo
            // form; the capture holds one entry).
            w.write_bit_long(1);
            w.write_bit_long(1);
            w.write_bit_double(station);
            w.write_bit_double(adjustment);
            w.write_bit_long(1);
            w.write_bit_long(n as i32);
            for (st, v) in &q.curve {
                w.write_bit_double(*st);
                w.write_bit_double(*v);
                w.write_bit_double(0.0);
            }
            // Vertex table 1: the stored curve's rows, the closing row
            // pointing at the display curve's count.
            w.write_bit_long(n as i32 - 1);
            w.write_bit_double(0.0);
            for i in 1..=n - 2 {
                w.write_bit_long(i as i32);
                w.write_bit_long(i as i32);
            }
            w.write_bit_long(n as i32 - 1);
            w.write_bit_long(display_n as i32);
            for (st, v) in &display {
                w.write_bit_double(*st);
                w.write_bit_double(*v);
                w.write_bit_double(0.0);
            }
            // Vertex table 2: the display curve's rows, the last row 0.
            w.write_bit_long(display_n as i32 - 1);
            w.write_bit_double(0.0);
            for i in 1..=display_n - 2 {
                w.write_bit_long(i as i32);
                w.write_bit_long(i as i32);
            }
            w.write_bit_long(display_n as i32 - 1);
            w.write_bit_long(0);
            for _ in 0..13 {
                w.write_bit_double(0.0);
            }
            w.write_bit_double(lo);
            w.write_bit_double(hi);
            bits(w, TAIL);
        },
        Body { refs, strings },
    )?;
    Ok(())
}

/// The repairs of a mass haul deletion: each naming survivor's handle,
/// the parsed common and record to write back, and the rebuilt bytes
/// with their handle bits.
type MassHaulRepairs = Vec<(Handle, EntityCommon, ToolsetEntity, Vec<u8>, i64)>;

/// The sample line group's class: the app writes its repair by splicing
/// the removed handle's slot out of its reference stream (the capture's
/// `18163 -> 18159` body, one slot gone).
const SAMPLE_LINE_GROUP: &str = "AECC_SAMPLE_LINE_GROUP";

/// The mass haul view's class: the app writes its repair by zeroing the
/// removed handle's entries in place — the slots stay, their handles
/// become handle zero (the capture's eleven slots stay eleven,
/// `5D28/4` and `5D28/5` become `0/4` and `0/5`).
const MASS_HAUL_VIEW: &str = "AECC_MASS_HAUL_VIEW";

/// The records that name any handle in `removed` back, and their
/// repairs, in the application's own per-holder style: a sample line
/// group's slot is spliced out, a mass haul view's entries are zeroed
/// in place (the slots stay). A dropped reactor entry goes with the
/// rest. A naming holder of any other class refuses (nothing is
/// removed or written until every naming record repairs the way the
/// application's own deletions repair — all-or-nothing), and every
/// record qualifies by a bit-for-bit re-encode before anything moves.
fn mass_haul_repairs(doc: &CadDocument, removed: &[u64]) -> Result<MassHaulRepairs, DxfError> {
    let mut survivors: Vec<(Handle, EntityCommon, ToolsetEntity)> = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if removed.contains(&x.common.handle.value()) {
            continue;
        }
        let names = a.typed_handles().iter().any(|(r, _)| removed.contains(r))
            || x.common.reactors.iter().any(|r| removed.contains(&r.value()));
        if names {
            survivors.push((x.common.handle, x.common.clone(), a.clone()));
        }
    }
    let mut repairs = Vec::new();
    for (handle, mut common, data) in survivors {
        let splices = data.dxf_name == SAMPLE_LINE_GROUP;
        let zeroes = data.dxf_name == MASS_HAUL_VIEW;
        if !splices && !zeroes {
            return Err(invalid(&format!(
                "{} {} names the removed mass haul record back, and the application's own repair style for its class is not known",
                data.dxf_name,
                handle.value()
            )));
        }
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw0, _) = writer.encode_aec_entity_with_references(&common, &data, |_| {})?;
        if !same_record_bits(&raw0, data.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
            return Err(invalid(
                "a record that names the mass haul record back does not re-encode bit for bit",
            ));
        }
        common.reactors.retain(|r| !removed.contains(&r.value()));
        let (raw, bits) = writer.encode_aec_entity_with_references(&common, &data, |refs| {
            if splices {
                refs.retain(|r| !removed.contains(&r.handle.value()));
            } else {
                for r in refs.iter_mut() {
                    if removed.contains(&r.handle.value()) {
                        r.handle = Handle::new(0);
                    }
                }
            }
        })?;
        repairs.push((handle, common, data, raw, bits));
    }
    Ok(repairs)
}

/// Writes the collected repairs back: the rebuilt records' bytes, their
/// handle bits and source version, and the parsed common (whose
/// reference stream and reactor list the repair filtered).
fn write_mass_haul_repairs(doc: &mut CadDocument, repairs: MassHaulRepairs) {
    let version = doc.version;
    for (handle, common, mut data, raw, bits) in repairs {
        let Some(EntityType::Extended(x)) = doc.get_entity_mut(handle) else {
            continue;
        };
        let ExtendedEntityData::Civil(a) = &mut x.data else {
            continue;
        };
        data.raw_dwg_data = Some(raw);
        data.dwg_handle_bits = bits;
        data.dwg_source_version = Some(version);
        x.common = common;
        *a = data;
    }
}

/// Removes the mass haul line `line` the way the application's own
/// deletion does (the entdel capture's d18masshaulline pair,
/// `ENTDEL_d18masshaulline_1.dwg` → `ENTDEL_d18masshaulline_2.dwg`, the
/// deletion of the mass haul line `Mass Haul Line Total Volume`,
/// handle `5D28`): the line's record goes, and the two records that
/// named it back are written again in the application's own style —
/// the sample line group's `5D28/4` slot is spliced out of its
/// reference stream (18163 → 18159 bytes), and the mass haul view's
/// two `5D28` entries are zeroed in place (its slots stay, the handles
/// become handle zero; the parsed reference stream is exactly the
/// application's own: eleven slots). Every record qualifies by a
/// bit-for-bit re-encode before anything moves (all-or-nothing). No
/// object is removed (the capture's object census stays 4030).
///
/// THREE named differences stay, each pinned by the proof test
/// (`tests/rt_mass_haul_line_delete_cap.rs`):
/// 1. the application's splice of the sample line group also re-packs
///    the body's packed counts (the parsed records agree — one slot,
///    gone);
/// 2. the application's zeroing of the mass haul view also re-packs
///    its body (the parsed records agree — eleven slots with zeroed
///    handles);
/// 3. the root settings node `B8` drops the line's entry from its own
///    reference stream (13058 → 13036 bytes) and the network part
///    catalog def node `1138`'s bytes change without naming anything —
///    two AECC *object* repairs the crate's object writer has no
///    reference-edit re-encode for, so the rebuilt drawing keeps the
///    before bytes.
///
/// Refused, by name: a `line` that is not a civil record; a record of
/// another class; a naming holder whose class the application's repair
/// style is not known for; a record (the line's, a naming survivor's)
/// that is not one this crate re-encodes bit for bit — nothing is
/// removed or written until every record qualifies (all-or-nothing).
pub fn remove_mass_haul_line(doc: &mut CadDocument, line: Handle) -> Result<(), DxfError> {
    let erased = line.value();
    qualify_civil_removal(doc, line, "AECC_MASSHAULLINE", "mass haul line")?;
    let repairs = mass_haul_repairs(doc, &[erased])?;
    if doc.remove_entity(line).is_none() {
        return Err(invalid("the mass haul line was not found"));
    }
    write_mass_haul_repairs(doc, repairs);
    Ok(())
}

/// Removes the mass haul view `view` the way the application's own
/// deletion does (the entdel capture's d18masshaulview pair,
/// `ENTDEL_d18masshaulview_1.dwg` → `ENTDEL_d18masshaulview_2.dwg`, the
/// deletion of the mass haul view `Mass Haul Balancing`, handle `5D29`):
/// the view's record goes, and the sample line group that named it back
/// is written again without it — its `5D29/4` slot is spliced out of
/// its reference stream (18163 → 18159 bytes). The mass haul line the
/// view showed SURVIVES (the capture's census removes the view's line
/// alone): the application rewrites the surviving line's body in place
/// — its balancing numbers zeroed, byte 24 on, the reference stream
/// untouched — and the crate does not reproduce that body patch (the
/// parsed reference stream never named the view; the app-only rewrite
/// is a named gap). Every record qualifies by a bit-for-bit re-encode
/// before anything moves (all-or-nothing). No object is removed (the
/// capture's object census stays 4030).
///
/// THREE named differences stay, each pinned by the proof test
/// (`tests/rt_mass_haul_view_delete_cap.rs`): the surviving line's
/// app-only body patch (the crate keeps the before bytes), the sample
/// line group's packed-count re-pack (the parsed records agree), and
/// the root settings node's dropped entry plus the catalog def node's
/// app-only rewrite (object repairs the crate's object writer has no
/// reference-edit re-encode for).
///
/// Refused, by name: a `view` that is not a civil record; a record of
/// another class; a naming holder whose class the application's repair
/// style is not known for; a record (the view's, the sample line
/// group's) that is not one this crate re-encodes bit for bit —
/// nothing is removed or written until every record qualifies
/// (all-or-nothing).
pub fn remove_mass_haul_view(doc: &mut CadDocument, view: Handle) -> Result<(), DxfError> {
    let erased = view.value();
    qualify_civil_removal(doc, view, "AECC_MASS_HAUL_VIEW", "mass haul view")?;
    let repairs = mass_haul_repairs(doc, &[erased])?;
    if doc.remove_entity(view).is_none() {
        return Err(invalid("the mass haul view was not found"));
    }
    write_mass_haul_repairs(doc, repairs);
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::bits::Bits;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    const GUID: [u8; 16] = [0x72, 0x72, 0x0d, 0xc0, 0x23, 0xec, 0x4d, 0x3a, 0xe3, 0xbc, 0x76, 0x5a, 0x84, 0xe3, 0xd1, 0xb5];
    fn curve() -> Vec<(f64, f64)> {
        vec![(0.0, 0.0), (25.0, -641.4001390494934), (50.0, 538.2354845344805), (1210.0, 271308.3549908486), (1658.6262214244061, -89055.10911632466)]
    }

    /// A stub mass haul line style: the style's record itself is not
    /// written yet (the create sample's style is a 435-byte display
    /// component record); a test only needs an object of the class to
    /// reference.
    fn stub_style(doc: &mut CadDocument) -> Handle {
        let handle = doc.allocate_handle();
        put_object(doc, "AECC_MASS_HAUL_LINE_STYLE", handle, Handle::new(0), vec![], |w| w.write_bit_long(0), Body { refs: vec![], strings: vec![] }).unwrap();
        handle
    }

    fn setup() -> (CadDocument, Handle, Handle) {
        let v = crate::types::Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        let g = crate::classes::aec::civil::add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let s = stub_style(&mut doc);
        (doc, g, s)
    }

    #[test]
    fn writes_the_create_path_record_and_reads_it_back() {
        let (mut doc, g, s) = setup();
        let cv = curve();
        let h = add_mass_haul_line(&mut doc, g, s, "Total Volume (1)", 500.0, &cv, GUID, None).unwrap();
        // The record reads back through the shipped reader, in memory and
        // after a save/reopen.
        let line = |doc: &CadDocument| arch(doc, h).unwrap().mass_haul_points();
        assert_eq!(line(&doc).iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), cv);
        let path = std::env::temp_dir().join(format!("civil-mass-haul-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let a = arch(&back, h).unwrap();
        assert_eq!(a.dxf_name, "AECC_MASSHAULLINE");
        assert_eq!(a.cpp_class_name, "AeccDbMassHaulLine");
        assert_eq!(line(&back), line(&doc));
        assert_eq!(a.decode().strings[2], "Total Volume (1)");
        let refs: Vec<u64> = a.typed_handles().iter().map(|r| r.0).collect();
        assert!(refs.contains(&g.value()) && refs.contains(&s.value()));
    }

    #[test]
    fn the_record_carries_the_create_path_form() {
        // Bit-walk of the written class stream: the head words, the
        // all-zero GUID 1, the free haul, the two tables with polyline #2
        // empty (last row 0) and the trailer of 13 zero doubles and the
        // curve's volume range.
        let (mut doc, g, s) = setup();
        let cv = curve();
        let h = add_mass_haul_line(&mut doc, g, s, "MHL", 500.0, &cv, GUID, None).unwrap();
        let raw = arch(&doc, h).unwrap().raw_dwg_data.clone().unwrap();
        let mut best = None;
        for start in 0..raw.len() * 8 - 100 {
            let mut b = Bits::new(&raw, start, raw.len() * 8);
            let ok = [80, 0, 80, 80, 0].iter().all(|w| b.bit_long() == Some(*w))
                && b.bit_long() == Some(0x1002_5F04)
                && b.bit_long() == Some(0x4080_9313)
                && b.bits_value(2) == Some(0)
                && b.bit_long() == Some(0);
            if ok {
                best = Some(start);
                break;
            }
        }
        let start = best.unwrap();
        let mut b = Bits::new(&raw, start, raw.len() * 8);
        for w in [80, 0, 80, 80, 0] {
            assert_eq!(b.bit_long().unwrap(), w);
        }
        assert_eq!(b.bit_long().unwrap(), 0x1002_5F04, "u1");
        assert_eq!(b.bit_long().unwrap(), 0x4080_9313, "the create-path head word");
        b.skip(2).unwrap();
        assert_eq!(b.bit_long().unwrap(), 0);
        b.skip(128).unwrap(); // GUID 1, all zeros
        b.skip(2 + 128 + 127).unwrap();
        assert_eq!(b.bit_double().unwrap(), 500.0);
        assert_eq!((b.bit_long().unwrap(), b.bit_long().unwrap()), (1, 0));
        let n = cv.len();
        assert_eq!(b.bit_long().unwrap(), n as i32);
        let point = |b: &mut Bits<'_>| (b.bit_double().unwrap(), b.bit_double().unwrap());
        for p in &cv {
            assert_eq!(point(&mut b), *p);
            assert_eq!(b.bit_double().unwrap(), 0.0);
        }
        // Table 1, polyline #1 (the curve again), table 2 with the last
        // row pointing at 0.
        let table = |b: &mut Bits<'_>| {
            assert_eq!(b.bit_long().unwrap(), n as i32 - 1);
            assert_eq!(b.bit_double().unwrap(), 0.0);
            for j in 1..n as i32 - 1 {
                assert_eq!((b.bit_long().unwrap(), b.bit_long().unwrap()), (j, j));
            }
            (b.bit_long().unwrap(), b.bit_long().unwrap())
        };
        assert_eq!(table(&mut b), (n as i32 - 1, n as i32));
        for p in &cv {
            assert_eq!(point(&mut b), *p);
            assert_eq!(b.bit_double().unwrap(), 0.0);
        }
        assert_eq!(table(&mut b), (n as i32 - 1, 0));
        for _ in 0..13 {
            assert_eq!(b.bit_double().unwrap(), 0.0);
        }
        let (lo, hi) = cv.iter().fold((f64::INFINITY, f64::NEG_INFINITY), |(a, c), p| (a.min(p.1), c.max(p.1)));
        assert_eq!((b.bit_double().unwrap(), b.bit_double().unwrap()), (lo, hi));
    }

    #[test]
    fn rejects_bad_inputs() {
        let (mut doc, g, s) = setup();
        add_mass_haul_line(&mut doc, g, s, "", 500.0, &curve(), GUID, None).unwrap_err();
        add_mass_haul_line(&mut doc, g, s, "M", 500.0, &[(0.0, 0.0)], GUID, None).unwrap_err();
        add_mass_haul_line(&mut doc, g, s, "M", 500.0, &[(0.0, 0.0), (0.0, 1.0)], GUID, None).unwrap_err();
        add_mass_haul_line(&mut doc, g, s, "M", -1.0, &curve(), GUID, None).unwrap_err();
        add_mass_haul_line(&mut doc, g, s, "M", 500.0, &[(0.0, 0.0), (f64::NAN, 1.0)], GUID, None).unwrap_err();
        add_mass_haul_line(&mut doc, Handle::new(0xdead), s, "M", 500.0, &curve(), GUID, None).unwrap_err();
        add_mass_haul_line(&mut doc, g, g, "M", 500.0, &curve(), GUID, None).unwrap_err();
        add_mass_haul_line(&mut doc, g, s, "M", 500.0, &curve(), GUID, Some("nope")).unwrap_err();
    }

    // --- The free-haul display's derivable pieces ---
    //
    // Fixtures are the update-path capture (Mass Haul-2.dwg, handle
    // 0x5D28; artifacts 2026-11-30T22-5x_res_mh, runlog + evaluation
    // tables): the recorded segments of the stored 132-point curve and
    // the stored derived doubles, given with their exact bits. Bit-exact
    // means equal `f64::to_bits`.

    /// ULP distance in int64 mantissa space (the round's metric).
    fn ulp(a: f64, b: f64) -> u64 {
        (a.to_bits() as i64 - b.to_bits() as i64).unsigned_abs()
    }

    /// A recorded curve segment: its left and right (station, volume) points.
    type Seg = ((f64, f64), (f64, f64));

    /// The recorded zero-crossing segments: (segment, captured station).
    fn zc_fixtures() -> Vec<(Seg, f64)> {
        vec![
            // seg 1: (25, -641.4001390494934) → (50, 538.2354845344805)
            (((25.0, -641.4001390494934), (50.0, 538.2354845344805)), f64::from_bits(0x4043_4bed_6fb9_3dd9)),
            // seg 47: (590, 3240.9121281100233) → (600, -628.7579216460945)
            (((590.0, 3240.9121281100233), (600.0, -628.7579216460945)), f64::from_bits(0x4082_b300_55fb_4f06)),
            // seg 72: (900, -13828.300992839533) → (910, 4135.633395602519)
            (((900.0, -13828.300992839533), (910.0, 4135.633395602519)), f64::from_bits(0x408c_5d95_1f0c_5424)),
            // seg 128: (1600, 55018.25770118064) → (1625, -26143.322618613893)
            (((1600.0, 55018.25770118064), (1625.0, -26143.322618613893)), f64::from_bits(0x4099_43c9_de5a_1385)),
        ]
    }

    #[test]
    fn decimal_fixtures_round_trip_the_recorded_bits() {
        // Guards the fixture literals: each decimal parses back to the
        // exact recorded double.
        assert_eq!(38.5931834845066_f64.to_bits(), 0x4043_4bed_6fb9_3dd9);
        assert_eq!(598.3751639970294_f64.to_bits(), 0x4082_b300_55fb_4f06);
        assert_eq!(907.6978131259134_f64.to_bits(), 0x408c_5d95_1f0c_5424);
        assert_eq!(1616.9471372675337_f64.to_bits(), 0x4099_43c9_de5a_1385);
        assert_eq!(1166.031258160346_f64.to_bits(), 0x4092_3820_0223_a1ad);
        assert_eq!(1505.8279586283365_f64.to_bits(), 0x4097_874f_d462_fc96);
        assert_eq!(271308.3549908486_f64.to_bits(), 0x4110_8f31_6b82_b894);
        assert_eq!(338.5931834845066_f64.to_bits(), 0x4075_297d_adf7_27bb);
        assert_eq!(607.6978131259134_f64.to_bits(), 0x4082_fd95_1f0c_5424);
        assert_eq!(1207.6978131259134_f64.to_bits(), 0x4092_deca_8f86_2a12);
        assert_eq!(1466.031258160346_f64.to_bits(), 0x4096_e820_0223_a1ad);
        assert_eq!(214.93621353005835_f64.to_bits(), 0x406a_ddf5_7613_b58c);
        assert_eq!(605.9530714557105_f64.to_bits(), 0x4082_ef9f_e3ed_6839);
    }

    #[test]
    fn zero_crossings_reproduce_the_captured_stations_bit_exactly() {
        // All four captured zero crossings: 0 ULP under the 2⁻⁴⁰
        // internal-volume rule (evaluation table row "rational, internal
        // y1 = k·2⁻⁴⁰, k = 1"; the natural f64 solve).
        for ((left, right), want) in zc_fixtures() {
            let got = zero_crossing(left, right).unwrap();
            assert_eq!(got.to_bits(), want.to_bits(), "zc segment {left:?} → {right:?}");
            assert_eq!(ulp(got, want), 0);
        }
    }

    #[test]
    fn the_stored_data_alone_misses_the_first_zero_crossing_by_one_ulp() {
        // The falsified form (runlog list, item 2): without the 2⁻⁴⁰
        // rule the stored data alone gives zc2/zc3/zc4 bit-exact but
        // misses zc1 by exactly +1 ULP — the recorded capture is NOT the
        // correctly rounded crossing of the stored pair, so the rule is
        // load-bearing.
        let ((left, right), want) = zc_fixtures()[0];
        let (x1, y1) = left;
        let (x2, y2) = right;
        let no_rule = x1 + (x2 - x1) * y1 / (y1 - y2);
        assert_eq!(ulp(no_rule, want), 1);
        assert!(no_rule > want, "the stored-data solve overshoots the capture");
    }

    #[test]
    fn min_line_crossings_reproduce_the_captured_stations_bit_exactly() {
        // The capture's minimum line sits at the stored curve ordinate of
        // point 99 (station 1210). Both recorded crossings: 0 ULP under
        // the natural interpolation, no rule needed (it cancels).
        let level = 271308.3549908486_f64;
        let ml1 = ((1150.0, 269513.2352897366), (1175.0, 272312.6408060676));
        let ml2 = ((1500.0, 280988.33909504727), (1525.0, 239464.43372133345));
        let got1 = min_line_crossing(ml1.0, ml1.1, level).unwrap();
        assert_eq!(got1.to_bits(), 0x4092_3820_0223_a1ad);
        assert_eq!(ulp(got1, 1166.031258160346), 0);
        let got2 = min_line_crossing(ml2.0, ml2.1, level).unwrap();
        assert_eq!(got2.to_bits(), 0x4097_874f_d462_fc96);
        assert_eq!(ulp(got2, 1505.8279586283365), 0);
    }

    #[test]
    fn free_haul_shifts_reproduce_the_captured_doubles_bit_exactly() {
        // All six recorded shift doubles (BD = 300.0): exact f64 add/sub.
        let bd = 300.0_f64;
        // The four shifts whose inputs are derivable (zero/min-line
        // crossings): 38.593…+300, 907.697…−300, 907.697…+300, 1166.031…+300.
        assert_eq!(free_haul_shifted(38.5931834845066, bd).to_bits(), 0x4075_297d_adf7_27bb);
        assert_eq!(free_haul_shifted(907.6978131259134, -bd).to_bits(), 0x4082_fd95_1f0c_5424);
        assert_eq!(free_haul_shifted(907.6978131259134, bd).to_bits(), 0x4092_deca_8f86_2a12);
        assert_eq!(free_haul_shifted(1166.031258160346, bd).to_bits(), 0x4096_e820_0223_a1ad);
        // The two shifted curve-vs-shift stations: the shift itself is
        // exact, but their inputs are the isolated residue (not derivable
        // from the record) — recorded here as the exact-shift fact only.
        assert_eq!(free_haul_shifted(214.93621353005835, bd).to_bits(), 0x4080_177d_5d84_ed63);
        assert_eq!(free_haul_shifted(605.9530714557105, bd).to_bits(), 0x408c_4f9f_e3ed_6839);
    }

    #[test]
    fn the_internal_volume_step_is_two_to_the_minus_forty() {
        assert_eq!(INTERNAL_VOLUME_STEP.to_bits(), 2.0_f64.powi(-40).to_bits());
        assert_eq!(INTERNAL_VOLUME_STEP.to_bits(), 0x3D70_0000_0000_0000);
    }

    // --- The balance display curve (the Mass Haul Balancing save) ---
    //
    // Fixtures are the 2026-12-08 capture pair (a wizard line, handle
    // 0x664E, before/after one balance-point move in the Mass Haul
    // Balancing editor; the full offset map is §3q" of
    // docs/civil-write.md). The reduced fixture curve splices the captured
    // segment (860 → 870) between three further captured points; the whole
    // 132 → 134-point reproduction was verified against the two records
    // bit for bit outside the repository (all 132 shifted points and the
    // inserted pair, 0 mismatches).

    /// The captured balance-point move: station and adjustment volume.
    const BALANCE_STATION: f64 = 861.325384941292;
    const BALANCE_ADJUSTMENT: f64 = 27000.0;

    /// The captured fixture curve (stored points; stations in meters,
    /// cumulative volumes).
    fn balance_curve() -> Vec<(f64, f64)> {
        vec![
            (800.0, -89055.10911632466),
            (860.0, -66891.76209500416),
            (870.0, -56660.22542926046),
            (1650.0, -69805.71997877816),
        ]
    }

    #[test]
    fn balance_fixtures_round_trip_the_recorded_bits() {
        // Guards the fixture literals: each decimal parses back to the
        // exact recorded double.
        assert_eq!(861.325384941292_f64.to_bits(), 0x408A_EA9A_636B_8BAE);
        assert_eq!(27000.0_f64.to_bits(), 0x40DA_5E00_0000_0000);
        assert_eq!((-66891.76209500416_f64).to_bits(), 0xC0F0_54BC_318A_87F5);
        assert_eq!((-56660.22542926046_f64).to_bits(), 0xC0EB_AA87_36B7_6CA8);
        assert_eq!((-65535.689632698806_f64).to_bits(), 0xC0EF_FFF6_1178_97F4);
        assert_eq!((-38535.689632698806_f64).to_bits(), 0xC0E2_D0F6_1178_97F4);
        assert_eq!((-29660.225429260463_f64).to_bits(), 0xC0DC_F70E_6D6E_D950);
        assert_eq!((-42805.71997877816_f64).to_bits(), 0xC0E4_E6B7_0A10_EF40);
    }

    #[test]
    fn the_balance_ordinate_reproduces_the_captured_ordinate_bit_exactly() {
        // The moved point's unshifted ordinate: the stored segment's
        // natural interpolation, 0 ULP on the capture.
        let got = curve_interpolation(
            (860.0, -66891.76209500416),
            (870.0, -56660.22542926046),
            BALANCE_STATION,
        )
        .unwrap();
        assert_eq!(got.to_bits(), 0xC0EF_FFF6_1178_97F4);
        assert_eq!(ulp(got, -65535.689632698806), 0);
    }

    #[test]
    fn the_balance_display_curve_reproduces_the_captured_curve_bit_exactly() {
        // The rebalanced display curve over the fixture curve: the
        // inserted pair at the balance station (unshifted then shifted)
        // and the shifted points right of it, all bit-exact.
        let got =
            balance_display_curve(&balance_curve(), BALANCE_STATION, BALANCE_ADJUSTMENT).unwrap();
        let want: Vec<(f64, f64)> = vec![
            (800.0, -89055.10911632466),
            (860.0, -66891.76209500416),
            (BALANCE_STATION, -65535.689632698806),
            (BALANCE_STATION, -38535.689632698806),
            (870.0, -29660.225429260463),
            (1650.0, -42805.71997877816),
        ];
        assert_eq!(got.len(), want.len());
        for (g, w) in got.iter().zip(&want) {
            assert_eq!(
                (g.0.to_bits(), g.1.to_bits()),
                (w.0.to_bits(), w.1.to_bits())
            );
        }
    }

    #[test]
    fn the_balance_adjustment_is_the_exact_f64_add() {
        // The captured shifted points right of the balance station are the
        // stored volumes plus exactly one f64 add of the adjustment (both
        // endpoints of the shifted range: the first shifted stored point
        // and the last stored point).
        assert_eq!(
            free_haul_shifted(-56660.22542926046, BALANCE_ADJUSTMENT).to_bits(),
            (-29660.225429260463_f64).to_bits()
        );
        assert_eq!(
            free_haul_shifted(-69805.71997877816, BALANCE_ADJUSTMENT).to_bits(),
            (-42805.71997877816_f64).to_bits()
        );
    }

    #[test]
    fn degenerate_balance_inputs_return_none() {
        let c = balance_curve();
        assert_eq!(
            balance_display_curve(&c, BALANCE_STATION, f64::NAN),
            None,
            "non-finite adjustment"
        );
        assert_eq!(
            balance_display_curve(&c, 800.0, BALANCE_ADJUSTMENT),
            None,
            "station on the first stored point"
        );
        assert_eq!(
            balance_display_curve(&c, 1650.0, BALANCE_ADJUSTMENT),
            None,
            "station on the last stored point"
        );
        assert_eq!(
            balance_display_curve(&c, 870.0, BALANCE_ADJUSTMENT),
            None,
            "station on a stored point"
        );
        assert_eq!(
            balance_display_curve(&c, 2000.0, BALANCE_ADJUSTMENT),
            None,
            "station past the curve"
        );
        assert_eq!(
            balance_display_curve(&[(0.0, 0.0)], BALANCE_STATION, BALANCE_ADJUSTMENT),
            None,
            "one point"
        );
        assert_eq!(
            balance_display_curve(
                &[(0.0, 0.0), (0.0, 1.0)],
                BALANCE_STATION,
                BALANCE_ADJUSTMENT
            ),
            None,
            "stations not increasing"
        );
        assert_eq!(
            balance_display_curve(
                &[(0.0, 0.0), (f64::NAN, 1.0)],
                BALANCE_STATION,
                BALANCE_ADJUSTMENT
            ),
            None,
            "non-finite curve"
        );
        assert_eq!(
            curve_interpolation((870.0, 1.0), (860.0, 2.0), BALANCE_STATION),
            None,
            "non-increasing segment"
        );
        assert_eq!(
            curve_interpolation((860.0, 1.0), (870.0, 2.0), 900.0),
            None,
            "station outside the segment"
        );
    }

    #[test]
    fn degenerate_segments_return_none() {
        assert_eq!(zero_crossing((50.0, 1.0), (25.0, 2.0)), None, "non-increasing");
        assert_eq!(zero_crossing((25.0, 1.0), (50.0, f64::NAN)), None, "non-finite");
        assert_eq!(zero_crossing((25.0, 2.0), (50.0, 2.0 + INTERNAL_VOLUME_STEP)), None, "horizontal after the rule");
        assert_eq!(min_line_crossing((50.0, 1.0), (25.0, 2.0), 1.5), None, "non-increasing");
        assert_eq!(min_line_crossing((25.0, 2.0), (50.0, 2.0), 1.5), None, "horizontal");
    }

    // --- The stamp-less balance-point update writer ---
    // (the writers' EntityType/ExtendedEntityData come in with `super::*`)

    fn find_line(doc: &CadDocument) -> Handle {
        for e in doc.entities() {
            if let EntityType::Extended(x) = e {
                if let ExtendedEntityData::Civil(a) = &x.data {
                    if a.dxf_name == "AECC_MASSHAULLINE" {
                        return x.common.handle;
                    }
                }
            }
        }
        panic!("no mass haul line in the drawing");
    }

    fn line_bits(doc: &CadDocument, h: Handle) -> Vec<bool> {
        let a = super::super::network::aec_entity(doc, h).unwrap();
        let (data, start, end) = a.main_stream().unwrap();
        (start..end).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect()
    }

    #[test]
    fn sets_one_balance_point_reads_it_back_and_is_idempotent() {
        let (mut doc, g, s) = setup();
        let cv = curve();
        let h = add_mass_haul_line(&mut doc, g, s, "Total Volume (1)", 500.0, &cv, GUID, None).unwrap();
        assert!(mass_haul_balance_points(&doc, h).is_empty());
        set_mass_haul_balance_points(&mut doc, h, &[(600.0, 12000.0)]).unwrap();
        assert_eq!(mass_haul_balance_points(&doc, h), vec![(600.0, 12000.0)]);
        // Idempotence: the identical update rewrites the same record.
        let bits = line_bits(&doc, h);
        set_mass_haul_balance_points(&mut doc, h, &[(600.0, 12000.0)]).unwrap();
        assert_eq!(line_bits(&doc, h), bits, "a zero-change update must re-encode the record exactly");
        // The stored curve keeps reading back through the create-path
        // reader is NOT claimed (the reader's framing stops at the
        // balance list); the record itself survives a file roundtrip.
        let path = std::env::temp_dir().join(format!("civil-mass-haul-balance-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(mass_haul_balance_points(&back, find_line(&back)), vec![(600.0, 12000.0)]);
    }

    #[test]
    fn the_balance_refusals_are_named() {
        let (mut doc, g, s) = setup();
        let cv = curve();
        let h = add_mass_haul_line(&mut doc, g, s, "Total Volume (1)", 500.0, &cv, GUID, None).unwrap();
        let err = set_mass_haul_balance_points(&mut doc, h, &[(600.0, 12000.0), (700.0, 1.0)]).unwrap_err();
        assert!(err.to_string().contains("exactly one balance point"), "{err}");
        let err = set_mass_haul_balance_points(&mut doc, h, &[]).unwrap_err();
        assert!(err.to_string().contains("exactly one balance point"), "{err}");
        let err = set_mass_haul_balance_points(&mut doc, h, &[(f64::NAN, 1.0)]).unwrap_err();
        assert!(err.to_string().contains("finite"), "{err}");
        // A station off the stored curve cannot build the display pair.
        let err = set_mass_haul_balance_points(&mut doc, h, &[(99999.0, 1.0)]).unwrap_err();
        assert!(err.to_string().contains("outside the stored curve"), "{err}");
        // Nothing was written by any refusal.
        assert!(mass_haul_balance_points(&doc, h).is_empty());
    }

    #[test]
    fn refuses_a_record_that_carries_the_balancing_stamp() {
        let (mut doc, g, s) = setup();
        let cv = curve();
        let h = add_mass_haul_line(&mut doc, g, s, "Total Volume (1)", 500.0, &cv, GUID, None).unwrap();
        // Splice the application's stamped head flag ([01][BL 2] plus 135
        // bits) behind the per-save word and re-put the record.
        let bits = line_bits(&doc, h);
        let mut stamped: Vec<bool> = bits[..102].to_vec();
        stamped.extend([false, true]);
        stamped.extend([false, true]);
        stamped.extend((0..8).map(|i| i == 6));
        stamped.extend([false; 135]);
        stamped.extend(bits[104..].to_vec());
        let common = doc.get_entity(h).unwrap().common().clone();
        put_entity(
            &mut doc,
            "AECC_MASSHAULLINE",
            common,
            |w| stamped.iter().for_each(|b| w.write_bit(*b)),
            Body {
                refs: vec![soft_pointer(0), soft_pointer(g.value()), soft_pointer(s.value())],
                strings: vec!["AeccImpMassHaulLine".into(), String::new(), "Total Volume (1)".into(), String::new()],
            },
        )
        .unwrap();
        let err = set_mass_haul_balance_points(&mut doc, h, &[(600.0, 12000.0)]).unwrap_err();
        assert!(err.to_string().contains("balancing stamp"), "{err}");
        assert_eq!(line_bits(&doc, h), stamped, "a refusal must leave the record as it was");
    }

    #[test]
    fn the_stamp_less_repeat_capture_equals_the_written_record_but_the_per_save_word() {
        let Some(dir) = std::env::var_os("MASSHAUL_REPEAT_CAP_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut before =
            DwgReader::from_file(dir.join("mhl_view1.dwg")).unwrap().read().unwrap();
        let after = DwgReader::from_file(dir.join("5_balance_repeat_done.dwg"))
            .unwrap()
            .read()
            .unwrap();
        // The capture's typed edit: one balance point at the station the
        // application recorded (the exact double) and its adjustment.
        let hb = find_line(&before);
        let ha = find_line(&after);
        assert!(mass_haul_balance_points(&before, hb).is_empty());
        assert_eq!(mass_haul_balance_points(&after, ha), vec![(861.33, 27000.0)]);
        set_mass_haul_balance_points(&mut before, hb, &[(861.33, 27000.0)]).unwrap();
        let written = line_bits(&before, hb);
        let captured = line_bits(&after, ha);
        assert_eq!(written.len(), captured.len(), "the record length must match the capture exactly");
        let mut word = 0;
        for i in 0..written.len() {
            if (68..102).contains(&i) {
                word += usize::from(written[i] != captured[i]);
            } else {
                assert_eq!(written[i], captured[i], "bit {i} differs outside the per-save word");
            }
        }
        // The capture rewrote the application's per-save word; the writer
        // carries the record's own word, so the word alone differs.
        assert!(word > 0, "the capture's per-save word must differ from the carried word");
    }
}