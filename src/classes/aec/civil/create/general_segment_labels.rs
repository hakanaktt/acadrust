//! The general segment label writer — `AECC_GENERAL_SEGMENT_LABEL`
//! (`AeccDbGeneralLabel`): the attached forms (the capture's DIST
//! form, the figure-target form) and the free-standing note form.
//! The reader:
//! [`crate::classes::aec::civil::segment_labels`].
//!
//! A general segment label hangs a note-style label on a segment of
//! another entity — a feature line in the grading drawings, a survey
//! figure in the survey ones. Its class body maps (the 2026-12-01
//! six-state capture over one feature-line label; see
//! [`crate::classes::aec::civil::segment_labels`]): after the shared head,
//! schema word and state word 0x20 the attached form carries
//!
//! ```text
//! scaffold, BD ratio, scaffold, RC revision, scaffold, RC 0x05,
//! scaffold, BD 0.025, BD 0.05, BD dist, scaffold
//! ```
//!
//! where `ratio` is the 0-based segment index plus the fraction of that
//! segment's length and `dist` is the station — the sum of the prior
//! segments' lengths plus the fraction times this segment's length (the
//! verification math: the capture's label at ratio 0.18197... on the
//! 100.0 segment stores 18.197..., and at ratio 2.48413... on the
//! 75.0 segment after 250.0 stores 286.30988...).
//!
//! ## Shape
//!
//! - `add_general_segment_label` takes typed inputs only: the target
//!   entity, the position along it (a station, or an explicit ratio),
//!   the record's two anchor doubles, the layer, the two
//!   `AECC_LABEL_COLLECTOR_STYLE` handles, the figure form's optional
//!   carried anchor point, and the record's scaffold.
//!   The (index, fraction) pair and the distance are derived from the
//!   target's own decoded segment geometry — the feature line's
//!   site-container edge ([`feature_line_vertices`]), or the survey
//!   figure's cached traverse; a bulged segment's length is the arc
//!   its bulge subtends (the capture proves only straight segments;
//!   the arc math is the standard bulge geometry — the figure-target
//!   map verifies it against the corpus's stored anchor points).
//! - The record: the head protocol words and state word 0x20, the
//!   mapped fields computed from the inputs (ratio, distance,
//!   revision 0x2 — the attached form's observed-at-birth counter — and
//!   the placement byte 0x05), and the two anchor doubles 0.025/0.05
//!   (field values, constant in every record of the capture).
//! - The references: the capture's nine slots — soft 0, soft 0, the
//!   target (soft), hard 0, the record itself (hard), soft 0, hard 0,
//!   the two collector styles (hard). The texts lead with the
//!   implementation class name `AeccImpGeneralLabel` (the record's own
//!   first string in the capture; the #713 rule), three empty texts
//!   after.
//! - The label's drawn position is **not** in the class body (the
//!   capture's along-segment drag changed only the ratio and distance
//!   words): position and extents ride the entity *common* data's
//!   graphic-image section, which the writer does not emit — the
//!   application regenerates the metafile on its own save (the
//!   segment-table writer's precedent).
//!
//! ## The scaffold, the anchors, and the refused forms
//!
//! The scaffold runs (269 + 81 + 64 + 27 bits, then a tail of 112 in
//! the DIST form and 174 in the figure-target form) are constant in
//! every record of a drawing — but the corpus's drawings carry
//! different scaffolds and different anchor doubles, so nothing here is
//! a class constant. The scaffold and the two anchor doubles are
//! carried verbatim from the record being rebuilt (the `ClassRun` rule:
//! never invented, never interpreted, #518) and, being capture-extracted
//! bits, are not embedded as source constants (the #852/#856
//! vendor-content ruling). The dragged-off and reversed forms insert a
//! bit run the capture diff does not decompose; the writer ships the
//! two attached forms and the free-standing note form and refuses the
//! rest (the #518 named refusal — no scan, no try-both): a rebuilt
//! dragged/reversed record would need the run's internals, which are
//! unmapped. The note form's own run (the corpus's 82/84/124/168/210-
//! bit widths, behind the revision byte) is carried verbatim in the
//! typed record ([`GeneralSegmentNote`]) and written back from it — a
//! rebuilt note record equals its source bit for bit.
//!
//! Survey-figure targets and the figure-target form (the 2026-12-02
//! enumeration map over the corpus's Survey-4D/5B and Grading-6/7/8
//! records — the corrected +78 frame): a label on an `AECC_SVFIGURE`
//! (or on a feature line of a drawing whose labels carry the figure
//! form, as the gradings' do) has **no distance word** — the DIST slot
//! carries the label's anchor-point X and an anchor-point Y follows,
//! and the tail scaffold run widens to 174 bits. The ratio's segment
//! enumeration is the mapped one: the labeled figure's **cached
//! traverse segments — the `SvFigureCurveCache` satellite's vertex run
//! minus one, the closure segment included** (a closed figure's cache
//! repeats its first vertex once at the end), 0-based; the fraction is
//! the fraction of that segment's **arc length** (the bulge
//! `tan(sweep / 4)` math). The anchor point is the point at `fraction`
//! of segment `index` — linear on a straight, the bulge arc's sweep
//! interpolation on a curve — and the corpus proves the derivation **to
//! the bit** on the straight segments: rebuilt through this writer from
//! the satellite's cached traverse, every resolvable attached record
//! re-encodes bit for bit. The honest boundary: none of the corpus's
//! labels sits on an arc segment (the figures carry bulges; the labels
//! all sit on straights), so the arc branch is the standard bulge
//! geometry, flagged as unverified against a stored anchor — the same
//! flag the DIST form's arc length carries. The form is selected by the
//! carried scaffold's
//! tail — 112 bits is the capture's DIST form (feature-line targets),
//! 174 bits the figure-target form — and a survey-figure target
//! requires the figure form: the DIST form's distance semantics are
//! the capture's feature-line mapping, and no DIST word exists in a
//! figure-form body.
//!
//! ## The edit writers
//!
//! An existing corridor feature line label is edited in place
//! ([`set_general_segment_label_position`]) or removed
//! ([`remove_general_segment_label`]) — the application's edits of
//! such a label (the 2026-12-13 user-click capture: of two corridor
//! feature line labels the user moved one and deleted the other, four
//! application saves). The captured move changes NO typed field of
//! the class body: the record's ratio, anchor doubles, anchor point,
//! state word, references and texts stand bit for bit, and the
//! record-level delta of the move save equals the application's own
//! first-resave normalization of an untouched label — the same pair
//! shows an un-moved at-birth label (the reader's figure-attached
//! form, revision 2, the 961-bit body) rewritten by a plain re-save
//! into the normalized form (the reader's note classification,
//! revision 3, the 961 + 168-bit inserted run) with every typed field
//! preserved. The drag's visual position rides the regenerated
//! graphic metafile; the class body does not store it. The deletion
//! removes the label's record and nothing else — every surviving
//! record of the drawing is byte-identical (no tombstone, no
//! back-reference to repair). Both writers are all-or-nothing: the
//! record must decode and re-encode bit for bit from its own values
//! before anything is written.

use super::support::*;
use super::ClassRun;
use crate::classes::aec::civil::segment_labels::{GeneralSegmentBody, GeneralSegmentFigureAttached, GeneralSegmentNote, GeneralSegmentScaffold};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::types::{Handle, Vector2};
use crate::CadDocument;

/// The state word every written label carries (the capture's form: a
/// one-byte `BS` 0x20 in all seven records).
const STATE: i16 = 0x20;
/// The placement byte of the attached form.
const PLACEMENT: u8 = 0x05;
/// The revision counter the attached form carries (the observed-at-birth
/// value; it steps on a drag-off or a reverse, which this writer does
/// not write).
const REVISION: u8 = 0x02;

/// The scaffold run widths of the attached form (post-state body bits;
/// see [`GeneralSegmentScaffold`]).
const SCAFFOLD_HEAD: usize = 269;
const SCAFFOLD_MID: usize = 81;
const SCAFFOLD_BLOCK: usize = 64;
const SCAFFOLD_GAP: usize = 27;
const SCAFFOLD_TAIL: usize = 112;
/// The figure-target form's wider tail (its form marker; the 961-bit
/// post-state body against the DIST form's 833).
const SCAFFOLD_TAIL_FIGURE: usize = 174;
/// The note form's inserted-run widths (the corpus's 34 note records'
/// five runs, constant per width class; the reader's own enumerated
/// classification).
const NOTE_RUN_BITS: [usize; 5] = [82, 84, 124, 168, 210];

/// Where along the labeled entity's segments the label sits.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum GeneralSegmentPosition {
    /// A station: the distance along the target's segments; the writer
    /// finds the segment and the fraction of it.
    Station(f64),
    /// An explicit ratio: the 0-based segment index in its integer part
    /// and the fraction of that segment's length in the fraction part
    /// (the record's own RATIO word).
    Ratio(f64),
}

/// Writes a general segment label attached to `target` — an
/// `AECC_FEATURE_LINE` (the capture's DIST form), an
/// `AECC_AUTO_CORRIDOR_FEATURE_LINE` (the corridor feature line
/// extraction's record; always the figure-target form, its traverse
/// the site container's edge) or an `AECC_SVFIGURE`
/// (the figure-target form; a feature-line target takes that form too
/// when the carried scaffold's tail runs 174 bits, as the grading
/// drawings' labels do) — positioned by `position`, labeled with the
/// collector styles `style` and `alt_style`, on `layer` (the drawing's
/// default when `None`). `anchors` are the record's two anchor doubles,
/// carried from the drawing's own records (the capture's carry 0.025,
/// 0.05; the corpus's figure-form drawings carry the (1/12, 1/6) pair).
/// The record's scaffold comes from `scaffold` — its tail's width is
/// what selects the body form (see the [module](self) notes).
///
/// Returns the record's handle.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_general_segment_label(
    doc: &mut CadDocument,
    target: Handle,
    position: GeneralSegmentPosition,
    anchors: [f64; 2],
    style: Handle,
    alt_style: Handle,
    layer: Option<&str>,
    scaffold: &GeneralSegmentScaffold,
) -> Result<Handle, DxfError> {
    let kind = aec_of(doc, target);
    let figure_target = kind.as_deref() == Some("AECC_SVFIGURE");
    let corridor_target = kind.as_deref() == Some("AECC_AUTO_CORRIDOR_FEATURE_LINE");
    let line_target = kind.as_deref() == Some("AECC_FEATURE_LINE");
    if !figure_target && !corridor_target && !line_target {
        return Err(invalid(
            "the general segment label's target must be an AECC_FEATURE_LINE, an AECC_AUTO_CORRIDOR_FEATURE_LINE or an AECC_SVFIGURE (the three labeled kinds the attached forms map)",
        ));
    }
    // the form follows the carried scaffold's tail (the ClassRun rule:
    // the form is the record's, not the caller's whim)
    let figure_form = scaffold.tail.bits == SCAFFOLD_TAIL_FIGURE;
    if (figure_target || corridor_target) && !figure_form {
        return Err(invalid(
            "a survey figure or corridor feature line target's label carries the figure-target form: its scaffold tail runs 174 bits, not the DIST form's 112",
        ));
    }
    check_scaffold(scaffold, if figure_form { SCAFFOLD_TAIL_FIGURE } else { SCAFFOLD_TAIL })?;
    if !(object(doc, style) || aec_of(doc, style).is_some())
        || !(object(doc, alt_style) || aec_of(doc, alt_style).is_some())
    {
        return Err(invalid("the general segment label's styles must be civil records"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let own = handle.value();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    // the capture's nine slots: the target (slot 2, soft), the record
    // itself (slot 4, hard), the two collector styles (slots 7/8, hard)
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(target.value()),
        hard_pointer(0),
        hard_pointer(own),
        soft_pointer(0),
        hard_pointer(0),
        hard_pointer(style.value()),
        hard_pointer(alt_style.value()),
    ];
    let strings = vec!["AeccImpGeneralLabel".to_string(), String::new(), String::new(), String::new()];
    let scaffold = scaffold.clone();
    if figure_form {
        // the labeled figure's cached traverse: the segment index from
        // the ratio, the anchor point at the fraction of that segment
        let points = target_figure_points(doc, target)
            .ok_or_else(|| invalid("the general segment label's target figure's cached traverse cannot be read (no class-739 satellite, or the feature line's site edge is unreadable)"))?;
        let segments = segment_lengths(points.iter().copied());
        let (ratio, _) = resolve(&segments, position)?;
        let index = ratio.floor() as usize;
        let fraction = ratio - ratio.floor();
        let point = point_at_fraction(points[index], points[index + 1], fraction);
        put_entity(doc, "AECC_GENERAL_SEGMENT_LABEL", common, |w| {
            write_figure_body(w, ratio, REVISION, anchors, point, &scaffold)
        }, Body { refs, strings })?;
    } else {
        let segments = target_segments(doc, target)
            .ok_or_else(|| invalid("the general segment label's target feature line's geometry cannot be read"))?;
        let (ratio, dist) = resolve(&segments, position)?;
        put_entity(doc, "AECC_GENERAL_SEGMENT_LABEL", common, |w| write_body(w, ratio, dist, anchors, &scaffold), Body { refs, strings })?;
    }
    Ok(handle)
}

/// Writes a free-standing general note label — the note form of the
/// general segment label (see [`GeneralSegmentNote`], the reader's
/// [module](crate::classes::aec::civil::segment_labels) notes). The record
/// is rebuilt from its decoded typed values: `note` carries the ratio,
/// the revision byte, the two anchor doubles, the anchor point and the
/// carried runs (the 269/81-bit scaffolds, the body run behind the
/// revision byte — its interior does not decompose into civil forms —
/// and the 174-bit tail); `target` is the `AECC_SVFIGURE` the record
/// names in its slot 2 (the corpus's 34 note records are all
/// figure-anchored); `style`/`alt_style` are the two collector styles
/// of slots 7/8; `layer` the drawing's default when `None`.
///
/// The writer verifies what the reader proves: the ratio must resolve
/// inside the labeled figure's cached traverse. The anchor point is
/// carried, not derived — the crate's bulge interpolation misses the
/// application's on two of the corpus's eight per-drawing arc-segment
/// records by one ulp, and a rebuilt record must equal its source bit
/// for bit. Refused with named errors: a target that is not a survey
/// figure, carried runs that are not the mapped widths (head 269, mid
/// 81, body 99 + one of the five note run widths, tail 174), styles
/// that are no civil records, an unknown layer, a ratio that does not
/// resolve inside the traverse, and a ratio, anchor or anchor point of
/// 0 or 1 (the bit writer compresses those to the short BD forms the
/// note reader refuses).
///
/// Returns the record's handle.
pub fn add_general_segment_note(
    doc: &mut CadDocument,
    target: Handle,
    note: &GeneralSegmentNote,
    style: Handle,
    alt_style: Handle,
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    if aec_of(doc, target).as_deref() != Some("AECC_SVFIGURE") {
        return Err(invalid(
            "the general note label's target must be an AECC_SVFIGURE (the corpus's note records are all figure-anchored)",
        ));
    }
    let ok = |run: &ClassRun, bits: usize| run.bits == bits && run.bytes.len() == bits.div_ceil(8);
    if !ok(&note.head, SCAFFOLD_HEAD)
        || !ok(&note.mid, SCAFFOLD_MID)
        || !ok(&note.tail, SCAFFOLD_TAIL_FIGURE)
        || !NOTE_RUN_BITS.contains(&note.inserted_bits)
        || !ok(&note.body, SCAFFOLD_BLOCK + 8 + SCAFFOLD_GAP + note.inserted_bits)
    {
        return Err(invalid(
            "the general note label's carried runs are not the mapped widths (head 269, mid 81, body 99 + one of the five note run widths, tail 174)",
        ));
    }
    if !(object(doc, style) || aec_of(doc, style).is_some())
        || !(object(doc, alt_style) || aec_of(doc, alt_style).is_some())
    {
        return Err(invalid("the general note label's styles must be civil records"));
    }
    let points = target_figure_points(doc, target).ok_or_else(|| {
        invalid("the general note label's target figure's cached traverse cannot be read (no class-739 satellite)")
    })?;
    let segments = segment_lengths(points.iter().copied());
    let index = note.ratio.floor();
    if !note.ratio.is_finite()
        || note.ratio < 0.0
        || !(0.0..segments.len() as f64).contains(&index)
    {
        return Err(invalid(
            "the general note label's ratio does not resolve inside the labeled figure's cached traverse",
        ));
    }
    if [note.ratio].iter().chain(note.anchors.iter()).chain(note.anchor_point.iter()).any(|v| *v == 0.0 || *v == 1.0) {
        return Err(invalid(
            "the general note label's ratio, anchors and anchor point must not be 0 or 1 (the bit writer's short BD forms are not the note reader's raw form)",
        ));
    }
    if !note.anchors.iter().all(|v| v.is_finite()) || !note.anchor_point.iter().all(|v| v.is_finite()) {
        return Err(invalid("the general note label's anchors and anchor point must be finite"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let handle = doc.allocate_handle();
    let own = handle.value();
    let common = EntityCommon {
        handle,
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(target.value()),
        hard_pointer(0),
        hard_pointer(own),
        soft_pointer(0),
        hard_pointer(0),
        hard_pointer(style.value()),
        hard_pointer(alt_style.value()),
    ];
    let strings = vec!["AeccImpGeneralLabel".to_string(), String::new(), String::new(), String::new()];
    put_entity(doc, "AECC_GENERAL_SEGMENT_LABEL", common, |w| write_note_body(w, note), Body { refs, strings })?;
    Ok(handle)
}

/// The note form's class body: the head protocol words, the state
/// word, the carried runs, and the mapped fields between them (see
/// the reader's [module](crate::classes::aec::civil::segment_labels) notes
/// for the offsets) — the figure layout behind the carried body run.
fn write_note_body(w: &mut DwgMergedWriter, note: &GeneralSegmentNote) {
    for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
        w.write_bit_long(v);
    }
    w.write_bit_short(STATE);
    run(w, &note.head);
    w.write_bit_double(note.ratio);
    run(w, &note.mid);
    w.write_byte(note.revision);
    run(w, &note.body);
    w.write_bit_double(note.anchors[0]);
    w.write_bit_double(note.anchors[1]);
    w.write_bit_double(note.anchor_point[0]);
    w.write_bit_double(note.anchor_point[1]);
    run(w, &note.tail);
}

/// The record's class body: the head protocol words, the state word,
/// the carried scaffold runs, and the mapped fields between them (see
/// the [module](self) notes for the offsets).
/// the carried scaffold runs, and the mapped fields between them (see
/// the [module](self) notes for the offsets).
fn write_body(w: &mut DwgMergedWriter, ratio: f64, dist: f64, anchors: [f64; 2], scaffold: &GeneralSegmentScaffold) {
    for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
        w.write_bit_long(v);
    }
    w.write_bit_short(STATE);
    run(w, &scaffold.head);
    w.write_bit_double(ratio);
    run(w, &scaffold.mid);
    w.write_byte(REVISION);
    run(w, &scaffold.block);
    w.write_byte(PLACEMENT);
    run(w, &scaffold.gap);
    w.write_bit_double(anchors[0]);
    w.write_bit_double(anchors[1]);
    w.write_bit_double(dist);
    run(w, &scaffold.tail);
}

/// The record's figure-form class body: the same head protocol words
/// and state word, the carried scaffold runs, and the figure-form
/// fields between them — no distance word; the anchor point in its
/// place, one BD more, the 174-bit tail (see the [module](self) notes
/// for the offsets). `revision` is the record's own revision byte —
/// the at-birth form's observed 0x02 on the create path, the record's
/// own value on the edit path.
fn write_figure_body(w: &mut DwgMergedWriter, ratio: f64, revision: u8, anchors: [f64; 2], point: [f64; 2], scaffold: &GeneralSegmentScaffold) {
    for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
        w.write_bit_long(v);
    }
    w.write_bit_short(STATE);
    run(w, &scaffold.head);
    w.write_bit_double(ratio);
    run(w, &scaffold.mid);
    w.write_byte(revision);
    run(w, &scaffold.block);
    w.write_byte(PLACEMENT);
    run(w, &scaffold.gap);
    w.write_bit_double(anchors[0]);
    w.write_bit_double(anchors[1]);
    w.write_bit_double(point[0]);
    w.write_bit_double(point[1]);
    run(w, &scaffold.tail);
}

/// The form of a qualified corridor feature line label's class body:
/// the at-birth figure-attached layout, or the application's
/// save-time normalized form the reader classifies as the note body
/// (the 961 + 168-bit inserted run — the run carried whole, its
/// interior does not decompose into civil forms).
#[derive(Debug, Clone)]
enum QualifiedLabel {
    /// The at-birth figure-attached form.
    Figure(GeneralSegmentFigureAttached),
    /// The application's save-time normalized form.
    Normalized(GeneralSegmentNote),
}

impl QualifiedLabel {
    /// The body written back in the form the record carries, with the
    /// typed values of `self`.
    fn write(&self, w: &mut DwgMergedWriter) {
        match self {
            Self::Figure(f) => write_figure_body(w, f.ratio, f.revision, f.anchors, f.anchor_point, &f.scaffold),
            Self::Normalized(n) => write_note_body(w, n),
        }
    }
}

/// The fields an update writer carries or rewrites over a qualified
/// corridor label: the entity's common part, the decoded body, the
/// reference list as `(handle, flag)` pairs and the class texts.
type CorridorQualified = (EntityCommon, QualifiedLabel, Vec<(u64, u8)>, Vec<String>);

/// The qualified record behind an existing corridor feature line
/// label: the common data, the decoded body, the reference slots and
/// the class texts. This is the all-or-nothing gate of both edit
/// writers: the record must be an `AECC_GENERAL_SEGMENT_LABEL` in the
/// attached state word whose target slot names an
/// `AECC_AUTO_CORRIDOR_FEATURE_LINE`, its body must decode to one of
/// the two attached forms, and its class body must re-encode bit for
/// bit from the decoded values and carried runs — a refusal leaves
/// the drawing untouched, and an accepted edit starts from a record
/// this crate reproduces exactly.
///
/// Refused, by name: a `label` that is not found or not a general
/// segment label; a record that is not one this crate reads; a state
/// word other than the attached form's 0x20 (a dragged-off or
/// reversed label's edit form is not captured); a target that is not
/// a corridor feature line (this writer's scope — the capture's
/// labels all hang on one); a body of the DIST-attached form (the
/// corridor capture's labels all carry the figure layout); a body
/// that does not re-encode bit for bit.
fn qualified_corridor_label(
    doc: &CadDocument,
    label: Handle,
) -> Result<CorridorQualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(label) else {
        return Err(invalid("the general segment label was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a general segment label"));
    };
    if a.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
        return Err(invalid("the record is not a general segment label"));
    }
    let seg = a
        .segment_label()
        .ok_or_else(|| invalid("the general segment label's record is not one this crate reads"))?;
    if seg.state != STATE as u8 {
        return Err(invalid(
            "the general segment label's state word is not the attached form's 0x20 (a dragged-off or reversed label's edit form is not captured)",
        ));
    }
    let refs = a.typed_handles();
    let target = refs.get(2).map(|r| r.0).unwrap_or(0);
    if aec_of(doc, Handle::new(target)).as_deref() != Some("AECC_AUTO_CORRIDOR_FEATURE_LINE") {
        return Err(invalid(
            "the label's target is not an AECC_AUTO_CORRIDOR_FEATURE_LINE (this writer's scope is the corridor feature line labels; a feature-line or survey-figure target's edit is not captured)",
        ));
    }
    let body = match a.general_segment_body() {
        Some(GeneralSegmentBody::FigureAttached(f)) => QualifiedLabel::Figure(f),
        Some(GeneralSegmentBody::Note(n)) => QualifiedLabel::Normalized(n),
        Some(GeneralSegmentBody::Attached(_)) => {
            return Err(invalid(
                "the label's body is the DIST-attached form (the corridor capture's labels all carry the figure layout; a DIST form's edit is not captured)",
            ));
        }
        Some(GeneralSegmentBody::Inserted { .. }) => {
            return Err(invalid(
                "the label's body is the dragged-off or reversed form (the application's other edit forms; their edit is not captured)",
            ));
        }
        None => return Err(invalid("the label's body is not one this crate reads")),
    };
    let (data, start, end) = a
        .main_stream()
        .ok_or_else(|| invalid("the label's class body is not readable"))?;
    let mut w = DwgMergedWriter::new(crate::io::dwg::DwgVersion::AC24, crate::types::DxfVersion::AC1032);
    body.write(&mut w);
    w.main_mut().flush();
    let bits = usize::try_from(w.main().position_in_bits()).unwrap_or(usize::MAX);
    let out = w.main().buffer();
    let nbits = end - start;
    let same = bits >= nbits
        && (0..nbits)
            .all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1);
    if !same {
        return Err(invalid(
            "the label's record does not re-encode bit for bit from its decoded values",
        ));
    }
    Ok((x.common.clone(), body, refs, a.decode().strings))
}

/// Moves an existing corridor feature line label (`label`) along its
/// feature line's traverse — `position` in the same terms the create
/// writer takes ([`GeneralSegmentPosition`]): the record's ratio word
/// is set to the resolved (segment, fraction) and the anchor point to
/// the traverse interpolation at it (the create writer's derivation,
/// proven to the bit on the capture's traverse — the corridor
/// extraction breaks curves into chords, so the linear branch is the
/// one under test). Everything else is the record's own: the two
/// anchor doubles, the revision byte, the state word, the carried
/// runs in the form the record carries (the at-birth figure layout,
/// or the application's save-time normalized form), the references,
/// texts, handle, owner and layer. The label's drawn position on the
/// sheet is the graphic metafile's, which the application regenerates
/// on its own save (the create writer's precedent).
///
/// The capture boundary: the application's move save of an at-birth
/// label also rewrites the record into its normalized form (the
/// reader's note classification, revision 3, the 168-bit inserted
/// run) with every typed field preserved bit for bit — that
/// normalization is the application's own rewrite of a form it no
/// longer stores, not the move's typed change, and this writer does
/// not claim it (the inserted run's interior does not decompose; the
/// typed equality is proven record for record in the tests).
///
/// Refused, by name: every [`qualified_corridor_label`] refusal; a
/// position that does not resolve inside the traverse; a resolved
/// ratio of exactly 0 or 1 (the bit writer's short BD forms are not
/// the reader's raw form).
pub fn set_general_segment_label_position(
    doc: &mut CadDocument,
    label: Handle,
    position: GeneralSegmentPosition,
) -> Result<(), DxfError> {
    let (common, body, refs, strings) = qualified_corridor_label(doc, label)?;
    let points = target_figure_points(doc, Handle::new(refs[2].0)).ok_or_else(|| {
        invalid("the labeled corridor feature line's traverse cannot be read")
    })?;
    let segments = segment_lengths(points.iter().copied());
    let (ratio, _) = resolve(&segments, position)?;
    if ratio == 0.0 || ratio == 1.0 {
        return Err(invalid(
            "the resolved position's ratio is exactly 0 or 1 (the bit writer's short BD forms are not the reader's raw form; the capture shows no label at a segment boundary)",
        ));
    }
    let index = ratio.floor() as usize;
    let fraction = ratio - ratio.floor();
    let point = point_at_fraction(points[index], points[index + 1], fraction);
    let moved = match &body {
        QualifiedLabel::Figure(f) => QualifiedLabel::Figure(GeneralSegmentFigureAttached {
            ratio,
            anchor_point: point,
            ..f.clone()
        }),
        QualifiedLabel::Normalized(n) => QualifiedLabel::Normalized(GeneralSegmentNote {
            ratio,
            anchor_point: point,
            ..n.clone()
        }),
    };
    put_entity(doc, "AECC_GENERAL_SEGMENT_LABEL", common, |w| moved.write(w), Body {
        refs: refs
            .iter()
            .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
            .collect(),
        strings,
    })?;
    Ok(())
}

/// Removes an existing corridor feature line label (`label`) from the
/// drawing — the application's deletion of such a label. The capture
/// (the 2026-12-13 user-click pair's delete save) shows what that
/// leaves in the file: the label's record disappears and nothing else
/// changes — no tombstone, and no surviving record names the label
/// back (the labeled feature line, its site container, the corridor
/// and the other label stand byte for byte), so no repair is written.
///
/// The record is qualified first (all-or-nothing; see
/// [`qualified_corridor_label`]) — the writer deletes only a record
/// this crate reads back exactly. Refused, by name: every
/// [`qualified_corridor_label`] refusal.
pub fn remove_general_segment_label(doc: &mut CadDocument, label: Handle) -> Result<(), DxfError> {
    qualified_corridor_label(doc, label)?;
    if doc.remove_entity(label).is_none() {
        return Err(invalid("the general segment label was not found"));
    }
    Ok(())
}

/// Writes a carried run's bits (a final partial byte high-aligned, the
/// `ClassRun` packing).
fn run(w: &mut DwgMergedWriter, run: &ClassRun) {
    for i in 0..run.bits {
        w.write_bit(run.bytes[i / 8] & (0x80 >> (i % 8)) != 0);
    }
}

/// The scaffold's runs must be exactly the mapped widths — the writer
/// never pads or trims a carried run. `tail_bits` is the form's tail
/// width (112 DIST, 174 figure-target).
fn check_scaffold(scaffold: &GeneralSegmentScaffold, tail_bits: usize) -> Result<(), DxfError> {
    let ok = |run: &ClassRun, bits: usize| run.bits == bits && run.bytes.len() == bits.div_ceil(8);
    if ok(&scaffold.head, SCAFFOLD_HEAD)
        && ok(&scaffold.mid, SCAFFOLD_MID)
        && ok(&scaffold.block, SCAFFOLD_BLOCK)
        && ok(&scaffold.gap, SCAFFOLD_GAP)
        && ok(&scaffold.tail, tail_bits)
    {
        Ok(())
    } else {
        Err(invalid("the general segment label's scaffold runs are not the mapped widths"))
    }
}

/// The target's segment lengths, in order: the feature line's
/// site-container edge (the capture's path).
fn target_segments(doc: &CadDocument, target: Handle) -> Option<Vec<f64>> {
    let EntityType::Extended(x) = doc.get_entity(target)? else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    if a.dxf_name != "AECC_FEATURE_LINE" {
        return None;
    }
    let vertices = super::site::feature_line_vertices(doc, target)?;
    Some(segment_lengths(vertices.iter().map(|v| (Vector2::new(v.point.x, v.point.y), v.bulge))))
}

/// The labeled target's cached traverse as (xy, bulge) points: a survey
/// figure's class-739 satellite's curve cache (the
/// `SvFigureCurveCache` vertex run, closure vertex included when the
/// figure is closed), a corridor feature line's site-container edge
/// ([`auto_corridor_feature_line_vertices`], the corridor-label
/// capture's figure-form target), or the feature line's
/// site-container edge (the grading drawings' figure-form labels hang
/// on an edge the same way the DIST form's do). `pub(crate)`: the
/// note-form reader's corpus test joins the records' labeled handles
/// through it.
pub(crate) fn target_figure_points(doc: &CadDocument, target: Handle) -> Option<Vec<(Vector2, f64)>> {
    if aec_of(doc, target).as_deref() == Some("AECC_SVFIGURE") {
        for (_, o) in crate::document::in_key_order(&doc.objects) {
            let crate::objects::ObjectType::Civil(a) = o else { continue };
            let Some(cache) = a.svfigure_curve_cache() else { continue };
            if cache.figure == target.value() {
                return Some(
                    cache
                        .vertices
                        .iter()
                        .zip(cache.bulges.iter())
                        .map(|(v, b)| (Vector2::new(v.x, v.y), *b))
                        .collect(),
                );
            }
        }
        return None;
    }
    if aec_of(doc, target).as_deref() == Some("AECC_AUTO_CORRIDOR_FEATURE_LINE") {
        let vertices = super::site::auto_corridor_feature_line_vertices(doc, target)?;
        return Some(vertices.iter().map(|v| (Vector2::new(v.point.x, v.point.y), v.bulge)).collect());
    }
    let vertices = super::site::feature_line_vertices(doc, target)?;
    Some(vertices.iter().map(|v| (Vector2::new(v.point.x, v.point.y), v.bulge)).collect())
}

/// The point at `fraction` of a segment's arc length: linear on a
/// straight, the bulge arc's sweep interpolation on a curve (the same
/// math the map verifies against the corpus's stored anchor points —
/// `b = tan(theta / 4)`, the center on the chord's left for a positive
/// sweep, arc-length fraction = angle fraction). `pub(crate)`: the
/// note-form reader's corpus test verifies the stored anchor point
/// against this derivation.
pub(crate) fn point_at_fraction(p0: (Vector2, f64), p1: (Vector2, f64), fraction: f64) -> [f64; 2] {
    let (a, b) = (p0.0, p1.0);
    if p0.1 == 0.0 {
        return [a.x + fraction * (b.x - a.x), a.y + fraction * (b.y - a.y)];
    }
    let theta = 4.0 * p0.1.atan();
    let chord = (b.x - a.x).hypot(b.y - a.y);
    let radius = chord / (2.0 * (theta.abs() / 2.0).sin());
    let (mid_x, mid_y) = ((a.x + b.x) / 2.0, (a.y + b.y) / 2.0);
    let (dx, dy) = (b.x - a.x, b.y - a.y);
    let length = dx.hypot(dy);
    let offset = radius * (theta / 2.0).cos() * theta.signum();
    let (cx, cy) = (mid_x - dy / length * offset, mid_y + dx / length * offset);
    let start = (a.y - cy).atan2(a.x - cx);
    let angle = start + theta * fraction;
    [cx + radius * angle.cos(), cy + radius * angle.sin()]
}

/// Consecutive segment lengths of a vertex run; a bulged segment's
/// length is the arc its bulge subtends (`b = tan(theta / 4)`).
fn segment_lengths(vertices: impl Iterator<Item = (Vector2, f64)>) -> Vec<f64> {
    let points: Vec<(Vector2, f64)> = vertices.collect();
    let mut lengths = Vec::new();
    for w in points.windows(2) {
        let chord = (w[1].0.x - w[0].0.x).hypot(w[1].0.y - w[0].0.y);
        if w[0].1 == 0.0 {
            lengths.push(chord);
        } else {
            let theta = 4.0 * w[0].1.abs().atan();
            lengths.push(chord / (2.0 * (theta / 2.0).sin()) * theta);
        }
    }
    lengths
}

/// The (ratio, distance) for `position` along segments of these
/// lengths: the ratio's integer part picks the segment, the fraction
/// part the spot in it, and the distance is the sum of the prior
/// segments plus the fraction times this one (the verification math).
fn resolve(segments: &[f64], position: GeneralSegmentPosition) -> Result<(f64, f64), DxfError> {
    match position {
        GeneralSegmentPosition::Station(station) => {
            if !station.is_finite() || station < 0.0 {
                return Err(invalid("the general segment label's station must be finite and non-negative"));
            }
            let mut prior = 0.0;
            for (i, &len) in segments.iter().enumerate() {
                if station <= prior + len {
                    let fraction = (station - prior) / len;
                    return Ok((i as f64 + fraction, prior + fraction * len));
                }
                prior += len;
            }
            Err(invalid("the general segment label's station is past the target's end"))
        }
        GeneralSegmentPosition::Ratio(ratio) => {
            if !ratio.is_finite() || ratio < 0.0 {
                return Err(invalid("the general segment label's ratio must be finite and non-negative"));
            }
            let index = ratio.floor();
            let fraction = ratio - index;
            if fraction >= 1.0 {
                return Err(invalid("the general segment label's ratio fraction must be below 1"));
            }
            let len = *segments
                .get(index as usize)
                .ok_or_else(|| invalid("the general segment label's ratio names a segment the target does not have"))?;
            let prior: f64 = segments[..index as usize].iter().sum();
            Ok((index + fraction, prior + fraction * len))
        }
    }
}

/// The dxf name of the entity at `handle`, when it is an Arch entity.
fn aec_of(doc: &CadDocument, handle: Handle) -> Option<String> {
    match doc.get_entity(handle) {
        Some(EntityType::Extended(e)) => match &e.data {
            ExtendedEntityData::Civil(a) => Some(a.dxf_name.clone()),
            _ => None,
        },
        _ => None,
    }
}

/// Whether `handle` resolves to a non-entity object (a style record).
fn object(doc: &CadDocument, handle: Handle) -> bool {
    doc.objects.contains_key(&handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::{add_feature_line, add_feature_line_vertices, add_site, FeatureLineVertex};
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector3};

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    /// A bit window over a record's merged raw buffer: `read` receives
    /// the class stream's start and end bit and the raw bytes.
    pub(super) fn with_record<R>(doc: &CadDocument, handle: Handle, read: impl FnOnce(usize, usize, &[u8], usize) -> R) -> R {
        let EntityType::Extended(x) = doc.get_entity(handle).unwrap() else {
            panic!("no entity at {handle:?}")
        };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("not an arch entity") };
        let reader = crate::classes::aec::decode::open_entity(a).unwrap();
        let raw = a.raw_dwg_data.as_deref().unwrap();
        let start = usize::try_from(reader.position_in_bits()).unwrap();
        let end = start + usize::try_from(reader.main_remaining_bits()).unwrap();
        let handle_bits = usize::try_from(a.dwg_handle_bits).unwrap();
        read(start, end, raw, handle_bits)
    }

    /// The record's class stream, as bits (the head through the body's
    /// last bit; the text and handle streams ride behind it).
    pub(super) fn class_stream(doc: &CadDocument, handle: Handle) -> String {
        with_record(doc, handle, |start, end, raw, _| {
            (start..end).map(|i| if raw[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()
        })
    }

    /// The record's text stream, as bits (between the class body's end
    /// and the flag bit at the handle stream's start).
    fn text_stream(doc: &CadDocument, handle: Handle) -> String {
        with_record(doc, handle, |_, end, raw, handle_bits| {
            let handle_start = raw.len() * 8 - handle_bits;
            (end..handle_start - 1).map(|i| if raw[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()
        })
    }

    /// A hand-built scaffold: the mapped widths, zero bits. Owned bytes
    /// for the structural tests (no captured content; the widths are
    /// the map's).
    fn synthetic_scaffold() -> GeneralSegmentScaffold {
        let run = |bits: usize| ClassRun { bytes: vec![0u8; bits.div_ceil(8)], bits };
        GeneralSegmentScaffold { head: run(SCAFFOLD_HEAD), mid: run(SCAFFOLD_MID), block: run(SCAFFOLD_BLOCK), gap: run(SCAFFOLD_GAP), tail: run(SCAFFOLD_TAIL) }
    }

    /// A placeholder collector style record (the writer checks its
    /// style handles resolve; the tests' styles are never read back).
    fn style_record(doc: &mut CadDocument) -> Handle {
        let handle = doc.allocate_handle();
        put_object(
            doc,
            "AECC_LABEL_COLLECTOR_STYLE",
            handle,
            doc.header.model_space_block_handle,
            vec![],
            |w| {
                w.write_bit_long(0);
            },
            Body { refs: vec![], strings: vec![] },
        )
        .unwrap();
        handle
    }

    /// The capture's anchor doubles (the values the six-state capture's
    /// records store; the tests carry them as the writer requires).
    const ANCHORS: [f64; 2] = [0.025, 0.05];

    /// A site with one 4-segment feature line (the capture FL1's
    /// geometry: 100, 150, 75, 100) and two placeholder styles.
    fn stage() -> (CadDocument, Handle, Handle, Handle) {
        let mut doc = drawing();
        let site = add_site(&mut doc, "SITE", "").unwrap();
        let target = add_feature_line(
            &mut doc,
            site,
            "FL1",
            &[Vector3::new(0.0, 0.0, 0.0), Vector3::new(100.0, 0.0, 0.0), Vector3::new(100.0, 150.0, 0.0), Vector3::new(25.0, 150.0, 0.0), Vector3::new(25.0, 50.0, 0.0)],
            None,
        )
        .unwrap();
        let style = style_record(&mut doc);
        let alt_style = style_record(&mut doc);
        (doc, target, style, alt_style)
    }

    /// The head every written record opens with (the shared head words,
    /// the schema word, the one-byte state word 0x20), as bits.
    fn recorded_head() -> String {
        let schema = 0x1002_5F04u32.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>();
        ["0101010000", "10", "0101010000", "0101010000", "10", "00", &schema, "0100100000"].concat()
    }

    /// The little-endian f64 a BD word carries, read from the body's
    /// bits at `at` (the 2-bit form then 64 raw bits).
    fn body_word(post: &str, at: usize) -> f64 {
        let le: Vec<u8> = (0..8).map(|i| u8::from_str_radix(&post[at + 2 + i * 8..at + 10 + i * 8], 2).unwrap()).collect();
        f64::from_le_bytes(le.try_into().unwrap())
    }

    #[test]
    fn the_written_body_carries_the_mapped_fields() {
        let (mut doc, target, style, alt_style) = stage();
        let h = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.25), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap();
        let bits = class_stream(&doc, h);
        assert_eq!(&bits[..78], &recorded_head());
        // post-state: the scaffold's 269 carried bits, then the ratio word
        let post = &bits[78..];
        assert_eq!(&post[..269], &"0".repeat(269));
        assert_eq!(&post[269..271], "00");
        assert_eq!(body_word(post, 269), 0.25);
        // the revision byte, the placement byte, the carried gap
        assert_eq!(u8::from_str_radix(&post[416..424], 2).unwrap(), 0x02);
        assert_eq!(u8::from_str_radix(&post[488..496], 2).unwrap(), 0x05);
        assert_eq!(&post[496..523], &"0".repeat(27));
        // the two anchor doubles and the distance
        assert_eq!(&post[523..525], "00");
        assert_eq!(body_word(post, 523), 0.025);
        assert_eq!(&post[589..591], "00");
        assert_eq!(body_word(post, 589), 0.05);
        assert_eq!(&post[655..657], "00");
        assert_eq!(body_word(post, 655), 25.0);
        // the attached form's body is exactly 833 post-state bits
        assert_eq!(post.len(), 833);
        // and it decodes back
        let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        assert_eq!(a.dxf_name, "AECC_GENERAL_SEGMENT_LABEL");
        assert_eq!(a.cpp_class_name, "AeccDbGeneralLabel");
        let GeneralSegmentBody::Attached(body) = a.general_segment_body().unwrap() else { panic!() };
        assert_eq!(body.ratio, 0.25);
        assert_eq!(body.dist, 25.0);
        assert_eq!(body.revision, 0x02);
        assert_eq!(body.anchors, [0.025, 0.05]);
        assert_eq!(body.scaffold, synthetic_scaffold());
        // the record's meaning lives in the handle stream
        let label = a.segment_label().unwrap();
        assert_eq!(label.labeled, target.value());
        assert_eq!(label.self_reference, h.value());
        assert_eq!(label.label_style, style.value());
        assert_eq!(label.alt_label_style, alt_style.value());
        assert_eq!(a.decode().strings[0], "AeccImpGeneralLabel");
        assert_eq!(a.decode().strings.len(), 4);
    }

    #[test]
    fn a_station_resolves_the_segment_and_the_fraction() {
        let (mut doc, target, style, alt_style) = stage();
        let read = |doc: &CadDocument, h: Handle| {
            let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!() };
            let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
            match a.general_segment_body().unwrap() {
                GeneralSegmentBody::Attached(body) => body,
                _ => panic!("attached"),
            }
        };
        // a quarter into the 100 segment: exact in binary
        let h = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Station(25.0), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap();
        let body = read(&doc, h);
        assert_eq!(body.ratio, 0.25);
        assert_eq!(body.dist, 25.0);
        // 25 into the 75 segment (station 275): the same arithmetic the
        // writer runs, recomputed here
        let h = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Station(275.0), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap();
        let body = read(&doc, h);
        assert_eq!(body.ratio, 2.0 + 25.0 / 75.0);
        assert_eq!(body.dist, 250.0 + 25.0 / 75.0 * 75.0);
        // an explicit ratio re-derives the distance the same way
        let h = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(2.25), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap();
        let body = read(&doc, h);
        assert_eq!(body.dist, 250.0 + 0.25 * 75.0);
    }

    #[test]
    fn a_written_label_survives_a_file_round_trip() {
        let (mut doc, target, style, alt_style) = stage();
        let h = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.25), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap();
        let before = class_stream(&doc, h);
        let path = std::env::temp_dir().join(format!("civil-general-segment-label-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let EntityType::Extended(x) = back.get_entity(h).unwrap() else { panic!("missing after round trip") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        assert_eq!(a.dxf_name, "AECC_GENERAL_SEGMENT_LABEL");
        assert_eq!(a.cpp_class_name, "AeccDbGeneralLabel");
        let GeneralSegmentBody::Attached(body) = a.general_segment_body().unwrap() else { panic!("decodes as the attached form") };
        assert_eq!(body.ratio, 0.25);
        assert_eq!(body.dist, 25.0);
        let label = a.segment_label().unwrap();
        assert_eq!(label.labeled, target.value());
        assert_eq!(label.self_reference, h.value());
        assert_eq!(a.decode().strings[0], "AeccImpGeneralLabel");
        // the class body rides the file unchanged
        assert_eq!(class_stream(&back, h), before);
    }

    #[test]
    fn the_writer_refuses_out_of_form_input() {
        let (mut doc, target, style, alt_style) = stage();
        // a station past the target's end, a ratio naming no segment,
        // an unknown layer, a non-target (any kind that is neither an
        // AECC_FEATURE_LINE nor an AECC_SVFIGURE — the two labeled
        // kinds the two attached forms map), scaffold runs of the
        // wrong widths
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Station(500.0), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap_err();
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(4.0), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap_err();
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.999), ANCHORS, style, alt_style, Some("NO-SUCH"), &synthetic_scaffold()).unwrap_err();
        add_general_segment_label(&mut doc, style, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap_err();
        let mut short = synthetic_scaffold();
        short.tail.bits -= 1;
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, None, &short).unwrap_err();
        let mut long = synthetic_scaffold();
        long.head.bytes.push(0);
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, None, &long).unwrap_err();
        // a valid label, for the layer happy path
        doc.layers.add(crate::tables::Layer::new("C-LABEL")).unwrap();
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, Some("C-LABEL"), &synthetic_scaffold()).unwrap();
    }

    /// A hand-built figure-form scaffold: the mapped widths (174-bit
    /// tail), zero bits. Owned bytes for the structural tests.
    fn synthetic_figure_scaffold() -> GeneralSegmentScaffold {
        let run = |bits: usize| ClassRun { bytes: vec![0u8; bits.div_ceil(8)], bits };
        GeneralSegmentScaffold { head: run(SCAFFOLD_HEAD), mid: run(SCAFFOLD_MID), block: run(SCAFFOLD_BLOCK), gap: run(SCAFFOLD_GAP), tail: run(SCAFFOLD_TAIL_FIGURE) }
    }

    #[test]
    fn the_figure_form_writes_the_mapped_fields() {
        let (mut doc, target, style, alt_style) = stage();
        // ratio 2.25 on the capture FL1 geometry: segment 2 runs
        // (100, 150) -> (25, 150), so the anchor point is (81.25, 150)
        let h = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(2.25), ANCHORS, style, alt_style, None, &synthetic_figure_scaffold()).unwrap();
        let bits = class_stream(&doc, h);
        assert_eq!(&bits[..78], &recorded_head());
        let post = &bits[78..];
        // the figure form's post-state body is exactly 961 bits
        assert_eq!(post.len(), 961);
        assert_eq!(&post[..269], &"0".repeat(269));
        assert_eq!(body_word(post, 269), 2.25);
        assert_eq!(u8::from_str_radix(&post[416..424], 2).unwrap(), 0x02);
        assert_eq!(u8::from_str_radix(&post[488..496], 2).unwrap(), 0x05);
        assert_eq!(body_word(post, 523), 0.025);
        assert_eq!(body_word(post, 589), 0.05);
        // no distance word: the anchor point in its place, one BD more
        assert_eq!(body_word(post, 655), 81.25);
        assert_eq!(body_word(post, 721), 150.0);
        assert_eq!(&post[787..], &"0".repeat(174));
        // it decodes back as the figure-target form
        let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!() };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        let GeneralSegmentBody::FigureAttached(body) = a.general_segment_body().unwrap() else { panic!("figure form") };
        assert_eq!(body.ratio, 2.25);
        assert_eq!(body.anchor_point, [81.25, 150.0]);
        assert_eq!(body.anchors, [0.025, 0.05]);
        assert_eq!(body.revision, 0x02);
        assert_eq!(body.scaffold, synthetic_figure_scaffold());
        // the same label by station: the arc-length walk lands on the
        // same segment and fraction (250 + 0.25 x 75)
        let h2 = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Station(250.0 + 0.25 * 75.0), ANCHORS, style, alt_style, None, &synthetic_figure_scaffold()).unwrap();
        let bits2 = class_stream(&doc, h2);
        assert_eq!(&bits2[78..][269..271], "00");
        assert_eq!(body_word(&bits2[78..], 269), 2.25);
        assert_eq!(body_word(&bits2[78..], 655), 81.25);
    }

    #[test]
    fn the_writer_refuses_out_of_form_figure_input() {
        let (mut doc, target, style, alt_style) = stage();
        let fig = synthetic_figure_scaffold();
        // the figure form's index out of the cached traverse's range
        // (the FL1 target has four segments: 0..=3), a non-finite
        // station, a station past the end
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(4.0), ANCHORS, style, alt_style, None, &fig).unwrap_err();
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Station(f64::NAN), ANCHORS, style, alt_style, None, &fig).unwrap_err();
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Station(500.0), ANCHORS, style, alt_style, None, &fig).unwrap_err();
        // a non-target still refuses (a style record is no figure)
        add_general_segment_label(&mut doc, style, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, None, &fig).unwrap_err();
        // a DIST-form scaffold carries no figure-form body
        add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap();
    }

    /// The arc branch of the anchor-point interpolation is standard
    /// bulge geometry: no corpus label sits on an arc segment (the
    /// figures carry bulges, the labels sit on straights), so this pins
    /// the math's shape — a bulge-1 half-turn on chord (0,0) → (2,0)
    /// traverses counterclockwise (the positive-bulge convention) and
    /// passes through (1, −1) at the half; the endpoints come back at
    /// fractions 0 and 1.
    #[test]
    fn the_arc_interpolation_follows_the_bulge_geometry() {
        let p0 = (Vector2::new(0.0, 0.0), 1.0);
        let p1 = (Vector2::new(2.0, 0.0), 0.0);
        let close = |a: [f64; 2], b: [f64; 2]| (a[0] - b[0]).abs() < 1e-12 && (a[1] - b[1]).abs() < 1e-12;
        assert!(close(point_at_fraction(p0, p1, 0.0), [0.0, 0.0]));
        assert!(close(point_at_fraction(p0, p1, 1.0), [2.0, 0.0]));
        let [mx, my] = point_at_fraction(p0, p1, 0.5);
        assert!(close([mx, my], [1.0, -1.0]), "got ({mx}, {my})");
        // a negative bulge sweeps the other way
        let n0 = (Vector2::new(0.0, 0.0), -1.0);
        let [mx, my] = point_at_fraction(n0, p1, 0.5);
        assert!(close([mx, my], [1.0, 1.0]), "got ({mx}, {my})");
        // the arc its bulge subtends: chord 2, bulge 1 -> theta = pi,
        // radius 1, length pi
        let len = segment_lengths([(p0.0, p0.1), (p1.0, p1.1)].into_iter());
        assert!((len[0] - std::f64::consts::PI).abs() < 1e-12, "got {}", len[0]);
    }

    #[test]
    fn a_figure_form_label_survives_a_file_round_trip() {
        let (mut doc, target, style, alt_style) = stage();
        let h = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(2.25), ANCHORS, style, alt_style, None, &synthetic_figure_scaffold()).unwrap();
        let before = class_stream(&doc, h);
        let path = std::env::temp_dir().join(format!("civil-general-segment-label-figure-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let EntityType::Extended(x) = back.get_entity(h).unwrap() else { panic!("missing after round trip") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        assert_eq!(a.dxf_name, "AECC_GENERAL_SEGMENT_LABEL");
        let GeneralSegmentBody::FigureAttached(body) = a.general_segment_body().unwrap() else { panic!("decodes as the figure form") };
        assert_eq!(body.ratio, 2.25);
        assert_eq!(body.anchor_point, [81.25, 150.0]);
        let label = a.segment_label().unwrap();
        assert_eq!(label.labeled, target.value());
        assert_eq!(class_stream(&back, h), before);
    }

    /// The corpus pins (`ACADRUST_CIVIL_TUTORIALS_DIR`, the
    /// figure-form drawings of the 2026-12-02 map — the map's four
    /// (Survey-4D/5B, Grading-7/8) plus Grading-6, whose pair the same
    /// form maps): every resolvable attached figure-target record
    /// re-encodes **bit for bit through the fully typed path** (class
    /// body and text stream; the ratio from the record, the anchor
    /// point derived from the cached traverse — the writer's
    /// interpolation equals the stored anchor to the bit, the map's T3
    /// at full strength). The two dangling records —
    /// their labeled figure the file no longer carries — refuse (no
    /// traverse to derive from), and the inserted-run records stay the
    /// named refusal (the #518 pattern). No corpus byte ships in the
    /// tree (the vendor-content ruling).
    #[test]
    fn the_figure_corpus_records_reencode_bit_exact() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let (mut exact, mut dangling, mut other, mut arcs, mut t3_checked) = (0usize, 0usize, 0usize, 0usize, 0usize);
        for name in ["Survey-4D.dwg", "Survey-5B.dwg", "Grading-6.dwg", "Grading-7.dwg", "Grading-8.dwg"] {
            let mut doc = DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
            // decode everything before the rebuild mutates the drawing
            let mut records = Vec::new();
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
                    continue;
                }
                let handle = x.common.handle;
                let label = a.segment_label().unwrap();
                match a.general_segment_body() {
                    Some(GeneralSegmentBody::FigureAttached(body)) => {
                        records.push((handle, label.labeled, label.label_style, label.alt_label_style, body.clone(), class_stream(&doc, handle), text_stream(&doc, handle)));
                    }
                    // the inserted-run states: out of the writer's reach
                    // by name (the #518 pattern)
                    _ => other += 1,
                }
            }
            for (handle, labeled, style, alt_style, body, class, text) in records {
                let labeled = Handle::new(labeled);
                let h = match add_general_segment_label(&mut doc, labeled, GeneralSegmentPosition::Ratio(body.ratio), body.anchors, Handle::new(style), Handle::new(alt_style), None, &body.scaffold) {
                    Ok(h) => h,
                    Err(_) => {
                        // the dangling records: the labeled figure the
                        // file no longer carries — no traverse, no
                        // derivation
                        dangling += 1;
                        continue;
                    }
                };
                // the class body: bit for bit, anchor point derived
                assert_eq!(class_stream(&doc, h), class, "{name} {handle:?}");
                // the text stream: the four strings, bit for bit
                assert_eq!(text_stream(&doc, h), text, "{name} {handle:?}: text");
                exact += 1;
                // the anchor the writer derived equals the stored one to
                // the bit (the map's T3), on the segment the ratio names
                let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!() };
                let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
                let GeneralSegmentBody::FigureAttached(computed) = a.general_segment_body().unwrap() else { panic!("figure form") };
                assert_eq!(computed.anchor_point, body.anchor_point, "{name} {handle:?}: T3 to the bit");
                // count the labels whose segment is an arc (the bulge
                // interpolation's share of the pin; the corpus's is
                // zero — every label sits on a straight, so the arc
                // branch stays the standard-geometry flag)
                if let Some(points) = target_figure_points(&doc, labeled) {
                    let index = body.ratio.floor() as usize;
                    if points[index].1 != 0.0 {
                        arcs += 1;
                    }
                }
                t3_checked += 1;
            }
        }
        println!("figure corpus: {exact} bit-exact typed re-encodes ({arcs} on arc segments), {dangling} dangling refusals, {other} other-form records; T3 to the bit on {t3_checked} records");
        assert_eq!(exact + dangling + other, 80, "the corpus's figure-form drawings' 80 records");
        assert_eq!(exact, 44, "every resolvable attached record re-encodes bit for bit");
        assert_eq!(dangling, 2, "the two dangling records refuse (no cached traverse)");
        assert_eq!(t3_checked, 44, "T3 to the bit on every resolvable record");
    }

    /// The capture pins: the six-state capture's four attached records
    /// re-encode bit-exact through this writer (the class body and the
    /// text stream; the distance re-derived from the target's own
    /// geometry), and its dragged-off/reversed records classify as the
    /// inserted forms the writer refuses. Runs only with the captures
    /// mounted (`ACADRUST_GSL_CAPTURES_DIR`, the directory holding
    /// `gsl_b.dwg` … `gsl_e.dwg`); no captured byte ships in the tree
    /// (the vendor-content ruling).
    #[test]
    fn the_capture_records_reencode_bit_exact() {
        let Some(dir) = std::env::var_os("ACADRUST_GSL_CAPTURES_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut checked = 0;
        for name in ["gsl_b.dwg", "gsl_c.dwg", "gsl_c2.dwg", "gsl_d.dwg", "gsl_e.dwg"] {
            let doc = DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
                    continue;
                }
                let handle = x.common.handle;
                let label = a.segment_label().unwrap();
                let Some(GeneralSegmentBody::Attached(body)) = a.general_segment_body() else {
                    // the dragged-off / reversed records: classified by
                    // their inserted run; the writer has no form for
                    // them (the named refusal)
                    match a.general_segment_body() {
                        Some(GeneralSegmentBody::Inserted { run_bits, .. }) => {
                            assert!([104, 146].contains(&run_bits), "{name} {handle:?}: run {run_bits}");
                        }
                        other => panic!("{name} {handle:?}: {other:?}"),
                    }
                    continue;
                };
                // rebuild through the writer: the ratio from the
                // record, the distance re-derived from the target's own
                // edge geometry, the scaffold the record carries
                let mut out = drawing();
                let site = add_site(&mut out, "SITE", "").unwrap();
                let fl = doc.get_entity(Handle::new(label.labeled)).unwrap();
                let EntityType::Extended(fx) = fl else { panic!() };
                let ExtendedEntityData::Civil(fa) = &fx.data else { panic!() };
                let vertices = {
                    let container = Handle::new(fa.feature_line_container().unwrap());
                    let crate::objects::ObjectType::Civil(o) = &doc.objects[&container] else { panic!() };
                    let topology = o.feature_line_topology().unwrap();
                    let edge = fa.feature_line_edge().unwrap();
                    let index = topology.edge_ids.iter().position(|id| *id == edge).unwrap();
                    topology.edges[index]
                        .iter()
                        .map(|v| FeatureLineVertex { point: Vector3::new(v.point.x, v.point.y, v.z), bulge: v.bulge, elevation_point: v.is_elevation_point() })
                        .collect::<Vec<_>>()
                };
                let rebuilt_target = add_feature_line_vertices(&mut out, site, "FL1", &vertices, None).unwrap();
                // the styles exist in `out` as placeholders (the body
                // carries no handles; the rebuilt handle stream names
                // the rebuilt drawing's records)
                let style = style_record(&mut out);
                let alt_style = style_record(&mut out);
                let h = add_general_segment_label(&mut out, rebuilt_target, GeneralSegmentPosition::Ratio(body.ratio), body.anchors, style, alt_style, None, &body.scaffold).unwrap();
                // the class body: bit for bit
                assert_eq!(class_stream(&out, h), class_stream(&doc, handle), "{name} {handle:?}");
                // the text stream: the four strings, bit for bit
                assert_eq!(text_stream(&out, h), text_stream(&doc, handle), "{name} {handle:?}: text");
                checked += 1;
            }
        }
        assert_eq!(checked, 4, "the capture's four attached records");
    }

    /// The corpus's note records rebuilt through the writer: all 34
    /// free-standing note labels rebuild from their decoded typed
    /// values (`GeneralSegmentNote` + the two style handles), survive
    /// in the drawing, and every rebuilt record's class body and text
    /// stream equal its source record's **bit for bit**; one rebuilt
    /// drawing is saved and re-read and the record reads back with the
    /// same class body. No corpus byte ships in the tree.
    #[test]
    fn the_note_corpus_records_rebuild_bit_for_bit() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut rebuilt = 0;
        for name in ["Survey-4D.dwg", "Survey-5B.dwg", "Grading-6.dwg", "Grading-7.dwg", "Grading-8.dwg"] {
            let mut doc = DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
            let mut records = Vec::new();
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
                    continue;
                }
                let Some(GeneralSegmentBody::Note(note)) = a.general_segment_body() else { continue };
                let label = a.segment_label().unwrap();
                records.push((
                    x.common.handle,
                    Handle::new(label.labeled),
                    note.clone(),
                    Handle::new(label.label_style),
                    Handle::new(label.alt_label_style),
                    class_stream(&doc, x.common.handle),
                    text_stream(&doc, x.common.handle),
                ));
            }
            for (handle, labeled, note, style, alt_style, class, text) in records {
                let h = add_general_segment_note(&mut doc, labeled, &note, style, alt_style, None)
                    .unwrap_or_else(|e| panic!("{name} {handle:?}: the rebuild refuses: {e}"));
                assert_eq!(class_stream(&doc, h), class, "{name} {handle:?}");
                assert_eq!(text_stream(&doc, h), text, "{name} {handle:?}: text");
                rebuilt += 1;
                if rebuilt == 1 {
                    // one full file round trip: the written record reads
                    // back with its class body bit for bit
                    let path = std::env::temp_dir().join("acadrust_note_rebuild.dwg");
                    DwgWriter::write_to_file(&path, &doc).unwrap();
                    let back = DwgReader::from_file(&path).unwrap().read().unwrap();
                    assert_eq!(class_stream(&back, h), class, "{name} {handle:?}: file round trip");
                    std::fs::remove_file(&path).unwrap();
                }
            }
        }
        assert_eq!(rebuilt, 34, "the corpus's 34 free-standing note labels");
    }

    /// The note writer's named refusals: a target that is not a survey
    /// figure, carried runs of the wrong widths, a ratio past the
    /// traverse, and a double of 0 or 1 (the short BD forms). The
    /// figure-targeted refusals run against the corpus's own survey
    /// figure; always-on without it: the target-kind refusal.
    #[test]
    fn a_note_writer_refuses_the_named_inputs() {
        let (mut doc, target, style, _alt) = stage();
        let run = |bits: usize| ClassRun { bytes: vec![0u8; bits.div_ceil(8)], bits };
        let note = |body_bits: usize| GeneralSegmentNote {
            head: run(269),
            mid: run(81),
            ratio: 0.5,
            revision: 0x03,
            anchors: [1.0 / 12.0, 1.0 / 6.0],
            anchor_point: [2.5, 7.5],
            body: run(body_bits),
            tail: run(174),
            inserted_bits: body_bits - 99,
        };
        // the stage's target is a feature line — refused by kind
        add_general_segment_note(&mut doc, target, &note(183), style, style, None).unwrap_err();
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let Ok(mut read) = DwgReader::from_file(dir.join("Survey-4D.dwg")) else { return };
        let Ok(mut doc) = read.read() else { return };
        // a real note record's figure and styles: figure 14367's, per
        // the 2026-12-13 probe (the handle the first note record names
        // in its slot 2 and its collector styles)
        let (labeled, style, alt_style) = doc.entities().find_map(|e| {
            let EntityType::Extended(x) = e else { return None };
            let ExtendedEntityData::Civil(a) = &x.data else { return None };
            let Some(GeneralSegmentBody::Note(_)) = a.general_segment_body() else { return None };
            let label = a.segment_label()?;
            Some((Handle::new(label.labeled), Handle::new(label.label_style), Handle::new(label.alt_label_style)))
        }).expect("the corpus's note records carry a figure and styles");
        // a body run of a width that is not 99 + one of the five note
        // run widths
        add_general_segment_note(&mut doc, labeled, &note(100), style, alt_style, None).unwrap_err();
        // a ratio past the traverse
        let mut past = note(183);
        past.ratio = 100.5;
        add_general_segment_note(&mut doc, labeled, &past, style, alt_style, None).unwrap_err();
        // a 0 double (the bit writer's short BD form)
        let mut zero = note(183);
        zero.anchor_point = [0.0, 7.5];
        add_general_segment_note(&mut doc, labeled, &zero, style, alt_style, None).unwrap_err();
        // the correct form writes and reads back as the figure form's
        // note layout (the written record decodes to the same values)
        let h = add_general_segment_note(&mut doc, labeled, &note(183), style, alt_style, None).unwrap();
        let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!("written note missing") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!() };
        let GeneralSegmentBody::Note(back) = a.general_segment_body().unwrap() else { panic!("reads back as the note form") };
        assert_eq!(back.ratio, 0.5);
        assert_eq!(back.inserted_bits, 84);
    }

    /// The corpus's note-form records (`ACADRUST_CIVIL_TUTORIALS_DIR`,
    /// the survey drawings — the free-standing general labels): all 34
    /// decode as the note form; every labeled handle resolves to the
    /// record's `AECC_SVFIGURE`; every ratio resolves inside its
    /// figure's cached traverse; and every stored anchor point equals
    /// the crate's traverse interpolation **to the bit** — the arc
    /// segments included, the arc branch's first verification against
    /// stored records. Census: 34 notes + the 46 figure-decoded
    /// attached records = the drawings' 80.
    #[test]
    fn the_note_corpus_records_decode_and_verify() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let (mut notes, mut figure, mut arcs) = (0usize, 0usize, 0usize);
        for name in ["Survey-4D.dwg", "Survey-5B.dwg", "Grading-6.dwg", "Grading-7.dwg", "Grading-8.dwg"] {
            let doc = DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
                    continue;
                }
                match a.general_segment_body() {
                    Some(GeneralSegmentBody::Note(note)) => {
                        let label = a.segment_label().expect("the note record's reference slots decode");
                        assert!(aec_of(&doc, Handle::new(label.labeled)).as_deref() == Some("AECC_SVFIGURE"), "{name}: the labeled record is a survey figure");
                        let points = target_figure_points(&doc, Handle::new(label.labeled)).expect("the labeled figure's cached traverse");
                        let segments = segment_lengths(points.iter().copied());
                        let index = note.ratio.floor() as usize;
                        assert!(note.ratio >= 0.0 && index < segments.len(), "{name}: the ratio resolves inside the traverse");
                        let fraction = note.ratio - index as f64;
                        let computed = point_at_fraction(points[index], points[index + 1], fraction);
                        if points[index].1 == 0.0 {
                            assert_eq!(computed, note.anchor_point, "{name}: the anchor point to the bit");
                        } else {
                            // an arc-segment note: the crate's bulge
                            // interpolation agrees to within one ulp of
                            // the stored point (6 of the 8 arc notes
                            // bit-exact; the application's expression
                            // order is not recoverable — the two
                            // residues differ in the last place). The
                            // reader carries the stored doubles
                            // verbatim; the bound bounds the DERIVATION.
                            let ulp = |a: f64, b: f64| {
                                (a.to_bits() as i64 - b.to_bits() as i64).abs() <= 1
                            };
                            assert!(ulp(computed[0], note.anchor_point[0]) && ulp(computed[1], note.anchor_point[1]), "{name}: the arc anchor within one ulp");
                            arcs += 1;
                        }
                        assert_eq!(note.tail.bits, 174);
                        assert_eq!(note.body.bits, 99 + note.inserted_bits);
                        notes += 1;
                    }
                    Some(GeneralSegmentBody::FigureAttached(_)) => figure += 1,
                    other => panic!("{name}: unclassified body {other:?}"),
                }
            }
        }
        println!("note corpus: {notes} note records ({arcs} on arc segments, bound to one ulp; the straights bit-exact), {figure} figure-attached");
        assert_eq!(notes, 34, "the corpus's free-standing note labels");
        assert_eq!(notes + figure, 80, "the survey and grading drawings' 80 records, no census drift");
    }

    /// The corpus sweep (`ACADRUST_CIVIL_TUTORIALS_DIR`): the census of
    /// the general segment labels in the survey and grading drawings —
    /// how many decode as the writer's two attached forms (the capture's
    /// DIST form, the figure-target form), how many as the free-standing
    /// note form, how many as the capture's inserted (dragged-off/
    /// reversed) widths, and how many are unclassified. The split is
    /// reported, not forced.
    #[test]
    fn the_corpus_sweep() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut attached = 0;
        let mut figure = 0;
        let mut note = 0;
        let mut inserted = 0;
        let mut unmapped = 0;
        for name in ["Survey-4D.dwg", "Survey-5B.dwg", "Grading-6.dwg", "Grading-7.dwg", "Grading-8.dwg"] {
            let path = dir.join(name);
            let Ok(mut reader) = DwgReader::from_file(&path) else {
                println!("sweep: {name} not mounted");
                continue;
            };
            let Ok(doc) = reader.read() else {
                println!("sweep: {name} does not read");
                continue;
            };
            let (mut a_count, mut f_count, mut n_count, mut i_count, mut u_count) = (0, 0, 0, 0, 0);
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
                    continue;
                }
                match a.general_segment_body() {
                    Some(GeneralSegmentBody::Attached(_)) => a_count += 1,
                    Some(GeneralSegmentBody::FigureAttached(_)) => f_count += 1,
                    Some(GeneralSegmentBody::Note(_)) => n_count += 1,
                    Some(GeneralSegmentBody::Inserted { .. }) => i_count += 1,
                    None => u_count += 1,
                }
            }
            if a_count + f_count + n_count + i_count + u_count == 0 {
                println!("sweep: {name}: no general segment labels (a rebuilt copy? the corpus census's file is not mounted)");
                continue;
            }
            println!("sweep: {name}: {a_count} DIST-attached, {f_count} figure-attached, {n_count} note, {i_count} inserted, {u_count} unmapped");
            attached += a_count;
            figure += f_count;
            note += n_count;
            inserted += i_count;
            unmapped += u_count;
        }
        println!("sweep: {attached} DIST-attached, {figure} figure-attached, {note} note, {inserted} inserted, {unmapped} unmapped — the attached subsets and the note form are the writer's forms; the rest is the named refusal census");
    }
}

#[cfg(test)]
mod corridor_capture_tests {
    use super::*;
    use crate::classes::aec::civil::auto_corridor_feature_line_vertices;

    /// The capture's general label on a corridor feature line: its
    /// figure-attached anchor point is the crate's interpolation over
    /// the labeled record's site traverse — to the bit. The site
    /// traverse has no bulge (corridor extraction breaks curves into
    /// chords), so the linear branch is the one under test.
    #[test]
    fn the_corridor_label_anchor_is_the_traverse_interpolation_to_the_bit() {
        let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let doc = crate::io::dwg::DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let mut labels = Vec::new();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name == "AECC_GENERAL_SEGMENT_LABEL" {
                labels.push(x.common.handle);
            }
        }
        let [h] = labels.as_slice() else { panic!("the capture holds one general label, not {}", labels.len()) };
        let EntityType::Extended(x) = doc.get_entity(*h).unwrap() else { panic!("expected EntityType::Extended") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("expected ExtendedEntityData::Civil") };
        let label = a.segment_label().expect("the label decodes");
        let GeneralSegmentBody::FigureAttached(body) = a.general_segment_body().expect("the body decodes") else {
            panic!("the body is not the figure-attached form");
        };
        let points = auto_corridor_feature_line_vertices(&doc, Handle::new(label.labeled))
            .expect("the labeled feature line's traverse");
        let index = body.ratio.floor() as usize;
        assert!(index + 1 < points.len(), "the ratio's segment exists");
        let got = point_at_fraction(
            (Vector2::new(points[index].point.x, points[index].point.y), points[index].bulge),
            (Vector2::new(points[index + 1].point.x, points[index + 1].point.y), points[index + 1].bulge),
            body.ratio - body.ratio.floor(),
        );
        assert_eq!(got[0].to_bits(), body.anchor_point[0].to_bits(), "anchor x to the bit");
        assert_eq!(got[1].to_bits(), body.anchor_point[1].to_bits(), "anchor y to the bit");
    }

    /// The capture's corridor feature line label rebuilds bit for bit:
    /// the captured record's own ratio, anchor doubles and carried
    /// scaffold go through `add_general_segment_label` with the
    /// labeled corridor feature line as the target, and the written
    /// class body equals the captured one — every bit (the anchor
    /// point is the writer's derivation; the scaffold is carried).
    #[test]
    fn the_corridor_label_rebuilds_bit_for_bit_from_its_fields() {
        let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let mut doc = crate::io::dwg::DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let mut labels = Vec::new();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name == "AECC_GENERAL_SEGMENT_LABEL" {
                labels.push(x.common.handle);
            }
        }
        let [h] = labels.as_slice() else { panic!("the capture holds one general label, not {}", labels.len()) };
        let (layer, label, body) = {
            let EntityType::Extended(x) = doc.get_entity(*h).unwrap() else { panic!("expected EntityType::Extended") };
            let ExtendedEntityData::Civil(a) = &x.data else { panic!("expected ExtendedEntityData::Civil") };
            (
                x.common.layer.clone(),
                a.segment_label().expect("the captured label decodes"),
                a.general_segment_body().expect("the captured body decodes"),
            )
        };
        let GeneralSegmentBody::FigureAttached(body) = body else { panic!("the captured body is not the figure form") };
        let written = add_general_segment_label(
            &mut doc,
            Handle::new(label.labeled),
            GeneralSegmentPosition::Ratio(body.ratio),
            body.anchors,
            Handle::new(label.label_style),
            Handle::new(label.alt_label_style),
            Some(&layer),
            &body.scaffold,
        )
        .expect("the corridor feature line target writes");
        assert_ne!(written.value(), h.value(), "the rebuilt record is a new one");
        assert_eq!(tests::class_stream(&doc, written), tests::class_stream(&doc, *h), "the rebuilt class body is the captured one, bit for bit");
    }
}
