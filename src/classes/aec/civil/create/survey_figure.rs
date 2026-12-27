//! Survey figures (`AECC_SVFIGURE`), written in the straight 2D record form
//! the application stores against a SQLite survey database (the 2026-11-27
//! svfig capture's app-written records: TESTFIG1, state1.dwg `0x2647`, and
//! LONG-NAME-CAPTURE-…, captures.dwg `0x2643`; the 2D record of CURVED-
//! CAPTURE-1 `0x2654` pins the same class stream). The record:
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
//!
//! # The test fixtures' provenance (the vendor-content remediation)
//!
//! The class-stream fixtures and traverse constants the tests below pin
//! are hand-built synthetics (the maintainer's vendor-content ruling,
//! PR #852 review 2026-12-01: bytes or coordinates extracted from
//! Autodesk-distributed or app-saved drawings cannot ship in the
//! repository — PR #738's capture extracts predate the ruling and are
//! retired by it). They follow the record grammar above with made-up
//! context blocks and traverse values, at the frame shapes the capture's
//! records keep. The bit-exact comparison against the application's own
//! records — the writer reproducing the capture pins behind the carried
//! context, the quantizer tracking the application's graphic corners —
//! runs against the capture drawings themselves, behind
//! `ACADRUST_SVFIG_CAPTURES_DIR` (the directory holding the 2026-11-27
//! svfig capture's `state1.dwg` and `captures.dwg`); without the
//! variable those tests return and the synthetic fixtures carry the
//! grammar.
//! # The curved variant
//!
//! A figure the survey database no longer backs keeps its arc in a
//! satellite record: an `AECC_FEATURE_STYLE` (class 739) object stored
//! right after the figure, whose first class-body handle is the figure's.
//! The capture's CURVED-CAPTURE-1 pair pins the association on both sides:
//! the satellite's first handle is the figure, and the figure's two
//! display-style slots point at the satellite — the display cache is the
//! satellite. [`add_survey_figure_curved`] writes both records: the figure
//! in the same straight 2D form over the curve's PIs (the traverse keeps
//! the PIs and the closure repeat — the capture's curved figure's own 2D
//! record is exactly this), then the satellite carrying the whole curve.
//! The satellite is a site container at display-cache size — the ordinary
//! container grammar (see the survey module's curve-cache documentation
//! and [`crate::classes::aec::civil::topology`]) — and the writer emits its
//! fields with the bit writer, the way the site container writer does:
//! the container head (the key words behind the object framing's marker),
//! the empty elevation-point table and element list, the container gate,
//! the PIs as the node list (chained by id), the closed traverse as the
//! single edge with the bulges on its `kind 1` vertices, and the two
//! faces the closed edge separates. The recorded field values are the
//! capture's own (the edge flags `0x1_0031`, the point flags `0x812` /
//! `0x10F_0812` / `0x802` with the arc word `0x10F_0000`, the face flags
//! `0xE` and the two faces' entry half-edges) — over the capture's PIs
//! and bulge the emitted record is the captured satellite's class body
//! bit for bit, and over any vertex count and arc placement the written
//! satellite reads back through `topology()`.
//!
//! The typed fields are the seven cached
//! doubles and the references: the satellite's first handle is the figure
//! (the reader's anchor), the owner and the third soft reference are the
//! site face, and the figure's display-style slots are the satellite's
//! handle. The recorded record's sixth soft slot names a grading-linked
//! record of the source figure alone and is written as the null handle.
//! The style's per-drawing display-component layers — the trailing run of
//! hard refs every figure satellite of a drawing keeps (a per-drawing
//! constant; the curve cache 0x2653 and the straight cache 0x1E27 of the
//! capture drawing carry it record-identical) — are donated from the
//! context donor's own satellite (the same one-donor rule the
//! survey-database context head follows), and the write refuses on a
//! drawing whose figure satellite carries no such block: the forensic
//! round on the 2/2-crashing curved_a.dwg localized the host fault to
//! the written satellite and this block was its only substantive delta
//! against the know-good file class. The satellite takes the handle right
//! after the figure's: the codec serializes objects in handle order, so
//! the pair keeps the recorded adjacency (the satellite record immediately
//! after the figure's).

use super::stormwater::graphic_image;
use super::support::*;
use super::super::survey::{is_straight_2d, TRAILER};
use crate::classes::aec::decode::open_entity;
use crate::classes::ToolsetEntity;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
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
/// The graphic-image section's word for the two-ring bbox solid (the
/// elevated form's record count: the text, two rings and four connectors).
const GRAPHIC_SOLID_WORD: u32 = 8;
/// The two-ring solid's recorded header block — the section's axis run as
/// the application's own solid records keep it: the tutorials' Survey-4D
/// lot record and the 2026-12-08 stage capture agree bit for bit (the
/// flat 2D form's identity axes are the create form's, `graphic_image`'s).
const SOLID_AXES: [f64; 9] = [0.0, 0.0, 1.0, 1.0, 0.0, 0.0, 0.2, 1.0, 0.0];
const GRAPHIC_WORD: &str = "AeccDbSvFigure (AeccSurvey130)";
/// The graphic-image section's recorded axis run: the nine doubles every
/// figure graphic carries in its header's axis block (flat and solid
/// alike; `graphic_image`'s identity run is overwritten with it).
/// The graphic rectangle's inset from the bbox's low corner, in drawing
/// units (the capture's records: the origin sits 0.1 past the low corner).
const GRAPHIC_INSET: f64 = 0.1;
/// The curve-cache satellite's straight edge word (the create form's
/// class word; the application's elevated edges carry `0x800` beside it).
const EDGE_WORD_STRAIGHT: i32 = 0x1_0031;
/// The edge word bit the application's elevated edges carry (the
/// 2026-12-08 stage capture: a planar figure's `0x1_0031` edge becomes
/// `0x1_0831` when its vertices hold elevations; the satellite records
/// born elevated — the tutorial figures' curve caches — keep it set).
const EDGE_WORD_ELEVATED: i32 = 0x800;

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
fn record_stream(a: &ToolsetEntity) -> Option<(&[u8], usize, usize)> {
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
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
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
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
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
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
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
    check_references(doc, site_face, figure_style)?;
    object(doc, display_style)
        .filter(|o| o.dxf_name == "AECC_FEATURE_STYLE")
        .map(|_| ())
        .ok_or_else(|| invalid("the display style is not a feature style record"))?;
    let donor = context_donor(doc).ok_or_else(|| {
        invalid(
            "the drawing has no straight-2D survey figure to carry the record's survey-database context: a survey figure joins the drawing's own survey database, and the record keeps the database's id nowhere else",
        )
    })?;
    let context = context_bits(doc, donor)
        .ok_or_else(|| invalid("the drawing's survey figure record has no readable context head"))?;
    let handle = doc.allocate_handle();
    let mut traverse = vertices.to_vec();
    traverse.push(vertices[0]); // the closure repeat of the first vertex
    write_figure_record(
        doc, handle, &context, name, site, &traverse, display_style, figure_style, site_face, layer,
    )
}

/// Adds a closed curved survey figure `name` on survey site `site` over
/// the curve's three PIs `pis` with the arc's `bulge` (the bulge at vertex
/// 1 — the arc sits on the v1→v2 segment, as the recorded model keeps it),
/// returning the figure's and the curve-cache satellite's handles. The
/// figure record is the same straight 2D form [`add_survey_figure`]
/// writes, over the PIs and their closure repeat — the capture's curved
/// figure's own 2D record is exactly this form — and the curve itself
/// lives in the `AECC_FEATURE_STYLE` satellite written right after it:
/// the recorded class body over the pinned head and runs with
/// the typed PIs and bulge, the figure's handle as the record's first
/// reference, the site face as owner and third reference, the two
/// display-style slots of the figure's own record pointing at the
/// satellite (the association the capture's pair pins on both sides — see
/// the [module](self) documentation), and the drawing's own
/// display-component layer block donated by the context donor's satellite
/// (the block whose absence crashed the host on curved_a.dwg). The
/// drawing must carry a
/// straight-2D figure to donate the survey-database context, as for the
/// straight writer. `layer` (layer "0" when `None`) must exist; the
/// figure style must be a survey figure style record.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_survey_figure_curved(
    doc: &mut CadDocument,
    site_face: Handle,
    figure_style: Handle,
    name: &str,
    site: &str,
    pis: &[(f64, f64)],
    bulge: f64,
    layer: Option<&str>,
) -> Result<(Handle, Handle), DxfError> {
    let finite = pis.iter().all(|p| p.0.is_finite() && p.1.is_finite()) && bulge.is_finite();
    if name.is_empty() || site.is_empty() || pis.len() != 3 || !finite || bulge == 0.0 {
        return Err(invalid(
            "a curved survey figure needs a name, a site, exactly three finite PIs and a non-zero finite bulge",
        ));
    }
    check_references(doc, site_face, figure_style)?;
    let donor = context_donor(doc).ok_or_else(|| {
        invalid(
            "the drawing has no straight-2D survey figure to carry the record's survey-database context: a survey figure joins the drawing's own survey database, and the record keeps the database's id nowhere else",
        )
    })?;
    let context = context_bits(doc, donor)
        .ok_or_else(|| invalid("the drawing's survey figure record has no readable context head"))?;
    // the display-component layer block every figure satellite of the
    // drawing carries (a per-drawing constant; see
    // [`display_component_layers`]) — donated by the context donor's own
    // satellite, the same one-donor rule the survey-database context head
    // follows
    let display_donor = figure_display_satellite(doc, donor).ok_or_else(|| {
        invalid(
            "the drawing's own straight-2D survey figure keeps no display-style satellite record to donate the curve cache's display-component layer block",
        )
    })?;
    let display_layers = display_component_layers(doc, display_donor).ok_or_else(|| {
        invalid(
            "the drawing's own figure satellite carries no display-component layer block to donate: every figure satellite of a drawing keeps the same trailing hard layer refs, and the application's loader expects them on written satellites",
        )
    })?;
    let handle = doc.allocate_handle();
    let satellite = doc.allocate_handle();
    let mut traverse = pis.to_vec();
    traverse.push(pis[0]); // the closure repeat of the first PI
    write_figure_record(
        doc, handle, &context, name, site, &traverse, satellite, figure_style, site_face, layer,
    )?;
    // the curve cache: the PIs as the nodes, the bulge of the segment
    // that starts at each (the arc at vertex 1)
    let bulges = [0.0, bulge, 0.0];
    write_curve_cache_satellite(doc, satellite, handle, site_face, pis, &bulges, &display_layers)?;
    Ok((handle, satellite))
}

/// A figure record's class-739 satellite (its display-style slot): the
/// second reference in the record's handle stream (a hard pointer — the
/// recorded association).
fn figure_display_satellite(doc: &CadDocument, figure: Handle) -> Option<Handle> {
    let EntityType::Extended(x) = doc.get_entity(figure)? else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    let (value, kind) = *a.typed_handles().get(1)?;
    (kind == 5).then_some(Handle::new(value))
}

/// The display-component layer block of the drawing's own figure
/// satellites: the trailing run of hard pointers in a figure-linked
/// class-739 satellite's references. The block is a per-drawing constant —
/// every figure satellite of the capture drawing carries the same 18
/// layer refs in the same order (verified record-exact on the curve
/// cache 0x2653 and the straight cache 0x1E27 alike) — and the
/// application's loader expects it on written satellites too: the
/// crashed curved_a.dwg (2/2 host crashes at open) is record-identical
/// to the know-good adopt_c.dwg except for the written satellite, whose
/// only substantive deltas were this missing block.
fn display_component_layers(doc: &CadDocument, satellite: Handle) -> Option<Vec<u64>> {
    let object = object(doc, satellite)?;
    let mut block: Vec<u64> = Vec::new();
    for (value, kind) in object.typed_handles().into_iter().rev() {
        if kind != 5 {
            break;
        }
        block.push(value);
    }
    block.reverse();
    (!block.is_empty()).then_some(block)
}

/// The references both figure forms keep: the site face (a parcel face
/// record) and the figure style (a survey figure style record).
fn check_references(
    doc: &CadDocument,
    site_face: Handle,
    figure_style: Handle,
) -> Result<(), DxfError> {
    let is_parcel_face = match doc.get_entity(site_face) {
        Some(EntityType::Extended(x)) => matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PARCEL"),
        _ => object(doc, site_face).is_some_and(|o| o.dxf_name == "AECC_PARCEL"),
    };
    if !is_parcel_face {
        return Err(invalid("the site face is not a parcel face record"));
    }
    object(doc, figure_style)
        .filter(|o| o.dxf_name == "AECC_SVFIGURE_STYLE")
        .map(|_| ())
        .ok_or_else(|| invalid("the figure style is not a survey figure style record"))?;
    Ok(())
}

/// The figure's bounding-box graphic over the quantized traverse bbox: the
/// flat one-ring rectangle at `lo` when the elevation range collapses
/// (`lo == hi`, the planar 2D form), the two-ring solid with the four
/// high-to-low corner connectors when it spans — the two forms the
/// application's records keep (the 2026-12-08 stage capture: a planar
/// record's flat rectangle, the same record after one
/// `SetPointElevation` as the solid).
fn bbox_graphic(min_x: f64, min_y: f64, max_x: f64, max_y: f64, lo: f64, hi: f64) -> Vec<u8> {
    let (lo_x, lo_y) = (quantize(min_x), quantize(min_y));
    let (hi_x, hi_y) = (quantize(max_x), quantize(max_y));
    let origin = Vector3::new(lo_x + GRAPHIC_INSET, lo_y + GRAPHIC_INSET, 0.0);
    if lo == hi {
        let ring = vec![
            Vector3::new(lo_x, lo_y, lo),
            Vector3::new(hi_x, lo_y, lo),
            Vector3::new(hi_x, hi_y, lo),
            Vector3::new(lo_x, hi_y, lo),
            Vector3::new(lo_x, lo_y, lo),
        ];
        let mut blob = graphic_image(GRAPHIC_KIND, GRAPHIC_WORD, 2, origin, &[ring]);
        // the recorded axis run (see [`SOLID_AXES`]): the flat rectangle
        // carries it as the solid does
        for (i, v) in SOLID_AXES.iter().enumerate() {
            let at = 40 + i * 8;
            blob[at..at + 8].copy_from_slice(&v.to_le_bytes());
        }
        return blob;
    }
    let low = vec![
        Vector3::new(lo_x, lo_y, lo),
        Vector3::new(hi_x, lo_y, lo),
        Vector3::new(hi_x, hi_y, lo),
        Vector3::new(lo_x, hi_y, lo),
        Vector3::new(lo_x, lo_y, lo),
    ];
    // the high ring runs the opposite winding, from the top-right corner
    let high = vec![
        Vector3::new(hi_x, hi_y, hi),
        Vector3::new(hi_x, lo_y, hi),
        Vector3::new(lo_x, lo_y, hi),
        Vector3::new(lo_x, hi_y, hi),
        Vector3::new(hi_x, hi_y, hi),
    ];
    let connectors: Vec<Vec<Vector3>> = [(hi_x, hi_y), (hi_x, lo_y), (lo_x, lo_y), (lo_x, hi_y)]
        .iter()
        .map(|&(x, y)| vec![Vector3::new(x, y, hi), Vector3::new(x, y, lo)])
        .collect();
    let mut rings = vec![low, high];
    rings.extend(connectors);
    let mut blob = graphic_image(GRAPHIC_SOLID_WORD, GRAPHIC_WORD, 2, origin, &rings);
    // the solid form's recorded axis run (see [`SOLID_AXES`])
    for (i, v) in SOLID_AXES.iter().enumerate() {
        let at = 40 + i * 8;
        blob[at..at + 8].copy_from_slice(&v.to_le_bytes());
    }
    blob
}

/// Writes the straight 2D figure record over `traverse` (the vertices in
/// cache order, the closure repeat last) at the pre-allocated `handle`,
/// with `display` in the record's two display-style slots (the capture's
/// records point them at the figure's class-739 satellite).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn write_figure_record(
    doc: &mut CadDocument,
    handle: Handle,
    context: &str,
    name: &str,
    site: &str,
    traverse: &[(f64, f64)],
    display: Handle,
    figure_style: Handle,
    site_face: Handle,
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    let n = traverse.len();
    let layer = layer.unwrap_or("0");
    let layer_handle = doc
        .layers
        .get(layer)
        .map(|l| l.handle)
        .ok_or_else(|| invalid("layer does not exist"))?;
    let (min_x, min_y, max_x, max_y) = traverse.iter().fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(a, b, c, d), p| (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
    );
    let graphic = bbox_graphic(min_x, min_y, max_x, max_y, 0.0, 0.0);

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
            bits(w, context);
            // the straight form's head tail: eight 0x18 bytes, a single
            // 0 bit, then the count word — a BL (the traverse's entries
            // including the closure repeat), byte form to 255 and the
            // long form beyond
            for _ in 0..8 {
                bits(w, "00011000");
            }
            bits(w, "0");
            w.write_bit_long(n as i32);
            // the traverse: BD-coded entries — x and y raw behind code
            // 00, z = 0.0 as code 10 — the closure repeat last
            let entry = |w: &mut DwgMergedWriter, p: (f64, f64)| {
                w.write_bit_double(p.0);
                w.write_bit_double(p.1);
                w.write_bit_double(0.0);
            };
            for p in traverse {
                entry(w, *p);
            }
            bits(w, TRAILER);
        },
        Body {
            refs: vec![
                soft_pointer(0),
                hard_pointer(display.value()),
                hard_pointer(display.value()),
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

/// The curve-cache satellite's container fields (see
/// [`write_curve_cache_satellite`]): the site-container grammar at
/// display-cache size over the stored `nodes` (each `BD x, BD y, BD z` —
/// the elevation an update carries lives here), `bulges` (the bulge of
/// the segment that starts at each node, 0.0 straight) and the single
/// edge's class word `edge_word` (the create form's `0x1_0031`; the
/// application's elevated edges carry `0x800` beside it — see
/// [`set_survey_figure_elevation`]).
fn write_curve_cache_fields(
    w: &mut DwgMergedWriter,
    nodes: &[Vector3],
    bulges: &[f64],
    edge_word: i32,
) {
    let n = nodes.len();
    // the container head behind the object framing's marker word
    w.write_bit_long(0); // the container key (a site container's)
    w.write_bit_long(0);
    w.write_bit_long(0);
    w.write_bit_long(32);
    bits(w, "0111010");
    // the empty elevation-point table and element list
    w.write_bit_long(1);
    w.write_bit_long(0);
    w.write_bit_long(1);
    w.write_bit_long(0);
    // the container gate
    w.write_bit_long(0x8000_0001_u32 as i32);
    // the node list: the PIs chained by id 1..=n, each closed by
    // the 010 tag and the next id's BL (0 last)
    w.write_bit_long(n as i32 + 1);
    w.write_bit_long(n as i32);
    w.write_bit_long(1);
    for (i, p) in nodes.iter().enumerate() {
        w.write_bit_double(p.x);
        w.write_bit_double(p.y);
        w.write_bit_double(p.z);
        bits(w, "010");
        w.write_bit_long(if i + 1 == n { 0 } else { i as i32 + 2 });
    }
    // the single edge: next free id 2, one occupied slot, the
    // closed feature-line-style edge the capture carries (bit 1
    // closed, the class word 0x1_0030, the read mark 0x800)
    w.write_bit_long(2);
    w.write_bit_long(1);
    w.write_bit_long(0); // the slot tag
    w.write_bit_long(1); // the edge's id
    w.write_bit_long(edge_word);
    // the stored vertices (the closing copy is not stored)
    w.write_bit_long(n as i32);
    w.write_bit_long(0);
    for (i, b) in bulges.iter().enumerate() {
        let arc = *b != 0.0;
        // kind: 1 an arc starts here, 0 a line (the last stored
        // vertex starts the closing segment back to the first)
        w.write_bit_long(if arc { 1 } else { 0 });
        // the point flags: the capture's vertices carry the read
        // mark 0x800, the point's own 2, the follow mark 0x10
        // while another segment follows and the arc word
        // 0x10F_0000 on an arc (0x812, 0x10F_0812, 0x802 there)
        w.write_bit_long(
            0x800 | 0x2 | if i + 1 < n { 0x10 } else { 0 } | if arc { 0x10F_0000 } else { 0 },
        );
        w.write_bit_long(i as i32 + 1); // the node
                                        // the faces on the segment's two sides: the closed edge's
                                        // two faces (the reader appends the closing copy from
                                        // them)
        w.write_bit_long(1);
        w.write_bit_long(2);
        if arc {
            w.write_bit_double(*b);
            w.write_bit_long(0);
        }
    }
    // the edge's elevation-point keys and the three closing lists
    w.write_bit_long(0);
    w.write_bit_long(0);
    w.write_bit_long(0);
    w.write_bit_long(0);
    // the faces the closed edge separates: the outside face and
    // the face the figure bounds, each one loop through its entry
    // half-edge (the capture's recorded entries)
    w.write_bit_long(3); // the face list's next free id
    w.write_bit_long(2);
    for (id, entry) in [(1, 1), (2, n as i32)] {
        w.write_bit_long(id);
        w.write_bit_long(id);
        w.write_bit_long(0xE); // the face flags
        w.write_bit_long(1); // the loop count
        w.write_bit_long(entry);
        w.write_bit_long(1); // the entry's half-edge index
    }
    // the container's close: the recorded 8-bit word, the close's
    // BL words and its final bits — the display-cache form's own
    // close (byte-identical across the corpus census's satellites
    // and the capture; the reader reads the topology off the
    // graph and does not walk it)
    bits(w, "01000100");
    w.write_bit_long(0);
    for _ in 0..12 {
        w.write_bit_long(1);
    }
    w.write_bit_long(0);
    w.write_bit_long(0);
    bits(w, "10101010");
}

/// Writes the curve-cache satellite as the application's own
/// `DeletePIPoint` records it (the 2026-12-08 stage capture
/// `stage_del.dwg`, and the 2026-12-11 second and third deletes in a row
/// `svfig2del/stage2.dwg`/`stage3.dwg`): the pre-delete record with the
/// deleted vertex's entry removed and the deleted **node unlinked, not
/// renumbered** — the surviving nodes keep their original chain ids
/// (the id of the deleted one stays a hole), the next-free ids stay the
/// record's own, the stored vertices reference the surviving ids and the
/// re-created face's id, the edge word takes the edit bit
/// ([`EDGE_WORD_ELEVATED`] — set, never cleared, as for the elevation
/// edit), the stored-vertex flags take the edit mark (`0x20` — added to
/// the record's own marks: the create form's `0x812`/`0x802` become the
/// edited record's `0x832`/`0x822`, an already-edited record carries
/// them) and the faces carry the edit: the second face (the one whose
/// loop bounded the deleted half-edge) is re-created under the face
/// list's next-free id with its loop entry at the last surviving
/// half-edge, and the first face keeps its entry with the outside bit
/// (`0x8`) cleared from its flags word (`0xE` → `0x6`; an edited
/// record's `0x6` stays).
///
/// `nodes` are the SURVIVING vertices in order (the closure repeat
/// excluded, as in [`write_curve_cache_fields`]); `form` carries the
/// whole id/face bookkeeping READ from the record (see
/// [`delete_survey_figure_point`]): the surviving chain ids, the
/// next-free node/edge/face ids and the two faces. Every field is the
/// record's own or determined by the typed inputs, so the whole
/// reproduces the application's edited class body bit for bit over the
/// stage captures — one delete, and the second and third deletes in a
/// row on the same figure.
struct DeletedSatelliteForm {
    /// The surviving nodes' chain ids, in traverse order (the deleted
    /// one's hole dropped out).
    surviving: Vec<i32>,
    /// Each surviving vertex's stored-vertex flags word with the edit
    /// mark `0x20` set (the record's own marks carried).
    vertex_flags: Vec<i32>,
    /// The node list's next-free id (carried: the application does not
    /// reuse the ids of removed nodes).
    next_node: i32,
    /// The edge list's next-free id (carried).
    next_edge: i32,
    /// The outside (first) face: its id, its loop entry (node, half-edge
    /// index) and its flags word with the outside bit `0x8` cleared.
    outside: (i32, (i32, i32), i32),
    /// The re-created second face: its id, its loop entry (node,
    /// half-edge index) and its flags word (the deleted second face's
    /// own, carried).
    inner: (i32, (i32, i32), i32),
    /// The face list's next-free id (the re-created face's id + 1: the
    /// removed face's id joins the holes).
    next_face: i32,
}

/// Whether a closed ring given as its `n` vertices (the edge `i` → `i + 1
/// (mod n)`) crosses itself: any two non-adjacent edges with a proper
/// crossing (the stage2 capture's form: the crossing point the application
/// inserts twice). Edges sharing a vertex do not count; a ring this
/// simple never holds collinear overlaps (the create writer's inputs).
fn ring_self_intersects(nodes: &[Vector3]) -> bool {
    let n = nodes.len();
    let cross = |a: &Vector3, b: &Vector3, c: &Vector3| {
        (b.x - a.x) * (c.y - a.y) - (b.y - a.y) * (c.x - a.x)
    };
    let seg = |i: usize, j: usize, k: usize, l: usize| -> bool {
        let (a, b, c, d) = (&nodes[i], &nodes[j], &nodes[k], &nodes[l]);
        cross(a, b, c) * cross(a, b, d) < 0.0 && cross(c, d, a) * cross(c, d, b) < 0.0
    };
    for i in 0..n {
        let i2 = (i + 1) % n;
        for j in (i + 1)..n {
            let j2 = (j + 1) % n;
            if j == i2 || (i == 0 && j == n - 1) {
                continue; // adjacent edges share their vertex
            }
            if seg(i, i2, j, j2) {
                return true;
            }
        }
    }
    false
}

fn write_deleted_curve_cache_fields(
    w: &mut DwgMergedWriter,
    nodes: &[Vector3],
    form: &DeletedSatelliteForm,
    edge_word: i32,
) {
    let n = nodes.len();
    // the container head behind the object framing's marker word
    w.write_bit_long(0); // the container key (a site container's)
    w.write_bit_long(0);
    w.write_bit_long(0);
    w.write_bit_long(32);
    bits(w, "0111010");
    // the empty elevation-point table and element list
    w.write_bit_long(1);
    w.write_bit_long(0);
    w.write_bit_long(1);
    w.write_bit_long(0);
    // the container gate
    w.write_bit_long(0x8000_0001_u32 as i32);
    // the node list: the surviving PIs chained in their ORIGINAL ids (the
    // deleted id stays a hole; the next-free id is the record's own)
    w.write_bit_long(form.next_node);
    w.write_bit_long(n as i32);
    w.write_bit_long(form.surviving[0]);
    for (i, p) in nodes.iter().enumerate() {
        w.write_bit_double(p.x);
        w.write_bit_double(p.y);
        w.write_bit_double(p.z);
        bits(w, "010");
        w.write_bit_long(if i + 1 == n { 0 } else { form.surviving[i + 1] });
    }
    // the single edge: the record's own next-free id, one occupied slot,
    // the closed edge with the edit bit set in the record's own word
    w.write_bit_long(form.next_edge);
    w.write_bit_long(1);
    w.write_bit_long(0); // the slot tag
    w.write_bit_long(1); // the edge's id
    w.write_bit_long(edge_word | EDGE_WORD_ELEVATED);
    // the stored vertices (the surviving ids; the record's own flags
    // marks with the edit mark 0x20 set)
    w.write_bit_long(n as i32);
    w.write_bit_long(0);
    for (i, id) in form.surviving.iter().enumerate() {
        w.write_bit_long(0); // kind 0: a line (curved figures are refused)
        w.write_bit_long(form.vertex_flags[i]);
        w.write_bit_long(*id); // the node
        // the faces on the segment's two sides: the closed edge's
        // two faces — the second now the re-created face's id (the
        // reader appends the closing copy from them)
        w.write_bit_long(form.outside.0);
        w.write_bit_long(form.inner.0);
    }
    // the edge's elevation-point keys and the three closing lists
    w.write_bit_long(0);
    w.write_bit_long(0);
    w.write_bit_long(0);
    w.write_bit_long(0);
    // the faces the closed edge separates: the edited record's form —
    // the first face keeps its entry with its outside bit cleared; the
    // second face is re-created under the face list's next-free id with
    // its loop entry at the last surviving half-edge
    w.write_bit_long(form.next_face);
    w.write_bit_long(2);
    for (id, entry, flags) in [form.outside, form.inner] {
        w.write_bit_long(id);
        w.write_bit_long(id);
        w.write_bit_long(flags); // the face flags
        w.write_bit_long(1); // the loop count
        w.write_bit_long(entry.0);
        w.write_bit_long(entry.1); // the entry's half-edge index
    }
    // the container's close: the recorded 8-bit word, the close's
    // BL words and its final bits (as in [`write_curve_cache_fields`])
    bits(w, "01000100");
    w.write_bit_long(0);
    for _ in 0..12 {
        w.write_bit_long(1);
    }
    w.write_bit_long(0);
    w.write_bit_long(0);
    bits(w, "10101010");
}

/// Writes the curve-cache satellite of the figure at `figure`: the
/// `AECC_FEATURE_STYLE` record that carries the curve
/// ([`add_survey_figure_curved`]). The satellite is a site container at
/// display-cache size — the ordinary container grammar
/// ([`crate::classes::aec::civil::topology`]), the forms the site writer
/// ([`super::site::write_container`]) emits — so the record is written as
/// its fields, not as pinned runs: the container head (the key words the
/// class opens with behind the object framing's marker), the empty
/// elevation-point table and element list, the container gate, the PIs as
/// the node list (chained by id), the closed traverse as the single edge
/// (its bulges on the `kind 1` vertices, the edge and point flags the
/// capture's record carries) and the two faces the closed edge separates.
/// Over the capture's PIs and bulge this reproduces the captured
/// satellite's class body bit for bit, and over any vertex count and arc
/// placement the written satellite reads back through `topology()`.
///
/// `bulges` runs with the vertices: the bulge of the segment that starts
/// at each (0.0 straight). The record stores the `n` vertices; the closed
/// edge's closing copy of the first vertex is the reader's own append
/// (`topology` adds it when the last stored vertex carries faces).
fn write_curve_cache_satellite(
    doc: &mut CadDocument,
    satellite: Handle,
    figure: Handle,
    site_face: Handle,
    vertices: &[(f64, f64)],
    bulges: &[f64],
    display_layers: &[u64],
) -> Result<(), DxfError> {
    // the 2D form's z: the planar cache the create form writes
    let nodes: Vec<Vector3> = vertices
        .iter()
        .map(|p| Vector3::new(p.0, p.1, 0.0))
        .collect();
    put_object(
        doc,
        "AECC_FEATURE_STYLE",
        satellite,
        site_face,
        vec![],
        |w| write_curve_cache_fields(w, &nodes, bulges, EDGE_WORD_STRAIGHT),
        Body {
            refs: vec![
                // the association: the figure, first (the reader's anchor);
                // then the recorded stream shape — the site face in the
                // third and fifth soft slots, the per-record sixth slot
                // null (nothing in a written drawing determines it; the
                // recorded record's sixth slot names a grading-linked
                // record of the source figure alone) — then the drawing's
                // display-component layer block: the same trailing hard
                // refs every figure satellite of the drawing keeps, the
                // block whose absence crashed the host on curved_a.dwg
                soft_pointer(figure.value()),
                soft_pointer(0),
                soft_pointer(site_face.value()),
                soft_pointer(0),
                soft_pointer(site_face.value()),
                soft_pointer(0),
            ]
            .into_iter()
            .chain(display_layers.iter().map(|l| hard_pointer(*l)))
            .collect(),
            strings: vec![String::new()],
        },
    )
}

/// Sets the elevation of one vertex of an existing straight 2D survey
/// figure `figure` to `z` — vertex `index` in traverse order (the
/// application's `SetPointElevation` surface; the closing repeat of the
/// first vertex is not a vertex).
///
/// The application's own elevation edit (the 2026-12-08 stage capture on
/// an app-written figure) keeps the figure record's class stream
/// **verbatim** — the 2D traverse cache stays the planar cache the
/// creation wrote, z = 0 included — and carries the new state in the two
/// places the record family keeps it: the graphic-image section's
/// bounding-box solid (the flat one-ring rectangle while all vertices
/// share one elevation, the two-ring solid with four corner connectors
/// once they do not, `MinElevation`/`MaxElevation` as the ring z values)
/// and the figure's class-739 satellite record, whose node for the vertex
/// takes the new `BD z` and whose edge word takes the elevated bit
/// (`0x1_0031` becomes `0x1_0831`; the satellite records born elevated —
/// the tutorial figures' curve caches — keep it set, so the writer sets
/// the bit and never clears it). This writer reproduces exactly that: the
/// figure record is re-put with its own class bits, references and texts
/// verbatim and a fresh bbox graphic over the satellite's nodes (the
/// quantized node bbox — on the captured record the application's own
/// recomputed corners, to the bit), and the satellite is re-put over its
/// own carried form (the container grammar of
/// [`write_curve_cache_satellite`], the record's own edge word,
/// references and display-component layers) with the one node's z set.
/// Over the 2026-12-08 stage capture the update equals the application's
/// own edited record bit for bit — satellite class body, figure class
/// stream and bbox graphic alike.
///
/// Both records are qualified before either is written: the figure must
/// decode as the straight 2D form this crate writes (the frame arithmetic
/// of [`super::super::survey::is_straight_2d`]), and its class-739
/// satellite must decode as the figure's curve cache (the single-edge
/// container tied to the figure by its first reference and the figure's
/// two display-style slots) with every bulge zero.
///
/// Named refusals: a figure record of another form (a 3D, described 3D or
/// survey-database-projection record — not a record this crate writes); a
/// figure with no curve-cache satellite, or whose display-style slots do
/// not point at the satellite tied to it; a **curved** figure (a non-zero
/// bulge — the arc's application-side write route is a recorded wall: the
/// application's own save drops written curves); an index past the last
/// vertex; a non-finite `z`.
///
/// Not re-laid by this writer: the figure record's planar traverse cache
/// is the application's own display cache and stays as the record keeps
/// it, and the count-*increasing* PI edit now ships beside this writer
/// ([`insert_survey_figure_point`]: the application's modal Traverse
/// Editor insert — the satellite spliced, the figure record untouched
/// but the tail of its per-figure block, whose re-encoding that writer
/// names as a residue). The count-*decreasing* edit ships beside this
/// writer ([`delete_survey_figure_point`]: the application's non-modal
/// `DeletePIPoint`, whose capture that writer reproduces).
/// Any x/y vertex move is not written (no typed member; the UI grip edit
/// is user-only).
pub fn set_survey_figure_elevation(
    doc: &mut CadDocument,
    figure: Handle,
    index: usize,
    z: f64,
) -> Result<(), DxfError> {
    if !z.is_finite() {
        return Err(invalid("a survey figure vertex elevation must be finite"));
    }
    let Some(EntityType::Extended(x)) = doc.get_entity(figure) else {
        return Err(invalid("survey figure not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("survey figure not found"));
    };
    if a.dxf_name != "AECC_SVFIGURE" {
        return Err(invalid("survey figure not found"));
    }
    let Some((data, start, end)) = record_stream(a) else {
        return Err(invalid("the survey figure's record cannot be read"));
    };
    if !is_straight_2d(data, start, end) {
        return Err(invalid(
            "the figure's record is not the straight 2D form this crate writes: only a straight 2D survey figure is rewritten",
        ));
    }
    #[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
    let class_bits = {
        let all = bit_string(data);
        all[start..end].to_string()
    };
    let refs: Vec<(u64, u8)> = a.typed_handles();
    let strings: Vec<String> = a.decode().strings.clone();
    let common = x.common.clone();
    // the recorded association: the figure's two display-style slots name
    // its class-739 satellite, whose first reference names the figure
    let display = match (refs.get(1), refs.get(2)) {
        (Some(p), Some(q)) if p == q && p.1 == 5 => Handle::new(p.0),
        _ => {
            return Err(invalid(
                "the figure's display-style slots do not point at a class-739 satellite (the recorded association): the pair is not rewritten",
            ))
        }
    };
    // the figure's curve cache: the single-edge container tied to the
    // figure (the reader's anchor), resolved by the association
    let Some(satellite) = object(doc, display).filter(|s| s.dxf_name == "AECC_FEATURE_STYLE")
    else {
        return Err(invalid(
            "the figure keeps no curve-cache satellite record: a survey figure's vertex elevations live in its class-739 satellite, and this record is not one",
        ));
    };
    let satellite = satellite.clone();
    let Some(cache) = satellite.svfigure_curve_cache() else {
        return Err(invalid(
            "the figure keeps no curve-cache satellite record: a survey figure's vertex elevations live in its class-739 satellite, and this record keeps no single-edge curve cache",
        ));
    };
    if cache.figure != figure.value() {
        return Err(invalid(
            "the figure's display-style slots do not point at its curve-cache satellite (the recorded association): the pair is not rewritten",
        ));
    }
    if cache.bulges.iter().any(|b| *b != 0.0) {
        return Err(invalid(
            "a curved survey figure is not rewritten: the arc's application-side write route is a recorded wall (the application's own save drops written curves)",
        ));
    }
    // the stored nodes: the reader appends the closing copy of a closed
    // edge's first vertex — it is not a vertex of the figure
    let closed = cache.vertices.len() >= 2 && cache.vertices.last() == cache.vertices.first();
    let mut nodes = cache.vertices.clone();
    let mut bulges = cache.bulges.clone();
    if closed {
        nodes.pop();
        bulges.pop();
    }
    if index >= nodes.len() {
        return Err(invalid(&format!(
            "vertex index {index} is out of range: the figure has {} vertices (the closing repeat of the first vertex is not one)",
            nodes.len()
        )));
    }
    nodes[index].z = z;
    let (lo, hi) = nodes
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p.z), b.max(p.z))
        });
    // the edge word: the record's own, with the elevated bit set — never
    // cleared — when the vertices hold elevations (the capture's edit:
    // `0x1_0031` becomes `0x1_0831`)
    let mut edge_word = satellite
        .topology()
        .and_then(|t| t.edge_flags.first().copied())
        .ok_or_else(|| invalid("the figure keeps no curve-cache satellite record: a survey figure's vertex elevations live in its class-739 satellite, and this record keeps no single-edge curve cache"))?;
    if nodes.iter().any(|p| p.z != 0.0) {
        edge_word |= EDGE_WORD_ELEVATED;
    }
    // qualification complete — write the satellite, then the figure
    // record with its own class bits verbatim and the fresh bbox graphic
    let sat_refs: Vec<Ref> = satellite
        .typed_handles()
        .into_iter()
        .map(|(v, k)| Ref(reference_kind(k), v))
        .collect();
    let sat_strings = satellite.decode().strings.clone();
    rewrite_object(
        doc,
        display,
        |w| write_curve_cache_fields(w, &nodes, &bulges, edge_word),
        Body {
            refs: sat_refs,
            strings: sat_strings,
        },
    )?;
    let (min_x, min_y, max_x, max_y) = nodes.iter().fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(a, b, c, d), p| (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)),
    );
    let graphic = bbox_graphic(min_x, min_y, max_x, max_y, lo, hi);
    put_entity(
        doc,
        "AECC_SVFIGURE",
        EntityCommon {
            graphic_data: Some(graphic),
            ..common
        },
        |w| bits(w, &class_bits),
        Body {
            refs: refs
                .into_iter()
                .map(|(v, k)| Ref(reference_kind(k), v))
                .collect(),
            strings,
        },
    )?;
    Ok(())
}

/// Deletes one vertex of an existing straight 2D survey figure `figure` —
/// vertex `index` in traverse order (the application's `DeletePIPoint`
/// surface; the closing repeat of the first vertex is not a vertex).
///
/// The application's own delete (the 2026-12-08 stage capture
/// `base_a.dwg` → `stage_del.dwg`, saved by the application itself) keeps
/// the figure record's class stream **verbatim** — the 2D traverse cache
/// stays the pre-delete cache (the display cache the figure reads back
/// through [`super::super::survey`]), stale by the application's own
/// recording — and carries the edit in the two places the record family
/// keeps state: the graphic-image section's bounding-box rectangle (the
/// quantized bbox of the remaining vertices) and the figure's class-739
/// satellite, where the application does not renumber: it unlinks the
/// deleted vertex's node (the chain keeps the surviving nodes' original
/// ids, the deleted id stays a hole, the next-free id stays), removes the
/// stored-vertex entry, sets the edge word's edit bit (`0x1_0031` becomes
/// `0x1_0831`; set, never cleared, as for the elevation edit), re-marks
/// the surviving vertices' flags (`0x812` → `0x832`, the last vertex's
/// `0x802` → `0x822`) and re-creates the second face under the next id
/// with its loop entry at the last surviving half-edge (every stored
/// vertex's second-face reference follows it), the first face's
/// flags word `0xE` → `0x6`. This writer reproduces exactly that: the
/// figure record is re-put with its own class bits, references and texts
/// verbatim plus the fresh bbox graphic over the remaining nodes, and the
/// satellite is re-put over the recorded delete form
/// ([`write_deleted_curve_cache_fields`], the record's own references,
/// texts and display-component layers carried). On a closed figure the
/// remaining vertices keep their order; the closing copy of the first
/// vertex is the reader's own append and stays.
///
/// Both records are qualified before either is written (the same
/// all-or-nothing gate [`set_survey_figure_elevation`]): the
/// figure must decode as the straight 2D form this crate writes
/// ([`super::super::survey::is_straight_2d`]), and its class-739
/// satellite must decode as the figure's curve cache (the single-edge
/// container tied to the figure by its first reference and the figure's
/// two display-style slots) with every bulge zero. The deleted node's id
/// and the face bookkeeping are **read from the record**: the
/// application never renumbers the container's nodes — the chain keeps
/// the surviving nodes' original ids, an earlier delete leaves its id a
/// hole and the next-free ids stand — so deletes in a row work: each
/// delete unlinks the vertex's node where it stands and carries the
/// record's own counters, whatever earlier deletes left (the 2026-12-11
/// captures of the application's own second and third deletes in a row,
/// `svfig2del/stage2.dwg`/`stage3.dwg`, pin the form; they lift the
/// first cut's refusal of a second delete, which derived the ids as the
/// create form's contiguous 1..=n).
///
/// Named refusals: a figure record of another form (a 3D, described 3D or
/// survey-database-projection record — not a record this crate writes); a
/// figure with no curve-cache satellite, or whose display-style slots do
/// not point at the satellite tied to it; a **curved** figure (a non-zero
/// bulge — the arc's application-side write route is a recorded wall: the
/// application's own save drops written curves); an index past the last
/// vertex; a deletion that would leave the figure with fewer than two
/// vertices (no survey-figure record this crate reads holds fewer; the
/// application's own `DeletePIPoint` no-ops there — the stage5 capture);
/// a deletion that would leave the surviving ring **self-intersecting**
/// (the application inserts the crossing point twice and re-faces the
/// graph — the stage2 capture's rebuild form, not a form this writer
/// emits); a satellite an earlier delete left with a hole in its node ids
/// (the application's own later-delete saves re-select the outside face's
/// loop entry — stage4: (1,1) → (1,0) — and reorder the face list,
/// stage5: [1,7] → [8,1]; bookkeeping the record does not determine, so
/// the pair is not rewritten).
///
/// Not claimed: the application's own save also rebuilds the deleted
/// figure's derived records — it re-creates the satellite's
/// grading-linked record under a new handle, re-points the satellite's
/// grading-linked reference slot at it and clears the satellite's second
/// site-face slot (the control stage `stage_z.dwg`, an elevation edit on
/// the same base drawing, shows neither). Those are the application's
/// derived-object churn on its own rebuild, not part of the typed edit;
/// this writer keeps the satellite's references as the record carries
/// them. The id and flag marks are the record's own where the record
/// carries them; the two positional marks (the re-created face's loop
/// entry at the last surviving half-edge, the outside bit cleared on the
/// first face's flags word) are mapped on the captures (interior
/// deletes — one from a create-form record, then a second and third in a
/// row) and applied positionally.
/// The application's `InsertPIPoint` is its modal Traverse Editor —
/// the insert route stays unwritten (see [`set_survey_figure_elevation`]).
pub fn delete_survey_figure_point(
    doc: &mut CadDocument,
    figure: Handle,
    index: usize,
) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(figure) else {
        return Err(invalid("survey figure not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("survey figure not found"));
    };
    if a.dxf_name != "AECC_SVFIGURE" {
        return Err(invalid("survey figure not found"));
    }
    let Some((data, start, end)) = record_stream(a) else {
        return Err(invalid("the survey figure's record cannot be read"));
    };
    if !is_straight_2d(data, start, end) {
        return Err(invalid(
            "the figure's record is not the straight 2D form this crate writes: only a straight 2D survey figure is rewritten",
        ));
    }
    #[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
    let class_bits = {
        let all = bit_string(data);
        all[start..end].to_string()
    };
    let refs: Vec<(u64, u8)> = a.typed_handles();
    let strings: Vec<String> = a.decode().strings.clone();
    let common = x.common.clone();
    // the recorded association: the figure's two display-style slots name
    // its class-739 satellite, whose first reference names the figure
    let display = match (refs.get(1), refs.get(2)) {
        (Some(p), Some(q)) if p == q && p.1 == 5 => Handle::new(p.0),
        _ => {
            return Err(invalid(
                "the figure's display-style slots do not point at a class-739 satellite (the recorded association): the pair is not rewritten",
            ))
        }
    };
    // the figure's curve cache: the single-edge container tied to the
    // figure (the reader's anchor), resolved by the association
    let Some(satellite) = object(doc, display).filter(|s| s.dxf_name == "AECC_FEATURE_STYLE")
    else {
        return Err(invalid(
            "the figure keeps no curve-cache satellite record: a survey figure's vertices live in its class-739 satellite, and this record is not one",
        ));
    };
    let satellite = satellite.clone();
    let Some(cache) = satellite.svfigure_curve_cache() else {
        return Err(invalid(
            "the figure keeps no curve-cache satellite record: a survey figure's vertices live in its class-739 satellite, and this record keeps no single-edge curve cache",
        ));
    };
    if cache.figure != figure.value() {
        return Err(invalid(
            "the figure's display-style slots do not point at its curve-cache satellite (the recorded association): the pair is not rewritten",
        ));
    }
    if cache.bulges.iter().any(|b| *b != 0.0) {
        return Err(invalid(
            "a curved survey figure is not rewritten: the arc's application-side write route is a recorded wall (the application's own save drops written curves)",
        ));
    }
    // the stored nodes: the reader appends the closing copy of a closed
    // edge's first vertex — it is not a vertex of the figure
    let closed = cache.vertices.len() >= 2 && cache.vertices.last() == cache.vertices.first();
    let mut nodes = cache.vertices.clone();
    let mut bulges = cache.bulges.clone();
    if closed {
        nodes.pop();
        bulges.pop();
    }
    if index >= nodes.len() {
        return Err(invalid(&format!(
            "vertex index {index} is out of range: the figure has {} vertices (the closing repeat of the first vertex is not one)",
            nodes.len()
        )));
    }
    if nodes.len() < 3 {
        return Err(invalid(&format!(
            "deleting vertex {index} would leave the figure with {} vert{}: no survey-figure record this crate reads holds fewer than two",
            nodes.len() - 1,
            if nodes.len() == 2 { "ex" } else { "ices" },
        )));
    }
    // qualification complete — the deletion is the one node and its bulge
    // The record's own ids: the application never renumbers the nodes —
    // the chain keeps each node's original id, an earlier delete leaves
    // its id a hole and the next-free ids stand — so the deleted node's
    // id and the face bookkeeping are READ from the record (the
    // 2026-12-11 captures of the application's second and third deletes
    // in a row, svfig2del/stage2.dwg and stage3.dwg, lift the first
    // cut's refusal of a second delete, which derived the ids as the
    // create form's contiguous 1..=n).
    let topo = satellite.topology().ok_or_else(|| {
        invalid("the figure keeps no curve-cache satellite record: a survey figure's vertices live in its class-739 satellite, and this record keeps no single-edge curve cache")
    })?;
    if topo.edges.len() != 1 {
        return Err(invalid(
            "the figure's curve cache is not the single-edge container the display-style association reads: the pair is not rewritten",
        ));
    }
    if topo.edge_ids.first() != Some(&1) {
        return Err(invalid(
            "the figure's curve cache edge is not the container's edge 1: the pair is not rewritten",
        ));
    }
    let mut chain: Vec<i32> = topo.edges[0].iter().map(|v| v.node).collect();
    if closed {
        chain.pop();
    }
    if chain.len() != nodes.len() {
        return Err(invalid(
            "the figure's curve cache does not store one node per vertex: the pair is not rewritten",
        ));
    }
    // The application resolves a deletion that self-intersects the
    // surviving ring by inserting the crossing point twice and re-facing
    // the graph (the stage2 capture: node id 8 twice at the crossing,
    // flags 0xc30, faces [1,4,5]) — not a form this writer emits, so the
    // deletion is refused by name before anything is written.
    let surviving_nodes: Vec<Vector3> = nodes
        .iter()
        .enumerate()
        .filter(|(i, _)| *i != index)
        .map(|(_, p)| *p)
        .collect();
    if ring_self_intersects(&surviving_nodes) {
        return Err(invalid(
            "deleting this vertex would make the figure's ring self-intersect: the application's own edit inserts the crossing point twice and re-faces its graph (the 2026-12-12 svfig2del stage 2), a form this writer does not emit — the pair is not rewritten",
        ));
    }
    // The application's own later-delete saves carry bookkeeping this
    // record does not determine — the outside face's loop entry is
    // re-selected per save (stage4: (1,1) → (1,0); six capture samples
    // admit no rule) and the face list is re-ordered (stage5: [1,7] →
    // [8,1]) — so a satellite with a hole in its node ids (an earlier
    // delete; the stage2 capture's crossing-insert form among them) is
    // refused by name (the 2026-12-12 svfig2del captures).
    let contiguous = chain.iter().copied().eq(1..=nodes.len() as i32);
    if !contiguous {
        return Err(invalid(
            "the figure's curve cache numbers its nodes with holes from an earlier delete: the application's own later-delete saves re-select the outside face's loop entry and re-order its face list (the 2026-12-12 svfig2del stages 4 and 5), bookkeeping this writer does not derive — the pair is not rewritten",
        ));
    }
    // the stored vertices' face pairs: every surviving entry carries the
    // same pair (the create form (1, 2); an edited record (1, the
    // re-created face's id))
    let mut pairs: Vec<(i32, i32)> = topo.edges[0].iter().map(|v| v.faces).collect();
    if closed {
        pairs.pop();
    }
    pairs.retain(|f| *f != (0, 0));
    pairs.sort();
    pairs.dedup();
    if pairs.len() != 1 {
        return Err(invalid(
            "the figure's stored vertices do not share one face pair: the pair is not rewritten",
        ));
    }
    let (first_face, second_face) = pairs[0];
    if topo.face_ids != vec![first_face, second_face]
        || topo.face_flags.len() != 2
    {
        return Err(invalid(
            "the figure's curve cache does not list the stored vertices' two faces: the pair is not rewritten",
        ));
    }
    if topo.outside_entries.len() != 1 {
        return Err(invalid(
            "the outside face keeps more than one loop entry: the delete form is recorded with exactly one",
        ));
    }
    let deleted_id = chain[index];
    if topo.outside_entries[0].0 == deleted_id {
        return Err(invalid(
            "the outside face's loop entry names the deleted node: the application's own move of such an entry is not captured, and the pair is not rewritten",
        ));
    }
    let surviving: Vec<i32> = chain.iter().copied().filter(|id| *id != deleted_id).collect();
    // the edge word: the record's own — the delete form's edit bit is
    // set in the writer ([`write_deleted_curve_cache_fields`]), never
    // cleared
    let edge_word = topo.edge_flags.first().copied().ok_or_else(|| invalid("the figure keeps no curve-cache satellite record: a survey figure's vertices live in its class-739 satellite, and this record keeps no single-edge curve cache"))?;
    let form = DeletedSatelliteForm {
        vertex_flags: topo.edges[0]
            .iter()
            .take(chain.len())
            .enumerate()
            .filter(|(i, _)| *i != index)
            .map(|(_, v)| v.flags | 0x20)
            .collect(),
        surviving: surviving.clone(),
        next_node: topo.next_node,
        next_edge: topo.next_edge,
        outside: (first_face, topo.outside_entries[0], topo.outside_face_flags & !0x8),
        inner: (
            topo.next_face,
            (*surviving.last().unwrap(), 1),
            topo.face_flags[1],
        ),
        next_face: topo.next_face + 1,
    };
    nodes.remove(index);
    bulges.remove(index);
    // write the satellite, then the figure record with its own class bits
    // verbatim and the fresh bbox graphic over the remaining nodes
    let sat_refs: Vec<Ref> = satellite
        .typed_handles()
        .into_iter()
        .map(|(v, k)| Ref(reference_kind(k), v))
        .collect();
    let sat_strings = satellite.decode().strings.clone();
    // Kept to restore the satellite when the figure's write fails, so a
    // refusal writes nothing.
    let satellite_before = doc.objects.get(&display).cloned();
    rewrite_object(
        doc,
        display,
        |w| write_deleted_curve_cache_fields(w, &nodes, &form, edge_word),
        Body {
            refs: sat_refs,
            strings: sat_strings,
        },
    )?;
    let (min_x, min_y, max_x, max_y) = nodes.iter().fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(a, b, c, d), p| (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)),
    );
    let (lo, hi) = nodes
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p.z), b.max(p.z))
        });
    let graphic = bbox_graphic(min_x, min_y, max_x, max_y, lo, hi);
    let written = put_entity(
        doc,
        "AECC_SVFIGURE",
        EntityCommon {
            graphic_data: Some(graphic),
            ..common
        },
        |w| bits(w, &class_bits),
        Body {
            refs: refs
                .into_iter()
                .map(|(v, k)| Ref(reference_kind(k), v))
                .collect(),
            strings,
        },
    );
    if let Err(e) = written {
        if let Some(before) = satellite_before {
            doc.objects.insert(display, before);
        }
        return Err(e);
    }
    Ok(())
}

/// The class-body encoding of a BL: the writer's own table (`10` for 0,
/// the byte form to 255, the long form beyond) — the forms the spliced
/// patches are re-encoded in.
fn bl_bits(value: i32) -> String {
    if value == 0 {
        "10".to_string()
    } else if (1..=255).contains(&value) {
        format!("01{value:08b}")
    } else {
        let mut s = String::from("00");
        s.extend(value.to_le_bytes().iter().map(|b| format!("{b:08b}")));
        s
    }
}

/// The class-body encoding of a BD ([`DwgMergedWriter::write_bit_double`]'s
/// table: `10` for 0.0, `01` for 1.0, the raw double beyond).
fn bd_bits(value: f64) -> String {
    if value == 0.0 {
        "10".to_string()
    } else if value == 1.0 {
        "01".to_string()
    } else {
        let mut s = String::from("00");
        s.extend(value.to_le_bytes().iter().map(|b| format!("{b:08b}")));
        s
    }
}

/// A bounded cursor over a class body's `"0"/"1"` bit string (MSB
/// first): the mechanical reader the point insert walks the carried
/// satellite body with. Every read is width-exact — the splice needs
/// each field's bit site, not only its value.
struct BodyBits<'a> {
    bits: &'a str,
    pos: usize,
}

impl<'a> BodyBits<'a> {
    fn new(bits: &'a str) -> Self {
        Self { bits, pos: 0 }
    }
    fn take(&mut self, n: usize) -> Option<&'a str> {
        let s = self.bits.get(self.pos..self.pos.checked_add(n)?)?;
        self.pos += n;
        Some(s)
    }
    fn skip(&mut self, n: usize) -> Option<()> {
        self.take(n).map(|_| ())
    }
    /// BS in the two-bit-prefixed short form the version word keeps.
    fn short(&mut self) -> Option<i16> {
        match self.take(2)? {
            "00" => {
                let s = self.take(16)?;
                let mut b = [0u8; 2];
                for (item, i) in b.iter_mut().zip(0..2) {
                    *item = u8::from_str_radix(s.get(i * 8..i * 8 + 8)?, 2).ok()?;
                }
                Some(i16::from_le_bytes(b))
            }
            _ => None,
        }
    }
    /// BL at the cursor.
    fn bl(&mut self) -> Option<i32> {
        match self.take(2)? {
            "00" => {
                let s = self.take(32)?;
                let mut b = [0u8; 4];
                for (item, i) in b.iter_mut().zip(0..4) {
                    *item = u8::from_str_radix(s.get(i * 8..i * 8 + 8)?, 2).ok()?;
                }
                Some(i32::from_le_bytes(b))
            }
            "01" => Some(i32::from(u8::from_str_radix(self.take(8)?, 2).ok()?)),
            "10" => Some(0),
            _ => None,
        }
    }
    /// A BL with its bit site: `(offset, width, value)`.
    fn bl_site(&mut self) -> Option<(usize, usize, i32)> {
        let at = self.pos;
        let v = self.bl()?;
        Some((at, self.pos - at, v))
    }
    /// A BD's width (the value is not needed — the splice carries the
    /// stored entries and writes the new one itself).
    fn skip_bd(&mut self) -> Option<()> {
        match self.take(2)? {
            "00" => self.skip(64),
            _ => Some(()),
        }
    }
    /// BD at the cursor, value and all.
    fn bd(&mut self) -> Option<f64> {
        match self.take(2)? {
            "00" => {
                let s = self.take(64)?;
                let mut b = [0u8; 8];
                for (item, i) in b.iter_mut().zip(0..8) {
                    *item = u8::from_str_radix(s.get(i * 8..i * 8 + 8)?, 2).ok()?;
                }
                Some(f64::from_le_bytes(b))
            }
            "01" => Some(1.0),
            _ => Some(0.0),
        }
    }
}

/// One stored-vertex entry's patch sites, with the values the record
/// itself carries: the flags and second-face words the insert re-encodes
/// and the node id that confirms the splice against the id chain.
struct VertSite {
    flags_at: usize,
    flags_w: usize,
    flags: i32,
    node: i32,
    f2_at: usize,
    f2_w: usize,
    f2: i32,
}

/// The carried satellite class body over the stored vertex count `n`,
/// spliced for a new stored vertex `index` at (`x`, `y`): the recorded
/// insert form as a typed bit walk — the head's count words re-encoded
/// same-width, the node-list chain re-pointed at the new node (the
/// predecessor's trailing id), the new node entry (the typed point, the
/// closed tag, the predecessor's old trailing) after it, the edge word's
/// edit mark set, the stored-vertex entry spliced in with the surviving
/// entries' flags and second-face words marked, and the face list's next
/// free id and re-created face's ids — every other bit carried verbatim.
/// Each patch refuses unless its re-encoding keeps the carried width.
#[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
fn splice_insert_satellite_body(
    body: &str,
    n: usize,
    index: usize,
    x: f64,
    y: f64,
) -> Result<String, DxfError> {
    let wrong_form = |detail: &str| {
        invalid(&format!(
            "the figure's curve-cache satellite does not read as the recorded single-edge form the point insert splices: {detail}"
        ))
    };
    let width = |field: &str, old: usize, new: &str| {
        if new.len() != old {
            Err(invalid(&format!(
                "the point insert's {field} re-encoding changes the field's width ({old} carried bits, {} needed): the record is not spliced",
                new.len()
            )))
        } else {
            Ok(())
        }
    };
    let mut c = BodyBits::new(body);
    if c.short() != Some(0x04BE) {
        return Err(wrong_form("the version word"));
    }
    // the container head: the four key words, the constant bits, the
    // empty elevation-point table and element list, the gate
    let keys = [c.bl(), c.bl(), c.bl(), c.bl()];
    if keys != [Some(0), Some(0), Some(0), Some(32)] {
        return Err(wrong_form("the container head"));
    }
    c.skip(7).ok_or_else(|| wrong_form("the container head"))?;
    let head5 = [c.bl(), c.bl(), c.bl(), c.bl(), c.bl()];
    if head5[..4] != [Some(1), Some(0), Some(1), Some(0)]
        || head5[4].map(|v| v as u32) != Some(0x8000_0001)
    {
        return Err(wrong_form("the elevation-point table or container gate"));
    }
    // the node list's head: next free id, count, chain start id
    let (nplus_at, nplus_w, nplus) = c.bl_site().ok_or_else(|| wrong_form("the node list"))?;
    let (n_at, n_w, n_body) = c.bl_site().ok_or_else(|| wrong_form("the node list"))?;
    let start_id = c.bl().ok_or_else(|| wrong_form("the node list"))?;
    if n_body != n as i32 || nplus != n as i32 + 1 {
        return Err(wrong_form("the node list's head disagrees with the decoded cache"));
    }
    let new_id = nplus; // the new node's id: the head's next free id
    // the node entries: BD x, BD y, BD z, the closed tag, the trailing id
    let mut spans = Vec::with_capacity(n);
    let mut trails = Vec::with_capacity(n);
    for _ in 0..n {
        let e0 = c.pos;
        for _ in 0..3 {
            c.skip_bd().ok_or_else(|| wrong_form("the node entries"))?;
        }
        if c.take(3) != Some("010") {
            return Err(wrong_form("the node entries' tag"));
        }
        trails.push(c.bl_site().ok_or_else(|| wrong_form("the node entries"))?);
        spans.push((e0, c.pos));
    }
    let node_end = c.pos;
    // the chain: entry 0 carries the start id, each entry's trailing the
    // next entry's — the walk must visit every id 1..=n once and close
    let mut chain_end_ok = false;
    let mut seen = vec![false; n];
    let mut pred: Option<((usize, usize), usize, usize, i32)> = None; // span, trail at, trail w, value
    let mut id = start_id;
    for (i, &(trail_at, trail_w, trail_v)) in trails.iter().enumerate() {
        let ok_id = id >= 1 && (id as usize) <= n && !seen[id as usize - 1];
        if !ok_id {
            return Err(wrong_form("the node list's id chain"));
        }
        seen[id as usize - 1] = true;
        if id == index as i32 {
            pred = Some((spans[i], trail_at, trail_w, trail_v));
        }
        let last = i + 1 == n;
        chain_end_ok = last == (trail_v == 0);
        id = trail_v;
    }
    if !chain_end_ok || seen.iter().any(|s| !s) {
        return Err(wrong_form("the node list's id chain"));
    }
    let Some((pred_span, pred_at, pred_w, pred_next)) = pred else {
        return Err(wrong_form("the node list's id chain misses the splice point"));
    };
    // the edge: next free id, one occupied slot, its tag and id, the word
    if c.bl() != Some(2) || c.bl() != Some(1) {
        return Err(wrong_form("the edge block"));
    }
    let _slot_tag = c.bl().ok_or_else(|| wrong_form("the edge block"))?;
    let _edge_id = c.bl().ok_or_else(|| wrong_form("the edge block"))?;
    let (word_at, word_w, word) = c.bl_site().ok_or_else(|| wrong_form("the edge block"))?;
    // the stored vertices: count, second head word, kind/flags/node/f1/f2
    let (vcount_at, vcount_w, vcount) = c.bl_site().ok_or_else(|| wrong_form("the stored vertices"))?;
    if vcount != n as i32 {
        return Err(wrong_form("the stored vertices' count disagrees with the decoded cache"));
    }
    let _verts_head = c.bl().ok_or_else(|| wrong_form("the stored vertices"))?;
    let mut vspans = Vec::with_capacity(n);
    let mut vsites: Vec<VertSite> = Vec::with_capacity(n);
    for _ in 0..n {
        let e0 = c.pos;
        if c.bl() != Some(0) {
            return Err(wrong_form("a curved stored vertex"));
        }
        let (flags_at, flags_w, flags) =
            c.bl_site().ok_or_else(|| wrong_form("the stored vertices"))?;
        let node = c.bl().ok_or_else(|| wrong_form("the stored vertices"))?;
        let _f1 = c.bl().ok_or_else(|| wrong_form("the stored vertices"))?;
        let (f2_at, f2_w, f2) = c.bl_site().ok_or_else(|| wrong_form("the stored vertices"))?;
        vspans.push((e0, c.pos));
        vsites.push(VertSite { flags_at, flags_w, flags, node, f2_at, f2_w, f2 });
    }
    let verts_end = c.pos;
    // the marks: the recorded pre-edit flags (the read mark and the
    // point's own 2, the follow mark 0x10 on the mid entries / the
    // record's own 0x400-and-follow form on the last), the second-face
    // word 2
    for (i, v) in vsites.iter().enumerate() {
        let expect = if i + 1 == n { 0x802 } else { 0x812 };
        if v.flags != expect {
            let flags = v.flags;
            return Err(wrong_form(&format!(
                "the stored vertices' flags word {flags:#x} (the recorded pre-edit form is {expect:#x}; a satellite of another edit state is not spliced)"
            )));
        }
        if v.f2 != 2 {
            return Err(wrong_form("the stored vertices' second-face word"));
        }
    }
    // the ids the splice re-points are the record's own, never derived:
    // the stored vertices must name distinct nodes, the entry at
    // `index - 1` must name the chain predecessor the walk found and the
    // entry at `index` that predecessor's own trailing successor — a
    // satellite whose ids do not confirm the chain (a post-delete
    // satellite's holed ids among them) is refused by name
    let mut named = vec![false; n];
    for v in &vsites {
        let ok = v.node >= 1 && (v.node as usize) <= n && !named[v.node as usize - 1];
        if !ok {
            return Err(wrong_form("the stored vertices' node ids"));
        }
        named[v.node as usize - 1] = true;
    }
    if vsites[index - 1].node != index as i32
        || (index < n && vsites[index].node != pred_next)
    {
        return Err(wrong_form(
            "the stored vertices' node ids disagree with the id chain at the splice point",
        ));
    }
    // the edge's elevation-point keys and the three closing lists
    for _ in 0..4 {
        c.bl().ok_or_else(|| wrong_form("the elevation-point keys"))?;
    }
    // the faces: next free id, count, two six-word faces
    let (ffree_at, ffree_w, ffree) = c.bl_site().ok_or_else(|| wrong_form("the faces"))?;
    if c.bl() != Some(2) {
        return Err(wrong_form("the faces' count"));
    }
    let mut face0_flags = None;
    let mut face1_ids: Option<(usize, usize, usize, usize)> = None;
    for face in 0..2 {
        for word_i in 0..6 {
            let (at, w, v) = c.bl_site().ok_or_else(|| wrong_form("the faces"))?;
            if face == 0 && word_i == 2 {
                face0_flags = Some((at, w, v));
            }
            if face == 1 && word_i == 0 {
                if v != 2 {
                    return Err(wrong_form("the re-created face's first id word"));
                }
                face1_ids = Some((at, w, 0, 0));
            }
            if face == 1 && word_i == 1 {
                if v != 2 {
                    return Err(wrong_form("the re-created face's second id word"));
                }
                face1_ids = face1_ids.map(|(at0, w0, _, _)| (at0, w0, at, w));
            }
        }
    }
    let Some((f0_at, f0_w, f0_v)) = face0_flags else {
        return Err(wrong_form("the faces"));
    };
    if f0_v != 0xE {
        return Err(wrong_form("the first face's flags word"));
    }
    let Some((id0_at, id0_w, id1_at, id1_w)) = face1_ids else {
        return Err(wrong_form("the faces"));
    };
    // qualification complete — assemble the spliced body
    let mut out = String::with_capacity(body.len() + 168);
    // the head through the node list's re-encoded count words
    out.push_str(&body[..nplus_at]);
    let enc = bl_bits(nplus + 1);
    width("node-list next-free id", nplus_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[nplus_at + nplus_w..n_at]);
    let enc = bl_bits(n as i32 + 1);
    width("node-list count", n_w, &enc)?;
    out.push_str(&enc);
    // the carried head tail (the chain start id), the entries before the
    // predecessor, the predecessor with its trailing re-pointed at the
    // new node, the new node entry (the typed point, the closed tag, the
    // predecessor's old trailing verbatim), the surviving entries
    out.push_str(&body[n_at + n_w..pred_span.0]);
    out.push_str(&body[pred_span.0..pred_at]);
    let enc = bl_bits(new_id);
    width("node-list predecessor's trailing id", pred_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&bd_bits(x));
    out.push_str(&bd_bits(y));
    out.push_str(&bd_bits(0.0));
    out.push_str("010");
    // the new node takes the predecessor's old trailing (the id that
    // followed it), carried verbatim
    out.push_str(&body[pred_at..pred_at + pred_w]);
    out.push_str(&body[pred_span.1..node_end]);
    // the edge block with the edit mark set in the record's own word
    out.push_str(&body[node_end..word_at]);
    let enc = bl_bits(word | EDGE_WORD_ELEVATED);
    width("edge word", word_w, &enc)?;
    out.push_str(&enc);
    // the stored vertices' re-encoded count, the entries with their marks
    // (mid 0x832, the record's last 0x822), the new entry at `index`
    out.push_str(&body[word_at + word_w..vcount_at]);
    let enc = bl_bits(n as i32 + 1);
    width("stored-vertex count", vcount_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[vcount_at + vcount_w..vspans[0].0]);
    for (i, &(e0, e1)) in vspans.iter().enumerate() {
        if i == index {
            out.push_str(&bl_bits(0));
            out.push_str(&bl_bits(0x832));
            out.push_str(&bl_bits(new_id));
            out.push_str(&bl_bits(1));
            out.push_str(&bl_bits(3));
        }
        let v = &vsites[i];
        out.push_str(&body[e0..v.flags_at]);
        let enc = bl_bits(if i + 1 == n { 0x822 } else { 0x832 });
        width("stored-vertex flags", v.flags_w, &enc)?;
        out.push_str(&enc);
        out.push_str(&body[v.flags_at + v.flags_w..v.f2_at]);
        let enc = bl_bits(3);
        width("stored-vertex second-face word", v.f2_w, &enc)?;
        out.push_str(&enc);
        out.push_str(&body[v.f2_at + v.f2_w..e1]);
    }
    // the carried closing lists, the faces' next free id, the first
    // face's flags word (0xE → 0x6), the re-created face's two id words
    // (2 → the next free id), the tail
    out.push_str(&body[verts_end..ffree_at]);
    let enc = bl_bits(ffree + 1);
    width("face list's next free id", ffree_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[ffree_at + ffree_w..f0_at]);
    let enc = bl_bits(0x6);
    width("the first face's flags word", f0_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[f0_at + f0_w..id0_at]);
    // the re-created face takes the face list's carried next free id
    // (the id before the count's bump)
    let enc = bl_bits(ffree);
    width("the re-created face's first id", id0_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[id0_at + id0_w..id1_at]);
    let enc = bl_bits(ffree);
    width("the re-created face's second id", id1_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[id1_at + id1_w..]);
    Ok(out)
}

/// Inserts a new planar vertex (`x`, `y`) into an existing straight 2D
/// survey figure `figure` at stored position `index` — between the
/// stored vertices `index - 1` and `index`, the application's
/// `InsertPIPoint` Traverse-Editor edit (the closing repeat of a closed
/// figure's first vertex is not a vertex, and `index` 0 — before the
/// first vertex — is refused with the head bookkeeping: the capture pins
/// no insert there).
///
/// The edit lives in the figure's curve-cache satellite (the class-739
/// record the figure's two display-style slots point at, resolved the
/// way [`set_survey_figure_elevation`] resolves it). The satellite is
/// spliced as its own carried bits: the recorded insert re-points the
/// node list's chain at the new node, splices the node entry (the typed
/// point in the writer's own BD form) and the stored-vertex entry (flags
/// `0x832`, the second-face word 3) in at `index`, marks the surviving
/// entries (mid flags `0x812` → `0x832`, the record's last `0x802` →
/// `0x822`), sets the edge word's edit mark `0x800` and re-creates the
/// bounded face under the next id — every other bit, the references (the
/// site-face slot before the kept one cleared, the recorded edit's churn
/// apart) and the texts carried.
///
/// The ids are the record's own, never derived: the new node's id is the
/// node-list head's next-free id as the record carries it, the splice
/// point is located in the id chain the record itself keeps (its start
/// id and trailing ids), and the chain must confirm against the stored
/// vertices — the entry at `index - 1` names the chain's predecessor id,
/// the entry at `index` its old successor, every entry a distinct node.
/// A satellite whose ids the chain does not confirm — a post-delete
/// satellite's holed ids among them (the #1163 lesson's rule) — is
/// refused by name; so is one whose flags or second-face words are the
/// edited form's (a second insert on an edited satellite is not
/// recorded). The all-or-nothing rule covers the whole edit: the body is
/// walked, every patch width-checked and the whole new body built before
/// the one record is written, and that record (`rewrite_object`) is
/// re-encoded in full before the drawing is touched — a failure anywhere
/// leaves every bit as it was.
///
/// Not re-laid by this writer: the application's Traverse-Editor insert
/// also re-encodes the tail of the figure record's per-figure block (the
/// application-owned context the module documentation names — the one
/// figure-record delta the capture pair shows, 37 moving bits confined
/// to class-stream bits [373,436)). That stamp is not a function of the
/// typed input: the delete and elevation edit routes leave the record
/// untouched, a single before/after pair does not determine the
/// re-encoding, and no second insert capture exists to compare stamps
/// against — so the writer leaves the figure record (whose traverse
/// cache the insert also leaves stale, and whose bbox graphic an
/// inside-the-box insert does not move) as the record keeps it and
/// states the residue here rather than inventing it. Named refusals: a
/// figure record of another form (not the straight 2D form this crate
/// writes); no curve-cache satellite, or a satellite the display-style
/// slots do not point at; a curved figure (the arc write route is the
/// recorded save-drop wall); a satellite of another edit state (flags or
/// second-face words the recorded pre-edit form does not keep); `index`
/// 0 or past the last vertex; a figure of fewer than two vertices;
/// non-finite coordinates; a field whose re-encoding would change its
/// carried bit width.
pub fn insert_survey_figure_point(
    doc: &mut CadDocument,
    figure: Handle,
    index: usize,
    x: f64,
    y: f64,
) -> Result<(), DxfError> {
    if !x.is_finite() || !y.is_finite() {
        return Err(invalid("a survey figure vertex position must be finite"));
    }
    let Some(EntityType::Extended(xe)) = doc.get_entity(figure) else {
        return Err(invalid("survey figure not found"));
    };
    let ExtendedEntityData::Civil(a) = &xe.data else {
        return Err(invalid("survey figure not found"));
    };
    if a.dxf_name != "AECC_SVFIGURE" {
        return Err(invalid("survey figure not found"));
    }
    let Some((data, start, end)) = record_stream(a) else {
        return Err(invalid("the survey figure's record cannot be read"));
    };
    if !is_straight_2d(data, start, end) {
        return Err(invalid(
            "the figure's record is not the straight 2D form this crate writes: only a straight 2D survey figure is rewritten",
        ));
    }
    let refs: Vec<(u64, u8)> = a.typed_handles();
    // the recorded association: the figure's two display-style slots name
    // its class-739 satellite, whose first reference names the figure
    let display = match (refs.get(1), refs.get(2)) {
        (Some(p), Some(q)) if p == q && p.1 == 5 => Handle::new(p.0),
        _ => {
            return Err(invalid(
                "the figure's display-style slots do not point at a class-739 satellite (the recorded association): the pair is not rewritten",
            ))
        }
    };
    let Some(satellite) = object(doc, display).filter(|s| s.dxf_name == "AECC_FEATURE_STYLE")
    else {
        return Err(invalid(
            "the figure keeps no curve-cache satellite record: a survey figure's vertices live in its class-739 satellite, and this record is not one",
        ));
    };
    let satellite = satellite.clone();
    let Some(cache) = satellite.svfigure_curve_cache() else {
        return Err(invalid(
            "the figure keeps no curve-cache satellite record: a survey figure's vertices live in its class-739 satellite, and this record keeps no single-edge curve cache",
        ));
    };
    if cache.figure != figure.value() {
        return Err(invalid(
            "the figure's display-style slots do not point at its curve-cache satellite (the recorded association): the pair is not rewritten",
        ));
    }
    if cache.bulges.iter().any(|b| *b != 0.0) {
        return Err(invalid(
            "a curved survey figure is not rewritten: the arc's application-side write route is a recorded wall (the application's own save drops written curves)",
        ));
    }
    // the stored nodes: the reader appends the closing copy of a closed
    // edge's first vertex — it is not a vertex of the figure
    let closed = cache.vertices.len() >= 2 && cache.vertices.last() == cache.vertices.first();
    let n = cache.vertices.len() - usize::from(closed);
    if n < 2 {
        return Err(invalid(&format!(
            "inserting into a figure of {n} vertices: no survey-figure record this crate reads holds fewer than two"
        )));
    }
    if index == 0 {
        return Err(invalid(
            "inserting before the first vertex (index 0) is not written: the node-list head the splice would have to re-chain is part of the bookkeeping the capture does not pin",
        ));
    }
    if index >= n {
        return Err(invalid(&format!(
            "vertex index {index} is out of range: the figure has {n} vertices and the new point must go between the first and the last (the closing repeat of the first vertex is not one; appending at the terminator is not written)"
        )));
    }
    // qualification complete — splice the carried satellite body, the
    // figure record untouched (the named stamp residue)
    let (sat_data, sat_start, sat_end) = satellite
        .main_stream()
        .ok_or_else(|| invalid("the curve-cache satellite's record cannot be read"))?;
    let body: String = (sat_start..sat_end)
        .map(|i| if sat_data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' })
        .collect();
    let new_body = splice_insert_satellite_body(&body, n, index, x, y)?;
    let mut sat_refs: Vec<Ref> = satellite
        .typed_handles()
        .into_iter()
        .map(|(v, k)| Ref(reference_kind(k), v))
        .collect();
    if sat_refs.len() < 5 {
        return Err(invalid(
            "the curve-cache satellite's handle stream is shorter than the recorded form: the record is not spliced",
        ));
    }
    sat_refs[4] = Ref(DwgReferenceType::SoftPointer, 0);
    let sat_strings = satellite.decode().strings.clone();
    // the carried body opens with the record's version word (the 18 bits
    // [`BodyBits::short`] reads); [`rewrite_object`] writes that word
    // itself, so the splice's fields start behind it
    #[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
    let fields = &new_body[18..];
    rewrite_object(doc, display, |w| bits(w, fields), Body {
        refs: sat_refs,
        strings: sat_strings,
    })?;
    Ok(())
}


/// One node entry's coordinate sites: where the move patches the `BD x`
/// and `BD y` inside the carried entry.
struct NodeCoordSites {
    x_at: usize,
    x_w: usize,
    x0: f64,
    y_at: usize,
    y_w: usize,
    y0: f64,
}

/// The carried satellite class body over the stored vertex count `n`,
/// spliced for a planar move of the stored vertex at position `sat_index`
/// to (`x`, `y`): the recorded grip-edit form — the moved node's `BD x`/
/// `BD y` re-encoded in place (same-width enforced; the recorded entry
/// keeps full doubles), the edge word's edit mark set, the surviving
/// vertices re-marked and the faces re-created exactly as the point
/// insert marks them, counts and chain carried. The moved node is the
/// one the record's own ids name: the stored vertex entry at `sat_index`
/// is read for its node id, the chain is walked for the entry carrying
/// that id, and that entry's carried coordinates must be the stored
/// vertex's own before the patch — a record whose ids, chain and
/// coordinates do not agree is refused by name.
#[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
fn splice_move_satellite_body(
    body: &str,
    nodes: &[Vector3],
    sat_index: usize,
    x: f64,
    y: f64,
) -> Result<String, DxfError> {
    let n = nodes.len();
    let wrong_form = |detail: &str| {
        invalid(&format!(
            "the figure's curve-cache satellite does not read as the recorded single-edge form the vertex move splices: {detail}"
        ))
    };
    let width = |field: &str, old: usize, new: &str| {
        if new.len() != old {
            Err(invalid(&format!(
                "the vertex move's {field} re-encoding changes the field's width ({old} carried bits, {} needed): the record is not spliced",
                new.len()
            )))
        } else {
            Ok(())
        }
    };
    let mut c = BodyBits::new(body);
    if c.short() != Some(0x04BE) {
        return Err(wrong_form("the version word"));
    }
    let keys = [c.bl(), c.bl(), c.bl(), c.bl()];
    if keys != [Some(0), Some(0), Some(0), Some(32)] {
        return Err(wrong_form("the container head"));
    }
    c.skip(7).ok_or_else(|| wrong_form("the container head"))?;
    let head5 = [c.bl(), c.bl(), c.bl(), c.bl(), c.bl()];
    if head5[..4] != [Some(1), Some(0), Some(1), Some(0)]
        || head5[4].map(|v| v as u32) != Some(0x8000_0001)
    {
        return Err(wrong_form("the elevation-point table or container gate"));
    }
    let (_nplus_at, _nplus_w, nplus) = c.bl_site().ok_or_else(|| wrong_form("the node list"))?;
    let (_n_at, _n_w, n_body) = c.bl_site().ok_or_else(|| wrong_form("the node list"))?;
    let start_id = c.bl().ok_or_else(|| wrong_form("the node list"))?;
    if n_body != n as i32 || nplus != n as i32 + 1 {
        return Err(wrong_form("the node list's head disagrees with the decoded cache"));
    }
    // the node entries, each with its coordinate sites
    let mut node_spans = Vec::with_capacity(n);
    let mut coords = Vec::with_capacity(n);
    let mut trails = Vec::with_capacity(n);
    for _ in 0..n {
        let e0 = c.pos;
        let (x_at, x_w, x0) = {
            let at = c.pos;
            let v = c.bd().ok_or_else(|| wrong_form("the node entries"))?;
            (at, c.pos - at, v)
        };
        let (y_at, y_w, y0) = {
            let at = c.pos;
            let v = c.bd().ok_or_else(|| wrong_form("the node entries"))?;
            (at, c.pos - at, v)
        };
        c.skip_bd().ok_or_else(|| wrong_form("the node entries"))?;
        if c.take(3) != Some("010") {
            return Err(wrong_form("the node entries' tag"));
        }
        trails.push(c.bl_site().ok_or_else(|| wrong_form("the node entries"))?);
        node_spans.push((e0, c.pos));
        coords.push(NodeCoordSites { x_at, x_w, x0, y_at, y_w, y0 });
    }
    // the chain: the entries in id order; the moved node's id is the
    // stored vertex entry's own — read below, matched here
    let mut chain_end_ok = false;
    let mut seen = vec![false; n];
    let mut id_of_entry = vec![0i32; n];
    let mut id = start_id;
    for (i, &(_, _, trail_v)) in trails.iter().enumerate() {
        let ok_id = id >= 1 && (id as usize) <= n && !seen[id as usize - 1];
        if !ok_id {
            return Err(wrong_form("the node list's id chain"));
        }
        seen[id as usize - 1] = true;
        id_of_entry[i] = id;
        let last = i + 1 == n;
        chain_end_ok = last == (trail_v == 0);
        id = trail_v;
    }
    if !chain_end_ok || seen.iter().any(|s| !s) {
        return Err(wrong_form("the node list's id chain"));
    }
    // the edge block
    if c.bl() != Some(2) || c.bl() != Some(1) {
        return Err(wrong_form("the edge block"));
    }
    let _slot_tag = c.bl().ok_or_else(|| wrong_form("the edge block"))?;
    let _edge_id = c.bl().ok_or_else(|| wrong_form("the edge block"))?;
    let (word_at, word_w, word) = c.bl_site().ok_or_else(|| wrong_form("the edge block"))?;
    // the stored vertices
    let (_vc_at, _vc_w, vcount) = c.bl_site().ok_or_else(|| wrong_form("the stored vertices"))?;
    if vcount != n as i32 {
        return Err(wrong_form("the stored vertices' count disagrees with the decoded cache"));
    }
    let _verts_head = c.bl().ok_or_else(|| wrong_form("the stored vertices"))?;
    let mut vspans = Vec::with_capacity(n);
    let mut vsites: Vec<VertSite> = Vec::with_capacity(n);
    for _ in 0..n {
        let e0 = c.pos;
        if c.bl() != Some(0) {
            return Err(wrong_form("a curved stored vertex"));
        }
        let (flags_at, flags_w, flags) =
            c.bl_site().ok_or_else(|| wrong_form("the stored vertices"))?;
        let node = c.bl().ok_or_else(|| wrong_form("the stored vertices"))?;
        let _f1 = c.bl().ok_or_else(|| wrong_form("the stored vertices"))?;
        let (f2_at, f2_w, f2) = c.bl_site().ok_or_else(|| wrong_form("the stored vertices"))?;
        vspans.push((e0, c.pos));
        vsites.push(VertSite { flags_at, flags_w, flags, node, f2_at, f2_w, f2 });
    }
    let verts_end = c.pos;
    for (i, v) in vsites.iter().enumerate() {
        let expect = if i + 1 == n { 0x802 } else { 0x812 };
        if v.flags != expect {
            let flags = v.flags;
            return Err(wrong_form(&format!(
                "the stored vertices' flags word {flags:#x} (the recorded pre-edit form is {expect:#x}; a satellite of another edit state is not spliced)"
            )));
        }
        if v.f2 != 2 {
            return Err(wrong_form("the stored vertices' second-face word"));
        }
    }
    // the ids: the stored vertices name distinct nodes, and the moved
    // entry's node id picks the chain entry the move patches
    let mut named = vec![false; n];
    for v in &vsites {
        let ok = v.node >= 1 && (v.node as usize) <= n && !named[v.node as usize - 1];
        if !ok {
            return Err(wrong_form("the stored vertices' node ids"));
        }
        named[v.node as usize - 1] = true;
    }
    // the moved entry: the chain entry carrying the stored vertex's own
    // node id — the id read from the record, the chain the record keeps,
    // and the entry's carried coordinates confirmed against the stored
    // vertex before anything is patched
    let moved_id = vsites[sat_index].node;
    let moved_entry = (0..n)
        .find(|&i| {
            id_of_entry[i] == moved_id
                && (coords[i].x0 - nodes[sat_index].x).abs() < 1e-6
                && (coords[i].y0 - nodes[sat_index].y).abs() < 1e-6
        })
        .ok_or_else(|| {
            wrong_form(
                "the moved stored vertex's node id is not in the node list's chain at its coordinates",
            )
        })?;
    // the edge's elevation-point keys and the three closing lists
    for _ in 0..4 {
        c.bl().ok_or_else(|| wrong_form("the elevation-point keys"))?;
    }
    let (ffree_at, ffree_w, ffree) = c.bl_site().ok_or_else(|| wrong_form("the faces"))?;
    if c.bl() != Some(2) {
        return Err(wrong_form("the faces' count"));
    }
    let mut face0_flags = None;
    let mut face1_ids: Option<(usize, usize, usize, usize)> = None;
    for face in 0..2 {
        for word_i in 0..6 {
            let (at, w, v) = c.bl_site().ok_or_else(|| wrong_form("the faces"))?;
            if face == 0 && word_i == 2 {
                face0_flags = Some((at, w, v));
            }
            if face == 1 && word_i == 0 {
                if v != 2 {
                    return Err(wrong_form("the re-created face's first id word"));
                }
                face1_ids = Some((at, w, 0, 0));
            }
            if face == 1 && word_i == 1 {
                if v != 2 {
                    return Err(wrong_form("the re-created face's second id word"));
                }
                face1_ids = face1_ids.map(|(at0, w0, _, _)| (at0, w0, at, w));
            }
        }
    }
    let Some((f0_at, f0_w, f0_v)) = face0_flags else {
        return Err(wrong_form("the faces"));
    };
    if f0_v != 0xE {
        return Err(wrong_form("the first face's flags word"));
    }
    let Some((id0_at, id0_w, id1_at, id1_w)) = face1_ids else {
        return Err(wrong_form("the faces"));
    };
    // qualification complete — assemble the spliced body
    let mut out = String::with_capacity(body.len() + 8);
    out.push_str(&body[..node_spans[moved_entry].0]);
    let moved = &coords[moved_entry];
    let entry_start = node_spans[moved_entry].0;
    out.push_str(&body[entry_start..moved.x_at]);
    let enc = bd_bits(x);
    width("moved node's x", moved.x_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[moved.x_at + moved.x_w..moved.y_at]);
    let enc = bd_bits(y);
    width("moved node's y", moved.y_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[moved.y_at + moved.y_w..node_spans[moved_entry].1]);
    out.push_str(&body[node_spans[moved_entry].1..word_at]);
    let enc = bl_bits(word | EDGE_WORD_ELEVATED);
    width("edge word", word_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[word_at + word_w..vspans[0].0]);
    for (i, &(e0, e1)) in vspans.iter().enumerate() {
        let v = &vsites[i];
        out.push_str(&body[e0..v.flags_at]);
        let enc = bl_bits(if i + 1 == n { 0x822 } else { 0x832 });
        width("stored-vertex flags", v.flags_w, &enc)?;
        out.push_str(&enc);
        out.push_str(&body[v.flags_at + v.flags_w..v.f2_at]);
        let enc = bl_bits(3);
        width("stored-vertex second-face word", v.f2_w, &enc)?;
        out.push_str(&enc);
        out.push_str(&body[v.f2_at + v.f2_w..e1]);
    }
    out.push_str(&body[verts_end..ffree_at]);
    let enc = bl_bits(ffree + 1);
    width("face list's next free id", ffree_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[ffree_at + ffree_w..f0_at]);
    let enc = bl_bits(0x6);
    width("the first face's flags word", f0_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[f0_at + f0_w..id0_at]);
    let enc = bl_bits(ffree);
    width("the re-created face's first id", id0_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[id0_at + id0_w..id1_at]);
    let enc = bl_bits(ffree);
    width("the re-created face's second id", id1_w, &enc)?;
    out.push_str(&enc);
    out.push_str(&body[id1_at + id1_w..]);
    Ok(out)
}

/// The figure record's class stream with its traverse entries rebuilt
/// over `values` (the satellite's node values in the figure's read
/// order, the closure repeat last — the application's grip edit re-syncs
/// the stale cache to the satellite exactly): the head, context, the
/// straight form's `0x18` tail and the count word carried, every entry
/// `BD x, BD y, BD z`, the frame trailer carried and structurally
/// confirmed. The carried traverse must track the satellite's vertex
/// order within the shared solved-point tolerance (the record's own
/// values sit a few ulps off the satellite's doubles — the cache is the
/// application's display cache); a traverse of another order is refused.
#[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
fn figure_traverse_body(class_bits: &str, values: &[(f64, f64, f64)]) -> Result<String, DxfError> {
    let wrong_form = |detail: &str| {
        invalid(&format!(
            "the survey figure's record does not read as the straight 2D traverse the vertex move re-syncs: {detail}"
        ))
    };
    let mut c = BodyBits::new(class_bits);
    // the straight 2D frame: head to bit 436, the eight `0x18` bytes and
    // the single 0 bit, then the count word (the anchors
    // [`is_straight_2d`] qualifies the record by)
    c.skip(436).ok_or_else(|| wrong_form("the head"))?;
    for _ in 0..8 {
        if c.take(8) != Some("00011000") {
            return Err(wrong_form("the head's tail run"));
        }
    }
    if c.take(1) != Some("0") {
        return Err(wrong_form("the head's tail run"));
    }
    let count = c.bl().ok_or_else(|| wrong_form("the count word"))?;
    if count != values.len() as i32 {
        return Err(wrong_form("the count word disagrees with the moved traverse"));
    }
    let entries_start = c.pos;
    for _ in 0..count {
        for _ in 0..3 {
            c.skip_bd().ok_or_else(|| wrong_form("the traverse entries"))?;
        }
    }
    let entries_end = c.pos;
    if class_bits[entries_end..] != *TRAILER {
        return Err(wrong_form("the frame trailer"));
    }
    let mut out = String::with_capacity(class_bits.len());
    out.push_str(&class_bits[..entries_start]);
    for (x, y, z) in values {
        out.push_str(&bd_bits(*x));
        out.push_str(&bd_bits(*y));
        out.push_str(&bd_bits(*z));
    }
    out.push_str(&class_bits[entries_end..]);
    Ok(out)
}

/// Moves the planar position of one vertex of an existing straight 2D
/// survey figure `figure` to (`x`, `y`) — vertex `index` in the figure's
/// read order (the application's grip edit: the dragged vertex; the
/// closing repeat of a closed figure's first vertex is not a vertex).
///
/// Both records the edit lives in are rewritten. The curve-cache
/// satellite (the class-739 record the display-style slots point at)
/// carries the moved node — its `BD x`/`BD y` re-encoded in place, the
/// edge word's edit mark `0x800` set, the surviving vertices re-marked
/// (mid `0x812` → `0x832`, the record's last `0x802` → `0x822`, second-
/// face words 2 → 3), the faces re-created (next free id bumped, the
/// first face's flags `0xE` → `0x6`, the bounded face under the carried
/// free id) and the site-face slot before the kept one cleared — the
/// marks identical to the point insert's recorded edit; the figure
/// record's traverse cache is re-synced to the satellite's node values
/// (the application's own after-edit form: every entry re-encoded, the
/// carried cache's few-ulp-off display values replaced), the head,
/// context, count word and trailer carried — on this edit route the
/// application moves no per-figure stamp, and the moved-inside-the-box
/// capture leaves the graphic unchanged, so the writer re-computes the
/// graphic from the moved nodes' bbox by the flat rule this crate's
/// create writer reproduces bit for bit.
///
/// The ids are the record's own, never derived: the moved node is the
/// one the stored-vertex entry at the mapped satellite position names,
/// found in the id chain the record keeps, with the distinct-node and
/// chain confirmations of [`insert_survey_figure_point`]. The all-or-
/// nothing rule includes a failure after the first write: the satellite
/// is written first and restored to its own bits if the figure record's
/// write fails. Named refusals: a figure record of another form (not the
/// straight 2D form this crate writes); no curve-cache satellite, or a
/// satellite the display-style slots do not point at; a curved figure
/// (the recorded save-drop wall); a satellite of another edit state;
/// a traverse cache that does not track the satellite's vertex order;
/// an index past the last vertex; non-finite coordinates; a field whose
/// re-encoding would change its carried bit width.
#[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
pub fn move_survey_figure_vertex(
    doc: &mut CadDocument,
    figure: Handle,
    index: usize,
    x: f64,
    y: f64,
) -> Result<(), DxfError> {
    if !x.is_finite() || !y.is_finite() {
        return Err(invalid("a survey figure vertex position must be finite"));
    }
    let Some(EntityType::Extended(xe)) = doc.get_entity(figure) else {
        return Err(invalid("survey figure not found"));
    };
    let ExtendedEntityData::Civil(a) = &xe.data else {
        return Err(invalid("survey figure not found"));
    };
    if a.dxf_name != "AECC_SVFIGURE" {
        return Err(invalid("survey figure not found"));
    }
    let Some((data, start, end)) = record_stream(a) else {
        return Err(invalid("the survey figure's record cannot be read"));
    };
    if !is_straight_2d(data, start, end) {
        return Err(invalid(
            "the figure's record is not the straight 2D form this crate writes: only a straight 2D survey figure is rewritten",
        ));
    }
    let class_bits = {
        let all = bit_string(data);
        all[start..end].to_string()
    };
    // the figure's own traverse read: the read order the typed `index`
    // names, closure repeat last — the record's real values that must
    // confirm the satellite mapping below
    let traverse = a
        .survey_figure_geometry()
        .ok_or_else(|| invalid("the figure's traverse cache cannot be read"))?
        .vertices;
    let refs: Vec<(u64, u8)> = a.typed_handles();
    let strings: Vec<String> = a.decode().strings.clone();
    let common = xe.common.clone();
    // the recorded association: the figure's two display-style slots name
    // its class-739 satellite, whose first reference names the figure
    let display = match (refs.get(1), refs.get(2)) {
        (Some(p), Some(q)) if p == q && p.1 == 5 => Handle::new(p.0),
        _ => {
            return Err(invalid(
                "the figure's display-style slots do not point at a class-739 satellite (the recorded association): the pair is not rewritten",
            ))
        }
    };
    let Some(satellite) = object(doc, display).filter(|s| s.dxf_name == "AECC_FEATURE_STYLE")
    else {
        return Err(invalid(
            "the figure keeps no curve-cache satellite record: a survey figure's vertices live in its class-739 satellite, and this record is not one",
        ));
    };
    let satellite = satellite.clone();
    let Some(cache) = satellite.svfigure_curve_cache() else {
        return Err(invalid(
            "the figure keeps no curve-cache satellite record: a survey figure's vertices live in its class-739 satellite, and this record keeps no single-edge curve cache",
        ));
    };
    if cache.figure != figure.value() {
        return Err(invalid(
            "the figure's display-style slots do not point at its curve-cache satellite (the recorded association): the pair is not rewritten",
        ));
    }
    if cache.bulges.iter().any(|b| *b != 0.0) {
        return Err(invalid(
            "a curved survey figure is not rewritten: the arc's application-side write route is a recorded wall (the application's own save drops written curves)",
        ));
    }
    // the stored nodes: the reader appends the closing copy of a closed
    // edge's first vertex — it is not a vertex of the figure
    let closed = cache.vertices.len() >= 2 && cache.vertices.last() == cache.vertices.first();
    let mut nodes = cache.vertices.clone();
    if closed {
        nodes.pop();
    }
    let n = nodes.len();
    if n < 2 {
        return Err(invalid(&format!(
            "moving a vertex of a figure of {n} vertices: no survey-figure record this crate reads holds fewer than two"
        )));
    }
    if index >= n {
        return Err(invalid(&format!(
            "vertex index {index} is out of range: the figure has {n} vertices (the closing repeat of the first vertex is not one)"
        )));
    }
    // the mapping of the figure's read order onto the satellite's stored
    // order is the record's own (the capture's traverse runs one past the
    // satellite's chain; a create-form figure's runs level with it), so
    // every traverse entry must match exactly one satellite node within
    // the shared solved-point tolerance — that match, read from the
    // record's own values, is what the move follows
    let order = |e: &str| {
        invalid(&format!(
            "the figure's traverse cache does not track the satellite's vertex order ({e}): the pair is not rewritten"
        ))
    };
    if traverse.len() != n + 1 {
        return Err(order("the closure repeat missing"));
    }
    let mut match_of: Vec<usize> = Vec::with_capacity(n);
    for t in traverse.iter().take(n) {
        let Some(j) = (0..n)
            .find(|&j| (t.x - nodes[j].x).abs() < 1e-6 && (t.y - nodes[j].y).abs() < 1e-6)
        else {
            return Err(order("an entry off every satellite node"));
        };
        if match_of.contains(&j) {
            return Err(order("two entries on one satellite node"));
        }
        match_of.push(j);
    }
    if (traverse[n].x - traverse[0].x).abs() >= 1e-6
        || (traverse[n].y - traverse[0].y).abs() >= 1e-6
    {
        return Err(order("the closure repeat off the first vertex"));
    }
    let sat_index = match_of[index];
    // qualification complete — splice the satellite, re-sync the figure's
    // traverse, recompute the graphic
    let (sat_data, sat_start, sat_end) = satellite
        .main_stream()
        .ok_or_else(|| invalid("the curve-cache satellite's record cannot be read"))?;
    let body: String = (sat_start..sat_end)
        .map(|i| if sat_data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' })
        .collect();
    let new_body = splice_move_satellite_body(&body, &nodes, sat_index, x, y)?;
    nodes[sat_index].x = x;
    nodes[sat_index].y = y;
    // the traverse in the figure's read order: the satellite's node
    // values at the record's own match, the closure repeat last
    let mut values: Vec<(f64, f64, f64)> = (0..n)
        .map(|i| {
            let p = &nodes[match_of[i]];
            (p.x, p.y, p.z)
        })
        .collect();
    values.push(values[0]);
    let new_class = figure_traverse_body(&class_bits, &values)?;
    let mut sat_refs: Vec<Ref> = satellite
        .typed_handles()
        .into_iter()
        .map(|(v, k)| Ref(reference_kind(k), v))
        .collect();
    if sat_refs.len() < 5 {
        return Err(invalid(
            "the curve-cache satellite's handle stream is shorter than the recorded form: the record is not spliced",
        ));
    }
    let sat_refs_restored = sat_refs.clone();
    sat_refs[4] = Ref(DwgReferenceType::SoftPointer, 0);
    let sat_strings = satellite.decode().strings.clone();
    // the splice's fields start behind the version word `rewrite_object`
    // writes itself (see [`insert_survey_figure_point`])
    let sat_fields = &new_body[18..];
    rewrite_object(doc, display, |w| bits(w, sat_fields), Body {
        refs: sat_refs,
        strings: sat_strings,
    })?;
    let (min_x, min_y, max_x, max_y) = nodes.iter().fold(
        (
            f64::INFINITY,
            f64::INFINITY,
            f64::NEG_INFINITY,
            f64::NEG_INFINITY,
        ),
        |(a, b, c, d), p| (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)),
    );
    let (lo, hi) = nodes
        .iter()
        .fold((f64::INFINITY, f64::NEG_INFINITY), |(a, b), p| {
            (a.min(p.z), b.max(p.z))
        });
    let graphic = bbox_graphic(min_x, min_y, max_x, max_y, lo, hi);
    // the figure record second: a failure here restores the satellite's
    // own bits (all-or-nothing past the first write)
    let written = put_entity(
        doc,
        "AECC_SVFIGURE",
        EntityCommon {
            graphic_data: Some(graphic),
            ..common
        },
        |w| bits(w, &new_class),
        Body {
            refs: refs
                .into_iter()
                .map(|(v, k)| Ref(reference_kind(k), v))
                .collect(),
            strings,
        },
    );
    if let Err(e) = written {
        // the satellite goes back to its own bits; a restore that fails
        // is the error the caller sees, with the write's cause kept
        return match rewrite_object(doc, display, |w| bits(w, &body[18..]), Body {
            refs: sat_refs_restored,
            strings: satellite.decode().strings.clone(),
        }) {
            Ok(()) => Err(e),
            Err(e2) => Err(invalid(&format!(
                "the vertex move wrote the satellite and the figure record's write failed ({e}); restoring the satellite failed too: {e2}"
            ))),
        };
    }
    Ok(())
}

/// The record reference kind a typed handle's code names (2 soft owner,
/// 3 hard owner, 4 soft pointer, 5 hard pointer).
fn reference_kind(code: u8) -> DwgReferenceType {
    match code {
        2 => DwgReferenceType::SoftOwnership,
        3 => DwgReferenceType::HardOwnership,
        5 => DwgReferenceType::HardPointer,
        _ => DwgReferenceType::SoftPointer,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// Hand-built synthetic class streams in the straight 2D record form
    /// (the vendor-content ruling, PR #852 review 2026-12-01 — see the
    /// [module](self) provenance note): the record grammar above with a
    /// made-up survey-database id, made-up per-figure blocks and made-up
    /// traverse values, at the frame shapes the capture's records keep
    /// (4 + 1, 6 + 1 and 3 + 1 entries; the closure repeat last). The
    /// bit-exact comparisons against the capture records themselves run
    /// behind `ACADRUST_SVFIG_CAPTURES_DIR` ([`capture_stream`]).
    const SYNTH_STRAIGHT_STREAM: &str =
        include_str!("../../../../../tests/fixtures/survey_figure_synth_straight_stream.txt");
    const SYNTH_LONGNAME_STREAM: &str =
        include_str!("../../../../../tests/fixtures/survey_figure_synth_longname_stream.txt");
    const SYNTH_CURVED_STREAM: &str =
        include_str!("../../../../../tests/fixtures/survey_figure_synth_curved_stream.txt");
    /// The traverses the synthetic streams encode: made-up PIs (the
    /// closure repeat the writer appends is not listed).
    const SYNTH_STRAIGHT_PIS: [(f64, f64); 4] = [
        (1234.56, 821.34),
        (1298.75, 902.41),
        (1381.62, 847.19),
        (1310.88, 771.53),
    ];
    const SYNTH_LONGNAME_PIS: [(f64, f64); 6] = [
        (1204.19, 836.72),
        (1259.83, 911.28),
        (1338.47, 942.16),
        (1402.91, 878.54),
        (1351.06, 801.37),
        (1272.44, 776.95),
    ];
    const SYNTH_CURVED_PIS: [(f64, f64); 3] = [
        (1240.31, 858.19),
        (1332.75, 897.42),
        (1408.62, 833.08),
    ];

    /// The stored traverse a writer run over `pis` keeps: the closure
    /// repeat of the first vertex last.
    fn closed(pis: &[(f64, f64)]) -> Vec<(f64, f64)> {
        let mut v = pis.to_vec();
        v.push(pis[0]);
        v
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
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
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

    /// Writes a straight-2D donor record carrying `stream` as its class
    /// stream, so the drawing carries a survey-database context the
    /// writer can join (the synthetic tests use the synthetic straight
    /// stream; the capture checks hand the record's live bits to the
    /// same helper). `extra` appends bits to the class stream, breaking
    /// the 2D frame for the gate test.
    #[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
    fn write_donor_bits(
        doc: &mut CadDocument,
        face: Handle,
        display: Handle,
        style: Handle,
        stream: &str,
        name: &str,
        site: &str,
        extra: &str,
    ) -> Handle {
        let handle = doc.allocate_handle();
        let (min_x, min_y, max_x, max_y) = SYNTH_STRAIGHT_PIS.iter().fold(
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
                bits(w, stream);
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
                    name.to_string(),
                    site.to_string(),
                ],
            },
        )
        .unwrap()
    }

    fn write_donor_ext(doc: &mut CadDocument, face: Handle, display: Handle, style: Handle, extra: &str) -> Handle {
        // the donor's name is 8 characters, as the capture's TESTFIG1
        // record's is: the record's total bit length feeds the straight
        // gate's 3D-form exclusion arithmetic, and the gate's green case
        // is pinned at this record size
        write_donor_bits(doc, face, display, style, SYNTH_STRAIGHT_STREAM, "SYNTFIG1", "Survey Site", extra)
    }

    fn write_donor(doc: &mut CadDocument, face: Handle, display: Handle, style: Handle) -> Handle {
        write_donor_ext(doc, face, display, style, "")
    }

    /// A display-style satellite stub carrying `layers` hard refs — the
    /// drawing-constant display-component block the curved writer donates
    /// (see [`display_component_layers`]).
    fn stub_display_satellite(doc: &mut CadDocument, layers: &[Handle]) -> Handle {
        let handle = doc.allocate_handle();
        put_object(
            doc,
            "AECC_FEATURE_STYLE",
            handle,
            Handle::new(0),
            vec![],
            |w| w.write_bit_long(0),
            Body {
                refs: layers.iter().map(|l| hard_pointer(l.value())).collect(),
                strings: vec![],
            },
        )
        .unwrap();
        handle
    }

    fn setup() -> (CadDocument, Handle, Handle, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let face = stub_ref(&mut doc, "AECC_PARCEL");
        // the display-component layer stubs the donor's satellite carries
        // (the drawing-constant block the curved writer donates)
        let l1 = stub_ref(&mut doc, "AECC_FEATURE_STYLE");
        let l2 = stub_ref(&mut doc, "AECC_FEATURE_STYLE");
        let display = stub_display_satellite(&mut doc, &[l1, l2]);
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
        add_survey_figure(&mut doc, face, display, style, "F2", "Site", &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)], None).unwrap();
    }

    #[test]
    fn rejects_bad_inputs() {
        let (mut doc, face, display, style) = setup();
        let v = &[(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        add_survey_figure(&mut doc, face, display, style, "", "S", v, None).unwrap_err();
        add_survey_figure(&mut doc, face, display, style, "F", "", v, None).unwrap_err();
        add_survey_figure(&mut doc, face, display, style, "F", "S", &[(0.0, 0.0), (10.0, 0.0)], None).unwrap_err();
        add_survey_figure(&mut doc, face, display, style, "F", "S", &[(0.0, 0.0), (f64::NAN, 0.0), (1.0, 1.0)], None).unwrap_err();
        add_survey_figure(&mut doc, face, Handle::new(0xdead), style, "F", "S", v, None).unwrap_err();
        add_survey_figure(&mut doc, face, face, style, "F", "S", v, None).unwrap_err();
        add_survey_figure(&mut doc, face, display, face, "F", "S", v, None).unwrap_err();
        add_survey_figure(&mut doc, face, display, style, "F", "S", v, Some("nope")).unwrap_err();
    }

    #[test]
    fn writes_a_figure_and_reads_it_back() {
        let (mut doc, face, display, style) = setup();
        let h = add_survey_figure(&mut doc, face, display, style, "NEWFIG", "Survey Site", &SYNTH_STRAIGHT_PIS, None).unwrap();
        // the record reads back through the shipped reader, in memory and
        // after a save/reopen
        let fig = |doc: &CadDocument| {
            let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!("entity") };
            let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
            (a.survey_figure().unwrap(), a.survey_figure_geometry().unwrap())
        };
        let (f, g) = fig(&doc);
        assert_eq!((f.name.as_str(), f.site.as_str()), ("NEWFIG", "Survey Site"));
        let expect = closed(&SYNTH_STRAIGHT_PIS);
        assert_eq!(g.vertices.iter().map(|v| (v.x, v.y)).collect::<Vec<_>>(), expect);
        assert_eq!((g.min_elevation, g.max_elevation), (0.0, 0.0));
        let path = std::env::temp_dir().join(format!("civil-svfig-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let (f2, g2) = fig(&back);
        assert_eq!((f2.name.as_str(), f2.site.as_str()), ("NEWFIG", "Survey Site"));
        assert_eq!(g2, g);
        // the handle stream keeps the record's references, kinds included:
        // the sixth reference a hard null (code 5), the recorded form
        let EntityType::Extended(x) = back.get_entity(h).unwrap() else { panic!("entity") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
        let refs: Vec<(u64, u8)> = a.typed_handles().iter().map(|r| (r.0, r.1)).collect();
        assert_eq!(refs, vec![
            (0, 4), (display.value(), 5), (display.value(), 5), (0, 4),
            (style.value(), 5), (0, 5), (face.value(), 5),
        ]);
        assert_eq!(a.decode().strings, vec![IMPS.to_string(), String::new(), String::new(), "NEWFIG".to_string(), "Survey Site".to_string()]);
    }

    #[test]
    fn the_synth_longname_stream_reproduces_behind_the_carried_context() {
        // Writing the synthetic long traverse with the synthetic straight
        // donor reproduces the hand-built stream everywhere except the
        // carried context (head bits [216,436)), which the record keeps
        // nowhere else and the writer carries from the drawing's own
        // figure. The written head fields, the straight tail, the count
        // word, the BD-coded entries and the trailer are exact — the
        // grammar the capture's records keep, on bytes we own (the same
        // assertions against the capture records themselves run behind
        // `ACADRUST_SVFIG_CAPTURES_DIR`).
        let (mut doc, face, display, style) = setup();
        let donor_context = SYNTH_STRAIGHT_STREAM[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS].to_string();
        let h = add_survey_figure(&mut doc, face, display, style, "SYNTFIG1-LONGNAME-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789", "Survey Site", &SYNTH_LONGNAME_PIS, None).unwrap();
        let written = stream_of(&doc, h);
        assert_eq!(written.len(), SYNTH_LONGNAME_STREAM.len());
        // the per-figure block: fresh per figure in the app's own records
        let (pf, pf_end) = (355, 436);
        assert_eq!(&written[..CONTEXT_AT], &SYNTH_LONGNAME_STREAM[..CONTEXT_AT], "the written head fields are the stream's");
        assert_eq!(&written[CONTEXT_AT + CONTEXT_BITS..], &SYNTH_LONGNAME_STREAM[CONTEXT_AT + CONTEXT_BITS..], "head tail, count word, entries, trailer");
        assert_eq!(&written[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS], &donor_context, "the carried context is the donor's");
        assert_ne!(&written[pf..pf_end], &SYNTH_LONGNAME_STREAM[pf..pf_end]);
        // the exact-bit accounting of the stream: every bit exact but the
        // carried context's bits where the donor's per-figure block
        // differs from the stream's (the two blocks agree in most
        // positions; the head fields and the database id agree
        // everywhere)
        let carried_diffs = donor_context[pf - CONTEXT_AT..pf_end - CONTEXT_AT].bytes()
            .zip(SYNTH_LONGNAME_STREAM[pf..pf_end].bytes())
            .filter(|(a, b)| a != b).count();
        let exact = written.bytes().zip(SYNTH_LONGNAME_STREAM.bytes()).filter(|(a, b)| a == b).count();
        assert_eq!(exact, written.len() - carried_diffs, "every bit exact but the carried block's differing ones");
        assert!(carried_diffs > 0, "the streams' per-figure blocks do differ");
    }

    #[test]
    fn the_synth_straight_stream_reproduces_from_the_longname_fixture() {
        // The other direction: the donor carries the synthetic long
        // stream's context, the writer writes the synthetic straight
        // traverse — again exact but the carried context.
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let face = stub_ref(&mut doc, "AECC_PARCEL");
        let display = stub_ref(&mut doc, "AECC_FEATURE_STYLE");
        let style = stub_ref(&mut doc, "AECC_SVFIGURE_STYLE");
        // the donor is the synthetic long stream itself
        let handle = doc.allocate_handle();
        let (min_x, min_y, max_x, max_y) = SYNTH_LONGNAME_PIS.iter().fold(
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
            |w| bits(w, SYNTH_LONGNAME_STREAM),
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
                    // the donor's name is 54 characters, as the capture's
                    // LONG-NAME record's is (the straight gate's green case
                    // is pinned at this record size)
                    "SYNTFIG1-LONGNAME-ABCDEFGHIJKLMNOPQRSTUVWXYZ0123456789".to_string(),
                    "Survey Site".to_string(),
                ],
            },
        ).unwrap();
        let h = add_survey_figure(&mut doc, face, display, style, "SYNTH-STRAIGHT", "Survey Site", &SYNTH_STRAIGHT_PIS, None).unwrap();
        let written = stream_of(&doc, h);
        assert_eq!(&written[..CONTEXT_AT], &SYNTH_STRAIGHT_STREAM[..CONTEXT_AT]);
        assert_eq!(&written[CONTEXT_AT + CONTEXT_BITS..], &SYNTH_STRAIGHT_STREAM[CONTEXT_AT + CONTEXT_BITS..]);
        assert_eq!(&written[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS], &SYNTH_LONGNAME_STREAM[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS]);
    }

    #[test]
    fn the_synth_curved_stream_is_the_same_2d_form() {
        // The synthetic curved stream is the same straight 2D form (the
        // arc lives app-side only on the capture's record this stream
        // stands in for): the frame closes for the 134-bit stride, the
        // entry codes read `10` `00` (the BD z = 0.0 code then the next
        // entry's BD x code) and its context head is the straight
        // stream's (one survey database) — so the writer's record form
        // covers the 2D records with an arc in the application's object
        // model; the figure a writer emits over the traverse is straight
        // by construction.
        let frame = SYNTH_CURVED_STREAM.len() - 530;
        assert_eq!(frame % 134, 0);
        let count = frame / 134;
        assert_eq!(count, 4);
        for i in 0..count {
            let at = 513 + i * 134 + 130;
            assert_eq!(&SYNTH_CURVED_STREAM[at..at + 4], "1000", "entry {i}: BD z code then BD x code");
        }
        assert_eq!(SYNTH_CURVED_STREAM[..355], SYNTH_STRAIGHT_STREAM[..355]);
        // the traverse the shipped reader decodes from it: the entry
        // doubles decode from the stream's bits (the BD mantissa = 8
        // bytes, LE, MSB bit first) and match the synthetic constants
        // bit for bit
        let rd = |at: usize| {
            let mut bytes = [0u8; 8];
            for (k, byte) in bytes.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&SYNTH_CURVED_STREAM[at + k * 8..at + k * 8 + 8], 2).unwrap();
            }
            f64::from_le_bytes(bytes)
        };
        for (i, p) in closed(&SYNTH_CURVED_PIS).iter().enumerate() {
            let at = 513 + i * 134;
            assert_eq!((rd(at).to_bits(), rd(at + 66).to_bits()), (p.0.to_bits(), p.1.to_bits()), "curved cache entry {i}");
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
        let h = add_survey_figure(&mut doc, face, display, style, "FEW", "Survey Site", &SYNTH_STRAIGHT_PIS, None).unwrap();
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
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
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
        let h = add_survey_figure(&mut doc, face, display, style, "G1", "Survey Site", &SYNTH_STRAIGHT_PIS, None).unwrap();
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
        let (min_x, min_y, max_x, max_y) = SYNTH_STRAIGHT_PIS.iter().fold(
            (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |(a, b, c, d), p| (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
        );
        let (lo_x, lo_y) = (quantize(min_x), quantize(min_y));
        let (hi_x, hi_y) = (quantize(max_x), quantize(max_y));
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
    fn the_quantizer_rounds_to_the_nearest_multiple_of_256_ulps() {
        // made-up values: the mantissa rounds to the nearest multiple of
        // 256 ulps, ties up — the quantization the writer emits for the
        // graphic rectangle's corners (how it tracks the application's
        // recomputed corners is the capture checks' business, behind
        // `ACADRUST_SVFIG_CAPTURES_DIR`)
        let q = |b: u64| quantize(f64::from_bits(b)).to_bits();
        assert_eq!(q(0x4019000000000000), 0x4019000000000000, "aligned: unchanged");
        assert_eq!(q(0x401900000000007f), 0x4019000000000000, "below the midpoint: down");
        assert_eq!(q(0x4019000000000080), 0x4019000000000100, "the tie rounds up");
        assert_eq!(q(0x40190000000000ff), 0x4019000000000100, "above the midpoint: up");
    }

    // ─── the capture checks (env-gated) ────────────────────────────────
    //
    // The bit-exact comparisons against the application's own records —
    // the parity the vendor-content ruling keeps out of the tree as
    // shipped bytes — run against the capture drawings themselves, behind
    // `ACADRUST_SVFIG_CAPTURES_DIR` (the directory holding the 2026-11-27
    // svfig capture's `state1.dwg` and `captures.dwg`: TESTFIG1
    // `0x2647`; LONG-NAME-CAPTURE-… `0x2643`; CURVED-CAPTURE-1 `0x2654`).
    // Without the variable the tests return; the synthetic fixtures
    // above carry the grammar.

    /// The capture drawings' directory, from `ACADRUST_SVFIG_CAPTURES_DIR`.
    fn capture_dir() -> Option<std::path::PathBuf> {
        std::env::var_os("ACADRUST_SVFIG_CAPTURES_DIR").map(std::path::PathBuf::from)
    }

    /// A capture record's class stream and traverse (the PIs; the
    /// closure repeat the shipped reader decodes last is popped), plus
    /// the record's name and site: the first `AECC_SVFIGURE` of the
    /// drawing whose name starts with `name`.
    fn capture_stream(
        dir: &std::path::Path,
        file: &str,
        name: &str,
    ) -> (String, Vec<(f64, f64)>, String, String) {
        let doc = DwgReader::from_file(dir.join(file)).unwrap().read().unwrap();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            let Some(f) = a.survey_figure() else { continue };
            if !f.name.starts_with(name) {
                continue;
            }
            let (data, start, end) = record_stream(a).unwrap();
            let stream = bit_string(data)[start..end].to_string();
            let g = a.survey_figure_geometry().unwrap();
            let mut vs: Vec<(f64, f64)> = g.vertices.iter().map(|v| (v.x, v.y)).collect();
            assert_eq!(vs[0], *vs.last().unwrap(), "the capture's closed traverse repeats its first vertex");
            vs.pop();
            return (stream, vs, f.name, f.site);
        }
        panic!("no {name} record in {file}");
    }

    /// `setup` with a donor whose class stream is `stream` (the capture
    /// checks hand the record's live bits to the same helper the
    /// synthetic tests use).
    fn setup_with_stream(stream: &str, name: &str, site: &str) -> (CadDocument, Handle, Handle, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let face = stub_ref(&mut doc, "AECC_PARCEL");
        let display = stub_ref(&mut doc, "AECC_FEATURE_STYLE");
        let style = stub_ref(&mut doc, "AECC_SVFIGURE_STYLE");
        write_donor_bits(&mut doc, face, display, style, stream, name, site, "");
        (doc, face, display, style)
    }

    #[test]
    fn the_capture_longname_record_reproduces_bit_for_bit_behind_the_carried_context() {
        let Some(dir) = capture_dir() else { return };
        // the donor is the TESTFIG1 record itself (state1.dwg `0x2647`);
        // the traverse and name are LONG-NAME's (captures.dwg `0x2643`)
        let (t1, _t1_vs, t1_name, t1_site) = capture_stream(&dir, "state1.dwg", "TESTFIG1");
        let (ln, ln_vs, ln_name, ln_site) = capture_stream(&dir, "captures.dwg", "LONG-NAME-CAPTURE");
        let (mut doc, face, display, style) = setup_with_stream(&t1, &t1_name, &t1_site);
        let donor_context = t1[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS].to_string();
        let h = add_survey_figure(&mut doc, face, display, style, &ln_name, &ln_site, &ln_vs, None).unwrap();
        let written = stream_of(&doc, h);
        assert_eq!(written.len(), ln.len());
        // the per-figure block: fresh per figure in the app's own records
        let (pf, pf_end) = (355, 436);
        assert_eq!(&written[..CONTEXT_AT], &ln[..CONTEXT_AT], "the written head fields are the pin's");
        assert_eq!(&written[CONTEXT_AT + CONTEXT_BITS..], &ln[CONTEXT_AT + CONTEXT_BITS..], "head tail, count word, entries, trailer");
        assert_eq!(&written[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS], &donor_context, "the carried context is the donor's");
        assert_ne!(&written[pf..pf_end], &ln[pf..pf_end]);
        // the exact-bit accounting of the pin: every bit exact but the
        // carried context's bits where the donor's per-figure block
        // differs from the pin's (the two app-written blocks agree in
        // most positions; the head fields and the database id agree
        // everywhere)
        let carried_diffs = donor_context[pf - CONTEXT_AT..pf_end - CONTEXT_AT].bytes()
            .zip(ln[pf..pf_end].bytes())
            .filter(|(a, b)| a != b).count();
        let exact = written.bytes().zip(ln.bytes()).filter(|(a, b)| a == b).count();
        assert_eq!(exact, written.len() - carried_diffs, "every bit exact but the carried block's differing ones");
        assert!(carried_diffs > 0, "the pins' per-figure blocks do differ");
    }

    #[test]
    fn the_capture_testfig1_record_reproduces_from_the_longname_record() {
        let Some(dir) = capture_dir() else { return };
        // the other direction: the donor carries LONG-NAME's context, the
        // writer writes TESTFIG1's traverse — again exact but the
        // carried context
        let (t1, t1_vs, t1_name, t1_site) = capture_stream(&dir, "state1.dwg", "TESTFIG1");
        let (ln, _ln_vs, ln_name, ln_site) = capture_stream(&dir, "captures.dwg", "LONG-NAME-CAPTURE");
        let (mut doc, face, display, style) = setup_with_stream(&ln, &ln_name, &ln_site);
        let h = add_survey_figure(&mut doc, face, display, style, &t1_name, &t1_site, &t1_vs, None).unwrap();
        let written = stream_of(&doc, h);
        assert_eq!(&written[..CONTEXT_AT], &t1[..CONTEXT_AT]);
        assert_eq!(&written[CONTEXT_AT + CONTEXT_BITS..], &t1[CONTEXT_AT + CONTEXT_BITS..]);
        assert_eq!(&written[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS], &ln[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS]);
    }

    #[test]
    fn the_capture_curved_record_is_the_same_2d_form() {
        let Some(dir) = capture_dir() else { return };
        // CURVED-CAPTURE-1's record is the same straight 2D form at the
        // class stream (its arc lives app-side only): the frame closes
        // for the 134-bit stride, the entry codes read `10` `00` (the BD
        // z = 0.0 code then the next entry's BD x code) and its context
        // head is the TESTFIG1 donor's (one survey database)
        let (t1, _t1_vs, _t1_name, _t1_site) = capture_stream(&dir, "state1.dwg", "TESTFIG1");
        let (cv, cv_vs, _cv_name, _cv_site) = capture_stream(&dir, "captures.dwg", "CURVED-CAPTURE");
        let frame = cv.len() - 530;
        assert_eq!(frame % 134, 0);
        let count = frame / 134;
        assert_eq!(count, 4);
        for i in 0..count {
            let at = 513 + i * 134 + 130;
            assert_eq!(&cv[at..at + 4], "1000", "entry {i}: BD z code then BD x code");
        }
        assert_eq!(cv[..355], t1[..355]);
        // the traverse the shipped reader decodes from it: the entry
        // doubles decode from the stream's bits (the BD mantissa = 8
        // bytes, LE, MSB bit first) and match the record's cache bit for
        // bit
        let rd = |at: usize| {
            let mut bytes = [0u8; 8];
            for (k, byte) in bytes.iter_mut().enumerate() {
                *byte = u8::from_str_radix(&cv[at + k * 8..at + k * 8 + 8], 2).unwrap();
            }
            f64::from_le_bytes(bytes)
        };
        for (i, p) in closed(&cv_vs).iter().enumerate() {
            let at = 513 + i * 134;
            assert_eq!((rd(at).to_bits(), rd(at + 66).to_bits()), (p.0.to_bits(), p.1.to_bits()), "curved cache entry {i}");
        }
    }

    /// The capture record's graphic-image bbox rectangle: the type-6
    /// five-point ring of its graphic section.
    fn capture_ring(a: &ToolsetEntity) -> Vec<Vector3> {
        let graphic = crate::classes::aec::decode::entity_graphic_data(a).unwrap();
        let graphics = crate::entities::ProxyGraphics::decode(&graphic).unwrap();
        for record in &graphics.records {
            if let crate::entities::ProxyGraphicRecord::Unknown { record_type: 6, data } = record {
                if let Some(pts) = crate::classes::aec::polyline_from_type6(data) {
                    if pts.len() == 5 {
                        return pts;
                    }
                }
            }
        }
        panic!("no bbox ring in the capture record's graphic");
    }

    #[test]
    fn the_quantizer_tracks_the_capture_records_graphic_corners() {
        let Some(dir) = capture_dir() else { return };
        // The app's own corners are recomputed from its database; the
        // record's cache doubles determine them only within the shared
        // solved-point tolerance. Over the capture records' corners the
        // nearest-256-ulp rounding of the cache value lands within
        // 0x100 ulps of every corner: on CURVED all three own-PI
        // corners are exact; on TESTFIG1 two of four are exact (its
        // other two sit 0x100 and 0xD0 ulps away — the application
        // recomputes them from its database, which the record does not
        // carry). CURVED's fourth, the max-y corner, is the
        // application's arc extent — no quantized PI determines it.
        let doc = DwgReader::from_file(dir.join("state1.dwg")).unwrap().read().unwrap();
        let t1 = doc.entities().find_map(|e| {
            let EntityType::Extended(x) = e else { return None };
            let ExtendedEntityData::Civil(a) = &x.data else { return None };
            a.survey_figure().filter(|f| f.name == "TESTFIG1").map(|_| a.clone())
        }).unwrap();
        let t1_vs: Vec<(f64, f64)> = t1.survey_figure_geometry().unwrap().vertices.iter()
            .map(|v| (v.x, v.y)).collect();
        let ring = capture_ring(&t1);
        let (rx0, ry0, rx1, ry1) = ring.iter().fold(
            (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |(a, b, c, d), p| (a.min(p.x), b.min(p.y), c.max(p.x), d.max(p.y)),
        );
        let (cx0, cy0, cx1, cy1) = t1_vs.iter().fold(
            (f64::INFINITY, f64::INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY),
            |(a, b, c, d), p| (a.min(p.0), b.min(p.1), c.max(p.0), d.max(p.1)),
        );
        let mut exact = 0;
        for (cache, app) in [(cx0, rx0), (cx1, rx1), (cy0, ry0), (cy1, ry1)] {
            let q = quantize(cache).to_bits();
            assert!(q.abs_diff(app.to_bits()) <= 0x100, "{q:#x} vs {:#x}", app.to_bits());
            exact += (q == app.to_bits()) as usize;
        }
        assert_eq!(exact, 2, "TESTFIG1: two of its four corners reproduce exactly");
        // CURVED's ring covers the application's arc extent: its low
        // corner is the quantized min corner of the PIs, exactly; the
        // far corners are the arc's, which no quantized PI determines —
        // the named limit of the 2D record for a curved figure (the
        // writer emits the PI bbox there, the application the arc's)
        let doc = DwgReader::from_file(dir.join("captures.dwg")).unwrap().read().unwrap();
        let cv = doc.entities().find_map(|e| {
            let EntityType::Extended(x) = e else { return None };
            let ExtendedEntityData::Civil(a) = &x.data else { return None };
            a.survey_figure().filter(|f| f.name.starts_with("CURVED-CAPTURE")).map(|_| a.clone())
        }).unwrap();
        let cv_vs: Vec<(f64, f64)> = cv.survey_figure_geometry().unwrap().vertices.iter()
            .map(|v| (v.x, v.y)).collect();
        let ring = capture_ring(&cv);
        let min_cx = cv_vs.iter().map(|p| p.0).fold(f64::INFINITY, f64::min);
        let min_cy = cv_vs.iter().map(|p| p.1).fold(f64::INFINITY, f64::min);
        let max_cx = cv_vs.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max);
        let max_cy = cv_vs.iter().map(|p| p.1).fold(f64::NEG_INFINITY, f64::max);
        assert_eq!(ring[0].x.to_bits(), quantize(min_cx).to_bits(), "CURVED's ring low corner x is the quantized PI exactly");
        assert_eq!(ring[0].y.to_bits(), quantize(min_cy).to_bits(), "CURVED's ring low corner y is the quantized PI exactly");
        let max_rx = ring.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let max_ry = ring.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        assert!(max_rx >= quantize(max_cx) && max_ry >= quantize(max_cy), "the ring covers the PIs");
        assert!(max_rx > quantize(max_cx) || max_ry > quantize(max_cy), "the arc extends the ring past the PIs");
    }

    /// The written satellite's class body bits (main stream start..end).
    fn satellite_bits(doc: &CadDocument, satellite: Handle) -> String {
        let a = match doc.objects.get(&satellite) {
            Some(crate::objects::ObjectType::Civil(a)) => a,
            _ => panic!("satellite object"),
        };
        let (data, start, end) = a.main_stream().unwrap();
        (start..end)
            .map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' })
            .collect()
    }

    /// The capture drawing's curve-cache satellite (its cache carries a
    /// non-zero bulge; the straight-cache satellites' bulges are 0), with
    /// the seven typed doubles — the curved figure's PIs and the arc's
    /// bulge — read from the capture record at run time (the
    /// vendor-content ruling keeps the captured bytes out of the tree;
    /// the bit-exact comparisons against them run behind
    /// `ACADRUST_SVFIG_CAPTURES_DIR`).
    fn capture_curve_inputs(doc: &CadDocument) -> (Handle, Vec<(f64, f64)>, f64) {
        let (sat, cache) = doc
            .objects
            .iter()
            .find_map(|(h, o)| match o {
                crate::objects::ObjectType::Civil(a) => a
                    .svfigure_curve_cache()
                    .filter(|c| c.bulges.iter().any(|b| *b != 0.0))
                    .map(|c| (*h, c)),
                _ => None,
            })
            .expect("the capture drawing's curve-cache satellite");
        let pis: Vec<(f64, f64)> = cache.vertices[..3].iter().map(|p| (p.x, p.y)).collect();
        assert_eq!(cache.vertices.len(), 4, "the cache's closed traverse is the three PIs + the closure repeat");
        assert_eq!(cache.bulges, vec![0.0, cache.bulges[1], 0.0, 0.0], "the bulge sits at vertex 1");
        (sat, pis, cache.bulges[1])
    }

    /// A made-up bulge for the synthetic curved writes (the recorded
    /// bulge is a capture value; the figure record is the straight 2D
    /// form and carries no bulge — only the satellite does).
    const SYNTH_CURVED_BULGE: f64 = -0.5;

    /// Writing the capture's curved figure over its own PIs and bulge
    /// reproduces the captured satellite's class body bit for bit, wires
    /// the pair both ways (the satellite's first handle is the figure, the
    /// figure's display-style slots are the satellite) and decodes through
    /// the shipped curve-cache reader.
    #[test]
    fn the_curved_writer_reproduces_the_capture_satellite_bit_exact() {
        let Some(dir) = capture_dir() else { return };
        let captured = DwgReader::from_file(dir.join("captures.dwg")).unwrap().read().unwrap();
        let (cap_sat, pis, bulge) = capture_curve_inputs(&captured);
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) =
            add_survey_figure_curved(&mut doc, face, style, "CURVED-NEW", "Survey Site", &pis, bulge, None).unwrap();
        // the recorded adjacency: the satellite takes the next handle
        assert_eq!(sat.value(), fig.value() + 1);
        // the class body is the captured record's, bit for bit
        assert_eq!(satellite_bits(&doc, sat), satellite_bits(&captured, cap_sat));
        // the decode: the seven typed values, bit for bit, the figure tie
        let sat_obj = match doc.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.clone(),
            _ => panic!("satellite object"),
        };
        let cache = sat_obj.svfigure_curve_cache().unwrap();
        assert_eq!(cache.figure, fig.value());
        // the closed edge ends with the closing copy of the first vertex
        let mut expect = pis.clone();
        expect.push(pis[0]);
        assert_eq!(cache.vertices.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), expect);
        assert_eq!(cache.bulges, vec![0.0, bulge, 0.0, 0.0]);
        // the handle stream: the figure first, then the recorded soft
        // shape over the site face, then the drawing's display-component
        // layer block (donated from the drawing's own satellite)
        let refs: Vec<(u64, u8)> = sat_obj.typed_handles();
        assert_eq!(
            &refs[..6],
            &[
                (fig.value(), 4),
                (0, 4),
                (face.value(), 4),
                (0, 4),
                (face.value(), 4),
                (0, 4),
            ]
        );
        let donor_block = match doc.objects.get(&_display) {
            Some(crate::objects::ObjectType::Civil(a)) => a.typed_handles(),
            _ => panic!("donor satellite"),
        };
        assert!(!donor_block.is_empty());
        assert_eq!(&refs[6..], &donor_block[..], "the donated display-component block is the drawing's own, hard refs in stream order");
        assert!(refs[6..].iter().all(|(_, k)| *k == 5));
        // the figure's record points its display-style slots at the
        // satellite and keeps the straight 2D form over the PIs
        let EntityType::Extended(x) = doc.get_entity(fig).unwrap() else { panic!("figure") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
        let fig_refs: Vec<(u64, u8)> = a.typed_handles();
        assert_eq!(
            fig_refs,
            vec![
                (0, 4),
                (sat.value(), 5),
                (sat.value(), 5),
                (0, 4),
                (style.value(), 5),
                (0, 5), // the app's records keep a hard null here (pinned)
                (face.value(), 5)
            ]
        );
        let g = a.survey_figure_geometry().unwrap();
        let mut expect: Vec<(f64, f64)> = pis.clone();
        expect.push(expect[0]); // the closure repeat
        assert_eq!(g.vertices.iter().map(|v| (v.x, v.y)).collect::<Vec<_>>(), expect);
    }

    /// The satellite emission is the container grammar, not a pinned
    /// record: over varied vertex counts and arc placements the written
    /// satellite reads back through the shipped curve-cache accessor with
    /// its vertices (the closed edge's closing copy included), bulges and
    /// figure tie exact — and its class body still closes on the recorded
    /// close.
    #[test]
    fn the_satellite_reads_back_at_varied_vertex_counts_and_arc_placements() {
        fn round_trip(doc: &mut CadDocument, face: Handle, vs: &[(f64, f64)], bs: &[f64]) {
            let figure = doc.allocate_handle();
            let sat = doc.allocate_handle();
            write_curve_cache_satellite(doc, sat, figure, face, vs, bs, &[]).unwrap();
            let o = match doc.objects.get(&sat) {
                Some(crate::objects::ObjectType::Civil(a)) => a.clone(),
                _ => panic!("satellite object"),
            };
            let cache = o.svfigure_curve_cache().unwrap();
            assert_eq!(cache.figure, figure.value());
            let mut expect = vs.to_vec();
            expect.push(vs[0]); // the closed edge's closing copy
            assert_eq!(cache.vertices.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), expect);
            let mut expect_bulges = bs.to_vec();
            expect_bulges.push(0.0);
            assert_eq!(cache.bulges, expect_bulges);
        }
        let (mut doc, face, _display, _style) = setup();
        // four PIs, the arc at vertex 2
        round_trip(&mut doc, face, &[(0.0, 0.0), (10.0, 0.0), (12.0, 8.0), (4.0, 9.0)], &[0.0, 0.0, -0.35, 0.0]);
        // six PIs, arcs at the first and at the last stored vertex (the
        // last one's arc runs the closing segment back to the first)
        round_trip(
            &mut doc,
            face,
            &[(100.0, 100.0), (110.0, 102.0), (118.0, 108.0), (120.0, 118.0), (112.0, 124.0), (104.0, 120.0)],
            &[0.4, 0.0, 0.0, 0.0, 0.0, -0.5],
        );
        // three straight PIs — no arc at all
        round_trip(&mut doc, face, &[(0.0, 0.0), (5.0, 0.0), (5.0, 5.0)], &[0.0, 0.0, 0.0]);
        // two PIs, the arc on the only segment pair
        round_trip(&mut doc, face, &[(0.0, 0.0), (20.0, 0.0)], &[0.25, 0.25]);
    }

    /// The curved figure's class stream is the straight 2D form over the
    /// PIs: identical to what the straight writer emits over the same
    /// traverse with the same context donor (the same survey database).
    #[test]
    fn the_curved_figure_record_is_the_straight_2d_form_over_the_pis() {
        let (mut doc, face, display, style) = setup();
        let (fig, _sat) =
            add_survey_figure_curved(&mut doc, face, style, "CURVED-NEW", "Survey Site", &SYNTH_CURVED_PIS, SYNTH_CURVED_BULGE, None).unwrap();
        let straight = add_survey_figure(&mut doc, face, display, style, "STRAIGHT-TWIN", "Survey Site", &SYNTH_CURVED_PIS, None).unwrap();
        assert_eq!(stream_of(&doc, fig), stream_of(&doc, straight));
        // the frame closes for the 134-bit stride with the synthetic
        // curved stream's four entries (three PIs + the closure); the
        // shared head through the per-figure block's start is the
        // synthetic curved record's own
        let stream = stream_of(&doc, fig);
        assert_eq!(stream.len(), SYNTH_CURVED_STREAM.len());
        assert_eq!(&stream[..355], &SYNTH_CURVED_STREAM[..355]);
    }

    /// The written pair survives a save/reopen: the satellite decodes
    /// through the shipped reader with its class body bit-identical, the
    /// figure with its traverse.
    #[test]
    fn the_written_pair_survives_a_save_reopen() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) =
            add_survey_figure_curved(&mut doc, face, style, "CURVED-NEW", "Survey Site", &SYNTH_CURVED_PIS, SYNTH_CURVED_BULGE, None).unwrap();
        let before = satellite_bits(&doc, sat);
        let path = std::env::temp_dir().join(format!("civil-svfig-curved-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(satellite_bits(&back, sat), before, "the satellite class body survives");
        let sat_obj = match back.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.clone(),
            _ => panic!("satellite object"),
        };
        let cache = sat_obj.svfigure_curve_cache().unwrap();
        assert_eq!(cache.figure, fig.value());
        assert_eq!(cache.bulges, vec![0.0, SYNTH_CURVED_BULGE, 0.0, 0.0]);
        let EntityType::Extended(x) = back.get_entity(fig).unwrap() else { panic!("figure") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
        let f = a.survey_figure().unwrap();
        assert_eq!((f.name.as_str(), f.site.as_str()), ("CURVED-NEW", "Survey Site"));
    }

    #[test]
    fn the_curved_writer_refuses_bad_inputs() {
        let (mut doc, face, _display, style) = setup();
        let pis = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0)];
        add_survey_figure_curved(&mut doc, face, style, "", "S", &pis, 1.0, None).unwrap_err();
        add_survey_figure_curved(&mut doc, face, style, "F", "", &pis, 1.0, None).unwrap_err();
        add_survey_figure_curved(&mut doc, face, style, "F", "S", &pis[..2], 1.0, None).unwrap_err();
        add_survey_figure_curved(&mut doc, face, style, "F", "S", &pis, 0.0, None).unwrap_err();
        add_survey_figure_curved(&mut doc, face, style, "F", "S", &[(0.0, 0.0), (f64::NAN, 0.0), (1.0, 1.0)], 1.0, None).unwrap_err();
        add_survey_figure_curved(&mut doc, face, style, "F", "S", &pis, f64::INFINITY, None).unwrap_err();
        add_survey_figure_curved(&mut doc, face, Handle::new(0xdead), "F", "S", &pis, 1.0, None).unwrap_err();
        add_survey_figure_curved(&mut doc, face, face, "F", "S", &pis, 1.0, None).unwrap_err();
        add_survey_figure_curved(&mut doc, face, style, "F", "S", &pis, 1.0, Some("nope")).unwrap_err();
        // a drawing without a context donor is refused, as for the
        // straight writer
        let mut bare = CadDocument::new();
        bare.version = DxfVersion::AC1032;
        let f2 = stub_ref(&mut bare, "AECC_PARCEL");
        let _d2 = stub_ref(&mut bare, "AECC_FEATURE_STYLE");
        let s2 = stub_ref(&mut bare, "AECC_SVFIGURE_STYLE");
        let err = add_survey_figure_curved(&mut bare, f2, s2, "F", "S", &pis, 1.0, None).unwrap_err();
        assert!(err.to_string().contains("no straight-2D survey figure"), "{err}");
        // a drawing whose donor's satellite carries no display-component
        // layer block is refused (the block the crashed curved_a.dwg
        // lacked is not invented)
        let mut blind = CadDocument::new();
        blind.version = DxfVersion::AC1032;
        let f3 = stub_ref(&mut blind, "AECC_PARCEL");
        let d3 = stub_ref(&mut blind, "AECC_FEATURE_STYLE");
        let s3 = stub_ref(&mut blind, "AECC_SVFIGURE_STYLE");
        write_donor(&mut blind, f3, d3, s3);
        let err = add_survey_figure_curved(&mut blind, f3, s3, "F", "S", &pis, 1.0, None).unwrap_err();
        assert!(err.to_string().contains("display-component layer block"), "{err}");
    }

    // ─── the elevation update (set_survey_figure_elevation) ────────────

    /// A straight figure with its own curve-cache satellite — the pair
    /// form the app-written records keep (the figure's display-style
    /// slots point at the satellite, the satellite's first reference at
    /// the figure) — over `pis` with every bulge zero.
    fn write_straight_pair(
        doc: &mut CadDocument,
        face: Handle,
        style: Handle,
        name: &str,
        pis: &[(f64, f64)],
    ) -> (Handle, Handle) {
        let figure = doc.allocate_handle();
        let sat = doc.allocate_handle();
        let mut traverse = pis.to_vec();
        traverse.push(pis[0]);
        let context = SYNTH_STRAIGHT_STREAM[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS].to_string();
        write_figure_record(
            doc,
            figure,
            &context,
            name,
            "Survey Site",
            &traverse,
            sat,
            style,
            face,
            None,
        )
        .unwrap();
        write_curve_cache_satellite(doc, sat, figure, face, pis, &vec![0.0; pis.len()], &[])
            .unwrap();
        (figure, sat)
    }

    /// The type-6 polylines of a graphic-image section, in record order.
    fn graphic_polylines(g: &[u8]) -> Vec<Vec<Vector3>> {
        let graphics = crate::entities::ProxyGraphics::decode(g).unwrap();
        graphics
            .records
            .iter()
            .filter_map(|r| match r {
                crate::entities::ProxyGraphicRecord::Unknown {
                    record_type: 6,
                    data,
                } => crate::classes::aec::polyline_from_type6(data),
                _ => None,
            })
            .collect()
    }

    /// The raw entity record bits of `h` (whole `raw_dwg_data`).
    fn entity_raw(doc: &CadDocument, h: Handle) -> Vec<u8> {
        let EntityType::Extended(x) = doc.get_entity(h).unwrap() else {
            panic!("entity")
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            panic!("arch")
        };
        a.raw_dwg_data.clone().unwrap()
    }

    #[test]
    fn sets_a_built_figures_vertex_elevation() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "ELEV", &SYNTH_STRAIGHT_PIS);
        let class_before = class_bits(&doc, fig);
        let sat_before = satellite_bits(&doc, sat);
        set_survey_figure_elevation(&mut doc, fig, 1, 2.5).unwrap();
        // the figure record's class stream carried verbatim; the handle stands
        assert_eq!(class_bits(&doc, fig), class_before);
        // the satellite: the one node's z set, the carried nodes' x/y exact
        let cache = match doc.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.svfigure_curve_cache().unwrap(),
            _ => panic!("satellite"),
        };
        assert_eq!(cache.figure, fig.value());
        assert_eq!(cache.vertices.len(), SYNTH_STRAIGHT_PIS.len() + 1);
        assert_eq!(cache.vertices[1].z, 2.5);
        assert_eq!(
            (cache.vertices[1].x, cache.vertices[1].y),
            (SYNTH_STRAIGHT_PIS[1].0, SYNTH_STRAIGHT_PIS[1].1)
        );
        assert_eq!(cache.vertices.iter().filter(|v| v.z == 0.0).count(), 4);
        assert_eq!(cache.bulges, vec![0.0; 5]);
        assert_ne!(
            satellite_bits(&doc, sat),
            sat_before,
            "the node's z bits moved"
        );
        // the graphic: the two-ring solid at 0 / 2.5 with four connectors
        let EntityType::Extended(x) = doc.get_entity(fig).unwrap() else {
            panic!("entity")
        };
        assert_eq!(x.common.handle, fig);
        let polylines = graphic_polylines(&x.common.graphic_data.as_ref().unwrap());
        assert_eq!(polylines.len(), 6, "two rings + four connectors");
        assert_eq!(polylines[0].len(), 5);
        assert_eq!(polylines[0][0].z, 0.0);
        assert_eq!(polylines[1].len(), 5);
        assert_eq!(polylines[1][0].z, 2.5);
        assert!(polylines[2..].iter().all(|p| p.len() == 2));
        assert!(polylines[2..]
            .iter()
            .all(|p| p[0].z == 2.5 && p[1].z == 0.0));
        // the rings cover the quantized node bbox
        let (min_x, min_y) = (quantize(1234.56), quantize(771.53));
        let (max_x, max_y) = (quantize(1381.62), quantize(902.41));
        assert_eq!((polylines[0][0].x, polylines[0][0].y), (min_x, min_y));
        assert_eq!((polylines[1][0].x, polylines[1][0].y), (max_x, max_y));
    }

    #[test]
    fn an_elevation_update_survives_a_save_reopen() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "ELEV", &SYNTH_STRAIGHT_PIS);
        set_survey_figure_elevation(&mut doc, fig, 1, 2.5).unwrap();
        let (class_before, sat_before) = (class_bits(&doc, fig), satellite_bits(&doc, sat));
        let path =
            std::env::temp_dir().join(format!("civil-svfig-elev-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            class_bits(&back, fig),
            class_before,
            "the figure class bits survive"
        );
        assert_eq!(
            satellite_bits(&back, sat),
            sat_before,
            "the satellite class bits survive"
        );
        let cache = match back.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.svfigure_curve_cache().unwrap(),
            _ => panic!("satellite"),
        };
        assert_eq!(cache.vertices[1].z, 2.5);
    }

    #[test]
    fn a_zero_change_elevation_update_is_bit_exact() {
        // setting a vertex's elevation to the value it already has
        // rewrites neither record (a built pair: the graphic is the
        // record's own quantized form, the satellite its own carry)
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "ELEV", &SYNTH_STRAIGHT_PIS);
        let (fig_raw, sat_bits) = (entity_raw(&doc, fig), satellite_bits(&doc, sat));
        set_survey_figure_elevation(&mut doc, fig, 0, 0.0).unwrap();
        assert_eq!(
            entity_raw(&doc, fig),
            fig_raw,
            "the figure record is untouched"
        );
        assert_eq!(
            satellite_bits(&doc, sat),
            sat_bits,
            "the satellite is untouched"
        );
    }

    #[test]
    fn a_second_elevation_update_moves_the_range() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "ELEV", &SYNTH_STRAIGHT_PIS);
        set_survey_figure_elevation(&mut doc, fig, 1, 2.5).unwrap();
        set_survey_figure_elevation(&mut doc, fig, 2, -1.0).unwrap();
        let cache = match doc.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.svfigure_curve_cache().unwrap(),
            _ => panic!("satellite"),
        };
        assert_eq!((cache.vertices[1].z, cache.vertices[2].z), (2.5, -1.0));
        let EntityType::Extended(x) = doc.get_entity(fig).unwrap() else {
            panic!("entity")
        };
        let polylines = graphic_polylines(&x.common.graphic_data.as_ref().unwrap());
        assert_eq!(polylines[0][0].z, -1.0, "the low ring at the new minimum");
        assert_eq!(polylines[1][0].z, 2.5, "the high ring at the maximum");
    }

    #[test]
    fn the_elevation_update_refuses_by_name() {
        let (mut doc, face, _display, style) = setup();
        // non-finite z, unknown handle
        let (fig, _sat) = write_straight_pair(&mut doc, face, style, "ELEV", &SYNTH_STRAIGHT_PIS);
        assert!(set_survey_figure_elevation(&mut doc, fig, 0, f64::NAN).is_err());
        assert!(set_survey_figure_elevation(&mut doc, fig, 0, f64::INFINITY).is_err());
        assert!(set_survey_figure_elevation(&mut doc, Handle::new(0xdead), 0, 1.0).is_err());
        // the index past the last vertex, the closing repeat included
        let err = set_survey_figure_elevation(&mut doc, fig, 4, 1.0).unwrap_err();
        assert!(err.to_string().contains("out of range"), "{err}");
        assert!(set_survey_figure_elevation(&mut doc, fig, 40, 1.0).is_err());
        // a figure whose class-739 satellite is no curve cache: the
        // all-or-nothing leg — nothing is written, the figure record
        // keeps its every bit
        let donor = write_donor(&mut doc, face, _display, style);
        let raw_before = entity_raw(&doc, donor);
        let err = set_survey_figure_elevation(&mut doc, donor, 0, 1.0).unwrap_err();
        assert!(
            err.to_string().contains("keeps no curve-cache satellite"),
            "{err}"
        );
        assert_eq!(
            entity_raw(&doc, donor),
            raw_before,
            "the refused update wrote nothing"
        );
        // a curved figure (the recorded wall): the arc route is refused
        let (cfig, _csat) = add_survey_figure_curved(
            &mut doc,
            face,
            style,
            "CURVED",
            "Survey Site",
            &SYNTH_CURVED_PIS,
            SYNTH_CURVED_BULGE,
            None,
        )
        .unwrap();
        let err = set_survey_figure_elevation(&mut doc, cfig, 0, 1.0).unwrap_err();
        assert!(
            err.to_string()
                .contains("curved survey figure is not rewritten"),
            "{err}"
        );
        // a figure whose display-style slots point at a satellite tied
        // to another figure: the association does not walk
        let other = doc.allocate_handle();
        let tied = doc.allocate_handle();
        write_curve_cache_satellite(
            &mut doc,
            other,
            tied,
            face,
            &SYNTH_CURVED_PIS[..2],
            &[0.0, 0.0],
            &[],
        )
        .unwrap();
        let mut traverse = SYNTH_STRAIGHT_PIS.to_vec();
        traverse.push(SYNTH_STRAIGHT_PIS[0]);
        let context = SYNTH_STRAIGHT_STREAM[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS].to_string();
        let stray_handle = doc.allocate_handle();
        let stray = write_figure_record(
            &mut doc,
            stray_handle,
            &context,
            "STRAY",
            "Survey Site",
            &traverse,
            other,
            style,
            face,
            None,
        )
        .unwrap();
        let err = set_survey_figure_elevation(&mut doc, stray, 0, 1.0).unwrap_err();
        assert!(
            err.to_string()
                .contains("do not point at its curve-cache satellite"),
            "{err}"
        );
        // a figure record of another form (the 2D frame does not close)
        let broken = write_donor_ext(&mut doc, face, _display, style, "0");
        let err = set_survey_figure_elevation(&mut doc, broken, 0, 1.0).unwrap_err();
        assert!(
            err.to_string().contains("not the straight 2D form"),
            "{err}"
        );
    }

    // ─── the point-delete update (delete_survey_figure_point) ───────────

    #[test]
    fn deletes_a_built_figures_vertex() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "DEL", &SYNTH_STRAIGHT_PIS);
        let class_before = class_bits(&doc, fig);
        delete_survey_figure_point(&mut doc, fig, 1).unwrap();
        // the figure record's class stream carried verbatim — the stale
        // traverse is the application's own recorded form
        assert_eq!(class_bits(&doc, fig), class_before);
        // the figure's own traverse read still decodes the pre-delete PIs
        let EntityType::Extended(x) = doc.get_entity(fig).unwrap() else { panic!("figure") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
        assert_eq!(a.survey_figure_geometry().unwrap().vertices.len(), SYNTH_STRAIGHT_PIS.len() + 1);
        // the satellite: the remaining PIs in order, the closure repeat
        // regenerated, every bulge zero
        let cache = match doc.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.svfigure_curve_cache().unwrap(),
            _ => panic!("satellite"),
        };
        let mut expect: Vec<Vector3> = SYNTH_STRAIGHT_PIS
            .iter()
            .enumerate()
            .filter(|(i, _)| *i != 1)
            .map(|(_, p)| Vector3::new(p.0, p.1, 0.0))
            .collect();
        expect.push(expect[0]);
        assert_eq!(cache.vertices, expect);
        assert_eq!(cache.bulges, vec![0.0; expect.len()]);
        // the bbox graphic: the remaining nodes' quantized bbox, the flat
        // one-ring rectangle (no vertex holds an elevation)
        let graphic = x.common.graphic_data.clone().unwrap();
        let rings = graphic_polylines(&graphic);
        assert_eq!(rings.len(), 1);
        assert!(rings[0].iter().all(|p| p.z.to_bits() == 0u64));
        let min_x = expect.iter().map(|p| p.x).fold(f64::INFINITY, f64::min);
        let max_x = expect.iter().map(|p| p.x).fold(f64::NEG_INFINITY, f64::max);
        let min_y = expect.iter().map(|p| p.y).fold(f64::INFINITY, f64::min);
        let max_y = expect.iter().map(|p| p.y).fold(f64::NEG_INFINITY, f64::max);
        for p in &rings[0] {
            assert!(
                (p.x == quantize(min_x) || p.x == quantize(max_x))
                    && (p.y == quantize(min_y) || p.y == quantize(max_y)),
                "ring corner {p:?} off the remaining nodes' bbox"
            );
        }
    }

    /// The deleted state survives a save/reopen unchanged: the record
    /// forms the update applies are stable through the file gate (the
    /// update's idempotence leg).
    #[test]
    fn the_delete_update_survives_a_save_reopen() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "DEL", &SYNTH_STRAIGHT_PIS);
        delete_survey_figure_point(&mut doc, fig, 1).unwrap();
        let (sat_bits, class_bits_before, graphic_before) = (
            satellite_bits(&doc, sat),
            class_bits(&doc, fig),
            doc.get_entity(fig)
                .and_then(|e| match e {
                    EntityType::Extended(x) => x.common.graphic_data.clone(),
                    _ => None,
                })
                .unwrap(),
        );
        let path = std::env::temp_dir().join(format!("civil-svfig-del-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(satellite_bits(&back, sat), sat_bits, "the satellite class body survives");
        assert_eq!(class_bits(&back, fig), class_bits_before, "the stale traverse survives");
        let graphic_after = back
            .get_entity(fig)
            .and_then(|e| match e {
                EntityType::Extended(x) => x.common.graphic_data.clone(),
                _ => None,
            })
            .unwrap();
        assert_eq!(graphic_after, graphic_before, "the bbox graphic survives");
        let cache = match back.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.svfigure_curve_cache().unwrap(),
            _ => panic!("satellite"),
        };
        assert_eq!(cache.figure, fig.value());
        assert_eq!(cache.vertices.len(), SYNTH_STRAIGHT_PIS.len());
    }

    #[test]
    fn the_delete_update_refuses_by_name() {
        let (mut doc, face, _display, style) = setup();
        // unknown handle
        let (fig, _sat) = write_straight_pair(&mut doc, face, style, "DEL", &SYNTH_STRAIGHT_PIS);
        assert!(delete_survey_figure_point(&mut doc, Handle::new(0xdead), 0).is_err());
        // the index past the last vertex, the closing repeat included
        let err = delete_survey_figure_point(&mut doc, fig, 4).unwrap_err();
        assert!(err.to_string().contains("out of range"), "{err}");
        assert!(delete_survey_figure_point(&mut doc, fig, 40).is_err());
        // a deletion that would leave a single vertex
        let (two, _tsat) = write_straight_pair(&mut doc, face, style, "TWO", &SYNTH_STRAIGHT_PIS[..2]);
        let err = delete_survey_figure_point(&mut doc, two, 0).unwrap_err();
        assert!(err.to_string().contains("fewer than two"), "{err}");
        // the same gate on a three-PI figure: the first delete stands, the
        // second is refused
        let (three, _hsat) = write_straight_pair(&mut doc, face, style, "THREE", &SYNTH_STRAIGHT_PIS[..3]);
        delete_survey_figure_point(&mut doc, three, 1).unwrap();
        let err = delete_survey_figure_point(&mut doc, three, 0).unwrap_err();
        assert!(err.to_string().contains("fewer than two"), "{err}");
        // a figure whose class-739 satellite is no curve cache: the
        // all-or-nothing leg — nothing is written, the figure record
        // keeps its every bit
        let donor = write_donor(&mut doc, face, _display, style);
        let raw_before = entity_raw(&doc, donor);
        let err = delete_survey_figure_point(&mut doc, donor, 0).unwrap_err();
        assert!(err.to_string().contains("keeps no curve-cache satellite"), "{err}");
        assert_eq!(entity_raw(&doc, donor), raw_before, "the refused update wrote nothing");
        // a curved figure (the recorded wall): the arc route is refused
        let (cfig, _csat) = add_survey_figure_curved(
            &mut doc,
            face,
            style,
            "CURVED",
            "Survey Site",
            &SYNTH_CURVED_PIS,
            SYNTH_CURVED_BULGE,
            None,
        )
        .unwrap();
        let err = delete_survey_figure_point(&mut doc, cfig, 0).unwrap_err();
        assert!(err.to_string().contains("curved survey figure is not rewritten"), "{err}");
        // a figure whose display-style slots point at a satellite tied
        // to another figure: the association does not walk
        let other = doc.allocate_handle();
        let tied = doc.allocate_handle();
        write_curve_cache_satellite(
            &mut doc,
            other,
            tied,
            face,
            &SYNTH_CURVED_PIS[..2],
            &[0.0, 0.0],
            &[],
        )
        .unwrap();
        let mut traverse = SYNTH_STRAIGHT_PIS.to_vec();
        traverse.push(SYNTH_STRAIGHT_PIS[0]);
        let context = SYNTH_STRAIGHT_STREAM[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS].to_string();
        let stray_handle = doc.allocate_handle();
        let stray = write_figure_record(
            &mut doc,
            stray_handle,
            &context,
            "STRAY",
            "Survey Site",
            &traverse,
            other,
            style,
            face,
            None,
        )
        .unwrap();
        let raw_before = entity_raw(&doc, stray);
        let err = delete_survey_figure_point(&mut doc, stray, 0).unwrap_err();
        assert!(err.to_string().contains("do not point"), "{err}");
        assert_eq!(entity_raw(&doc, stray), raw_before, "the refused update wrote nothing");
    }

    // ─── the svfigvtx capture checks (env-gated) ────────────────────────
    //
    // The 2026-12-08 vertex-edit stage capture: C:\Temp\svfigvtx holds the
    // pristine base_a.dwg (the app-written straight-2D figures TESTFIG1,
    // FIGURE 0x2678, CONFIRM-LONG-NAME) and the application's own edits of
    // FIGURE — stage_z.dwg (SetPointElevation(1, 3.5)) and stage_del.dwg
    // (DeletePIPoint). The comparisons run behind `SVFIGVTX_CAPTURES_DIR`;
    // without the variable they return and the synthetic tests above carry
    // the grammar.

    /// The capture drawings' directory, from `SVFIGVTX_CAPTURES_DIR`.
    fn vtx_dir() -> Option<std::path::PathBuf> {
        std::env::var_os("SVFIGVTX_CAPTURES_DIR").map(std::path::PathBuf::from)
    }

    /// The FIGURE record (0x2678) and its class-739 satellite (0x2677).
    fn vtx_figure(doc: &CadDocument) -> (Handle, Handle) {
        let fig = Handle::new(0x2678);
        let EntityType::Extended(x) = doc.get_entity(fig).unwrap() else {
            panic!("figure")
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            panic!("arch")
        };
        assert_eq!(a.survey_figure().unwrap().name, "FIGURE");
        (fig, Handle::new(a.typed_handles()[1].0))
    }

    #[test]
    fn the_captured_satellite_carries_bit_for_bit() {
        // the zero-change update of the app-written record: the satellite
        // re-emitted over its own carried form is the record's own bits,
        // and the figure's class stream stands verbatim
        let Some(dir) = vtx_dir() else { return };
        let mut doc = DwgReader::from_file(dir.join("base_a.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (fig, sat) = vtx_figure(&doc);
        let (class_before, sat_before) = (class_bits(&doc, fig), satellite_bits(&doc, sat));
        set_survey_figure_elevation(&mut doc, fig, 1, 0.0).unwrap();
        assert_eq!(
            class_bits(&doc, fig),
            class_before,
            "the class stream is carried verbatim"
        );
        assert_eq!(
            satellite_bits(&doc, sat),
            sat_before,
            "the satellite re-encodes bit for bit"
        );
    }

    #[test]
    fn the_captured_setpointelevation_edit_reproduces() {
        // one edit, equal to the application's own: the satellite's class
        // body bit for bit, the figure's class stream bit for bit, and the
        // graphic differing only where the application recomputes the bbox
        // corners from its survey database (the ring/origin coordinate
        // doubles; the record's own cache determines them only within the
        // shared solved-point tolerance)
        let Some(dir) = vtx_dir() else { return };
        let mut doc = DwgReader::from_file(dir.join("base_a.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (fig, sat) = vtx_figure(&doc);
        set_survey_figure_elevation(&mut doc, fig, 1, 3.5).unwrap();
        let app = DwgReader::from_file(dir.join("stage_z.dwg"))
            .unwrap()
            .read()
            .unwrap();
        // the satellite: exact
        let mine = satellite_bits(&doc, sat);
        let theirs = satellite_bits(&app, sat);
        if std::env::var("DUMP_BITS").is_ok() && mine != theirs {
            std::fs::create_dir_all("/tmp/opencode/svfigvtx/decode").unwrap();
            std::fs::write("/tmp/opencode/svfigvtx/decode/oneedit_mine_sat.txt", &mine).unwrap();
            std::fs::write("/tmp/opencode/svfigvtx/decode/oneedit_app_sat.txt", &theirs).unwrap();
        }
        assert_eq!(mine, theirs, "the satellite class body");
        // the figure's class stream: exact (the application keeps it too)
        assert_eq!(
            class_bits(&doc, fig),
            class_bits(&app, fig),
            "the class stream"
        );
        // the bbox graphic: identical here — the record's quantized node
        // bbox is the application's recomputed bbox for this figure, to
        // the bit — and the ring z values are the exact elevations
        let mine = graphic_bytes(&doc, fig);
        let theirs = graphic_bytes(&app, fig);
        if std::env::var("DUMP_BITS").is_ok() && mine != theirs {
            std::fs::create_dir_all("/tmp/opencode/svfigvtx/decode").unwrap();
            std::fs::write("/tmp/opencode/svfigvtx/decode/oneedit_mine_gfx.bin", &mine).unwrap();
            std::fs::write("/tmp/opencode/svfigvtx/decode/oneedit_app_gfx.bin", &theirs).unwrap();
        }
        assert_eq!(mine, theirs, "the bbox graphic");
        let polylines = graphic_polylines(&mine);
        assert_eq!(polylines.len(), 6);
        assert_eq!(polylines[0][0].z.to_bits(), 0.0f64.to_bits());
        assert_eq!(polylines[1][0].z.to_bits(), 3.5f64.to_bits());
    }

    #[test]
    fn the_captured_delete_leaves_the_traverse_cache_stale() {
        // the application's own DeletePIPoint (non-modal) keeps the figure
        // record's class stream verbatim — the traverse cache still reads
        // the 7 pre-delete PIs + closure while the satellite stores 6 —
        // the app-shaped fact [`delete_survey_figure_point`] reproduces;
        // the crate's insert route stays refused by name (the insert is
        // the application's modal Traverse Editor, uncapturable)
        let Some(dir) = vtx_dir() else { return };
        let doc = DwgReader::from_file(dir.join("stage_del.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let base = DwgReader::from_file(dir.join("base_a.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (fig, sat) = vtx_figure(&doc);
        assert_eq!(
            class_bits(&doc, fig),
            class_bits(&base, fig),
            "the class stream stands"
        );
        let g = doc
            .get_entity_arc(fig)
            .and_then(|e| match &*e {
                EntityType::Extended(x) => {
                    let ExtendedEntityData::Civil(a) = &x.data else {
                        return None;
                    };
                    a.survey_figure_geometry()
                }
                _ => None,
            })
            .expect("the stale record still decodes: flat bbox + planar traverse");
        assert_eq!(
            g.vertices.len(),
            8,
            "the stale traverse: 7 PIs + the closure"
        );
        let cache = doc
            .objects
            .get(&sat)
            .map(|o| match o {
                crate::objects::ObjectType::Civil(a) => a.svfigure_curve_cache().unwrap(),
                _ => panic!("satellite"),
            })
            .unwrap();
        assert_eq!(
            cache.vertices.len(),
            7,
            "the satellite: 6 stored nodes + the closing copy"
        );
    }

    /// The graphic-image section bytes of a figure record.
    fn graphic_bytes(doc: &CadDocument, h: Handle) -> Vec<u8> {
        let EntityType::Extended(x) = doc.get_entity(h).unwrap() else {
            panic!("entity")
        };
        x.common.graphic_data.clone().unwrap()
    }

    /// The satellite's handle-stream slots of `h` (typed handle, kind).
    fn satellite_refs(doc: &CadDocument, h: Handle) -> Vec<(u64, u8)> {
        match doc.objects.get(&h) {
            Some(crate::objects::ObjectType::Civil(a)) => a.typed_handles(),
            _ => panic!("satellite"),
        }
    }

    #[test]
    fn the_captured_delete_edit_reproduces() {
        // one edit, equal to the application's own: the satellite's class
        // body bit for bit, the figure's class stream bit for bit (the
        // application keeps the stale traverse, so the writer does), and
        // the bbox graphic bit for bit
        let Some(dir) = vtx_dir() else { return };
        let mut doc = DwgReader::from_file(dir.join("base_a.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (fig, sat) = vtx_figure(&doc);
        delete_survey_figure_point(&mut doc, fig, 1).unwrap();
        let app = DwgReader::from_file(dir.join("stage_del.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let mine = satellite_bits(&doc, sat);
        let theirs = satellite_bits(&app, sat);
        if std::env::var("DUMP_BITS").is_ok() && mine != theirs {
            std::fs::create_dir_all("/tmp/opencode/svfigvtx/decode").unwrap();
            std::fs::write("/tmp/opencode/svfigvtx/decode/del_mine_sat.txt", &mine).unwrap();
            std::fs::write("/tmp/opencode/svfigvtx/decode/del_app_sat.txt", &theirs).unwrap();
        }
        assert_eq!(mine, theirs, "the satellite class body");
        assert_eq!(
            class_bits(&doc, fig),
            class_bits(&app, fig),
            "the class stream (the stale traverse the application keeps)"
        );
        let mine = graphic_bytes(&doc, fig);
        let theirs = graphic_bytes(&app, fig);
        if std::env::var("DUMP_BITS").is_ok() && mine != theirs {
            std::fs::create_dir_all("/tmp/opencode/svfigvtx/decode").unwrap();
            std::fs::write("/tmp/opencode/svfigvtx/decode/del_mine_gfx.bin", &mine).unwrap();
            std::fs::write("/tmp/opencode/svfigvtx/decode/del_app_gfx.bin", &theirs).unwrap();
        }
        assert_eq!(mine, theirs, "the bbox graphic");
        // the value read: the remaining PIs equal the application's own,
        // the satellite storing one node fewer than the stale traverse
        let cache = |doc: &CadDocument| {
            doc.objects
                .get(&sat)
                .map(|o| match o {
                    crate::objects::ObjectType::Civil(a) => a.svfigure_curve_cache().unwrap(),
                    _ => panic!("satellite"),
                })
                .unwrap()
        };
        assert_eq!(cache(&doc).vertices, cache(&app).vertices, "the remaining PIs");
        assert_eq!(cache(&doc).vertices.len(), 7, "6 PIs + the closure repeat");
    }

    #[test]
    fn the_captured_delete_leaves_the_satellites_references_as_the_record_keeps_them() {
        // the unclaimed leg, documented: the application's own save
        // re-creates the satellite's grading-linked record under a new
        // handle, re-points the grading-linked slot at it and clears the
        // second site-face slot; the writer keeps the record's own. Every
        // other slot is equal.
        let Some(dir) = vtx_dir() else { return };
        let mut doc = DwgReader::from_file(dir.join("base_a.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (fig, sat) = vtx_figure(&doc);
        delete_survey_figure_point(&mut doc, fig, 1).unwrap();
        let app = DwgReader::from_file(dir.join("stage_del.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let mine = satellite_refs(&doc, sat);
        let theirs = satellite_refs(&app, sat);
        assert_eq!(mine.len(), theirs.len());
        assert_eq!(&mine[..4], &theirs[..4], "the figure, the null and the first site-face slots");
        assert_eq!(&mine[6..], &theirs[6..], "the display-component layer block");
        assert_eq!(mine[4], mine[2], "the writer keeps the record's own second site-face slot");
        assert_eq!(theirs[4], (0, 4), "the application's save clears it");
        assert_ne!(mine[5], theirs[5], "the application's save re-points the grading-linked slot at its rebuilt record");
    }

    /// The 2026-12-11 two/three-delete captures' directory, from
    /// `SVFIG2DEL_CAPTURES_DIR` (stages of the application's own
    /// non-modal `DeletePIPoint`, one vertex deleted per stage, each a
    /// fresh copy of the previous, saved by the application itself).
    fn s2d_dir() -> Option<std::path::PathBuf> {
        std::env::var_os("SVFIG2DEL_CAPTURES_DIR").map(std::path::PathBuf::from)
    }

    /// What the captured chain's satellites carry, stage by stage — the
    /// 2026-12-12 captures document the application's LATER-delete forms:
    /// stage1 is the shipped delete form; stage2 is the crossing-insert
    /// rebuild a self-intersecting deletion gets; stage3 is the collapse
    /// back to the simple form; stage4 is a delete on a hole-y simple
    /// form whose outside loop entry the record does not determine; and
    /// stage5 (a no-op deletion) shows the face list's re-order. THE
    /// EVIDENCE LEG for the refusals ([`delete_survey_figure_point`]).
    #[test]
    fn the_captured_chain_documents_the_later_delete_forms() {
        let Some(dir) = s2d_dir() else { return };
        let read = |name: &str| {
            let doc = DwgReader::from_file(dir.join(format!("{name}.dwg")))
                .unwrap()
                .read()
                .unwrap();
            let (_, sat) = vtx_figure(&doc);
            match doc.objects.get(&sat) {
                Some(crate::objects::ObjectType::Civil(a)) => (a.topology().unwrap(), a.clone()),
                _ => panic!("satellite"),
            }
        };
        // stage1: the shipped form — chain [1,3,4,5,6,7] (the hole at 2),
        // faces [1,3], next-free node 8 / face 4, entry (1,1)
        let (t, _) = read("stage1");
        let ids: Vec<i32> = t.edges[0].iter().map(|v| v.node).collect();
        assert_eq!(&ids[..6], &[1, 3, 4, 5, 6, 7], "stage1: the surviving chain ids");
        assert_eq!(t.next_node, 8);
        assert_eq!(t.face_ids, vec![1, 3]);
        assert_eq!(t.next_face, 4);
        assert_eq!(t.outside_entries, vec![(1, 1)]);
        // stage2: the self-intersection rebuild — the crossing point
        // inserted twice under the next node id (8, flags 0xc30), the
        // faces split ([1,4,5], next-free 6), the outside entry moved to
        // the split anchor (4,0)
        let (t, _) = read("stage2");
        let ids: Vec<i32> = t.edges[0].iter().map(|v| v.node).collect();
        assert_eq!(
            &ids[..7],
            &[1, 8, 4, 5, 8, 6, 7],
            "stage2: the crossing inserted twice under node id 8"
        );
        assert_eq!(t.next_node, 9);
        assert_eq!(t.face_ids, vec![1, 4, 5]);
        assert_eq!(t.next_face, 6);
        assert_eq!(t.outside_entries, vec![(4, 0)]);
        let c30 = t.edges[0].iter().filter(|v| v.flags == 0xc30).count();
        assert_eq!(c30, 2, "stage2: both inserted nodes carry the 0xc30 flags");
        // stage3: the collapse back to the simple form — the sliver nodes
        // gone, one more face id consumed (next_face 6 -> 7, faces [1,6])
        let (t, _) = read("stage3");
        let ids: Vec<i32> = t.edges[0].iter().map(|v| v.node).collect();
        assert_eq!(&ids[..4], &[1, 5, 6, 7], "stage3: the collapsed chain");
        assert_eq!(t.next_node, 9, "stage3: the next-free node id stands");
        assert_eq!(t.face_ids, vec![1, 6]);
        assert_eq!(t.next_face, 7);
        assert_eq!(t.outside_entries, vec![(1, 1)]);
        // stage4: a delete on the hole-y simple form — every id/counter
        // follows the record's own, but the outside entry is re-selected
        // ((1,1) -> (1,0)); the record does not determine it
        let (t, _) = read("stage4");
        let ids: Vec<i32> = t.edges[0].iter().map(|v| v.node).collect();
        assert_eq!(&ids[..3], &[1, 6, 7], "stage4: the surviving chain ids");
        assert_eq!(t.face_ids, vec![1, 7]);
        assert_eq!(t.next_face, 8);
        assert_eq!(t.outside_entries, vec![(1, 0)], "stage4: the re-selected entry");
        // stage5: a no-op deletion whose save still re-orders the face
        // list and consumes a face id
        let (t, _) = read("stage5");
        assert_eq!(t.face_ids, vec![8, 1], "stage5: the face list re-ordered");
        assert_eq!(t.next_face, 9);
    }

    /// The captured stages against the writer: the one-edit update IS the
    /// application's own first delete (bit for bit), and the later deletes
    /// are refused by name — the self-intersection rebuild (stage2) and
    /// the hole-y form's re-selected loop entry (stages 3, 4).
    #[test]
    fn the_captured_stages_name_the_writers_bounds() {
        let Some(dir) = s2d_dir() else { return };
        // one edit from the create form: bit for bit the application's own
        let mut doc = DwgReader::from_file(dir.join("base_a.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (fig, sat) = vtx_figure(&doc);
        delete_survey_figure_point(&mut doc, fig, 1).unwrap();
        let app = DwgReader::from_file(dir.join("stage1.dwg"))
            .unwrap()
            .read()
            .unwrap();
        assert_eq!(satellite_bits(&doc, sat), satellite_bits(&app, sat), "stage1: the satellite class body");
        assert_eq!(class_bits(&doc, fig), class_bits(&app, fig), "stage1: the class stream");
        assert_eq!(graphic_bytes(&doc, fig), graphic_bytes(&app, fig), "stage1: the bbox graphic");
        // the same edit against the app's own 2026-12-08 stage capture
        if let Some(vtx) = vtx_dir() {
            let old = DwgReader::from_file(vtx.join("stage_del.dwg")).unwrap().read().unwrap();
            assert_eq!(satellite_bits(&doc, sat), satellite_bits(&old, sat), "stage_del: the satellite class body");
        }
        // a deletion that would self-intersect the ring: the application's
        // own record (stage2) is the crossing-insert rebuild — refused
        let mut doc = DwgReader::from_file(dir.join("stage1.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (fig, sat) = vtx_figure(&doc);
        let err = delete_survey_figure_point(&mut doc, fig, 1).unwrap_err();
        assert!(
            err.to_string().contains("self-intersect"),
            "the self-intersection refusal: {err}"
        );
        assert_eq!(
            satellite_bits(&doc, sat),
            satellite_bits(&app, sat),
            "the refusal left the satellite as it was"
        );
        // a satellite with holes: refused by name (the re-selected loop
        // entry the record does not determine — stages 4 and 5)
        for name in ["stage3", "stage4"] {
            let mut doc = DwgReader::from_file(dir.join(format!("{name}.dwg")))
                .unwrap()
                .read()
                .unwrap();
            let (fig, _sat) = vtx_figure(&doc);
            let err = delete_survey_figure_point(&mut doc, fig, 1).unwrap_err();
            assert!(
                err.to_string().contains("holes from an earlier delete"),
                "{name}: the hole-y refusal: {err}"
            );
        }
    }

    /// The one-edit update's idempotence on the stage capture: the
    /// deleted state re-reads from a saved file unchanged — the records
    /// the writer applied are stable through the file gate.
    #[test]
    fn the_captured_delete_survives_a_save_reopen() {
        let Some(dir) = vtx_dir() else { return };
        let mut doc = DwgReader::from_file(dir.join("base_a.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (fig, sat) = vtx_figure(&doc);
        delete_survey_figure_point(&mut doc, fig, 1).unwrap();
        let (sat_bits, class_bits_before, graphic_before) = (
            satellite_bits(&doc, sat),
            class_bits(&doc, fig),
            graphic_bytes(&doc, fig),
        );
        let path = std::env::temp_dir().join(format!("civil-svfig-del-cap-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(satellite_bits(&back, sat), sat_bits, "the satellite class body survives");
        assert_eq!(class_bits(&back, fig), class_bits_before, "the stale traverse survives");
        assert_eq!(graphic_bytes(&back, fig), graphic_before, "the bbox graphic survives");
    }
    #[test]
    fn inserts_a_built_figures_vertex() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "INS", &SYNTH_STRAIGHT_PIS);
        let (class_before, graphic_before) = (class_bits(&doc, fig), graphic_bytes(&doc, fig));
        insert_survey_figure_point(&mut doc, fig, 1, 1250.0, 830.0).unwrap();
        // the figure record untouched: the stale traverse and the bbox
        // graphic are the application's own recorded form (an
        // inside-the-box insert moves neither)
        assert_eq!(class_bits(&doc, fig), class_before);
        assert_eq!(graphic_bytes(&doc, fig), graphic_before);
        let EntityType::Extended(x) = doc.get_entity(fig).unwrap() else { panic!("figure") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
        assert_eq!(a.survey_figure_geometry().unwrap().vertices.len(), SYNTH_STRAIGHT_PIS.len() + 1);
        // the satellite: the new node at index 1, the others in order,
        // the closure repeat regenerated, every bulge zero
        let cache = match doc.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.svfigure_curve_cache().unwrap(),
            _ => panic!("satellite"),
        };
        assert_eq!(cache.figure, fig.value());
        let mut expect: Vec<Vector3> = SYNTH_STRAIGHT_PIS
            .iter()
            .map(|p| Vector3::new(p.0, p.1, 0.0))
            .collect();
        expect.insert(1, Vector3::new(1250.0, 830.0, 0.0));
        expect.push(expect[0]);
        assert_eq!(cache.vertices, expect);
        assert_eq!(cache.bulges, vec![0.0; expect.len()]);
        // the topology reads the spliced chain: one edge, its edit mark set
        let t = doc.objects.get(&sat).and_then(|o| match o {
            crate::objects::ObjectType::Civil(a) => a.topology(),
            _ => None,
        });
        assert_eq!(t.as_ref().map(|t| t.edge_flags.len()), Some(1));
        assert_eq!(t.as_ref().map(|t| t.edge_flags[0] & 0x800 != 0), Some(true));
    }

    /// The inserted state survives a save/reopen unchanged: the spliced
    /// record forms are stable through the file gate (the update's
    /// idempotence leg).
    #[test]
    fn the_insert_update_survives_a_save_reopen() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "INS", &SYNTH_STRAIGHT_PIS);
        insert_survey_figure_point(&mut doc, fig, 1, 1250.0, 830.0).unwrap();
        let (sat_bits, class_before, graphic_before) = (
            satellite_bits(&doc, sat),
            class_bits(&doc, fig),
            graphic_bytes(&doc, fig),
        );
        let path = std::env::temp_dir().join(format!("civil-svfig-ins-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(satellite_bits(&back, sat), sat_bits, "the spliced satellite survives");
        assert_eq!(class_bits(&back, fig), class_before, "the untouched figure survives");
        assert_eq!(graphic_bytes(&back, fig), graphic_before, "the graphic survives");
        let cache = match back.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.svfigure_curve_cache().unwrap(),
            _ => panic!("satellite"),
        };
        assert_eq!(cache.vertices.len(), SYNTH_STRAIGHT_PIS.len() + 2);
        assert_eq!(cache.vertices[1].x, 1250.0);
    }

    #[test]
    fn the_insert_update_refuses_by_name() {
        let (mut doc, face, _display, style) = setup();
        // unknown handle, and the coordinate gates first
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "INS", &SYNTH_STRAIGHT_PIS);
        assert!(matches!(
            insert_survey_figure_point(&mut doc, Handle::new(0xdead), 1, 1.0, 1.0),
            Err(_)
        ));
        let err = insert_survey_figure_point(&mut doc, fig, 1, f64::NAN, 1.0).unwrap_err();
        assert!(err.to_string().contains("must be finite"), "{err}");
        let err = insert_survey_figure_point(&mut doc, fig, 1, 1.0, f64::INFINITY).unwrap_err();
        assert!(err.to_string().contains("must be finite"), "{err}");
        // index 0 (the head bookkeeping), the last index (the terminator)
        // and past the range
        let err = insert_survey_figure_point(&mut doc, fig, 0, 1250.0, 830.0).unwrap_err();
        assert!(err.to_string().contains("before the first vertex"), "{err}");
        let err = insert_survey_figure_point(&mut doc, fig, 4, 1250.0, 830.0).unwrap_err();
        assert!(err.to_string().contains("out of range"), "{err}");
        assert!(matches!(
            insert_survey_figure_point(&mut doc, fig, 40, 1250.0, 830.0),
            Err(_)
        ));
        // a curved figure (the recorded wall)
        let (cfig, _csat) = add_survey_figure_curved(
            &mut doc,
            face,
            style,
            "CURVED",
            "Survey Site",
            &SYNTH_CURVED_PIS,
            SYNTH_CURVED_BULGE,
            None,
        )
        .unwrap();
        let err = insert_survey_figure_point(&mut doc, cfig, 1, 1250.0, 830.0).unwrap_err();
        assert!(err.to_string().contains("curved survey figure is not rewritten"), "{err}");
        // a figure whose display-style slots point at a satellite tied
        // to another figure: the association does not walk
        let other = doc.allocate_handle();
        let tied = doc.allocate_handle();
        write_curve_cache_satellite(
            &mut doc,
            other,
            tied,
            face,
            &SYNTH_CURVED_PIS[..2],
            &[0.0, 0.0],
            &[],
        )
        .unwrap();
        let mut traverse = SYNTH_STRAIGHT_PIS.to_vec();
        traverse.push(SYNTH_STRAIGHT_PIS[0]);
        let context = SYNTH_STRAIGHT_STREAM[CONTEXT_AT..CONTEXT_AT + CONTEXT_BITS].to_string();
        let stray_handle = doc.allocate_handle();
        let stray = write_figure_record(
            &mut doc,
            stray_handle,
            &context,
            "STRAY",
            "Survey Site",
            &traverse,
            other,
            style,
            face,
            None,
        )
        .unwrap();
        let raw_before = entity_raw(&doc, stray);
        let err = insert_survey_figure_point(&mut doc, stray, 1, 1250.0, 830.0).unwrap_err();
        assert!(err.to_string().contains("do not point"), "{err}");
        assert_eq!(entity_raw(&doc, stray), raw_before, "the refused update wrote nothing");
        // a satellite of another edit state: after one insert the marks
        // are the edited form's and a second insert refuses by name —
        // the app form of an edit on an edited satellite is not recorded
        insert_survey_figure_point(&mut doc, fig, 1, 1250.0, 830.0).unwrap();
        let sat_bits = satellite_bits(&doc, sat);
        let err = insert_survey_figure_point(&mut doc, fig, 2, 1250.0, 830.0).unwrap_err();
        assert!(err.to_string().contains("another edit state"), "{err}");
        assert_eq!(satellite_bits(&doc, sat), sat_bits, "the refused insert wrote nothing");
        // a post-delete satellite: the deleted record's holed ids do not
        // confirm the contiguous chain the insert splices (the #1163
        // lesson's derived-id rule, one edit later)
        let (dfig, _dsat) = write_straight_pair(&mut doc, face, style, "DEL", &SYNTH_STRAIGHT_PIS);
        delete_survey_figure_point(&mut doc, dfig, 1).unwrap();
        let err = insert_survey_figure_point(&mut doc, dfig, 1, 1250.0, 830.0).unwrap_err();
        assert!(
            err.to_string()
                .contains("does not read as the recorded single-edge form"),
            "{err}"
        );
    }

    #[test]
    fn moves_a_built_figures_vertex() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "MOV", &SYNTH_STRAIGHT_PIS);
        let class_before = class_bits(&doc, fig);
        move_survey_figure_vertex(&mut doc, fig, 1, 1250.0, 830.0).unwrap();
        // the figure record: the traverse cache re-synced to the
        // satellite's values (the moved one in place), the head and
        // trailer carried
        let EntityType::Extended(x) = doc.get_entity(fig).unwrap() else { panic!("figure") };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
        let g = a.survey_figure_geometry().unwrap();
        assert_eq!(g.vertices.len(), SYNTH_STRAIGHT_PIS.len() + 1);
        assert_eq!((g.vertices[1].x, g.vertices[1].y), (1250.0, 830.0));
        assert_eq!(g.vertices[0].x, SYNTH_STRAIGHT_PIS[0].0);
        assert_eq!(g.vertices[0].y, SYNTH_STRAIGHT_PIS[0].1);
        assert_ne!(class_bits(&doc, fig), class_before, "the traverse moved");
        // the satellite: the mapped stored vertex moved, the marks set
        let cache = match doc.objects.get(&sat) {
            Some(crate::objects::ObjectType::Civil(a)) => a.svfigure_curve_cache().unwrap(),
            _ => panic!("satellite"),
        };
        assert_eq!(cache.figure, fig.value());
        assert_eq!((cache.vertices[1].x, cache.vertices[1].y), (1250.0, 830.0));
        assert_eq!(cache.vertices[2].x, SYNTH_STRAIGHT_PIS[2].0);
        let t = doc.objects.get(&sat).and_then(|o| match o {
            crate::objects::ObjectType::Civil(a) => a.topology(),
            _ => None,
        });
        assert_eq!(t.as_ref().map(|t| t.edge_flags[0] & 0x800 != 0), Some(true));
        // the graphic: the flat ring over the moved nodes' bbox
        let rings = graphic_polylines(&x.common.graphic_data.as_ref().unwrap());
        assert_eq!(rings.len(), 1);
        let (min_x, _max_x) = (
            SYNTH_STRAIGHT_PIS.iter().map(|p| p.0).fold(f64::INFINITY, f64::min).min(1250.0),
            SYNTH_STRAIGHT_PIS.iter().map(|p| p.0).fold(f64::NEG_INFINITY, f64::max).max(1250.0),
        );
        assert!(rings[0].iter().any(|p| p.x == quantize(min_x)));
    }

    /// The moved state survives a save/reopen unchanged: both rewritten
    /// record forms stable through the file gate (the update's
    /// idempotence leg).
    #[test]
    fn the_move_update_survives_a_save_reopen() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "MOV", &SYNTH_STRAIGHT_PIS);
        move_survey_figure_vertex(&mut doc, fig, 1, 1250.0, 830.0).unwrap();
        let (sat_bits, class_bits_before, graphic_before) = (
            satellite_bits(&doc, sat),
            class_bits(&doc, fig),
            graphic_bytes(&doc, fig),
        );
        let path = std::env::temp_dir().join(format!("civil-svfig-mov-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        if let Err(e) = std::fs::remove_file(&path) {
            eprintln!("the temp drawing {path:?} stayed: {e}");
        }
        assert_eq!(satellite_bits(&back, sat), sat_bits, "the spliced satellite survives");
        assert_eq!(class_bits(&back, fig), class_bits_before, "the re-synced traverse survives");
        assert_eq!(graphic_bytes(&back, fig), graphic_before, "the graphic survives");
        let g = match back.get_entity(fig) {
            Some(EntityType::Extended(x)) => {
                let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
                a.survey_figure_geometry().unwrap()
            }
            _ => panic!("figure"),
        };
        assert_eq!((g.vertices[1].x, g.vertices[1].y), (1250.0, 830.0));
    }

    #[test]
    fn the_move_update_refuses_by_name() {
        let (mut doc, face, _display, style) = setup();
        let (fig, sat) = write_straight_pair(&mut doc, face, style, "MOV", &SYNTH_STRAIGHT_PIS);
        // the coordinate gates and the range
        let err = move_survey_figure_vertex(&mut doc, fig, 1, f64::NAN, 1.0).unwrap_err();
        assert!(err.to_string().contains("must be finite"), "{err}");
        let err = move_survey_figure_vertex(&mut doc, fig, 4, 1250.0, 830.0).unwrap_err();
        assert!(err.to_string().contains("out of range"), "{err}");
        assert!(matches!(move_survey_figure_vertex(&mut doc, fig, 40, 1.0, 1.0), Err(_)));
        // a curved figure (the recorded wall)
        let (cfig, _csat) = add_survey_figure_curved(
            &mut doc,
            face,
            style,
            "CURVED",
            "Survey Site",
            &SYNTH_CURVED_PIS,
            SYNTH_CURVED_BULGE,
            None,
        )
        .unwrap();
        let err = move_survey_figure_vertex(&mut doc, cfig, 1, 1250.0, 830.0).unwrap_err();
        assert!(err.to_string().contains("curved survey figure is not rewritten"), "{err}");
        // a moved satellite of another edit state: the moved marks are
        // the edited form's, and a second move refuses by name — the app
        // form of a move on an edited satellite is not recorded
        move_survey_figure_vertex(&mut doc, fig, 1, 1250.0, 830.0).unwrap();
        let sat_bits = satellite_bits(&doc, sat);
        let (fig_bits, fig_graphic) = (class_bits(&doc, fig), graphic_bytes(&doc, fig));
        let err = move_survey_figure_vertex(&mut doc, fig, 2, 1260.0, 840.0).unwrap_err();
        assert!(err.to_string().contains("another edit state"), "{err}");
        assert_eq!(satellite_bits(&doc, sat), sat_bits, "the refused move wrote nothing");
        assert_eq!(class_bits(&doc, fig), fig_bits);
        assert_eq!(graphic_bytes(&doc, fig), fig_graphic);
    }

    #[test]
    fn the_captured_move_edit_reproduces() {
        // one edit, equal to the application's own grip drag: the
        // satellite's class body bit for bit (the moved node's doubles
        // re-encoded in place, the marks the insert's edit carries), the
        // figure record's traverse cache re-synced to the satellite's
        // values bit for bit with the head, context and trailer carried —
        // on this edit route the application moves no per-figure stamp —
        // and the graphic unchanged (the drag stays inside the box)
        let Some(dir) = std::env::var_os("USERCLICKS_CAPTURES_DIR").map(std::path::PathBuf::from)
        else {
            return;
        };
        let base_doc = DwgReader::from_file(dir.join("3_svfig_grip.dwg")).unwrap().read().unwrap();
        let app_doc = DwgReader::from_file(dir.join("3_svfig_grip_done.dwg")).unwrap().read().unwrap();
        // the typed input: the dragged vertex is the one traverse entry
        // whose coordinates moved between the pair, its new position read
        // from the application's edited record at run time (no captured
        // byte, handle or session data ships)
        let (app_fig, _app_sat) = capture_figure(&app_doc);
        let (index, x, y) = {
            let g = match base_doc.get_entity(capture_figure(&base_doc).0) {
                Some(EntityType::Extended(x)) => {
                    let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
                    a.survey_figure_geometry().unwrap()
                }
                _ => panic!("figure"),
            };
            let g2 = match app_doc.get_entity(app_fig) {
                Some(EntityType::Extended(x)) => {
                    let ExtendedEntityData::Civil(a) = &x.data else { panic!("arch") };
                    a.survey_figure_geometry().unwrap()
                }
                _ => panic!("figure"),
            };
            let moved = (0..g.vertices.len()).find(|&i| {
                (g.vertices[i].x - g2.vertices[i].x).abs() > 1e-9
                    || (g.vertices[i].y - g2.vertices[i].y).abs() > 1e-9
            });
            let i = moved.unwrap_or_else(|| panic!("the dragged traverse entry"));
            (i, g2.vertices[i].x, g2.vertices[i].y)
        };
        let mut doc = base_doc.clone();
        let (fig, sat) = capture_figure(&doc);
        move_survey_figure_vertex(&mut doc, fig, index, x, y).unwrap();
        // the satellite: bit for bit
        let mine = satellite_bits(&doc, sat);
        let theirs = satellite_bits(&app_doc, sat);
        if std::env::var("DUMP_BITS").is_ok() && mine != theirs {
            if let Err(dump_err) = std::fs::create_dir_all("/tmp/opencode/insdecode")
                .and_then(|()| std::fs::write(format!("/tmp/opencode/insdecode/mov_mine_sat.txt"), &mine))
                .and_then(|()| std::fs::write(format!("/tmp/opencode/insdecode/mov_theirs_sat.txt"), &theirs))
            {
                eprintln!("the debug bit dump stayed unwritten: {dump_err}");
            }
        }
        assert_eq!(mine.len(), theirs.len(), "the class body's width");
        assert_eq!(mine, theirs, "the satellite class body");
        // the handle stream: the cleared slot, the kept slot and layers
        let refs = |d: &CadDocument, h: Handle| match d.objects.get(&h) {
            Some(crate::objects::ObjectType::Civil(a)) => a.typed_handles(),
            _ => panic!("satellite"),
        };
        let (mr, ar) = (refs(&doc, sat), refs(&app_doc, sat));
        assert_eq!(mr, ar, "the handle stream");
        // the figure record: bit for bit (the traverse re-synced, no
        // stamp on this route)
        assert_eq!(class_bits(&doc, fig), class_bits(&app_doc, fig), "the figure record");
        // the graphic: the drag stays inside the box
        assert_eq!(graphic_bytes(&doc, fig), graphic_bytes(&app_doc, fig));
    }

    /// The userclicks capture's CONFIRM-LONG-NAME figure and its
    /// curve-cache satellite, found by name and the recorded association
    /// (no recorded handle pinned here).
    fn capture_figure(doc: &CadDocument) -> (Handle, Handle) {
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name != "AECC_SVFIGURE" {
                continue;
            }
            let Some(f) = a.survey_figure() else { continue };
            if f.name.starts_with("CONFIRM-LONG-NAME") {
                let refs = a.typed_handles();
                return (x.common.handle, Handle::new(refs[1].0));
            }
        }
        panic!("the capture figure");
    }

    #[test]
    fn the_captured_insert_edit_reproduces() {
        // one edit, equal to the application's own: the satellite's class
        // body bit for bit (the splice is the recorded insert form), the
        // figure record untouched — against the application's one delta,
        // the per-figure block's tail the writer names as its residue,
        // confined to its window — and the bbox graphic (an
        // inside-the-box insert moves none)
        let Some(dir) = std::env::var_os("USERCLICKS_CAPTURES_DIR").map(std::path::PathBuf::from)
        else {
            return;
        };
        let base_doc = DwgReader::from_file(dir.join("2_svfig_insert.dwg")).unwrap().read().unwrap();
        let app_doc = DwgReader::from_file(dir.join("2_svfig_insert_done.dwg")).unwrap().read().unwrap();
        // the typed input: the new vertex read from the application's
        // edited satellite at run time (no captured byte ships)
        let (app_fig, app_sat) = capture_figure(&app_doc);
        let (x, y) = {
            let a = match app_doc.objects.get(&app_sat) {
                Some(crate::objects::ObjectType::Civil(a)) => a,
                _ => panic!("satellite"),
            };
            let v = a.svfigure_curve_cache().unwrap().vertices[1];
            (v.x, v.y)
        };
        assert_eq!(
            app_doc.objects.get(&app_sat).and_then(|o| match o {
                crate::objects::ObjectType::Civil(a) => a.svfigure_curve_cache(),
                _ => None,
            })
            .unwrap()
            .figure,
            app_fig.value()
        );
        let mut doc = base_doc.clone();
        let (fig, sat) = capture_figure(&doc);
        insert_survey_figure_point(&mut doc, fig, 1, x, y).unwrap();
        // the satellite: bit for bit
        let mine = satellite_bits(&doc, sat);
        let theirs = satellite_bits(&app_doc, sat);
        if std::env::var("DUMP_BITS").is_ok() && mine != theirs {
            std::fs::create_dir_all("/tmp/opencode/insdecode").unwrap();
            std::fs::write("/tmp/opencode/insdecode/ins_mine_sat.txt", &mine).unwrap();
            std::fs::write("/tmp/opencode/insdecode/ins_theirs_sat.txt", &theirs).unwrap();
        }
        assert_eq!(mine.len(), theirs.len(), "the class body's width");
        assert_eq!(mine, theirs, "the satellite class body");
        // the handle stream: the cleared site-face slot, the kept slot
        // and the display-component layers as the record keeps them
        let refs = |d: &CadDocument, h: Handle| match d.objects.get(&h) {
            Some(crate::objects::ObjectType::Civil(a)) => a.typed_handles(),
            _ => panic!("satellite"),
        };
        let (mr, ar) = (refs(&doc, sat), refs(&app_doc, sat));
        assert_eq!(mr.len(), ar.len());
        assert_eq!(mr[4], (0, 4), "the cleared slot");
        assert_eq!(&mr[..4], &ar[..4], "the anchor and the display slots");
        assert_eq!(&mr[5..], &ar[5..], "the kept slot and the layers");
        // the figure record: untouched by the writer; the application's
        // only delta (the named residue) confined to its window
        let mine_fig = class_bits(&doc, fig);
        assert_eq!(mine_fig, class_bits(&base_doc, fig), "the figure record untouched");
        let theirs_fig = class_bits(&app_doc, fig);
        assert_eq!(mine_fig.len(), theirs_fig.len());
        let diffs: Vec<usize> = mine_fig
            .bytes()
            .zip(theirs_fig.bytes())
            .enumerate()
            .filter(|(_, (a, b))| a != b)
            .map(|(i, _)| i)
            .collect();
        assert!(!diffs.is_empty(), "the application re-encodes the stamp");
        assert!(
            diffs.iter().all(|i| (371..443).contains(i)),
            "the stamp's differing bits {:?} leave the named window",
            diffs.first(),
        );
        // the graphic: the capture's insert is inside the bbox
        assert_eq!(graphic_bytes(&doc, fig), graphic_bytes(&base_doc, fig));
        assert_eq!(graphic_bytes(&app_doc, fig), graphic_bytes(&base_doc, fig));
    }
}
