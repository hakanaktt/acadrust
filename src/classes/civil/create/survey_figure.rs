//! Survey figures (`AECC_SVFIGURE`), written in the straight 2D record form
//! the application stores against a SQLite survey database (the 2026-11-27
//! svfig capture's app-written records: TESTFIG1, state1.dwg `0x2647`, and
//! LONG-NAME-CAPTURE-…, captures.dwg `0x2643`; the 2D record of CURVED-
//! CAPTURE-1 `0x2654` pins the same class stream — the arc lives only in
//! the application's object model, so a written figure is straight by
//! construction). The record:
//!
//! * the class stream opens with the shared civil head, written here as
//!   the fields every app-written record carries: `BL 80, 0, 80, 80, 0`,
//!   the version word (the byte run `04 5F 02 10`), `BL(byte) 32`, three
//!   zero fields in the record's long form (code `00` + RL 0 — the form
//!   the records store them in, not the short zero), the schema word
//!   (the byte run `00 00 09 01`), and the GUID marker `11`.
//! * the head then carries the application's own context, head bits
//!   [216,436): the survey database's 128-bit id, eleven constant bits,
//!   and the per-figure block [355,436). They appear in no network,
//!   style or face record, so the writer carries them from the drawing's
//!   own straight-2D figure and refuses a drawing that has none: the
//!   survey figures of a drawing belong to its survey database, and a
//!   second figure joins it rather than inventing one. The per-figure
//!   block differs per figure — across the capture's three app-written
//!   records some 40% of its 81 bits differ pairwise, with no decodable
//!   structure (likely a per-figure identifier the application derives
//!   from its survey database). No app-side fresh-create capture pair
//!   exists codec-side (the adopt leg is separately gated), so neither a
//!   derived nor a zeroed value is verifiable against the application;
//!   the writer carries the drawing's own figure's block and records the
//!   limitation: figures written this way share the donor's per-figure
//!   block — including whatever per-figure satellite (a display-style
//!   satellite, the review round's reading) the block may reference —
//!   until the app-side adopt leg pins the fresh-create form.
//! * the head closes with the straight form's tail: eight `0x18` bytes at
//!   bit 436, a single 0 bit, then the count word — a BL (the byte form
//!   to 255, the long form beyond; no cap, no truncation).
//! * the traverse cache keeps `count = vertices + 1` BD-coded entries —
//!   `BD x` and `BD y` raw behind code `00`, `BD z = 0.0` as code `10`:
//!   the code bits the records carry before each mantissa (the review
//!   round's re-read, confirmed bit for bit on all three pins — the
//!   134-bit stride is exactly 2×66 + 2), the closed figure's closure
//!   repeat of the first vertex last, then the 19-bit trailer
//!   `0001011111000000100` closing the frame at the stream's end. A
//!   coordinate that is exactly 0.0 or 1.0 takes the BD short code (as
//!   the application's own writer would), so the entry stride is not
//!   fixed — `survey::traverse_2d` decodes the same form: the count as
//!   `bit_long`, each entry as `bit_double` x, y, z, the frame closing
//!   on the trailer (the #750 decode-by-count-word point).
//! * the texts read `AeccImpSvFigure`, ``, ``, name, site (the 5-string
//!   form; the name is the fourth string — the mapping the live
//!   application confirmed for the DB dialect) and the handles read
//!   `[null, display style ×2, null, figure style, hard null, site face]`
//!   in the record's stream order — the sixth reference a hard null
//!   (code 5), the recorded form (#762's round). The record carries no
//!   survey-network reference: the network association lives in the
//!   survey database alone.
//! * the graphic-image section sketches the traverse's bounding box: one
//!   closed five-point rectangle at the figure's elevation (z 0 for the
//!   2D form) inset 0.1 drawing units from the low corner, under the
//!   `AeccDbSvFigure (AeccSurvey130)` schema word. The application's own
//!   corners are recomputed from its database and sit within the shared
//!   solved-point tolerance of the cache doubles without matching them bit
//!   for bit; the writer emits the cache bbox rounded to the nearest
//!   multiple of 256 ulps — the closest value the record's own data
//!   determines (the pins' corners match it within 0x100 ulps, most
//!   exactly).

use super::stormwater::graphic_image;
use super::support::*;
use super::super::survey::{is_straight_2d, TRAILER};
use crate::classes::arch::decode::open_entity;
use crate::classes::arch::ArchEntityData;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::types::{Handle, Vector3};
use crate::CadDocument;

/// Where the record's app-owned context begins and how long it is: head
/// bits [216,436) — the survey database's 128-bit id, eleven constant
/// bits and the per-figure block, carried from the drawing's own
/// straight-2D figure ([`context_bits`]).
const CONTEXT_AT: usize = 216;
const CONTEXT_BITS: usize = 220;
/// The head's version and schema words — the byte runs `04 5F 02 10` and
/// `00 00 09 01` as the records store them (little-endian values).
const HEAD_VERSION: i32 = 0x1002_5F04;
const HEAD_SCHEMA: i32 = 0x0109_0000;
/// The record's first text (the class's import name).
const IMPS: &str = "AeccImpSvFigure";
/// The graphic-image section's kind word (2D one-ring rectangle) and schema
/// word, as the capture's records keep them.
const GRAPHIC_KIND: u32 = 3;
const GRAPHIC_WORD: &str = "AeccDbSvFigure (AeccSurvey130)";
/// The graphic rectangle's inset from the bbox's low corner, in drawing
/// units (the capture's records: the origin sits 0.1 past the low corner).
const GRAPHIC_INSET: f64 = 0.1;

/// Rounds a double's mantissa to the nearest multiple of 256 ulps (ties
/// up): the quantization the application's display path applies and the
/// closest value to its recomputed graphic corners that the record's own
/// cache doubles determine (see the [module](self) documentation).
fn quantize(value: f64) -> f64 {
    let b = value.to_bits();
    let rounded = if b & 0xFF >= 0x80 { (b & !0xFF) + 0x100 } else { b & !0xFF };
    f64::from_bits(rounded)
}

/// The record's class stream and bit range, anchored the way the shipped
/// readers anchor it — `open_entity`'s main-stream start/end, never a
/// scan of `raw_dwg_data` for a marker.
fn record_stream(a: &ArchEntityData) -> Option<(&[u8], usize, usize)> {
    let reader = open_entity(a).ok()?;
    let start = usize::try_from(reader.position_in_bits()).ok()?;
    let len = usize::try_from(reader.main_remaining_bits()).ok()?;
    let data = a.raw_dwg_data.as_deref()?;
    let end = start.checked_add(len)?;
    (end <= data.len() * 8).then_some((data, start, end))
}

/// The drawing's straight-2D survey figure: the context donor whose head
/// the new figure's record carries ([`add_survey_figure`]). The gate is
/// the record's own frame arithmetic ([`is_straight_2d`] — the 2D frame
/// closes and its count word confirms it): a 3D-form figure at elevation
/// 0 fails it, its head running 535 bits to the count word against the
/// 2D form's 503.
fn context_donor(doc: &CadDocument) -> Option<Handle> {
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(a) = &x.data else { continue };
        if a.dxf_name != "AECC_SVFIGURE" {
            continue;
        }
        let Some((data, start, end)) = record_stream(a) else { continue };
        if is_straight_2d(data, start, end) {
            return Some(x.common.handle);
        }
    }
    None
}

/// The record's app-owned context: head bits [216,436) of a straight-2D
/// record's class stream — the survey database's id and the per-figure
/// block the application owns (see the [module](self) documentation).
/// The class stream is anchored on the shipped readers' main-stream
/// start/end ([`record_stream`]); a record without it has no context to
/// carry.
fn context_bits(doc: &CadDocument, donor: Handle) -> Option<String> {
    let EntityType::Extended(x) = doc.get_entity(donor)? else { return None };
    let ExtendedEntityData::Arch(a) = &x.data else { return None };
    let (data, start, _end) = record_stream(a)?;
    let at = start.checked_add(CONTEXT_AT)?;
    let til = at.checked_add(CONTEXT_BITS)?;
    let bits = bit_string(data);
    bits.get(at..til).map(str::to_string)
}

/// The record's bits as a `"0"/"1"` string, MSB first.
fn bit_string(data: &[u8]) -> String {
    let mut bit_string = String::with_capacity(data.len() * 8);
    for byte in data {
        for k in (0..8).rev() {
            bit_string.push(if (byte >> k) & 1 == 1 { '1' } else { '0' });
        }
    }
    bit_string
}

/// Adds a closed straight survey figure `name` on survey site `site` over
/// `vertices` (the traverse's vertices in order, three or more) to the
/// drawing, referencing the site's face `site_face`, the figure's display
/// style `display_style` and the figure style `figure_style` — the three
/// references the record's handle stream keeps. The record is the straight
/// 2D form the application writes against its SQLite survey database, and
/// it carries that database's id and per-figure state from the drawing's
/// own straight-2D survey figure: a drawing without one has no survey
/// database for the figure to join (the writer does not invent one — see
/// the [module](self) documentation). `layer` (layer "0" when `None`)
/// must exist; the three references must be objects of the classes the
/// capture's records keep.
#[allow(clippy::too_many_arguments)]
pub fn add_survey_figure(
    doc: &mut CadDocument,
    site_face: Handle,
    display_style: Handle,
    figure_style: Handle,
    name: &str,
    site: &str,
    vertices: &[(f64, f64)],
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    let n = vertices.len();
    let finite = vertices.iter().all(|p| p.0.is_finite() && p.1.is_finite());
    if name.is_empty() || site.is_empty() || n < 3 || !finite {
        return Err(invalid(
            "a survey figure needs a name, a site and three or more finite vertices",
        ));
    }
    let is_parcel_face = match doc.get_entity(site_face) {
        Some(EntityType::Extended(x)) => matches!(&x.data, ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_PARCEL"),
        _ => object(doc, site_face).is_some_and(|o| o.dxf_name == "AECC_PARCEL"),
    };
    if !is_parcel_face {
        return Err(invalid("the site face is not a parcel face record"));
    }
    object(doc, display_style)
        .filter(|o| o.dxf_name == "AECC_FEATURE_STYLE")
        .map(|_| ())
        .ok_or_else(|| invalid("the display style is not a feature style record"))?;
    object(doc, figure_style)
        .filter(|o| o.dxf_name == "AECC_SVFIGURE_STYLE")
        .map(|_| ())
        .ok_or_else(|| invalid("the figure style is not a survey figure style record"))?;
    let donor = context_donor(doc).ok_or_else(|| {
        invalid(
            "the drawing has no straight-2D survey figure to carry the record's survey-database context: a survey figure joins the drawing's own survey database, and the record keeps the database's id nowhere else",
        )
    })?;
    let context = context_bits(doc, donor)
        .ok_or_else(|| invalid("the drawing's survey figure record has no readable context head"))?;
    let handle = doc.allocate_handle();
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let (min_x, min_y, max_x, max_y) = vertices.iter().fold(
        (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
        |(a, b, c, d), p| (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
    );
    let (lo_x, lo_y) = (quantize(min_x), quantize(min_y));
    let ring = vec![
        Vector3::new(lo_x, lo_y, 0.0),
        Vector3::new(quantize(max_x), lo_y, 0.0),
        Vector3::new(quantize(max_x), quantize(max_y), 0.0),
        Vector3::new(lo_x, quantize(max_y), 0.0),
        Vector3::new(lo_x, lo_y, 0.0),
    ];
    let graphic = graphic_image(
        GRAPHIC_KIND,
        GRAPHIC_WORD,
        2,
        Vector3::new(lo_x + GRAPHIC_INSET, lo_y + GRAPHIC_INSET, 0.0),
        &[ring],
    );
    let common = EntityCommon {
        handle,
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        graphic_data: Some(graphic),
        ..EntityCommon::default()
    };
    put_entity(
        doc,
        "AECC_SVFIGURE",
        common,
        |w| {
            // the shared civil head, written as the fields the records
            // carry (constant across every app-written record)
            w.write_bit_long(80);
            w.write_bit_long(0);
            w.write_bit_long(80);
            w.write_bit_long(80);
            w.write_bit_long(0);
            w.write_bit_long(HEAD_VERSION);
            w.write_bit_long(32);
            // the three zero fields in the record's long form (code 00 +
            // RL 0) — the form the records store them in
            for _ in 0..3 {
                w.write_2bits(0);
                w.write_raw_long(0);
            }
            w.write_bit_long(HEAD_SCHEMA);
            // the GUID marker
            bits(w, "11");
            // the app-owned context: the survey database's id and the
            // per-figure block, carried from the drawing's own figure
            bits(w, &context);
            // the straight form's head tail: eight 0x18 bytes, a single
            // 0 bit, then the count word — a BL (vertices + 1, the
            // closure repeat included), byte form to 255 and the long
            // form beyond
            for _ in 0..8 {
                bits(w, "00011000");
            }
            bits(w, "0");
            w.write_bit_long(n as i32 + 1);
            // the traverse: BD-coded entries — x and y raw behind code
            // 00, z = 0.0 as code 10 — the closure repeat last
            let entry = |w: &mut DwgMergedWriter, p: (f64, f64)| {
                w.write_bit_double(p.0);
                w.write_bit_double(p.1);
                w.write_bit_double(0.0);
            };
            for p in vertices {
                entry(w, *p);
            }
            entry(w, vertices[0]);
            bits(w, TRAILER);
        },
        Body {
            refs: vec![
                soft_pointer(0),
                hard_pointer(display_style.value()),
                hard_pointer(display_style.value()),
                soft_pointer(0),
                hard_pointer(figure_style.value()),
                hard_pointer(0),
                hard_pointer(site_face.value()),
            ],
            strings: vec![
                IMPS.to_string(),
                String::new(),
                String::new(),
                name.to_string(),
                site.to_string(),
            ],
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// The class streams of the capture's straight-2D pins, from the
    /// records' main-stream anchor (the shipped readers' own) to the
    /// 19-bit trailer. TESTFIG1 = state1.dwg `0x2647`; LONG-NAME =
    /// captures.dwg `0x2643`; CURVED = captures.dwg `0x2654` (its class
    /// stream only — its graphic is the application's own curved
    /// geometry, extended by the arc).
    const TESTFIG1_STREAM: &str =
        include_str!("../../../../tests/fixtures/survey_figure_testfig1_stream.txt");
    const LONGNAME_STREAM: &str =
        include_str!("../../../../tests/fixtures/survey_figure_longname_stream.txt");
    const CURVED_STREAM: &str =
        include_str!("../../../../tests/fixtures/survey_figure_curved_stream.txt");
    /// The traverse vertices the pins' caches keep, bit for bit (the
    /// closure repeat last), as the capture's records store them.
    const TESTFIG1_CACHE_BITS: [[u64; 2]; 5] = [
        [0x40b343abe55ee4e1, 0x40b523b5a5c6a1b2],
        [0x40b35dab33a7c3c1, 0x40b56d183bdddc06],
        [0x40b3b03f94e1dff3, 0x40b52600baa9d0d2],
        [0x40b36c325796b30b, 0x40b4dfacea904730],
        [0x40b343abe55ee4e1, 0x40b523b5a5c6a1b2],
    ];
    const LONGNAME_CACHE_BITS: [[u64; 2]; 7] = [
        [0x40b3ac3a0f7d4409, 0x40b5d51c7a8743fd],
        [0x40b3e72fb29629bc, 0x40b60d196ff2cce4],
        [0x40b435cc8c0cb154, 0x40b5ca63deacd774],
        [0x40b3fc07d488e3dc, 0x40b57f579aa6c372],
        [0x40b3a0e94e120014, 0x40b58e3b8f9df834],
        [0x40b3daae049e2076, 0x40b5bfab424bdcca],
        [0x40b3ac3a0f7d4409, 0x40b5d51c7a8743fd],
    ];
    const CURVED_CACHE_BITS: [[u64; 2]; 4] = [
        [0x40b41aceaa0c7031, 0x40b70dc50a727c61],
        [0x40b48eebbbe00332, 0x40b731e77515371d],
        [0x40b4a354906d127b, 0x40b6fabcae7eb1b4],
        [0x40b41aceaa0c7031, 0x40b70dc50a727c61],
    ];

    fn vertices_of(bits: &[[u64; 2]], n: usize) -> Vec<(f64, f64)> {
        bits[..n].iter().map(|p| (f64::from_bits(p[0]), f64::from_bits(p[1]))).collect()
    }

    fn bit_string(raw: &[u8]) -> String {
        let mut s = String::with_capacity(raw.len() * 8);
        for byte in raw {
            for k in (0..8).rev() {
                s.push(if (byte >> k) & 1 == 1 { '1' } else { '0' });
            }
        }
        s
    }

    /// The written figure's class stream (from its main-stream anchor to
    /// the trailer), no framing assumed.
    fn class_bits(doc: &CadDocument, h: Handle) -> String {
        let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!("entity") };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!("arch") };
        let raw = a.raw_dwg_data.clone().unwrap();
        let bits = bit_string(&raw);
        let (_data, start, end) = record_stream(a).unwrap();
        bits[start..end].to_string()
    }

    /// The written figure's class stream, closed for the straight 2D
    /// frame: the count word at [503,511) confirms the division, the
    /// BD-coded entries behind it, the 19-bit trailer last.
    fn stream_of(doc: &CadDocument, h: Handle) -> String {
        let s = class_bits(doc, h);
        let frame = s.len() - 530;
        assert_eq!(frame % 134, 0, "the 2D frame closes");
        let count = frame / 134;
        assert_eq!(&s[503..511], format!("{count:08b}"), "the count word confirms");
        s
    }

    /// A stub of each reference class, so a test can reference records of
    /// the record's classes without writing those families. The stub keeps
    /// the class's own record kind: the site face is an entity record, the
    /// styles are dictionary objects.
    fn stub_ref(doc: &mut CadDocument, dxf: &str) -> Handle {
        let handle = doc.allocate_handle();
        if dxf == "AECC_PARCEL" {
            let common = EntityCommon {
                handle,
                owner_handle: doc.header.model_space_block_handle,
                layer: "0".into(),
                layer_handle: doc.layers.get("0").map(|l| l.handle),
                ..EntityCommon::default()
            };
            put_entity(doc, dxf, common, |w| w.write_bit_long(0), Body { refs: vec![], strings: vec![] }).unwrap();
        } else {
            put_object(doc, dxf, handle, Handle::new(0), vec![], |w| w.write_bit_long(0), Body { refs: vec![], strings: vec![] }).unwrap();
        }
        handle
    }

    /// The fixture donor: the TESTFIG1 record itself (the capture's
    /// app-written straight-2D record), so the drawing carries a
    /// survey-database context the writer can join. `extra` appends bits
    /// to the class stream, breaking the 2D frame for the gate test.
    fn write_donor_ext(doc: &mut CadDocument, face: Handle, display: Handle, style: Handle, extra: &str) -> Handle {
        let handle = doc.allocate_handle();
        let vs = vertices_of(&TESTFIG1_CACHE_BITS, 5);
        let (min_x, min_y, max_x, max_y) = vs.iter().fold(
            (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |(a, b, c, d), p| (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
        );
        let (lo_x, lo_y) = (quantize(min_x), quantize(min_y));
        let ring = vec![
            Vector3::new(lo_x, lo_y, 0.0),
            Vector3::new(quantize(max_x), lo_y, 0.0),
            Vector3::new(quantize(max_x), quantize(max_y), 0.0),
            Vector3::new(lo_x, quantize(max_y), 0.0),
            Vector3::new(lo_x, lo_y, 0.0),
        ];
        let graphic = graphic_image(
            GRAPHIC_KIND,
            GRAPHIC_WORD,
            2,
            Vector3::new(lo_x + GRAPHIC_INSET, lo_y + GRAPHIC_INSET, 0.0),
            &[ring],
        );
        let common = EntityCommon {
            handle,
            owner_handle: doc.header.model_space_block_handle,
            layer: "0".into(),
            layer_handle: doc.layers.get("0").map(|l| l.handle),
            graphic_data: Some(graphic),
            ..EntityCommon::default()
        };
        put_entity(
            doc,
            "AECC_SVFIGURE",
            common,
            |w| {
                bits(w, TESTFIG1_STREAM);
                bits(w, extra);
            },
            Body {
                refs: vec![
                    soft_pointer(0),
                    hard_pointer(display.value()),
                    hard_pointer(display.value()),
                    soft_pointer(0),
                    hard_pointer(style.value()),
                    hard_pointer(0),
                    hard_pointer(face.value()),
                ],
                strings: vec![
                    IMPS.to_string(),
                    String::new(),
                    String::new(),
                    "TESTFIG1".to_string(),
                    "Survey Site".to_string(),
                ],
            },
        )
        .unwrap()
    }

    fn write_donor(doc: &mut CadDocument, face: Handle, display: Handle, style: Handle) -> Handle {
        write_donor_ext(doc, face, display, style, "")
    }

    fn setup() -> (CadDocument, Handle, Handle, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let face = stub_ref(&mut doc, "AECC_PARCEL");
        let display = stub_ref(&mut doc, "AECC_FEATURE_STYLE");
        let style = stub_ref(&mut doc, "AECC_SVFIGURE_STYLE");
        write_donor(&mut doc, face, display, style);
        (doc, face, display, style)
    }

    #[test]
    fn refuses_a_drawing_without_a_context_donor() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let face = stub_ref(&mut doc, "AECC_PARCEL");
        let display = stub_ref(&mut doc, "AECC_FEATURE_STYLE");
        let style = stub_ref(&mut doc, "AECC_SVFIGURE_STYLE");
        let err = add_survey_figure(&mut doc, face, display, style, "F1", "Site", &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], None).unwrap_err();
        assert!(err.to_string().contains("no straight-2D survey figure"), "{err}");
    }

    #[test]
    fn refuses_a_donor_that_is_not_the_straight_2d_form() {
        // the gate is the record's own frame arithmetic: a figure whose
        // class stream no longer closes for the 2D frame (one bit extra
        // here; a 3D-form record's head runs to a different count-word
        // anchor) is no donor even though its name and styles are the
        // record's
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let face = stub_ref(&mut doc, "AECC_PARCEL");
        let display = stub_ref(&mut doc, "AECC_FEATURE_STYLE");
        let style = stub_ref(&mut doc, "AECC_SVFIGURE_STYLE");
        write_donor_ext(&mut doc, face, display, style, "0");
        let err = add_survey_figure(&mut doc, face, display, style, "F1", "Site", &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], None).unwrap_err();
        assert!(err.to_string().contains("no straight-2D survey figure"), "{err}");
        // and the intact record passes the same gate
        write_donor_ext(&mut doc, face, display, style, "");
        assert!(add_survey_figure(&mut doc, face, display, style, "F2", "Site", &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], None).is_ok());
    }

    #[test]
    fn rejects_bad_inputs() {
        let (mut doc, face, display, style) = setup();
        let v = &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        assert!(add_survey_figure(&mut doc, face, display, style, "", "S", v, None).is_err());
        assert!(add_survey_figure(&mut doc, face, display, style, "F", "", v, None).is_err());
        assert!(add_survey_figure(&mut doc, face, display, style, "F", "S", &[(0.0, 0.0), (10.0, 0.0)], None).is_err());
        assert!(add_survey_figure(&mut doc, face, display, style, "F", "S", &[(0.0, 0.0), (f64::NAN, 0.0), (1.0, 1.0)], None).is_err());
        assert!(add_survey_figure(&mut doc, face, Handle::new(0xdead), style, "F", "S", v, None).is_err());
        assert!(add_survey_figure(&mut doc, face, face, style, "F", "S", v, None).is_err());
        assert!(add_survey_figure(&mut doc, face, display, face, "F", "S", v, None).is_err());
        assert!(add_survey_figure(&mut doc, face, display, style, "F", "S", v, Some("nope")).is_err());
    }

    #[test]
    fn writes_the_pin_form_and_reads_it_back() {
        let (mut doc, face, display, style) = setup();
        let vs = vertices_of(&TESTFIG1_CACHE_BITS, 4);
        let h = add_survey_figure(&mut doc, face, display, style, "NEWFIG", "Survey Site", &vs, None).unwrap();
        // the record reads back through the shipped reader, in memory and
        // after a save/reopen
        let fig = |doc: &CadDocument| {
            let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!("entity") };
            let ExtendedEntityData::Arch(a) = &x.data else { panic!("arch") };
            (a.survey_figure().unwrap(), a.survey_figure_geometry().unwrap())
        };
        let (f, g) = fig(&doc);
        assert_eq!((f.name.as_str(), f.site.as_str()), ("NEWFIG", "Survey Site"));
        let expect: Vec<(f64, f64)> = TESTFIG1_CACHE_BITS.iter().take(5)
            .map(|p| (f64::from_bits(p[0]), f64::from_bits(p[1]))).collect();
        assert_eq!(g.vertices.iter().map(|v| (v.x, v.y)).collect::<Vec<_>>(), expect);
        assert_eq!((g.min_elevation, g.max_elevation), (0.0, 0.0));
        let path = std::env::temp_dir().join(format!("civil-svfig-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        let (f2, g2) = fig(&back);
        assert_eq!((f2.name.as_str(), f2.site.as_str()), ("NEWFIG", "Survey Site"));
        assert_eq!(g2, g);
        // the handle stream keeps the record's references, kinds included:
        // the sixth reference a hard null (code 5), the recorded form
        let EntityType::Extended(x) = back.get_entity(h).unwrap() else { panic!("entity") };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!("arch") };
        let refs: Vec<(u64, u8)> = a.typed_handles().iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(refs, vec![
            (0, 4), (display.value(), 5), (display.value(), 5), (0, 4),
            (style.value(), 5), (0, 5), (face.value(), 5),
        ]);
        assert_eq!(a.decode().strings, vec![IMPS.to_string(), String::new(), String::new(), "NEWFIG".to_string(), "Survey Site".to_string()]);
    }

    #[test]
    fn the_longname_pin_reproduces_behind_the_carried_context() {
        // Writing LONG-NAME's traverse with the fixture donor (TESTFIG1)
        // reproduces the pin's class stream everywhere except the
        // app-owned context (head bits [216,436)), which the record keeps
        // nowhere else and the writer carries from the drawing's own
        // figure. The written head fields, the straight tail, the count
        // word, the BD-coded entries and the trailer are exact.
        let (mut doc, face, display, style) = setup();
        let donor_context = TESTFIG1_STREAM[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS].to_string();
        let vs = vertices_of(&LONGNAME_CACHE_BITS, 6);
        let h = add_survey_figure(&mut doc, face, display, style, "LONG-NAME-CAPTURE-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", "Survey Site", &vs, None).unwrap();
        let written = stream_of(&doc, h);
        assert_eq!(written.len(), LONGNAME_STREAM.len());
        // the per-figure block: fresh per figure in the app's own records
        let (pf, pf_end) = (355, 436);
        assert_eq!(&written[..CONTEXT_AT], &LONGNAME_STREAM[..CONTEXT_AT], "the written head fields are the pin's");
        assert_eq!(&written[CONTEXT_AT + CONTEXT_BITS..], &LONGNAME_STREAM[CONTEXT_AT + CONTEXT_BITS..], "head tail, count word, entries, trailer");
        assert_eq!(&written[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS], &donor_context, "the carried context is the donor's");
        assert_ne!(&written[pf..pf_end], &LONGNAME_STREAM[pf..pf_end]);
        // the exact-bit accounting of the pin: every bit exact but the
        // carried context's bits where the donor's per-figure block
        // differs from the pin's (the two app-written blocks agree in
        // most positions; the head fields and the database id agree
        // everywhere)
        let carried_diffs = donor_context[pf - CONTEXT_AT..pf_end - CONTEXT_AT].bytes()
            .zip(LONGNAME_STREAM[pf..pf_end].bytes())
            .filter(|(a, b)| a != b).count();
        let exact = written.bytes().zip(LONGNAME_STREAM.bytes()).filter(|(a, b)| a == b).count();
        assert_eq!(exact, written.len() - carried_diffs, "every bit exact but the carried block's differing ones");
        assert!(carried_diffs > 0, "the pins' per-figure blocks do differ");
    }

    #[test]
    fn the_testfig1_pin_reproduces_from_the_longname_fixture() {
        // The other direction: the donor carries LONG-NAME's context, the
        // writer writes TESTFIG1's traverse — again exact but the carried
        // context.
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let face = stub_ref(&mut doc, "AECC_PARCEL");
        let display = stub_ref(&mut doc, "AECC_FEATURE_STYLE");
        let style = stub_ref(&mut doc, "AECC_SVFIGURE_STYLE");
        // the donor is the LONG-NAME record itself
        let handle = doc.allocate_handle();
        let vs = vertices_of(&LONGNAME_CACHE_BITS, 7);
        let (min_x, min_y, max_x, max_y) = vs.iter().fold(
            (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |(a, b, c, d), p| (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
        );
        let (lo_x, lo_y) = (quantize(min_x), quantize(min_y));
        let ring = vec![
            Vector3::new(lo_x, lo_y, 0.0),
            Vector3::new(quantize(max_x), lo_y, 0.0),
            Vector3::new(quantize(max_x), quantize(max_y), 0.0),
            Vector3::new(lo_x, quantize(max_y), 0.0),
            Vector3::new(lo_x, lo_y, 0.0),
        ];
        let graphic = graphic_image(GRAPHIC_KIND, GRAPHIC_WORD, 2,
            Vector3::new(lo_x + GRAPHIC_INSET, lo_y + GRAPHIC_INSET, 0.0), &[ring]);
        let common = EntityCommon {
            handle,
            owner_handle: doc.header.model_space_block_handle,
            layer: "0".into(),
            layer_handle: doc.layers.get("0").map(|l| l.handle),
            graphic_data: Some(graphic),
            ..EntityCommon::default()
        };
        put_entity(&mut doc, "AECC_SVFIGURE", common,
            |w| bits(w, LONGNAME_STREAM),
            Body {
                refs: vec![
                    soft_pointer(0),
                    hard_pointer(display.value()),
                    hard_pointer(display.value()),
                    soft_pointer(0),
                    hard_pointer(style.value()),
                    hard_pointer(0),
                    hard_pointer(face.value()),
                ],
                strings: vec![
                    IMPS.to_string(),
                    String::new(),
                    String::new(),
                    "LONG-NAME-CAPTURE-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".to_string(),
                    "Survey Site".to_string(),
                ],
            },
        ).unwrap();
        let vs = vertices_of(&TESTFIG1_CACHE_BITS, 4);
        let h = add_survey_figure(&mut doc, face, display, style, "TESTFIG1", "Survey Site", &vs, None).unwrap();
        let written = stream_of(&doc, h);
        assert_eq!(&written[..CONTEXT_AT], &TESTFIG1_STREAM[..CONTEXT_AT]);
        assert_eq!(&written[CONTEXT_AT + CONTEXT_BITS..], &TESTFIG1_STREAM[CONTEXT_AT + CONTEXT_BITS..]);
        assert_eq!(&written[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS], &LONGNAME_STREAM[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS]);
    }

    #[test]
    fn the_curved_pins_class_stream_is_the_same_2d_form() {
        // CURVED-CAPTURE-1's record is the same straight 2D form at the
        // class stream (its arc lives app-side only): the frame closes for
        // the 134-bit stride, the entry codes read `10` `00` (the BD z =
        // 0.0 code then the next entry's BD x code) and its context head
        // is the TESTFIG1 donor's (one survey database) — so the writer's
        // record form covers the capture's 2D records; the figure a writer
        // emits over CURVED's traverse is straight by construction.
        let frame = CURVED_STREAM.len() - 530;
        assert_eq!(frame % 134, 0);
        let count = frame / 134;
        assert_eq!(count, 4);
        for i in 0..count {
            let at = 513 + i * 134 + 130;
            assert_eq!(&CURVED_STREAM[at..at + 4], "1000", "entry {i}: BD z code then BD x code");
        }
        assert_eq!(CURVED_STREAM[..355], TESTFIG1_STREAM[..355]);
        // the traverse the shipped reader decodes from it: the entry
        // doubles decode from the stream's bits (the BD mantissa = 8
        // bytes, LE, MSB bit first) and match the capture's cache bit for
        // bit
        let rd = |at: usize| {
            let mut bytes = [0u8; 8];
            for (k, byte) in bytes.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&CURVED_STREAM[at + k * 8..at + k * 8 + 8], 2).unwrap();
            }
            f64::from_le_bytes(bytes)
        };
        for (i, p) in CURVED_CACHE_BITS.iter().enumerate() {
            let at = 513 + i * 134;
            assert_eq!((rd(at).to_bits(), rd(at + 66).to_bits()), (p[0], p[1]), "curved cache entry {i}");
        }
    }

    #[test]
    fn the_traverse_entries_are_bd_coded() {
        // a coordinate of exactly 0.0 or 1.0 takes the BD short code (10 /
        // 01), as the application's own writer would emit it — the entry
        // grammar is BD, not raw doubles behind forced code bits
        let (mut doc, face, display, style) = setup();
        let h = add_survey_figure(&mut doc, face, display, style, "BD", "Survey Site",
            &[(0.0, 1.0), (2.0, 3.0), (4.0, 5.0)], None).unwrap();
        let s = class_bits(&doc, h);
        // entry 0: BD x = 0.0 (code 10), BD y = 1.0 (code 01), BD z = 0.0
        assert_eq!(&s[511..517], "100110");
        // entry 1 opens with code 00: a raw mantissa behind it
        assert_eq!(&s[517..519], "00");
    }

    #[test]
    fn the_count_word_is_a_bit_long_beyond_the_byte_form() {
        // the review round's overflow: 255+ vertices truncated into a byte
        // frame the reader refused. The count word is a BL — the byte form
        // to 255 entries, the long form beyond — so 300 vertices write a
        // closed record, and the reader reads it back
        let (mut doc, face, display, style) = setup();
        let vs: Vec<(f64, f64)> = (0..300).map(|i| (100.0 + i as f64, 200.0 + i as f64)).collect();
        let h = add_survey_figure(&mut doc, face, display, style, "MANY", "Survey Site", &vs, None).unwrap();
        let s = class_bits(&doc, h);
        // 301 entries of 134 bits behind a long-form count word: the
        // stream closes for the 2D frame plus the 24 extra count bits
        assert_eq!(s.len(), 530 + 301 * 134 + 24);
        // the count word: the lone 0 bit at [500], then the BL long form
        // (code 00 at [501,503) + RL 301: the bytes 2D 01 00 00)
        assert_eq!(&s[501..503], "00");
        assert_eq!(&s[503..535], "00101101000000010000000000000000");
        // and the small form still byte-forms: 4 entries -> code 01 + 0x05
        let vs = vertices_of(&TESTFIG1_CACHE_BITS, 4);
        let h = add_survey_figure(&mut doc, face, display, style, "FEW", "Survey Site", &vs, None).unwrap();
        let s = stream_of(&doc, h);
        assert_eq!(&s[500..503], "001");
        assert_eq!(&s[503..511], "00000101");
    }

    /// Writes `vs` into a fresh drawing (the fixture donor), reads the
    /// record's geometry back through the shipped reader, writes the
    /// decoded vertices into another fresh drawing and returns both class
    /// streams: equal when the roundtrip write -> read -> write is
    /// bit-exact. The stored traverse ends in the writer's closure repeat
    /// of the first vertex; the writer appends it again, so the rewrite
    /// drops it.
    fn write_read_write(vs: &[(f64, f64)]) -> (String, String) {
        let (mut doc, face, display, style) = setup();
        let h = add_survey_figure(&mut doc, face, display, style, "RT", "Survey Site", vs, None).unwrap();
        let first = class_bits(&doc, h);
        let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!("entity") };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!("arch") };
        let g = a.survey_figure_geometry().expect("the written record reads back");
        let mut back: Vec<(f64, f64)> = g.vertices.iter().map(|v| (v.x, v.y)).collect();
        assert_eq!(back[0], *back.last().unwrap(), "the stored closure repeats the first vertex");
        back.pop(); // the closure repeat: the writer appends it again
        let (mut doc2, face2, display2, style2) = setup();
        let h2 = add_survey_figure(&mut doc2, face2, display2, style2, "RT", "Survey Site", &back, None).unwrap();
        (first, class_bits(&doc2, h2))
    }

    #[test]
    fn a_255_plus_vertex_record_roundtrips_bit_exact() {
        // the #738 holding case: a figure with 255 or more vertices — the
        // count word in the BL long form, every entry 134 bits here — now
        // decodes through the shipped reader, and writing the decoded
        // vertices again reproduces the record bit for bit
        let vs: Vec<(f64, f64)> = (0..300).map(|i| (100.0 + i as f64, 200.0 + i as f64)).collect();
        let (first, second) = write_read_write(&vs);
        if std::env::var("DUMP_BITS").is_ok() {
            std::fs::write("/tmp/opencode/rf738_reader/first300.txt", &first).unwrap();
            std::fs::write("/tmp/opencode/rf738_reader/second300.txt", &second).unwrap();
        }
        assert_eq!(second, first, "write -> read -> write is bit-exact");
        assert_eq!(&first[501..503], "00", "the long-form count word");
    }

    #[test]
    fn a_zero_one_coordinate_record_roundtrips_bit_exact() {
        // the other holding case: a 0.0 or 1.0 coordinate takes the BD
        // short code, so the entries are of unequal width and no stride
        // arithmetic frames the record — the count word and the trailer
        // do; the reader decodes it and the rewrite is bit-exact
        let vs = [(0.0, 1.0), (2.0, 3.0), (4.0, 5.0)];
        let (first, second) = write_read_write(&vs);
        if std::env::var("DUMP_BITS").is_ok() {
            std::fs::write("/tmp/opencode/rf738_reader/first01.txt", &first).unwrap();
            std::fs::write("/tmp/opencode/rf738_reader/second01.txt", &second).unwrap();
        }
        assert_eq!(second, first, "write -> read -> write is bit-exact");
        // the old fixed-stride frame does not close on this record: the
        // short codes shrink entries 0 and 3 (the closure repeat) to 6
        // bits each
        assert_ne!((first.len() - 530) % 134, 0, "not stride-closable");
        assert_eq!(&first[511..517], "100110", "entry 0: BD 0.0, BD 1.0, BD z = 0.0");
    }

    #[test]
    fn the_graphic_carries_the_schema_word_and_the_bbox_rectangle() {
        let (mut doc, face, display, style) = setup();
        let vs = vertices_of(&TESTFIG1_CACHE_BITS, 4);
        let h = add_survey_figure(&mut doc, face, display, style, "G1", "Survey Site", &vs, None).unwrap();
        let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!("entity") };
        let g = x.common.graphic_data.clone().unwrap();
        assert_eq!(g.len(), 316);
        let word: String = (0..30).map(|i| {
            let u = u16::from_le_bytes([g[112 + i * 2], g[113 + i * 2]]);
            char::from_u32(u as u32).unwrap()
        }).collect();
        assert_eq!(word, "AeccDbSvFigure (AeccSurvey130)");
        // the ring: the quantized bbox rectangle at z 0, closed
        let rd = |off: usize| f64::from_le_bytes(g[off..off + 8].try_into().unwrap());
        let (lo_x, lo_y) = (quantize(f64::from_bits(0x40b343abe55ee4e1)), quantize(f64::from_bits(0x40b4dfacea904730)));
        let (hi_x, hi_y) = (quantize(f64::from_bits(0x40b3b03f94e1dff3)), quantize(f64::from_bits(0x40b56d183bdddc06)));
        let expect = [
            (lo_x, lo_y), (hi_x, lo_y), (hi_x, hi_y), (lo_x, hi_y), (lo_x, lo_y),
        ];
        for (i, (ex, ey)) in expect.iter().enumerate() {
            let (x, y, z) = (rd(188 + i * 24), rd(196 + i * 24), rd(204 + i * 24));
            assert_eq!((x, y, z), (*ex, *ey, 0.0), "ring[{i}]");
        }
        // the origin sits GRAPHIC_INSET past the low corner
        assert_eq!((rd(16), rd(24), rd(32)), (lo_x + GRAPHIC_INSET, lo_y + GRAPHIC_INSET, 0.0));
    }

    #[test]
    fn the_quantizer_tracks_the_pins_corners() {
        // The app's own corners are recomputed from its database; the
        // record's cache doubles determine them only within the shared
        // solved-point tolerance. Over the pins' observed corners the
        // nearest-256-ulp rounding of the cache value lands within
        // 0x100 ulps of every corner: on CURVED all four are exact; on
        // TESTFIG1 two are exact (its other two sit 0x100 and 0xD0 ulps
        // away — the application recomputes them from its database, which
        // the record does not carry).
        let testfig1: [(u64, u64); 4] = [
            (0x40b343abe55ee4e1, 0x40b343abe55ee400),
            (0x40b3b03f94e1dff3, 0x40b3b03f94e1e000),
            (0x40b4dfacea904730, 0x40b4dfacea904800),
            (0x40b56d183bdddc00, 0x40b56d183bdddc00),
        ];
        let mut exact = 0;
        for (cache, app) in testfig1 {
            let q = quantize(f64::from_bits(cache)).to_bits();
            assert!(q.abs_diff(app) <= 0x100, "{q:#x} vs {app:#x}");
            exact += (q == app) as usize;
        }
        assert_eq!(exact, 2);
        // CURVED's four corners are all exactly determined
        let curved: [(u64, u64); 3] = [
            // CURVED's graphic corners over its own PIs (its fourth, the
            // max-y corner, is the application's arc extent — no quantized
            // PI determines it)
            (0x40b41aceaa0c7031, 0x40b41aceaa0c7000),
            (0x40b4a354906d127b, 0x40b4a354906d1200),
            (0x40b6fabcae7eb1b4, 0x40b6fabcae7eb200),
        ];
        for (cache, app) in curved {
            assert_eq!(quantize(f64::from_bits(cache)).to_bits(), app);
        }
    }
}
