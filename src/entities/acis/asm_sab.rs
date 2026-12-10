//! The `ASM BinaryFile4` SAB emitter: a typed B-rep model in, stream bytes out.
//!
//! Autodesk ShapeManager's binary SAB ("Standard ACIS Binary", magic
//! `ASM BinaryFile4`) is the modeler payload Civil 3D embeds in graded-site
//! containers — the format the crate's regular
//! [`SabReader`](super::SabReader) already parses (see PR #852's
//! `element_solids()` route). This module is the write side:
//! [`AsmSabWriter::write`] serializes an owned, typed B-rep model
//! ([`AsmModel`]) to those bytes, and [`AsmSabReader::read`] decodes them
//! back — the pair is the byte-exact pivot of the format.
//!
//! There is **one SAB codec**: the typed model is written through the
//! crate's [`SabWriter`](super::SabWriter) (its `write_asm4` entry — the
//! header words, the `0x0C` prefix + reserved long framing and the end
//! word live there) and read through [`SabReader`](super::SabReader) (its
//! raw-token entry). This layer owns only the typed grammar: the class
//! fields to tokens, and the tokens back to class fields.
//!
//! # The format (public grammar, per the validated emitter spec)
//!

//! ```text
//! header:  "ASM BinaryFile4"                      (the trailing 4 = ref width variant)
//!          4 × u32 LE words: (22300, 0, 2, 4)     constant in 22/22; words 1–2 UNKNOWN
//!          3 × string: 0x07 + u8 len + utf-8      product id, ASM version, c-locale timestamp
//!          3 × double: 0x06 + f64 LE              25.4 mm/unit, resabs 1e-6, resnor 1e-10
//! record:  lineage  prefix  class fields  0x11
//!   lineage: '-'-joined class parts; every part except the last is
//!            0x0E + u8 len + utf-8, the last is 0x0D (`plane-surface`
//!            = 0E 05 "plane" 0D 07 "surface")
//!   prefix: 0x0C + i32 (attribute-chain ref, −1 = none), then
//!           0x04 + u32 0xFFFFFFFF (reserved long; constant 8326/8326)
//!   boolean tags: 0x0A = true, 0x0B = false — NOTE the polarity is the
//!            mirror of classic SAB, where 0x0A is false; pinned by the
//!            corpus (the straight-curve ranges and the cone's v-range
//!            pairs put the true flags exactly where values follow).
//!            No second tag set exists for this: the mapping is the same
//!            per-field keyword mapping the classic records use (see
//!            `t_bool` here and the wire-side case in `SabWriter`)
//! end:     0E "End" 0E "of" 0E "ASM" 0D "data"  0x40  u32 0x189001E9
//!          (constant 22/22; not a checksum of the content)
//! ```
//!
//! # The proof and where it lives
//!
//! A tag-faithful writer driven by this grammar re-emits the 22 captured
//! ShapeManager streams of the tutorial graded sites byte-identical, which
//! proves the grammar complete for the corpus. Nothing extracted from the
//! tutorial drawings ships in the repository (the vendor-content ruling of
//! PRs #852/#856): `tests/asm_sab_emit.rs` emits and reads back a
//! hand-built body from made-up values byte-identically, and the 22-stream
//! corpus comparison (decode → emit → byte-compare over the streams the
//! six graded containers carry) runs behind `ACADRUST_CIVIL_TUTORIALS_DIR`,
//! the environment variable pointing at the local Civil Tutorials Drawings
//! folder.
//!
//! References are **absolute 0-based record indexes** (i32) over the record
//! stream in file order — the `asmheader` record is index 0, the end marker
//! is counted but never referenced; −1 is null; forward and backward refs
//! both occur. Subtype-internal tokens do not affect indexing.
//!
//! Every entity class (except `asmheader`) opens with an unnamed head ref
//! (−1 in every captured record). The per-class field grammar (field order
//! is positional and exact):
//!
//! | class (lineage) | fields after the prefix |
//! |-----------------|-------------------------|
//! | `asmheader` | string version |
//! | `body` | ref head, **ref first-lump**, ref, ref |
//! | `lump` | ref head, ref next-lump, **ref shell**, **ref body** |
//! | `shell` | ref ×3, **ref first-face**, ref, **ref lump** |
//! | `face` | ref prev, ref next-face, **ref loop**, **ref shell**, ref, **ref surface**, bool sense, bool side [, bool] |
//! | `loop` | ref ×2, **ref first-coedge**, **ref face** |
//! | `coedge` | ref head, **ref next, ref prev**, ref partner, **ref edge**, bool sense, **ref loop**, long, ref pcurve |
//! | `edge` | ref head, **ref start-vertex**, f64 start-param, **ref end-vertex**, f64 end-param, ref coedge, **ref curve**, bool, string marker |
//! | `vertex` | ref head, **ref edge**, long, **ref point** |
//! | `point` | ref head, position |
//! | `straight-curve` | ref head, **position, direction**, then either `false false` (unbounded) or `true f64 true f64` (parameter range) |
//! | `ellipse-curve` | ref head, **position, normal, major-axis**, f64 ratio, bool ×2 |
//! | `plane-surface` | ref head, **position (origin), normal, u-direction**, bool ×5 |
//! | `cone-surface` | ref head, **apex, axis, major-axis**, f64 ratio, bool ×2, f64 cos, f64 sin, f64 major-radius, bool, 4 × (bool, f64) |
//! | `pcurve` | ref head, long kind, then either **ref surface** (kind 1) or an inline surface block (kind 0), f64 ×2 tolerances |
//! | `spline-surface` | ref head, bool, subtype block (`net_spl_sur`), trailing tokens |
//! | `intcurve-curve` | ref head, bool, subtype block(s) with exact-internal data |
//! | `name_attrib-gen-attrib` | ref ×2, **ref owner**, enum ×4, string text |
//!
//! The `tcoedge-coedge` / `tedge-edge` / `tvertex-vertex` lineages are the
//! tolerant forms of `coedge` / `edge` / `vertex`: identical head grammar,
//! plus a trailing extension (an extra f64/int on the edge and vertex; a
//! fit-data tail carrying an inline `intcurve` block on the coedge). The
//! extension is preserved token-exactly as [`AsmToken`]s, not interpreted.
//!
//! # What this is not
//!
//! The emitter is the **format-level** capability. It does not generate
//! solution contents (which faces a grading engine produces, the app-private
//! solution-state words around each stream) — the per-grading B-reps come
//! from the capture route (PR #852's `element_solids()`), and this module
//! gives them a byte-faithful typed form and a write path.
//!
//! Honest bounds carried from the validated spec: the header's words 1–2
//! (0, 2) and the end word `0x189001E9` are corpus constants whose semantics
//! are undetermined (the end word matches 22/22 and is verified on decode);
//! the `edge` marker string (`unknown`/`tangent`) reads as a convexity-like
//! marker but is unnamed; the `face` 2-vs-3-bool variant trigger and the
//! `vertex` long are positional facts. Subtype-block interiors
//! (`net_spl_sur`, `par_int_cur`, `exp_par_cur`, …) are preserved exactly as
//! typed tokens — naming their internals is follow-up work.

/// A reference: an absolute 0-based record index, or −1 for null.
pub type AsmRef = i32;

use super::sab::{
    asm4_end_word, tags, SabError, SabReader, SabWriter, ASM4_END_WORD, ASM_BINARY_FILE4_MAGIC,
    ASM_BINARY_FILE_MAGIC,
};
use super::types::{SatDocument, SatHeader, SatPointer, SatRecord, SatToken, SatVersion};

// ============================================================================
// Typed model
// ============================================================================

/// A typed B-rep model of one `ASM BinaryFile4` stream: the file header plus
/// the entity records in stream order. References in the records are indexes
/// into [`entities`](AsmModel::entities) (the `asmheader` record included, so
/// a body typically sits at index 1); the end marker is not a record.
#[derive(Clone, Debug, PartialEq)]
pub struct AsmModel {
    /// The file-level header (words, strings, tolerances, end word).
    pub header: AsmHeader,
    /// The entity records, in stream order; index `i` here is record `i` on
    /// the wire. The `asmheader` record is a regular entry (usually index 0).
    pub entities: Vec<AsmEntity>,
}

/// The file header of an `ASM BinaryFile4` stream.
#[derive(Clone, Debug, PartialEq)]
pub struct AsmHeader {
    /// The 4 header words. Corpus value: `(22300, 0, 2, 4)` — word 0 is the
    /// save-format version, word 3 the reference width (this module verifies
    /// 4 and refuses other widths). **Words 1–2 are UNKNOWN**: constant in
    /// 22/22 streams, meaning undetermined; they are carried verbatim.
    pub words: [u32; 4],
    /// Product id string (corpus: `"Autodesk AutoCAD"`).
    pub product_id: String,
    /// Kernel version string (corpus: `"ASM 229.2.0.65535 NT"`).
    pub product_version: String,
    /// Save timestamp in c-locale form (`"Mon Feb  6 04:27:39 2023"` — note
    /// the double space for a single-digit day).
    pub timestamp: String,
    /// The three tolerance doubles (corpus: mm per drawing unit 25.4,
    /// `resabs` 1e-6, `resnor` 1e-10).
    pub tolerances: [f64; 3],
    /// The end-marker word; the corpus constant
    /// [`ASM4_END_WORD`](super::sab::ASM4_END_WORD), verified on decode
    /// (semantics unknown — it is not a checksum of the content).
    pub end_word: u32,
}

impl Default for AsmHeader {
    /// The corpus header words, kernel version and tolerances, with this
    /// library's product id and a neutral timestamp (as [`SatHeader::new`]
    /// writes) in place of a recorded session's. Callers producing their
    /// own streams may set their own product id and timestamp.
    ///
    /// [`SatHeader::new`]: super::types::SatHeader::new
    fn default() -> Self {
        AsmHeader {
            words: [22300, 0, 2, 4],
            product_id: "acadrust".to_string(),
            product_version: "ASM 229.2.0.65535 NT".to_string(),
            timestamp: "Thu Jan  1 00:00:00 2023".to_string(),
            tolerances: [25.4, 1e-06, 1e-10],
            end_word: super::sab::ASM4_END_WORD,
        }
    }
}

impl AsmModel {
    /// Append an entity with no attribute chain; returns its record index
    /// (use it for the references other records hold).
    pub fn push(&mut self, class: AsmClass) -> i32 {
        self.entities.push(AsmEntity { attribute: -1, class });
        (self.entities.len() - 1) as i32
    }
}

impl Default for AsmModel {
    /// An empty model with the corpus header.
    fn default() -> Self {
        AsmModel { header: AsmHeader::default(), entities: Vec::new() }
    }
}

/// One entity record: the attribute-chain prefix plus the typed class.
#[derive(Clone, Debug, PartialEq)]
pub struct AsmEntity {
    /// The prefix attribute-chain reference (the `0x0C` prefix field):
    /// the index of the `name_attrib-gen-attrib` record that owns this
    /// entity, or −1 for none.
    pub attribute: AsmRef,
    /// The class and its fields.
    pub class: AsmClass,
}

/// The entity classes of the captured corpus — all 20 lineages, with the
/// field grammar of the validated spec. Refs are [`AsmRef`] record indexes;
/// unnamed ref slots (`head`, `mid`, `tail`) are positional fields the
/// corpus carries unnamed (−1 in every captured record except the face's
/// forward face chain, where noted).
#[derive(Clone, Debug, PartialEq)]
pub enum AsmClass {
    /// `asmheader`: the stream's kernel version record (usually index 0).
    AsmHeader {
        /// The version string (corpus: `"229.2.0.65535"`).
        version: String,
    },
    /// `body`: the B-rep root.
    Body {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The first lump.
        first_lump: AsmRef,
        /// Unnamed trailing refs (−1 in the corpus).
        tail: [AsmRef; 2],
    },
    /// `lump`: one connected piece of material.
    Lump {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The next lump of the body, or −1 on the last.
        next_lump: AsmRef,
        /// The lump's shell.
        shell: AsmRef,
        /// The owning body.
        body: AsmRef,
    },
    /// `shell`: a closed set of faces.
    Shell {
        /// Unnamed head refs (−1 in the corpus).
        head: [AsmRef; 3],
        /// The first face.
        first_face: AsmRef,
        /// Unnamed mid ref (−1 in the corpus).
        mid: AsmRef,
        /// The owning lump.
        lump: AsmRef,
    },
    /// `face`: one surface patch of a shell.
    Face {
        /// Unnamed head ref (−1 in the corpus).
        prev: AsmRef,
        /// The next face of the shell (−1 on the last face in the BB4/3A
        /// streams; a live forward chain in the 3533 streams).
        next: AsmRef,
        /// The face's first loop.
        first_loop: AsmRef,
        /// The owning shell.
        shell: AsmRef,
        /// Unnamed mid ref (−1 in the corpus).
        mid: AsmRef,
        /// The face's surface.
        surface: AsmRef,
        /// The face sense.
        sense: bool,
        /// The sidedness.
        side: bool,
        /// Spline faces carry a third trailing bool (the variant trigger is
        /// unnamed; the corpus value is preserved either way).
        third_sense: Option<bool>,
    },
    /// `loop`: one closed run of coedges.
    Loop {
        /// Unnamed head refs (−1 in the corpus).
        head: [AsmRef; 2],
        /// The loop's first coedge.
        first_coedge: AsmRef,
        /// The owning face.
        face: AsmRef,
    },
    /// `coedge`: one side of an edge in a loop.
    Coedge {
        /// True for the tolerant lineage `tcoedge-coedge`, whose record
        /// carries the extension tail.
        tolerant: bool,
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The next coedge of the loop.
        next: AsmRef,
        /// The previous coedge of the loop.
        prev: AsmRef,
        /// The partner coedge (−1 in single-face bodies).
        partner: AsmRef,
        /// The traversed edge.
        edge: AsmRef,
        /// The traversal sense.
        sense: bool,
        /// The owning loop.
        loop_: AsmRef,
        /// The subtype long (0 in the corpus).
        subtype_id: i32,
        /// The coedge's pcurve, or −1.
        pcurve: AsmRef,
        /// The tolerant extension (`tcoedge-coedge` only): the fit-data tail
        /// (doubles plus an inline `intcurve` block), preserved exactly.
        extension: Vec<AsmToken>,
    },
    /// `edge`: a curve bounded by two vertices.
    Edge {
        /// True for the tolerant lineage `tedge-edge`.
        tolerant: bool,
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The start vertex.
        start_vertex: AsmRef,
        /// The parameter at the start vertex.
        start_param: f64,
        /// The end vertex.
        end_vertex: AsmRef,
        /// The parameter at the end vertex.
        end_param: f64,
        /// A coedge on this edge.
        coedge: AsmRef,
        /// The edge's curve.
        curve: AsmRef,
        /// A bool the corpus always carries as false.
        sense: bool,
        /// The trailing marker string (`"unknown"` / `"tangent"`); reads as
        /// a convexity-like marker, semantics unnamed — the corpus value is
        /// preserved verbatim.
        marker: String,
        /// The tolerant extension (`tedge-edge` only): an extra f64 and
        /// long, preserved exactly.
        extension: Vec<AsmToken>,
    },
    /// `vertex`: a point where edges meet.
    Vertex {
        /// True for the tolerant lineage `tvertex-vertex`.
        tolerant: bool,
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// An edge at this vertex.
        edge: AsmRef,
        /// The subtype long (0 or 1 in the corpus; semantics unnamed).
        subtype_id: i32,
        /// The vertex's point.
        point: AsmRef,
        /// The tolerant extension (`tvertex-vertex` only): three extra
        /// f64 tolerances, preserved exactly.
        extension: Vec<AsmToken>,
    },
    /// `point`: a position in space.
    Point {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The point's coordinates.
        position: [f64; 3],
    },
    /// `straight-curve`: an infinite or parameter-bounded line.
    StraightCurve {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// A point on the line.
        origin: [f64; 3],
        /// The line's unit direction.
        direction: [f64; 3],
        /// The parameter range, when bounded — a bounded line writes
        /// `true f64 true f64` on the wire (the flags are the has-value
        /// flags; see the boolean-polarity note in this module's format
        /// description); an unbounded line writes `false false`.
        parameter_range: Option<(f64, f64)>,
    },
    /// `ellipse-curve`: a full ellipse (observed as a cone's major ellipse).
    EllipseCurve {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The center.
        origin: [f64; 3],
        /// The ellipse's plane normal.
        normal: [f64; 3],
        /// The major-axis direction (its magnitude is the major radius).
        major_axis: [f64; 3],
        /// The minor/major ratio.
        ratio: f64,
        /// Two trailing bools (both false in the corpus; unnamed).
        unknown: [bool; 2],
    },
    /// `plane-surface`: an infinite plane.
    PlaneSurface {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The plane origin.
        origin: [f64; 3],
        /// The plane normal.
        normal: [f64; 3],
        /// The surface u-direction.
        u_direction: [f64; 3],
        /// Five trailing bools (all false in the corpus; unnamed).
        unknown: [bool; 5],
    },
    /// `cone-surface`: a cone (the grading slopes' surfaces).
    ConeSurface {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The apex.
        apex: [f64; 3],
        /// The axis direction.
        axis: [f64; 3],
        /// The ellipse major-axis direction (magnitude = major radius of
        /// the base ellipse).
        major_axis: [f64; 3],
        /// The minor/major ratio of the base ellipse.
        ratio: f64,
        /// Two bools after the ratio (false/false in the corpus; unnamed).
        unknown: [bool; 2],
        /// The cosine of the slope angle (with [`sin_angle`](AsmClass::ConeSurface::sin_angle),
        /// the sin/cos pair is the slope, e.g. 0.3162/0.9487 = 3:1).
        cos_angle: f64,
        /// The sine of the slope angle.
        sin_angle: f64,
        /// The major radius.
        major_radius: f64,
        /// A bool before the v-range pairs (false in the corpus; unnamed).
        unknown_sense: bool,
        /// Four (bool, f64) v-parameter-range pairs, preserved as observed.
        v_ranges: [(bool, f64); 4],
    },
    /// `pcurve`: a curve in a surface's parameter space.
    Pcurve {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The kind long (1 = surface-reference form, 0 = inline form in
        /// the corpus).
        kind: i32,
        /// The surface this curve lives on (the reference form).
        surface: Option<AsmRef>,
        /// The inline form's tokens (a sense bool plus the surface's exact
        /// subtype block), preserved exactly.
        inline: Vec<AsmToken>,
        /// The two fit tolerances.
        tolerances: [f64; 2],
    },
    /// `spline-surface`: a NURBS surface (the datum/feature-line faces).
    SplineSurface {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The head bool.
        sense: bool,
        /// The `net_spl_sur` subtype block (degree, knots, control net and
        /// the exact-internal fit data), preserved exactly.
        net: AsmSubtype,
        /// The trailing tokens after the block (4 bools in the corpus),
        /// preserved exactly.
        tail: Vec<AsmToken>,
    },
    /// `intcurve-curve`: an interpolated curve.
    IntcurveCurve {
        /// Unnamed head ref (−1 in the corpus).
        head: AsmRef,
        /// The head bool.
        sense: bool,
        /// The curve's subtype block(s) and trailing tokens, preserved
        /// exactly (the block carries the approximating `nubs` spline and
        /// exact-internal fit data).
        body: Vec<AsmToken>,
    },
    /// `name_attrib-gen-attrib`: a named attribute record (the corpus
    /// carries the `"Footprint Attribute"` kind, attached through the
    /// owning record's prefix attribute reference).
    NameAttrib {
        /// Two unnamed refs (−1 in the corpus).
        head: [AsmRef; 2],
        /// The owning record's index.
        owner: AsmRef,
        /// The four enum flags (1, 1, 1, 2 in the corpus).
        flags: [u32; 4],
        /// The attribute text.
        text: String,
    },
}

impl AsmClass {
    /// The record's lineage parts: `'-'`-joined they form the class name;
    /// on the wire every part except the last is a `0x0E` prefix and the
    /// last is the `0x0D` base type.
    pub fn lineage(&self) -> Vec<&'static str> {
        match self {
            AsmClass::AsmHeader { .. } => vec!["asmheader"],
            AsmClass::Body { .. } => vec!["body"],
            AsmClass::Lump { .. } => vec!["lump"],
            AsmClass::Shell { .. } => vec!["shell"],
            AsmClass::Face { .. } => vec!["face"],
            AsmClass::Loop { .. } => vec!["loop"],
            AsmClass::Coedge { tolerant, .. } => {
                if *tolerant {
                    vec!["tcoedge", "coedge"]
                } else {
                    vec!["coedge"]
                }
            }
            AsmClass::Edge { tolerant, .. } => {
                if *tolerant {
                    vec!["tedge", "edge"]
                } else {
                    vec!["edge"]
                }
            }
            AsmClass::Vertex { tolerant, .. } => {
                if *tolerant {
                    vec!["tvertex", "vertex"]
                } else {
                    vec!["vertex"]
                }
            }
            AsmClass::Point { .. } => vec!["point"],
            AsmClass::StraightCurve { .. } => vec!["straight", "curve"],
            AsmClass::EllipseCurve { .. } => vec!["ellipse", "curve"],
            AsmClass::PlaneSurface { .. } => vec!["plane", "surface"],
            AsmClass::ConeSurface { .. } => vec!["cone", "surface"],
            AsmClass::Pcurve { .. } => vec!["pcurve"],
            AsmClass::SplineSurface { .. } => vec!["spline", "surface"],
            AsmClass::IntcurveCurve { .. } => vec!["intcurve", "curve"],
            AsmClass::NameAttrib { .. } => vec!["name_attrib", "gen", "attrib"],
        }
    }
}

/// One typed data token of an exact-internal region (subtype-block
/// interiors, pcurve inline forms, tolerant extensions). Every variant
/// carries the semantic value of its wire tag; the emitter re-encodes each
/// variant to exactly the tag the grammar prescribes.
#[derive(Clone, Debug, PartialEq)]
pub enum AsmToken {
    /// `0x02` — a character.
    Char(u8),
    /// `0x03` — a short.
    Short(i16),
    /// `0x04` — a long/int.
    Int(i32),
    /// `0x05` — a float.
    Float(f32),
    /// `0x06` — a double.
    Double(f64),
    /// `0x07` — a length-prefixed string.
    String(String),
    /// A boolean false — written with the tag byte the tag table names
    /// `TRUE` (`0x0B`): the ASM lineage's polarity mirror, see
    /// [`t_bool`] (the per-field mapping below).
    False,
    /// A boolean true — written with the tag byte the tag table names
    /// `FALSE` (`0x0A`): the ASM lineage's polarity mirror, see
    /// [`t_bool`] (the per-field mapping below).
    True,
    /// `0x0C` — a record reference (absolute index; −1 null).
    Ref(AsmRef),
    /// `0x0D` — a payload identifier (`straight`, `nullbs`, `nubs`, laws).
    Ident(String),
    /// `0x13` — a position.
    Position([f64; 3]),
    /// `0x14` — a direction/vector.
    Vector([f64; 3]),
    /// `0x15` — an enum value.
    Enum(u32),
    /// `0x16` — a uv vector.
    Vector2([f64; 2]),
    /// `0x17` — a 64-bit integer.
    Int64(i64),
    /// `0x0F 0x0D name … 0x10` — a nested subtype block, preserved exactly.
    Subtype(AsmSubtype),
}

/// A subtype block: `0x0F` open, `0x0D` name, typed contents, `0x10` close.
/// The block name (`net_spl_sur`, `par_int_cur`, `exp_par_cur`, `ref`, …)
/// and its tokens are preserved exactly; naming the internals is follow-up.
#[derive(Clone, Debug, PartialEq)]
pub struct AsmSubtype {
    /// The block's payload-identifier name.
    pub name: String,
    /// The block's contents.
    pub tokens: Vec<AsmToken>,
}

// ============================================================================
// Emitter
// ============================================================================

/// Writes an [`AsmModel`] to `ASM BinaryFile4` bytes.
///
/// The typed model is written through the crate's one SAB codec: it
/// converts to a [`SatDocument`] (one [`SatRecord`] per entity, the class
/// fields to tagged tokens) and [`SabWriter::write_asm4`] writes the
/// header words, the records' `0x0C` prefix + reserved long framing, and
/// the end marker's word. Every byte-level decision lives in `sab.rs`.
pub struct AsmSabWriter;

impl AsmSabWriter {
    /// Serialize the model. The record order of `model.entities` is the wire
    /// order, so references (absolute indexes) are written as carried.
    pub fn write(model: &AsmModel) -> Vec<u8> {
        SabWriter::write_asm4(&document(model))
    }
}

/// The typed model as the codec's input document: one record per entity in
/// stream order, the header words carried verbatim (the reference-width
/// word is the `4` form's constant, which the codec writes).
fn document(model: &AsmModel) -> SatDocument {
    let records = model
        .entities
        .iter()
        .enumerate()
        .map(|(index, entity)| {
            let mut record = SatRecord::new(index as i32, &entity.class.lineage().join("-"));
            record.attribute = SatPointer::new(entity.attribute);
            // The reserved prefix long: −1 in every record of the corpus.
            record.subtype_id = -1;
            record.tokens = class_tokens(&entity.class);
            record
        })
        .collect();
    SatDocument::with_records(
        SatHeader {
            version: SatVersion::from_sat_number(model.header.words[0]),
            num_records: model.header.words[1] as usize,
            num_bodies: model.header.words[2] as usize,
            has_history: model.header.words[3] & 1 != 0,
            product_id: model.header.product_id.clone(),
            product_version: model.header.product_version.clone(),
            date: model.header.timestamp.clone(),
            spatial_resolution: model.header.tolerances[0],
            normal_tolerance: model.header.tolerances[1],
            resfit_tolerance: Some(model.header.tolerances[2]),
        },
        records,
    )
}

/// A raw tagged token: the exact tag byte and its little-endian payload,
/// carried through the codec verbatim.
fn tagged(tag: u8, payload: Vec<u8>) -> SatToken {
    SatToken::Sab { tag, data: payload }
}

fn t_ref(r: AsmRef) -> SatToken {
    SatToken::Pointer(SatPointer::new(r))
}

/// The ASM lineage's boolean mapping: a field's **true** is written with
/// the tag byte the tag table names [`FALSE`](tags) (`0x0A`), its false
/// with [`TRUE`](tags) (`0x0B`) — the mirror of the classic polarity,
/// pinned by the corpus (a bounded straight-curve's range reads
/// `0x0A f64 0x0A f64`; an unbounded one `0x0B 0x0B`). This is the same
/// per-field keyword mapping the classic records apply — where the wire
/// side of a `wire`'s sense is `TRUE` for `out` (the wire case in
/// `SabWriter::write_record`) — turned the other way for the ASM fields;
/// there is no second set of boolean tags.
fn t_bool(v: bool) -> SatToken {
    if v {
        SatToken::False
    } else {
        SatToken::True
    }
}

fn t_string(s: &str) -> SatToken {
    let mut data = vec![s.len() as u8];
    data.extend_from_slice(s.as_bytes());
    tagged(tags::STRING, data)
}

fn t_ident(name: &str) -> SatToken {
    let mut data = vec![name.len() as u8];
    data.extend_from_slice(name.as_bytes());
    tagged(tags::ENTITY_TYPE, data)
}

fn t_int(v: i32) -> SatToken {
    tagged(tags::INTEGER, v.to_le_bytes().to_vec())
}

fn t_double(v: f64) -> SatToken {
    tagged(tags::DOUBLE, v.to_le_bytes().to_vec())
}

fn t_enum(v: u32) -> SatToken {
    tagged(tags::ENUM, v.to_le_bytes().to_vec())
}

fn t_position(p: &[f64; 3]) -> SatToken {
    let mut data = Vec::with_capacity(24);
    for c in p {
        data.extend_from_slice(&c.to_le_bytes());
    }
    tagged(tags::POSITION, data)
}

fn t_vector(v: &[f64; 3]) -> SatToken {
    let mut data = Vec::with_capacity(24);
    for c in v {
        data.extend_from_slice(&c.to_le_bytes());
    }
    tagged(tags::DIRECTION, data)
}

/// The class fields as tagged tokens, in the grammar's positional order.
/// The numerics and strings ride as raw tagged tokens (the exact wire tag
/// and payload), so the codec re-emits them byte-for-byte; the booleans go
/// through the per-field mapping [`t_bool`].
fn class_tokens(class: &AsmClass) -> Vec<SatToken> {
    let mut t: Vec<SatToken> = Vec::new();
    match class {
        AsmClass::AsmHeader { version } => t.push(t_string(version)),
        AsmClass::Body { head, first_lump, tail } => {
            t.extend([t_ref(*head), t_ref(*first_lump)]);
            t.extend(tail.iter().map(|r| t_ref(*r)));
        }
        AsmClass::Lump { head, next_lump, shell, body } => {
            t.extend([t_ref(*head), t_ref(*next_lump), t_ref(*shell), t_ref(*body)]);
        }
        AsmClass::Shell { head, first_face, mid, lump } => {
            t.extend(head.iter().map(|r| t_ref(*r)));
            t.extend([t_ref(*first_face), t_ref(*mid), t_ref(*lump)]);
        }
        AsmClass::Face {
            prev,
            next,
            first_loop,
            shell,
            mid,
            surface,
            sense,
            side,
            third_sense,
        } => {
            t.extend([
                t_ref(*prev),
                t_ref(*next),
                t_ref(*first_loop),
                t_ref(*shell),
                t_ref(*mid),
                t_ref(*surface),
                t_bool(*sense),
                t_bool(*side),
            ]);
            if let Some(third) = third_sense {
                t.push(t_bool(*third));
            }
        }
        AsmClass::Loop { head, first_coedge, face } => {
            t.extend(head.iter().map(|r| t_ref(*r)));
            t.extend([t_ref(*first_coedge), t_ref(*face)]);
        }
        AsmClass::Coedge {
            tolerant: _,
            head,
            next,
            prev,
            partner,
            edge,
            sense,
            loop_,
            subtype_id,
            pcurve,
            extension,
        } => {
            t.extend([
                t_ref(*head),
                t_ref(*next),
                t_ref(*prev),
                t_ref(*partner),
                t_ref(*edge),
                t_bool(*sense),
                t_ref(*loop_),
                t_int(*subtype_id),
                t_ref(*pcurve),
            ]);
            push_tokens(&mut t, extension);
        }
        AsmClass::Edge {
            tolerant: _,
            head,
            start_vertex,
            start_param,
            end_vertex,
            end_param,
            coedge,
            curve,
            sense,
            marker,
            extension,
        } => {
            t.extend([
                t_ref(*head),
                t_ref(*start_vertex),
                t_double(*start_param),
                t_ref(*end_vertex),
                t_double(*end_param),
                t_ref(*coedge),
                t_ref(*curve),
                t_bool(*sense),
                t_string(marker),
            ]);
            push_tokens(&mut t, extension);
        }
        AsmClass::Vertex { tolerant: _, head, edge, subtype_id, point, extension } => {
            t.extend([t_ref(*head), t_ref(*edge), t_int(*subtype_id), t_ref(*point)]);
            push_tokens(&mut t, extension);
        }
        AsmClass::Point { head, position } => {
            t.extend([t_ref(*head), t_position(position)]);
        }
        AsmClass::StraightCurve { head, origin, direction, parameter_range } => {
            t.extend([t_ref(*head), t_position(origin), t_vector(direction)]);
            match parameter_range {
                None => {
                    t.extend([t_bool(false), t_bool(false)]);
                }
                Some((tmin, tmax)) => {
                    t.extend([t_bool(true), t_double(*tmin), t_bool(true), t_double(*tmax)]);
                }
            }
        }
        AsmClass::EllipseCurve { head, origin, normal, major_axis, ratio, unknown } => {
            t.extend([
                t_ref(*head),
                t_position(origin),
                t_vector(normal),
                t_vector(major_axis),
                t_double(*ratio),
            ]);
            t.extend(unknown.iter().map(|b| t_bool(*b)));
        }
        AsmClass::PlaneSurface { head, origin, normal, u_direction, unknown } => {
            t.extend([
                t_ref(*head),
                t_position(origin),
                t_vector(normal),
                t_vector(u_direction),
            ]);
            t.extend(unknown.iter().map(|b| t_bool(*b)));
        }
        AsmClass::ConeSurface {
            head,
            apex,
            axis,
            major_axis,
            ratio,
            unknown,
            cos_angle,
            sin_angle,
            major_radius,
            unknown_sense,
            v_ranges,
        } => {
            t.extend([
                t_ref(*head),
                t_position(apex),
                t_vector(axis),
                t_vector(major_axis),
                t_double(*ratio),
            ]);
            t.extend(unknown.iter().map(|b| t_bool(*b)));
            t.extend([t_double(*cos_angle), t_double(*sin_angle), t_double(*major_radius)]);
            t.push(t_bool(*unknown_sense));
            for (flag, value) in v_ranges {
                t.push(t_bool(*flag));
                t.push(t_double(*value));
            }
        }
        AsmClass::Pcurve { head, kind, surface, inline, tolerances } => {
            t.extend([t_ref(*head), t_int(*kind)]);
            match surface {
                Some(r) => t.push(t_ref(*r)),
                None => push_tokens(&mut t, inline),
            }
            t.extend(tolerances.iter().map(|v| t_double(*v)));
        }
        AsmClass::SplineSurface { head, sense, net, tail } => {
            t.extend([t_ref(*head), t_bool(*sense)]);
            push_subtype(&mut t, net);
            push_tokens(&mut t, tail);
        }
        AsmClass::IntcurveCurve { head, sense, body } => {
            t.extend([t_ref(*head), t_bool(*sense)]);
            push_tokens(&mut t, body);
        }
        AsmClass::NameAttrib { head, owner, flags, text } => {
            t.extend(head.iter().map(|r| t_ref(*r)));
            t.push(t_ref(*owner));
            t.extend(flags.iter().map(|f| t_enum(*f)));
            t.push(t_string(text));
        }
    }
    t
}

/// Typed tokens to tagged tokens; a subtype block opens with `0x0F`, its
/// name rides as a `0x0D` identifier, and the block closes with `0x10`.
fn push_tokens(out: &mut Vec<SatToken>, tokens: &[AsmToken]) {
    for token in tokens {
        match token {
            AsmToken::Char(v) => out.push(tagged(tags::CHARACTER, vec![*v])),
            AsmToken::Short(v) => out.push(tagged(tags::SHORT, v.to_le_bytes().to_vec())),
            AsmToken::Int(v) => out.push(t_int(*v)),
            AsmToken::Float(v) => out.push(tagged(tags::FLOAT, v.to_le_bytes().to_vec())),
            AsmToken::Double(v) => out.push(t_double(*v)),
            AsmToken::String(s) => out.push(t_string(s)),
            AsmToken::False => out.push(t_bool(false)),
            AsmToken::True => out.push(t_bool(true)),
            AsmToken::Ref(r) => out.push(t_ref(*r)),
            AsmToken::Ident(name) => out.push(t_ident(name)),
            AsmToken::Position(p) => out.push(t_position(p)),
            AsmToken::Vector(v) => out.push(t_vector(v)),
            AsmToken::Enum(v) => out.push(t_enum(*v)),
            AsmToken::Vector2(v) => {
                let mut data = Vec::with_capacity(16);
                for c in v {
                    data.extend_from_slice(&c.to_le_bytes());
                }
                out.push(tagged(tags::UV, data));
            }
            AsmToken::Int64(v) => out.push(tagged(tags::INTEGER64, v.to_le_bytes().to_vec())),
            AsmToken::Subtype(block) => push_subtype(out, block),
        }
    }
}

fn push_subtype(out: &mut Vec<SatToken>, block: &AsmSubtype) {
    out.push(tagged(tags::SUBTYPE_START, Vec::new()));
    out.push(t_ident(&block.name));
    push_tokens(out, &block.tokens);
    out.push(tagged(tags::SUBTYPE_END, Vec::new()));
}

// ============================================================================
// Decoder
// ============================================================================

/// A decode failure: what and where (`at` is the record index the failure
/// was detected at — 0 for the header and the framing around the record
/// stream).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsmSabError {
    /// The kind of failure.
    pub kind: AsmSabErrorKind,
    /// The record index the failure was detected at (0 = header/framing).
    pub at: usize,
}

/// The kinds of decode failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AsmSabErrorKind {
    /// The data does not start with the `ASM BinaryFile` magic.
    InvalidMagic,
    /// The data ends mid-record or mid-word.
    UnexpectedEof,
    /// A tag other than the grammar's was read where `expected` was due.
    UnexpectedTag {
        /// What the grammar prescribes there.
        expected: &'static str,
        /// The tag byte found.
        found: u8,
    },
    /// The magic's reference-width variant byte is not the `4` form.
    UnsupportedRefWidth(u32),
    /// The end-marker word is not the format constant (detectable content
    /// damage).
    EndWordMismatch(u32),
    /// A subtype block's `0x10` close is missing at a record boundary.
    UnterminatedSubtype,
    /// A `0x10` close arrived with no open block.
    UnbalancedSubtype,
    /// A length-prefixed string is not valid UTF-8.
    BadString,
    /// The class lineage is not one of the corpus classes.
    UnknownClass(String),
}

impl std::fmt::Display for AsmSabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} at record {}", self.kind, self.at)
    }
}

impl std::error::Error for AsmSabError {}

/// Reads `ASM BinaryFile4` bytes into an [`AsmModel`] — the emitter's
/// inverse. The bytes are parsed by the crate's one SAB codec
/// ([`SabReader::read_raw_with_consumed`], the entry that keeps the tags'
/// own polarity), and the raw token streams convert to the typed classes.
/// Decoding is structural: the class grammar's fields per the validated
/// spec, subtype-block interiors preserved exactly as typed tokens. A
/// stream whose class is outside the captured grammar refuses with
/// [`AsmSabErrorKind::UnknownClass`] (no fallback decoding).
pub struct AsmSabReader;

impl AsmSabReader {
    /// Decode a stream. The input must run through the end marker; trailing
    /// container bytes after it are ignored.
    pub fn read(data: &[u8]) -> Result<AsmModel, AsmSabError> {
        Self::read_with_consumed(data).map(|(model, _)| model)
    }

    /// Like [`read`](Self::read), also returning how many input bytes the
    /// stream occupied (through the end marker's word). The graded-site
    /// containers embed the streams without a length prefix, so a caller
    /// walking a container's elements measures the stream by parsing it —
    /// the same contract as the classic reader's
    /// [`SabReader::read_with_consumed`].
    pub fn read_with_consumed(data: &[u8]) -> Result<(AsmModel, usize), AsmSabError> {
        // The typed model reads the reference-width-4 form: the magic's
        // trailing variant byte names it, as the header's fourth word does.
        if !data.starts_with(ASM_BINARY_FILE4_MAGIC) {
            if data.starts_with(ASM_BINARY_FILE_MAGIC) {
                return Err(AsmSabError {
                    kind: AsmSabErrorKind::UnsupportedRefWidth(
                        data.get(14).copied().unwrap_or(b'?') as u32,
                    ),
                    at: 0,
                });
            }
            return Err(AsmSabError { kind: AsmSabErrorKind::InvalidMagic, at: 0 });
        }
        let (doc, consumed) =
            SabReader::read_raw_with_consumed(data).map_err(codec_error)?;

        // The end marker's tagged word: a format constant, verified.
        let end_word = asm4_end_word(data, consumed).ok_or(AsmSabError {
            kind: AsmSabErrorKind::UnexpectedEof,
            at: 0,
        })?;
        if end_word != ASM4_END_WORD {
            return Err(AsmSabError {
                kind: AsmSabErrorKind::EndWordMismatch(end_word),
                at: 0,
            });
        }

        let h = &doc.header;
        let Some(resfit) = h.resfit_tolerance else {
            return Err(AsmSabError {
                kind: AsmSabErrorKind::UnexpectedTag {
                    expected: "third tolerance double",
                    found: tags::END_OF_RECORD,
                },
                at: 0,
            });
        };
        if h.has_history {
            // The reference-width word's low bit: the `4` form carries none.
            return Err(AsmSabError {
                kind: AsmSabErrorKind::UnexpectedTag {
                    expected: "the reference-width word 4",
                    found: tags::INTEGER,
                },
                at: 0,
            });
        }
        let header = AsmHeader {
            // The four header words: version, record and body counts, and
            // the reference-width `4` (its low bit is the history flag the
            // codec reads; the checked form carries it clear).
            words: [
                h.version.sat_version_number(),
                h.num_records as u32,
                h.num_bodies as u32,
                4,
            ],
            product_id: h.product_id.clone(),
            product_version: h.product_version.clone(),
            timestamp: h.date.clone(),
            tolerances: [h.spatial_resolution, h.normal_tolerance, resfit],
            end_word,
        };

        let mut entities = Vec::with_capacity(doc.records.len());
        for (index, record) in doc.records.iter().enumerate() {
            if record.subtype_id != -1 {
                // The reserved prefix long: −1 in all 8326 corpus records.
                return Err(AsmSabError {
                    kind: AsmSabErrorKind::UnexpectedTag {
                        expected: "reserved long -1",
                        found: tags::INTEGER,
                    },
                    at: index,
                });
            }
            let class = decode_class(record, index)?;
            entities.push(AsmEntity { attribute: record.attribute.0, class });
        }
        // The consumed measure runs through the end marker's word (the
        // marker the codec reports + the 4-byte word this reader verified).
        Ok((AsmModel { header, entities }, consumed + 5))
    }
}

/// The one codec's errors, re-typed.
fn codec_error(err: SabError) -> AsmSabError {
    let kind = match err {
        SabError::InvalidMagic => AsmSabErrorKind::InvalidMagic,
        SabError::UnexpectedEof => AsmSabErrorKind::UnexpectedEof,
        SabError::UnknownTag(tag, _) => AsmSabErrorKind::UnexpectedTag {
            expected: "record or token",
            found: tag,
        },
        SabError::InvalidString => AsmSabErrorKind::BadString,
    };
    AsmSabError { kind, at: 0 }
}

/// The tag byte a raw token stands for (error reporting).
fn tag_of(token: &SatToken) -> u8 {
    match token {
        SatToken::Sab { tag, .. } => *tag,
        SatToken::Pointer(_) => tags::POINTER,
        SatToken::True => tags::TRUE,
        SatToken::False => tags::FALSE,
        _ => 0,
    }
}

/// One record's raw token stream, positioned: the typed grammar reads its
/// fields off it in order, and the record must end exactly at the last
/// prescribed field.
struct Fields<'a> {
    tokens: &'a [SatToken],
    pos: usize,
    at: usize,
}

impl<'a> Fields<'a> {
    fn err(&self, kind: AsmSabErrorKind) -> AsmSabError {
        AsmSabError { kind, at: self.at }
    }

    fn unexpected(&self, expected: &'static str, token: &SatToken) -> AsmSabError {
        self.err(AsmSabErrorKind::UnexpectedTag { expected, found: tag_of(token) })
    }

    fn peek(&self) -> Option<&'a SatToken> {
        self.tokens.get(self.pos)
    }

    fn take(&mut self) -> Result<&'a SatToken, AsmSabError> {
        let token = self
            .tokens
            .get(self.pos)
            .ok_or_else(|| self.err(AsmSabErrorKind::UnexpectedEof))?;
        self.pos += 1;
        Ok(token)
    }

    /// A raw tagged payload of the exact expected tag and width.
    fn payload(
        &mut self,
        expected: &'static str,
        want: u8,
        len: usize,
    ) -> Result<Vec<u8>, AsmSabError> {
        match self.take()? {
            SatToken::Sab { tag, data } if *tag == want && data.len() == len => Ok(data.clone()),
            t => Err(self.unexpected(expected, t)),
        }
    }

    fn reference(&mut self) -> Result<AsmRef, AsmSabError> {
        match self.take()? {
            SatToken::Pointer(p) => Ok(p.0),
            t => Err(self.unexpected("reference", t)),
        }
    }

    /// The per-field boolean mapping, read side: the tag the table names
    /// `FALSE` (`0x0A`) is the field's **true** — the mirror of the classic
    /// polarity, pinned by the corpus (see [`t_bool`], the write side, and
    /// the wire-side case in `SabWriter::write_record`).
    fn boolean(&mut self) -> Result<bool, AsmSabError> {
        match self.take()? {
            SatToken::False => Ok(true),
            SatToken::True => Ok(false),
            t => Err(self.unexpected("boolean", t)),
        }
    }

    fn integer(&mut self) -> Result<i32, AsmSabError> {
        let data = self.payload("integer", tags::INTEGER, 4)?;
        Ok(i32::from_le_bytes(data[..].try_into().unwrap()))
    }

    fn double(&mut self) -> Result<f64, AsmSabError> {
        let data = self.payload("double", tags::DOUBLE, 8)?;
        Ok(f64::from_le_bytes(data[..].try_into().unwrap()))
    }

    fn float(&mut self) -> Result<f32, AsmSabError> {
        let data = self.payload("float", tags::FLOAT, 4)?;
        Ok(f32::from_le_bytes(data[..].try_into().unwrap()))
    }

    fn enum_value(&mut self) -> Result<u32, AsmSabError> {
        let data = self.payload("enum", tags::ENUM, 4)?;
        Ok(u32::from_le_bytes(data[..].try_into().unwrap()))
    }

    fn string(&mut self) -> Result<String, AsmSabError> {
        match self.take()? {
            SatToken::Sab { tag: tags::STRING, data } if !data.is_empty() => {
                String::from_utf8(data[1..].to_vec())
                    .map_err(|_not_utf8| self.err(AsmSabErrorKind::BadString))
            }
            t => Err(self.unexpected("string", t)),
        }
    }

    /// A `0x0D`/`0x0E` identifier (subtype names, payload identifiers).
    fn ident(&mut self, expected: &'static str) -> Result<String, AsmSabError> {
        match self.take()? {
            SatToken::Sab { tag: tags::ENTITY_TYPE | tags::SUBTYPE, data } if !data.is_empty() => {
                String::from_utf8(data[1..].to_vec())
                    .map_err(|_not_utf8| self.err(AsmSabErrorKind::BadString))
            }
            t => Err(self.unexpected(expected, t)),
        }
    }

    fn position(&mut self) -> Result<[f64; 3], AsmSabError> {
        let data = self.payload("position", tags::POSITION, 24)?;
        Ok(le_doubles(&data))
    }

    fn vector(&mut self) -> Result<[f64; 3], AsmSabError> {
        let data = self.payload("vector", tags::DIRECTION, 24)?;
        Ok(le_doubles(&data))
    }

    fn refs(&mut self, n: usize) -> Result<Vec<AsmRef>, AsmSabError> {
        (0..n).map(|_| self.reference()).collect()
    }

    fn bools(&mut self, n: usize) -> Result<Vec<bool>, AsmSabError> {
        (0..n).map(|_| self.boolean()).collect()
    }

    /// One generic token; subtype opens consume through their paired close.
    fn token(&mut self) -> Result<AsmToken, AsmSabError> {
        let Some(token) = self.peek() else {
            return Err(self.err(AsmSabErrorKind::UnexpectedEof));
        };
        match tag_of(token) {
            tags::SUBTYPE_START => self.subtype().map(AsmToken::Subtype),
            tags::SUBTYPE_END => Err(self.err(AsmSabErrorKind::UnbalancedSubtype)),
            tags::POINTER => Ok(AsmToken::Ref(self.reference()?)),
            tags::STRING => Ok(AsmToken::String(self.string()?)),
            tags::INTEGER => Ok(AsmToken::Int(self.integer()?)),
            tags::DOUBLE => Ok(AsmToken::Double(self.double()?)),
            tags::FLOAT => Ok(AsmToken::Float(self.float()?)),
            tags::ENTITY_TYPE | tags::SUBTYPE => {
                Ok(AsmToken::Ident(self.ident("payload identifier")?))
            }
            tags::POSITION => Ok(AsmToken::Position(self.position()?)),
            tags::DIRECTION => Ok(AsmToken::Vector(self.vector()?)),
            tags::ENUM => Ok(AsmToken::Enum(self.enum_value()?)),
            tags::CHARACTER => {
                Ok(AsmToken::Char(self.payload("character", tags::CHARACTER, 1)?[0]))
            }
            tags::SHORT => {
                let data = self.payload("short", tags::SHORT, 2)?;
                Ok(AsmToken::Short(i16::from_le_bytes(data[..].try_into().unwrap())))
            }
            tags::UV => {
                let data = self.payload("uv vector", tags::UV, 16)?;
                Ok(AsmToken::Vector2([
                    f64::from_le_bytes(data[0..8].try_into().unwrap()),
                    f64::from_le_bytes(data[8..16].try_into().unwrap()),
                ]))
            }
            tags::INTEGER64 => {
                let data = self.payload("64-bit integer", tags::INTEGER64, 8)?;
                Ok(AsmToken::Int64(i64::from_le_bytes(data[..].try_into().unwrap())))
            }
            // The polarity mirror (see [`Fields::boolean`]).
            tags::FALSE => {
                self.pos += 1;
                Ok(AsmToken::True)
            }
            tags::TRUE => {
                self.pos += 1;
                Ok(AsmToken::False)
            }
            _ => Err(self.unexpected("token", token)),
        }
    }

    /// An open subtype block: `0x0F`, `0x0D` name, tokens, paired `0x10`.
    fn subtype(&mut self) -> Result<AsmSubtype, AsmSabError> {
        match self.take()? {
            SatToken::Sab { tag: tags::SUBTYPE_START, .. } => {}
            t => return Err(self.unexpected("subtype open", t)),
        }
        let name = self.ident("subtype name")?;
        let mut tokens = Vec::new();
        loop {
            match self.peek() {
                None => return Err(self.err(AsmSabErrorKind::UnterminatedSubtype)),
                Some(SatToken::Sab { tag: tags::SUBTYPE_END, .. }) => {
                    self.pos += 1;
                    return Ok(AsmSubtype { name, tokens });
                }
                Some(_) => tokens.push(self.token()?),
            }
        }
    }

    /// Tokens through the record's end (the tolerant extensions' tails, the
    /// pcurve inline form, the intcurve body).
    fn tokens_to_record_end(&mut self) -> Result<Vec<AsmToken>, AsmSabError> {
        let mut tokens = Vec::new();
        while self.pos < self.tokens.len() {
            tokens.push(self.token()?);
        }
        Ok(tokens)
    }
}

fn le_doubles(data: &[u8]) -> [f64; 3] {
    [
        f64::from_le_bytes(data[0..8].try_into().unwrap()),
        f64::from_le_bytes(data[8..16].try_into().unwrap()),
        f64::from_le_bytes(data[16..24].try_into().unwrap()),
    ]
}

/// One record's typed class: the lineage picks the grammar, the raw token
/// stream fills the fields.
fn decode_class(record: &SatRecord, at: usize) -> Result<AsmClass, AsmSabError> {
    let mut f = Fields { tokens: &record.tokens, pos: 0, at };
    let class = match record.entity_type.as_str() {
        "asmheader" => AsmClass::AsmHeader { version: f.string()? },
        "body" => {
            let head = f.reference()?;
            let first_lump = f.reference()?;
            let tail = f.refs(2)?;
            AsmClass::Body { head, first_lump, tail: tail.try_into().unwrap() }
        }
        "lump" => AsmClass::Lump {
            head: f.reference()?,
            next_lump: f.reference()?,
            shell: f.reference()?,
            body: f.reference()?,
        },
        "shell" => {
            let head = f.refs(3)?;
            let first_face = f.reference()?;
            let mid = f.reference()?;
            let lump = f.reference()?;
            AsmClass::Shell { head: head.try_into().unwrap(), first_face, mid, lump }
        }
        "face" => {
            let prev = f.reference()?;
            let next = f.reference()?;
            let first_loop = f.reference()?;
            let shell = f.reference()?;
            let mid = f.reference()?;
            let surface = f.reference()?;
            let sense = f.boolean()?;
            let side = f.boolean()?;
            // Spline faces carry a third trailing bool.
            let third_sense = match f.peek() {
                Some(SatToken::True | SatToken::False) => Some(f.boolean()?),
                _ => None,
            };
            AsmClass::Face { prev, next, first_loop, shell, mid, surface, sense, side, third_sense }
        }
        "loop" => {
            let head = f.refs(2)?;
            let first_coedge = f.reference()?;
            let face = f.reference()?;
            AsmClass::Loop { head: head.try_into().unwrap(), first_coedge, face }
        }
        "coedge" | "tcoedge-coedge" => {
            let head = f.reference()?;
            let next = f.reference()?;
            let prev = f.reference()?;
            let partner = f.reference()?;
            let edge = f.reference()?;
            let sense = f.boolean()?;
            let loop_ = f.reference()?;
            let subtype_id = f.integer()?;
            let pcurve = f.reference()?;
            let extension = f.tokens_to_record_end()?;
            AsmClass::Coedge {
                tolerant: record.entity_type == "tcoedge-coedge",
                head,
                next,
                prev,
                partner,
                edge,
                sense,
                loop_,
                subtype_id,
                pcurve,
                extension,
            }
        }
        "edge" | "tedge-edge" => {
            let head = f.reference()?;
            let start_vertex = f.reference()?;
            let start_param = f.double()?;
            let end_vertex = f.reference()?;
            let end_param = f.double()?;
            let coedge = f.reference()?;
            let curve = f.reference()?;
            let sense = f.boolean()?;
            let marker = f.string()?;
            let extension = f.tokens_to_record_end()?;
            AsmClass::Edge {
                tolerant: record.entity_type == "tedge-edge",
                head,
                start_vertex,
                start_param,
                end_vertex,
                end_param,
                coedge,
                curve,
                sense,
                marker,
                extension,
            }
        }
        "vertex" | "tvertex-vertex" => {
            let head = f.reference()?;
            let edge = f.reference()?;
            let subtype_id = f.integer()?;
            let point = f.reference()?;
            let extension = f.tokens_to_record_end()?;
            AsmClass::Vertex {
                tolerant: record.entity_type == "tvertex-vertex",
                head,
                edge,
                subtype_id,
                point,
                extension,
            }
        }
        "point" => {
            let head = f.reference()?;
            let position = f.position()?;
            AsmClass::Point { head, position }
        }
        "straight-curve" => {
            let head = f.reference()?;
            let origin = f.position()?;
            let direction = f.vector()?;
            // The bounds flags: a populated (true) first flag carries the
            // parameter range (`true f64 true f64` on the wire — true is
            // the FALSE-named tag, see [`t_bool`]); an unbounded line
            // writes `false false`.
            let bounded = f.boolean()?;
            let parameter_range = if bounded {
                let tmin = f.double()?;
                if !f.boolean()? {
                    return Err(f.err(AsmSabErrorKind::UnexpectedTag {
                        expected: "boolean true",
                        found: tags::TRUE,
                    }));
                }
                let tmax = f.double()?;
                Some((tmin, tmax))
            } else if f.boolean()? {
                return Err(f.err(AsmSabErrorKind::UnexpectedTag {
                    expected: "boolean false",
                    found: tags::FALSE,
                }));
            } else {
                None
            };
            AsmClass::StraightCurve { head, origin, direction, parameter_range }
        }
        "ellipse-curve" => {
            let head = f.reference()?;
            let origin = f.position()?;
            let normal = f.vector()?;
            let major_axis = f.vector()?;
            let ratio = f.double()?;
            let unknown = f.bools(2)?;
            AsmClass::EllipseCurve {
                head,
                origin,
                normal,
                major_axis,
                ratio,
                unknown: unknown.try_into().unwrap(),
            }
        }
        "plane-surface" => {
            let head = f.reference()?;
            let origin = f.position()?;
            let normal = f.vector()?;
            let u_direction = f.vector()?;
            let unknown = f.bools(5)?;
            AsmClass::PlaneSurface {
                head,
                origin,
                normal,
                u_direction,
                unknown: unknown.try_into().unwrap(),
            }
        }
        "cone-surface" => {
            let head = f.reference()?;
            let apex = f.position()?;
            let axis = f.vector()?;
            let major_axis = f.vector()?;
            let ratio = f.double()?;
            let unknown = f.bools(2)?;
            let cos_angle = f.double()?;
            let sin_angle = f.double()?;
            let major_radius = f.double()?;
            let unknown_sense = f.boolean()?;
            let mut v_ranges = [(false, 0.0); 4];
            for slot in &mut v_ranges {
                *slot = (f.boolean()?, f.double()?);
            }
            AsmClass::ConeSurface {
                head,
                apex,
                axis,
                major_axis,
                ratio,
                unknown: unknown.try_into().unwrap(),
                cos_angle,
                sin_angle,
                major_radius,
                unknown_sense,
                v_ranges,
            }
        }
        "pcurve" => {
            let head = f.reference()?;
            let kind = f.integer()?;
            // Reference form: the surface ref follows, then the two
            // tolerance doubles. Inline form: the surface is carried in the
            // record, with the two tolerance doubles as the record's final
            // fields.
            let (surface, inline, tolerances) = match f.peek() {
                Some(SatToken::Pointer(_)) => {
                    let surface = Some(f.reference()?);
                    let tolerances = [f.double()?, f.double()?];
                    (surface, Vec::new(), tolerances)
                }
                Some(_) => {
                    let mut inline = f.tokens_to_record_end()?;
                    let tolerance = |tokens: &mut Vec<AsmToken>| match tokens.pop() {
                        Some(AsmToken::Double(v)) => Some(v),
                        _ => None,
                    };
                    let Some(t2) = tolerance(&mut inline) else {
                        return Err(f.err(AsmSabErrorKind::UnexpectedTag {
                            expected: "tolerance double",
                            found: tags::END_OF_RECORD,
                        }));
                    };
                    let Some(t1) = tolerance(&mut inline) else {
                        return Err(f.err(AsmSabErrorKind::UnexpectedTag {
                            expected: "tolerance double",
                            found: tags::END_OF_RECORD,
                        }));
                    };
                    (None, inline, [t1, t2])
                }
                None => return Err(f.err(AsmSabErrorKind::UnexpectedEof)),
            };
            AsmClass::Pcurve { head, kind, surface, inline, tolerances }
        }
        "spline-surface" => {
            let head = f.reference()?;
            let sense = f.boolean()?;
            let net = match f.peek() {
                Some(SatToken::Sab { tag: tags::SUBTYPE_START, .. }) => f.subtype()?,
                Some(t) => return Err(f.unexpected("subtype block", t)),
                None => return Err(f.err(AsmSabErrorKind::UnexpectedEof)),
            };
            let tail = f.tokens_to_record_end()?;
            AsmClass::SplineSurface { head, sense, net, tail }
        }
        "intcurve-curve" => {
            let head = f.reference()?;
            let sense = f.boolean()?;
            let body = f.tokens_to_record_end()?;
            AsmClass::IntcurveCurve { head, sense, body }
        }
        "name_attrib-gen-attrib" => {
            let head = f.refs(2)?;
            let owner = f.reference()?;
            let mut flags = [0u32; 4];
            for flag in &mut flags {
                *flag = f.enum_value()?;
            }
            let text = f.string()?;
            AsmClass::NameAttrib { head: head.try_into().unwrap(), owner, flags, text }
        }
        other => return Err(AsmSabError { kind: AsmSabErrorKind::UnknownClass(other.to_string()), at }),
    };
    if f.pos != f.tokens.len() {
        return Err(f.unexpected("end of record", &f.tokens[f.pos]));
    }
    Ok(class)
}
