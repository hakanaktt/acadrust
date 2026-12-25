//! The corridor feature line label's edit writers — the application's
//! move and delete of an existing `AECC_GENERAL_SEGMENT_LABEL` on a
//! corridor feature line.
//!
//! Oracle: the 2026-12-13 user-click capture (four application saves
//! of one drawing: the finished corridor-label drawing re-saved; a
//! second label added; one of the two labels moved; the other
//! deleted), read from the directory named by `USERCLICKS4_CAP_DIR`
//! (the guarded copies; no captured byte ships in the tree).
//!
//! The capture's facts the tests prove:
//!
//! * the move changes NO typed field of the moved label's class body
//!   (ratio, anchor doubles, anchor point, references, compared at
//!   raw bit width); the record-level delta of the move save equals
//!   the application's own first-resave normalization of an untouched
//!   label (the at-birth figure form, revision 2, rewritten into the
//!   normalized form the reader classifies as the note body,
//!   revision 3, the 961 + 168-bit inserted run) — a normalization
//!   this writer does not claim;
//! * the delete removes the label's record and nothing else — every
//!   surviving record of the drawing is byte-identical.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::{
    auto_corridor_feature_line_vertices, remove_general_segment_label,
    set_general_segment_label_position, ClassRun, FeatureLineVertex, GeneralSegmentBody,
    GeneralSegmentPosition,
};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::{DwgReader, DwgWriter};
use acadrust::objects::ObjectType;
use acadrust::types::Handle;

/// The capture directory (`USERCLICKS4_CAP_DIR`), or nothing to sweep.
fn dir() -> Option<std::path::PathBuf> {
    std::env::var_os("USERCLICKS4_CAP_DIR").map(std::path::PathBuf::from)
}

fn open(path: impl AsRef<std::path::Path>) -> acadrust::CadDocument {
    DwgReader::from_file(path.as_ref()).unwrap().read().unwrap()
}

/// The typed view of one general segment label record.
#[derive(Clone)]
struct LabelView {
    /// The labeled feature line (the record's target slot).
    labeled: u64,
    body: GeneralSegmentBody,
    /// The record's class body bits, packed MSB-first (the writer's
    /// grain — a record's final partial byte also carries the merged
    /// stream's tail, which is framing, not content).
    body_raw: Vec<u8>,
    layer: String,
    refs: Vec<u64>,
    strings: Vec<String>,
}

/// The drawing's general segment labels by handle order.
fn labels(doc: &acadrust::CadDocument) -> Vec<(u64, LabelView)> {
    let mut out = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if a.dxf_name != "AECC_GENERAL_SEGMENT_LABEL" {
            continue;
        }
        let seg = a.segment_label().expect("the label decodes");
        out.push((
            x.common.handle.value(),
            LabelView {
                labeled: seg.labeled,
                body: a.general_segment_body().expect("the body decodes"),
                body_raw: {
                    let (_, start, end) = a.main_stream().expect("the class body reads");
                    packed_body((start, end), a.raw_dwg_data.as_deref().expect("the raw record"))
                },
                layer: x.common.layer.clone(),
                refs: a.typed_handles().iter().map(|r| r.0).collect(),
                strings: a.decode().strings,
            },
        ));
    }
    out.sort_by_key(|(h, _)| *h);
    out
}

/// An arch record's class body bits, packed MSB-first into bytes.
fn packed_body(bits: (usize, usize), data: &[u8]) -> Vec<u8> {
    let (start, end) = bits;
    let nbits = end - start;
    let mut out = vec![0u8; nbits.div_ceil(8)];
    for (i, b) in out.iter_mut().enumerate() {
        let mut byte = 0u8;
        for j in 0..8 {
            let bit = i * 8 + j;
            if bit < nbits
                && (data[(start + bit) / 8] >> (7 - (start + bit) % 8)) & 1 == 1
            {
                byte |= 0x80 >> j;
            }
        }
        *b = byte;
    }
    out
}

/// The ratio, anchor doubles and anchor point at raw bit width — the
/// grain the capture's typed equality is proven at.
fn typed_bits(body: &GeneralSegmentBody) -> (u64, [u64; 2], [u64; 2]) {
    match body {
        GeneralSegmentBody::FigureAttached(f) => (
            f.ratio.to_bits(),
            [f.anchors[0].to_bits(), f.anchors[1].to_bits()],
            [
                f.anchor_point[0].to_bits(),
                f.anchor_point[1].to_bits(),
            ],
        ),
        GeneralSegmentBody::Note(n) => (
            n.ratio.to_bits(),
            [n.anchors[0].to_bits(), n.anchors[1].to_bits()],
            [
                n.anchor_point[0].to_bits(),
                n.anchor_point[1].to_bits(),
            ],
        ),
        other => panic!("unexpected body form {other:?}"),
    }
}

/// The record's ratio word, whatever attached form it carries.
fn ratio_of(body: &GeneralSegmentBody) -> f64 {
    match body {
        GeneralSegmentBody::FigureAttached(f) => f.ratio,
        GeneralSegmentBody::Note(n) => n.ratio,
        other => panic!("unexpected body form {other:?}"),
    }
}

/// The carried runs of a body, in stream order — the record's own
/// form, whichever of the two attached forms it is.
fn carried_runs(body: &GeneralSegmentBody) -> Vec<ClassRun> {
    match body {
        GeneralSegmentBody::FigureAttached(f) => vec![
            f.scaffold.head.clone(),
            f.scaffold.mid.clone(),
            f.scaffold.block.clone(),
            f.scaffold.gap.clone(),
            f.scaffold.tail.clone(),
        ],
        GeneralSegmentBody::Note(n) => vec![
            n.head.clone(),
            n.mid.clone(),
            n.body.clone(),
            n.tail.clone(),
        ],
        other => panic!("unexpected body form {other:?}"),
    }
}

/// The moved and the kept label of the capture's move pair: exactly
/// one label's raw record differs between the second-add stage and
/// the move stage (identified from the records, not a hard-coded
/// handle); the other stands byte for byte.
fn moved_and_kept<'a>(
    one_b: &'a [(u64, LabelView)],
    two: &[(u64, LabelView)],
) -> (&'a (u64, LabelView), &'a (u64, LabelView)) {
    assert_eq!(one_b.len(), 2, "the stage holds both labels");
    assert_eq!(two.len(), 2, "the stage holds both labels");
    let (moved, kept) = match (one_b[0].1.body_raw == two[0].1.body_raw, one_b[1].1.body_raw == two[1].1.body_raw) {
        (false, true) => (&one_b[0], &one_b[1]),
        (true, false) => (&one_b[1], &one_b[0]),
        _ => panic!("exactly one label's record differs between the stages"),
    };
    let kept_after = two.iter().find(|(h, _)| *h == kept.0).unwrap();
    assert_eq!(
        kept.1.body_raw, kept_after.1.body_raw,
        "the un-moved label stands byte for byte"
    );
    (moved, kept)
}

/// Every arch record of the drawing (entities and objects) by handle:
/// the grain the nothing-else-changed claims are proven at.
fn raws(doc: &acadrust::CadDocument) -> Vec<(u64, Vec<u8>)> {
    let mut v: Vec<(u64, Vec<u8>)> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => {
                    a.raw_dwg_data.clone().map(|r| (x.common.handle.value(), r))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    let mut objects: Vec<(u64, &ObjectType)> = doc.objects.iter().map(|(h, o)| (h.value(), o)).collect();
    objects.sort_by_key(|(h, _)| *h);
    for (h, o) in objects {
        if let ObjectType::Civil(a) = o {
            if let Some(r) = &a.raw_dwg_data {
                v.push((h, r.clone()));
            }
        }
    }
    v.sort();
    v
}

/// Every arch record's class-body bits, packed — the content grain of
/// a cross-file record comparison (a record's final partial byte also
/// carries the merged stream's tail, which is framing, not content,
/// and the crate's framing pads differently from the application's).
fn body_records(doc: &acadrust::CadDocument) -> Vec<(u64, Vec<u8>)> {
    let mut v: Vec<(u64, Vec<u8>)> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => {
                    let (_, start, end) = a.main_stream()?;
                    let data = a.raw_dwg_data.as_deref()?;
                    Some((x.common.handle.value(), packed_body((start, end), data)))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    let mut objects: Vec<(u64, &ObjectType)> = doc.objects.iter().map(|(h, o)| (h.value(), o)).collect();
    objects.sort_by_key(|(h, _)| *h);
    for (h, o) in objects {
        if let ObjectType::Civil(a) = o {
            if let Some((data, start, end)) = a.main_stream() {
                v.push((h, packed_body((start, end), data)));
            }
        }
    }
    v.sort();
    v
}

/// The app's move-save rewrite of the moved label's record: every
/// typed field stands at bit width; the rewrite is the application's
/// save-time normalization (figure revision 2 -> the reader's
/// note-classified form, revision 3, the 168-bit inserted run) — the
/// boundary this writer does not claim.
#[test]
fn the_captured_move_changes_no_typed_field_of_the_record() {
    let Some(dir) = dir() else {
        println!("USERCLICKS4_CAP_DIR not set — nothing to sweep");
        return;
    };
    let one_b = labels(&open(dir.join("stage_1b.dwg")));
    let two = labels(&open(dir.join("stage_2.dwg")));
    let (moved, _) = moved_and_kept(&one_b, &two);
    let after = two.iter().find(|(h, _)| *h == moved.0).expect("the moved label stands");
    assert_eq!(
        typed_bits(&moved.1.body),
        typed_bits(&after.1.body),
        "the move changes no ratio, anchor or anchor-point bit"
    );
    assert_eq!(moved.1.refs, after.1.refs, "the references stand");
    assert_eq!(moved.1.strings, after.1.strings, "the class texts stand");
    assert_eq!(moved.1.layer, after.1.layer, "the layer stands");
    match (&moved.1.body, &after.1.body) {
        (GeneralSegmentBody::FigureAttached(b), GeneralSegmentBody::Note(n)) => {
            assert_eq!(b.revision, 2, "the at-birth revision");
            assert_eq!(
                n.revision, 3,
                "the application's save-time normalization steps the revision"
            );
            assert_eq!(n.inserted_bits, 168, "the normalized form's inserted run");
        }
        _ => panic!("the capture's forms: at-birth figure -> normalized (note-classified)"),
    }
}

/// The position writer rewrites the label in the form it carries: a
/// write of the record's own position reproduces the record bit for
/// bit, and a write of the application's moved position lands on the
/// application's typed values (the unclaimed boundary is the save-time
/// normalization above — the carried form and its revision byte stay
/// the record's own).
#[test]
fn the_position_writer_rewrites_the_label_in_its_own_form() {
    let Some(dir) = dir() else {
        println!("USERCLICKS4_CAP_DIR not set — nothing to sweep");
        return;
    };
    let mut doc = open(dir.join("stage_1b.dwg"));
    let one_b = labels(&doc);
    let two = labels(&open(dir.join("stage_2.dwg")));
    let (moved, _) = moved_and_kept(&one_b, &two);
    let handle = Handle::new(moved.0);
    let own = ratio_of(&moved.1.body);

    // the record's own position: a bit-for-bit no-op
    set_general_segment_label_position(&mut doc, handle, GeneralSegmentPosition::Ratio(own))
        .expect("the label's own position writes");
    let rewritten = labels(&doc).into_iter().find(|(h, _)| *h == moved.0).unwrap();
    assert_eq!(
        rewritten.1.body_raw, moved.1.body_raw,
        "the rewrite in the record's own form is a no-op, bit for bit"
    );

    // the application's moved position: the typed values land
    let after = two.iter().find(|(h, _)| *h == moved.0).unwrap();
    let app_ratio = ratio_of(&after.1.body);
    set_general_segment_label_position(&mut doc, handle, GeneralSegmentPosition::Ratio(app_ratio))
        .expect("the application's moved position writes");
    let moved_doc = labels(&doc).into_iter().find(|(h, _)| *h == moved.0).unwrap();
    assert_eq!(
        typed_bits(&moved_doc.1.body),
        typed_bits(&after.1.body),
        "typed fields equal the application's moved record"
    );
    assert_eq!(moved_doc.1.refs, after.1.refs, "references equal the application's record");
    assert_eq!(moved_doc.1.strings, after.1.strings, "class texts equal the application's record");
    assert_eq!(moved_doc.1.layer, after.1.layer, "layer equal to the application's record");
    // the writer keeps the record's own form: the at-birth figure form
    // and its revision byte are not rewritten into the normalized one
    assert!(
        matches!(moved_doc.1.body, GeneralSegmentBody::FigureAttached(ref f) if f.revision == 2),
        "the writer keeps the at-birth form and its revision byte"
    );
}

/// The position writer moves the label along the traverse: the ratio
/// word is the resolved position, the anchor point the traverse
/// interpolation at its fraction (linear on the straight segment the
/// test picks), every carried run and every other typed value stands,
/// and no other record of the drawing changes.
#[test]
fn the_position_writer_moves_the_label_along_the_traverse() {
    let Some(dir) = dir() else {
        println!("USERCLICKS4_CAP_DIR not set — nothing to sweep");
        return;
    };
    let mut doc = open(dir.join("stage_2.dwg"));
    let before = labels(&doc);
    let (moved, kept) = (&before[0], &before[1]);
    let before_raws = raws(&doc);

    // the first straight segment of the labeled traverse, mid-segment
    let traverse: Vec<FeatureLineVertex> =
        auto_corridor_feature_line_vertices(&doc, Handle::new(moved.1.labeled))
            .expect("the labeled feature line's traverse");
    let (index, _) = traverse
        .windows(2)
        .enumerate()
        .find(|(_, w)| w[0].bulge == 0.0)
        .expect("the traverse has a straight segment");
    let target_ratio = index as f64 + 0.5;
    assert!(
        (target_ratio - ratio_of(&moved.1.body)).abs() > f64::EPSILON,
        "the test's target is a real move"
    );

    set_general_segment_label_position(&mut doc, Handle::new(moved.0), GeneralSegmentPosition::Ratio(target_ratio))
        .expect("the move writes");
    let after = labels(&doc);
    let written = after.iter().find(|(h, _)| *h == moved.0).unwrap();

    // the ratio word is the resolved position, to the bit
    let (ratio, _, point) = typed_bits(&written.1.body);
    assert_eq!(ratio, target_ratio.to_bits(), "the ratio word is the resolved position");

    // the anchor point: linear interpolation at the fraction of the
    // straight segment (the derivation the create writer proves)
    let (p0, p1) = (&traverse[index], &traverse[index + 1]);
    let fraction = target_ratio - target_ratio.floor();
    let want = [
        p0.point.x + fraction * (p1.point.x - p0.point.x),
        p0.point.y + fraction * (p1.point.y - p0.point.y),
    ];
    assert_eq!(
        point,
        [want[0].to_bits(), want[1].to_bits()],
        "the anchor point is the traverse interpolation, to the bit"
    );

    // everything else stands
    assert_eq!(written.1.refs, moved.1.refs, "the references stand");
    assert_eq!(written.1.strings, moved.1.strings, "the class texts stand");
    assert_eq!(written.1.layer, moved.1.layer, "the layer stands");
    assert_eq!(
        carried_runs(&written.1.body),
        carried_runs(&moved.1.body),
        "the carried runs stand (the record's own form)"
    );
    match (&written.1.body, &moved.1.body) {
        (GeneralSegmentBody::Note(w), GeneralSegmentBody::Note(m)) => {
            assert_eq!(w.revision, m.revision, "the revision byte is the record's own");
            assert_eq!(w.anchors, m.anchors, "the anchor doubles stand");
            assert_eq!(w.inserted_bits, m.inserted_bits, "the inserted run's width stands");
        }
        _ => panic!("the moved record keeps its form"),
    }
    let kept_after = after.iter().find(|(h, _)| *h == kept.0).unwrap();
    assert_eq!(kept_after.1.body_raw, kept.1.body_raw, "the other label stands byte for byte");

    // no other record of the drawing changed
    let after_raws = raws(&doc);
    let changed: Vec<u64> = before_raws
        .iter()
        .zip(after_raws.iter())
        .filter(|(b, a)| b.0 == a.0 && b.1 != a.1)
        .map(|(b, _)| b.0)
        .collect();
    assert_eq!(changed, vec![moved.0], "exactly the moved label's record changed");
}

/// The delete writer removes the label's record and nothing else:
/// through a write and re-read, every surviving record stands byte
/// for byte, and the written drawing differs from the application's
/// delete save in at most the one per-save churn record the
/// application rewrites on every save of any kind.
#[test]
fn the_delete_writer_removes_the_label_and_nothing_else() {
    let Some(dir) = dir() else {
        println!("USERCLICKS4_CAP_DIR not set — nothing to sweep");
        return;
    };
    let mut doc = open(dir.join("stage_2.dwg"));
    let before = labels(&doc);
    let (moved, kept) = (&before[0], &before[1]);
    let removed = Handle::new(kept.0);

    remove_general_segment_label(&mut doc, removed).expect("the label removes");
    assert!(
        matches!(doc.get_entity(removed), None),
        "the record is gone"
    );

    // through a write and re-read, at the class-body grain (a record's
    // final partial byte also carries the merged stream's tail, which
    // is framing, not content)
    let path = std::env::temp_dir().join(format!("rt_corridor_label_del_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &doc).unwrap();
    let back = open(&path);
    std::fs::remove_file(&path).unwrap();

    let (stage2, stage3, written) = (
        body_records(&open(dir.join("stage_2.dwg"))),
        body_records(&open(dir.join("stage_3.dwg"))),
        body_records(&back),
    );
    assert_eq!(written.len(), stage2.len() - 1, "exactly the deleted record is gone");
    assert!(!written.iter().any(|(h, _)| *h == kept.0), "the deleted record is gone");
    for (h, r) in &written {
        let old = stage2.iter().find(|(h2, _)| h2 == h).expect("the record stood before");
        assert_eq!(r, &old.1, "record {h:X} stands byte for byte through the delete");
    }
    let vs_app: Vec<u64> = written
        .iter()
        .filter_map(|(h, r)| {
            let app = stage3.iter().find(|(h2, _)| h2 == h)?;
            (r != &app.1).then_some(*h)
        })
        .collect();
    assert!(
        vs_app.len() <= 1,
        "the written drawing differs from the application's delete save in at most the per-save churn record (got {vs_app:X?})"
    );

    let survivors = labels(&back);
    assert_eq!(survivors.len(), 1, "one label survives");
    assert_eq!(
        survivors[0].1.body_raw, moved.1.body_raw,
        "the surviving label equals the application's, byte for byte"
    );
}

/// Refusals, by name: a handle that is not a general segment label, a
/// missing handle, a position on a segment the traverse does not have,
/// a resolved ratio of exactly 0 or 1 — each leaves the drawing
/// untouched.
#[test]
fn the_edit_writers_refuse_by_name() {
    let Some(dir) = dir() else {
        println!("USERCLICKS4_CAP_DIR not set — nothing to sweep");
        return;
    };
    let mut doc = open(dir.join("stage_2.dwg"));
    let before = labels(&doc);

    // a handle that is not a label (the labeled feature line itself)
    let feature_line = Handle::new(before[0].1.labeled);
    assert!(
        set_general_segment_label_position(&mut doc, feature_line, GeneralSegmentPosition::Ratio(1.5)).is_err(),
        "a non-label refuses"
    );
    assert!(remove_general_segment_label(&mut doc, feature_line).is_err(), "a non-label refuses");

    // a missing handle
    let missing = Handle::new(0xDEAD_0);
    assert!(
        set_general_segment_label_position(&mut doc, missing, GeneralSegmentPosition::Ratio(1.5)).is_err(),
        "a missing handle refuses"
    );
    assert!(remove_general_segment_label(&mut doc, missing).is_err(), "a missing handle refuses");

    // a position past the traverse's end
    let label = Handle::new(before[0].0);
    assert!(
        set_general_segment_label_position(&mut doc, label, GeneralSegmentPosition::Station(1.0e9)).is_err(),
        "a past-end station refuses"
    );
    // a resolved ratio of exactly 0
    assert!(
        set_general_segment_label_position(&mut doc, label, GeneralSegmentPosition::Ratio(0.0)).is_err(),
        "a boundary ratio refuses"
    );

    let after = labels(&doc);
    assert_eq!(after.len(), before.len(), "a refusal leaves the drawing untouched");
    for ((h, a), (hb, b)) in after.iter().zip(before.iter()) {
        assert_eq!(h, hb);
        assert_eq!(a.body_raw, b.body_raw, "record {h:X} stands byte for byte through the refusals");
    }
}
