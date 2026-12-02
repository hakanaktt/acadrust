//! The general segment label writer — `AECC_GENERAL_SEGMENT_LABEL`
//! (`AeccDbGeneralLabel`), the attached form only. The reader:
//! [`crate::classes::civil::segment_labels`].
//!
//! A general segment label hangs a note-style label on a segment of
//! another entity — a feature line in the grading drawings, a survey
//! figure in the survey ones. Its class body maps (the 2026-12-01
//! six-state capture over one feature-line label; see
//! [`crate::classes::civil::segment_labels`]): after the shared head,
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
//!   `AECC_LABEL_COLLECTOR_STYLE` handles, and the record's scaffold.
//!   The (index, fraction) pair and the distance are derived from the
//!   target's own decoded segment geometry — the feature line's
//!   site-container edge ([`feature_line_vertices`]); a bulged
//!   feature-line segment's length is the arc its bulge subtends (the
//!   capture proves only straight segments; the arc math is the
//!   standard bulge geometry, flagged as unverified against a curved
//!   capture).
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
//! The scaffold runs (269 + 81 + 64 + 27 + 112 bits) are constant in
//! every record of the capture — but the corpus's other general labels
//! carry different scaffolds (their 961-bit bodies store different
//! anchor doubles and no distance word at all), so nothing here is a
//! class constant. The scaffold and the two anchor doubles are carried
//! verbatim from the record being rebuilt (the `ClassRun` rule: never
//! invented, never interpreted, #518) and, being capture-extracted
//! bits, are not embedded as source constants (the #852/#856
//! vendor-content ruling). The dragged-off and reversed forms insert a
//! bit run the capture diff does not decompose; the writer ships the
//! attached form only and refuses the rest (the #518 named refusal —
//! no scan, no try-both): a rebuilt dragged/reversed record would need
//! the run's internals, which are unmapped.
//!
//! Survey-figure targets are refused too, named: the corpus's figure
//! labels carry ratio indices far past the figure's own stored vertex
//! run (Survey-4D labels ratio 12.45... on a 5-vertex figure), so the
//! application's segment enumeration for figures is unmapped and no
//! typed derivation can stand in for it. Feature-line targets are the
//! capture-proved path; every other kind is refused.

use super::support::*;
use super::ClassRun;
use crate::classes::civil::segment_labels::GeneralSegmentScaffold;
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

/// Writes a general segment label attached to `target` (an
/// `AECC_FEATURE_LINE` — the capture-proved target kind; the corpus's
/// figure labels carry an unmapped segment enumeration and are refused
/// by name), positioned by `position`, labeled with the collector
/// styles `style` and `alt_style`, on `layer` (the drawing's default
/// when `None`). `anchors` are the record's two anchor doubles, carried
/// from the drawing's own records (the capture's carry 0.025, 0.05).
/// The record's scaffold comes from `scaffold` — the drawing's own
/// records carry it (see the [module](self) notes for why these are
/// carried inputs and what the writer refuses).
///
/// Returns the record's handle.
#[allow(clippy::too_many_arguments)]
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
    if !(arch_of(doc, target).is_some_and(|name| name == "AECC_FEATURE_LINE")) {
        return Err(invalid("the general segment label's target must be an AECC_FEATURE_LINE (the labeled kind whose segment enumeration the capture maps)"));
    }
    let segments = target_segments(doc, target)
        .ok_or_else(|| invalid("the general segment label's target feature line's geometry cannot be read"))?;
    let (ratio, dist) = resolve(&segments, position)?;
    check_scaffold(scaffold)?;
    if !(object(doc, style) || arch_of(doc, style).is_some())
        || !(object(doc, alt_style) || arch_of(doc, alt_style).is_some())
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
    put_entity(doc, "AECC_GENERAL_SEGMENT_LABEL", common, |w| write_body(w, ratio, dist, anchors, &scaffold), Body { refs, strings })?;
    Ok(handle)
}

/// The record's class body: the head protocol words, the state word,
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

/// Writes a carried run's bits (a final partial byte high-aligned, the
/// `ClassRun` packing).
fn run(w: &mut DwgMergedWriter, run: &ClassRun) {
    for i in 0..run.bits {
        w.write_bit(run.bytes[i / 8] & (0x80 >> (i % 8)) != 0);
    }
}

/// The scaffold's runs must be exactly the mapped widths — the writer
/// never pads or trims a carried run.
fn check_scaffold(scaffold: &GeneralSegmentScaffold) -> Result<(), DxfError> {
    let ok = |run: &ClassRun, bits: usize| run.bits == bits && run.bytes.len() == bits.div_ceil(8);
    if ok(&scaffold.head, SCAFFOLD_HEAD)
        && ok(&scaffold.mid, SCAFFOLD_MID)
        && ok(&scaffold.block, SCAFFOLD_BLOCK)
        && ok(&scaffold.gap, SCAFFOLD_GAP)
        && ok(&scaffold.tail, SCAFFOLD_TAIL)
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
    let ExtendedEntityData::Arch(a) = &x.data else { return None };
    if a.dxf_name != "AECC_FEATURE_LINE" {
        return None;
    }
    let vertices = super::site::feature_line_vertices(doc, target)?;
    Some(segment_lengths(vertices.iter().map(|v| (Vector2::new(v.point.x, v.point.y), v.bulge))))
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
fn arch_of(doc: &CadDocument, handle: Handle) -> Option<String> {
    match doc.get_entity(handle) {
        Some(crate::entities::EntityType::Extended(e)) => match &e.data {
            crate::entities::ExtendedEntityData::Arch(a) => Some(a.dxf_name.clone()),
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
    use crate::classes::civil::{add_feature_line, add_feature_line_vertices, add_site, ensure_civil, GeneralSegmentBody, FeatureLineVertex};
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
        let ExtendedEntityData::Arch(a) = &x.data else { panic!("not an arch entity") };
        let reader = crate::classes::arch::decode::open_entity(a).unwrap();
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
        let ExtendedEntityData::Arch(a) = &x.data else { panic!() };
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
            let ExtendedEntityData::Arch(a) = &x.data else { panic!() };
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
        let (doc, target, style, alt_style) = stage();
        let mut doc = doc;
        let h = add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.25), ANCHORS, style, alt_style, None, &synthetic_scaffold()).unwrap();
        let before = class_stream(&doc, h);
        let path = std::env::temp_dir().join(format!("civil-general-segment-label-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        let EntityType::Extended(x) = back.get_entity(h).unwrap() else { panic!("missing after round trip") };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!() };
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
        // an unknown layer, a non-target (any non-feature-line kind —
        // the corpus's figure labels carry ratio indices past the
        // figure's own vertex run, so the writer refuses every target
        // that is not an AECC_FEATURE_LINE by name), scaffold runs of
        // the wrong widths
        assert!(add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Station(500.0), ANCHORS, style, alt_style, None, &synthetic_scaffold()).is_err());
        assert!(add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(4.0), ANCHORS, style, alt_style, None, &synthetic_scaffold()).is_err());
        assert!(add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.999), ANCHORS, style, alt_style, Some("NO-SUCH"), &synthetic_scaffold()).is_err());
        assert!(add_general_segment_label(&mut doc, style, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, None, &synthetic_scaffold()).is_err());
        let mut short = synthetic_scaffold();
        short.tail.bits -= 1;
        assert!(add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, None, &short).is_err());
        let mut long = synthetic_scaffold();
        long.head.bytes.push(0);
        assert!(add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, None, &long).is_err());
        // a valid label, for the layer happy path
        let _ = doc.layers.add(crate::tables::Layer::new("C-LABEL"));
        assert!(add_general_segment_label(&mut doc, target, GeneralSegmentPosition::Ratio(0.5), ANCHORS, style, alt_style, Some("C-LABEL"), &synthetic_scaffold()).is_ok());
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
                let ExtendedEntityData::Arch(a) = &x.data else { continue };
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
                let ExtendedEntityData::Arch(fa) = &fx.data else { panic!() };
                let vertices = {
                    let container = Handle::new(fa.feature_line_container().unwrap());
                    let crate::objects::ObjectType::Arch(o) = doc.objects.get(&container).unwrap() else { panic!() };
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

    /// The corpus sweep (`ACADRUST_CIVIL_TUTORIALS_DIR`): the census of
    /// the general segment labels in the survey and grading drawings —
    /// how many decode as the writer's attached form, how many as the
    /// capture's inserted (dragged-off/reversed) widths, and how many
    /// are the corpus's other body form (961-bit bodies, different
    /// anchors, no distance word — unmapped, out of the writer's
    /// reach). The split is reported, not forced.
    #[test]
    fn the_corpus_sweep() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut attached = 0;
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
            let (mut a_count, mut i_count, mut u_count) = (0, 0, 0);
            for e in doc.entities() {
                let EntityType::Extended(x) = e else { continue };
                let ExtendedEntityData::Arch(a) = &x.data else { continue };
                if a.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
                    continue;
                }
                match a.general_segment_body() {
                    Some(GeneralSegmentBody::Attached(_)) => a_count += 1,
                    Some(GeneralSegmentBody::Inserted { .. }) => i_count += 1,
                    None => u_count += 1,
                }
            }
            if a_count + i_count + u_count == 0 {
                println!("sweep: {name}: no general segment labels (a rebuilt copy? the corpus census's file is not mounted)");
                continue;
            }
            println!("sweep: {name}: {a_count} attached, {i_count} inserted, {u_count} unmapped");
            attached += a_count;
            inserted += i_count;
            unmapped += u_count;
        }
        println!("sweep: {attached} attached, {inserted} inserted, {unmapped} unmapped — the attached subset is the writer's form; the rest is the named refusal census");
    }
}
