//! The `ASM BinaryFile4` SAB emitter: a typed B-rep model in, stream bytes out.
//!
//! Autodesk ShapeManager's binary SAB ("Standard ACIS Binary", magic
//! `ASM BinaryFile4`) is the modeler payload Civil 3D embeds in graded-site
//! containers — the format the crate's regular [`SabReader`](super::SabReader)
//! already parses (see PR #852's `element_solids()` route). This module is the
//! write side: [`AsmSabWriter::write`] serializes an owned, typed B-rep model
//! ([`AsmModel`]) to those bytes, and [`AsmSabReader::read`] decodes them
//! back — the pair is the byte-exact pivot of the format.
//!
//! # The format (public grammar, per the validated emitter spec)
//!
//! Derived from the 22 captured ShapeManager streams of the tutorial graded
//! sites (`Grading-3A` s1–s4, `Grading-4`…`Grading-8`, 708,250 B of stream
//! content through the end markers): a tag-faithful writer driven by this
//! grammar re-emits **22/22 streams byte-identical**, which proves the
//! grammar is complete for the corpus. The crate translation of that proof
//! lives in `tests/asm_sab_emit.rs` (the captured Grading-3A stream 2
//! round-trips byte-identically in-repo) and was re-run over all 22
//! re-extracted streams against this module (decode → emit → byte-compare:
//! 22/22).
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
//!            pairs put the true flags exactly where values follow)
//! end:     0E "End" 0E "of" 0E "ASM" 0D "data"  0x40  u32 0x189001E9
//!          (constant 22/22; not a checksum of the content)
//! ```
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

use super::sab::tags;

/// The `ASM BinaryFile4` magic (15 bytes; the trailing `4` is the ref-width variant).
const ASM_MAGIC: &[u8] = b"ASM BinaryFile4";

/// The end-marker u32: constant `0x189001E9` in all 22 captured streams and
/// verified on decode. It does not vary with content (no CRC32/Adler of any
/// prefix matches), so it is carried as a format constant, not a checksum.
const ASM_END_WORD: u32 = 0x189001E9;

/// A reference: an absolute 0-based record index, or −1 for null.
pub type AsmRef = i32;

// The ASM streams' boolean tags. NOTE the polarity: in an `ASM BinaryFile4`
// stream 0x0A encodes **true** and 0x0B encodes **false** — the mirror of
// the classic SAB tags [`tags::TRUE`](super::tags) names (0x0A = false
// there). The ASM polarity is pinned by the corpus, not chosen: the
// straight-curve's bounds flags read `0x0A f64 0x0A f64` for a bounded line
// and `0x0B 0x0B` for an unbounded one, and the cone's v-range pairs read
// `0x0A f64` for each populated slot (semantics as true = has-value; as
// classic = "false = finite", both readings put the value flags where the
// values are).
const ASM_TRUE: u8 = 0x0A;
const ASM_FALSE: u8 = 0x0B;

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
    /// The end-marker word; corpus constant [`ASM_END_WORD`], verified on
    /// decode (semantics unknown — it is not a checksum of the content).
    pub end_word: u32,
}

impl Default for AsmHeader {
    /// The corpus header: the values all 22 captured ShapeManager streams
    /// carry, timestamps included. Callers producing their own streams may
    /// want to set their own product id and timestamp.
    fn default() -> Self {
        AsmHeader {
            words: [22300, 0, 2, 4],
            product_id: "Autodesk AutoCAD".to_string(),
            product_version: "ASM 229.2.0.65535 NT".to_string(),
            timestamp: "Mon Feb  6 04:27:39 2023".to_string(),
            tolerances: [25.4, 1e-06, 1e-10],
            end_word: ASM_END_WORD,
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
    /// `0x0A` — boolean false.
    False,
    /// `0x0B` — boolean true.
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
/// The encoding choices all follow the validated grammar: booleans are
/// minimal tags (`0x0A`/`0x0B`), strings are `0x07` with a u8 length,
/// integer fields are `0x04`, reals are `0x06`, references are `0x0C` i32
/// at ref width 4.
pub struct AsmSabWriter;

impl AsmSabWriter {
    /// Serialize the model. The record order of `model.entities` is the wire
    /// order, so references (absolute indexes) are written as carried.
    pub fn write(model: &AsmModel) -> Vec<u8> {
        let mut buf = Vec::with_capacity(4096);
        buf.extend_from_slice(ASM_MAGIC);
        for word in model.header.words {
            buf.extend_from_slice(&word.to_le_bytes());
        }
        for s in [
            &model.header.product_id,
            &model.header.product_version,
            &model.header.timestamp,
        ] {
            write_short_string(&mut buf, tags::STRING, s);
        }
        for &t in &model.header.tolerances {
            buf.push(tags::DOUBLE);
            buf.extend_from_slice(&t.to_le_bytes());
        }
        for entity in &model.entities {
            write_lineage(&mut buf, &entity.class.lineage());
            // Prefix: the attribute-chain ref, then the reserved long.
            buf.push(tags::POINTER);
            buf.extend_from_slice(&entity.attribute.to_le_bytes());
            buf.push(tags::INTEGER);
            buf.extend_from_slice(&(-1i32).to_le_bytes());
            write_class(&mut buf, &entity.class);
            buf.push(tags::END_OF_RECORD);
        }
        write_lineage(&mut buf, &["End", "of", "ASM", "data"]);
        buf.push(0x40);
        buf.extend_from_slice(&model.header.end_word.to_le_bytes());
        buf
    }
}

fn write_short_string(buf: &mut Vec<u8>, tag: u8, s: &str) {
    let bytes = s.as_bytes();
    assert!(bytes.len() <= u8::MAX as usize, "string too long for SAB u8 length");
    buf.push(tag);
    buf.push(bytes.len() as u8);
    buf.extend_from_slice(bytes);
}

fn write_lineage(buf: &mut Vec<u8>, parts: &[&str]) {
    for (i, part) in parts.iter().enumerate() {
        let tag = if i + 1 == parts.len() {
            tags::ENTITY_TYPE
        } else {
            tags::SUBTYPE
        };
        write_short_string(buf, tag, part);
    }
}

fn write_ref(buf: &mut Vec<u8>, r: AsmRef) {
    buf.push(tags::POINTER);
    buf.extend_from_slice(&r.to_le_bytes());
}

fn write_int(buf: &mut Vec<u8>, v: i32) {
    buf.push(tags::INTEGER);
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_double(buf: &mut Vec<u8>, v: f64) {
    buf.push(tags::DOUBLE);
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_bool(buf: &mut Vec<u8>, v: bool) {
    buf.push(if v { ASM_TRUE } else { ASM_FALSE });
}

fn write_position(buf: &mut Vec<u8>, p: &[f64; 3]) {
    buf.push(tags::POSITION);
    for c in p {
        buf.extend_from_slice(&c.to_le_bytes());
    }
}

fn write_vector(buf: &mut Vec<u8>, v: &[f64; 3]) {
    buf.push(tags::DIRECTION);
    for c in v {
        buf.extend_from_slice(&c.to_le_bytes());
    }
}

fn write_enum(buf: &mut Vec<u8>, v: u32) {
    buf.push(tags::ENUM);
    buf.extend_from_slice(&v.to_le_bytes());
}

fn write_tokens(buf: &mut Vec<u8>, tokens: &[AsmToken]) {
    for token in tokens {
        match token {
            AsmToken::Char(v) => {
                buf.push(tags::CHARACTER);
                buf.push(*v);
            }
            AsmToken::Short(v) => {
                buf.push(tags::SHORT);
                buf.extend_from_slice(&v.to_le_bytes());
            }
            AsmToken::Int(v) => write_int(buf, *v),
            AsmToken::Float(v) => {
                buf.push(tags::FLOAT);
                buf.extend_from_slice(&v.to_le_bytes());
            }
            AsmToken::Double(v) => write_double(buf, *v),
            AsmToken::String(s) => write_short_string(buf, tags::STRING, s),
            AsmToken::False => buf.push(ASM_FALSE),
            AsmToken::True => buf.push(ASM_TRUE),
            AsmToken::Ref(r) => write_ref(buf, *r),
            AsmToken::Ident(name) => write_short_string(buf, tags::ENTITY_TYPE, name),
            AsmToken::Position(p) => write_position(buf, p),
            AsmToken::Vector(v) => write_vector(buf, v),
            AsmToken::Enum(v) => write_enum(buf, *v),
            AsmToken::Vector2(v) => {
                buf.push(tags::UV);
                for c in v {
                    buf.extend_from_slice(&c.to_le_bytes());
                }
            }
            AsmToken::Int64(v) => {
                buf.push(tags::INTEGER64);
                buf.extend_from_slice(&v.to_le_bytes());
            }
            AsmToken::Subtype(block) => write_subtype(buf, block),
        }
    }
}

fn write_subtype(buf: &mut Vec<u8>, block: &AsmSubtype) {
    buf.push(tags::SUBTYPE_START);
    write_short_string(buf, tags::ENTITY_TYPE, &block.name);
    write_tokens(buf, &block.tokens);
    // The on-disk close byte is 0x10 (the validated reader's parse stores it
    // as 0x0F "close" — a reader cosmetic quirk; emitters write 0x10).
    buf.push(tags::SUBTYPE_END);
}

fn write_class(buf: &mut Vec<u8>, class: &AsmClass) {
    match class {
        AsmClass::AsmHeader { version } => write_short_string(buf, tags::STRING, version),
        AsmClass::Body { head, first_lump, tail } => {
            write_ref(buf, *head);
            write_ref(buf, *first_lump);
            for r in tail {
                write_ref(buf, *r);
            }
        }
        AsmClass::Lump { head, next_lump, shell, body } => {
            write_ref(buf, *head);
            write_ref(buf, *next_lump);
            write_ref(buf, *shell);
            write_ref(buf, *body);
        }
        AsmClass::Shell { head, first_face, mid, lump } => {
            for r in head {
                write_ref(buf, *r);
            }
            write_ref(buf, *first_face);
            write_ref(buf, *mid);
            write_ref(buf, *lump);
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
            write_ref(buf, *prev);
            write_ref(buf, *next);
            write_ref(buf, *first_loop);
            write_ref(buf, *shell);
            write_ref(buf, *mid);
            write_ref(buf, *surface);
            write_bool(buf, *sense);
            write_bool(buf, *side);
            if let Some(third) = third_sense {
                write_bool(buf, *third);
            }
        }
        AsmClass::Loop { head, first_coedge, face } => {
            for r in head {
                write_ref(buf, *r);
            }
            write_ref(buf, *first_coedge);
            write_ref(buf, *face);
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
            write_ref(buf, *head);
            write_ref(buf, *next);
            write_ref(buf, *prev);
            write_ref(buf, *partner);
            write_ref(buf, *edge);
            write_bool(buf, *sense);
            write_ref(buf, *loop_);
            write_int(buf, *subtype_id);
            write_ref(buf, *pcurve);
            write_tokens(buf, extension);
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
            write_ref(buf, *head);
            write_ref(buf, *start_vertex);
            write_double(buf, *start_param);
            write_ref(buf, *end_vertex);
            write_double(buf, *end_param);
            write_ref(buf, *coedge);
            write_ref(buf, *curve);
            write_bool(buf, *sense);
            write_short_string(buf, tags::STRING, marker);
            write_tokens(buf, extension);
        }
        AsmClass::Vertex { tolerant: _, head, edge, subtype_id, point, extension } => {
            write_ref(buf, *head);
            write_ref(buf, *edge);
            write_int(buf, *subtype_id);
            write_ref(buf, *point);
            write_tokens(buf, extension);
        }
        AsmClass::Point { head, position } => {
            write_ref(buf, *head);
            write_position(buf, position);
        }
        AsmClass::StraightCurve { head, origin, direction, parameter_range } => {
            write_ref(buf, *head);
            write_position(buf, origin);
            write_vector(buf, direction);
            match parameter_range {
                None => {
                    write_bool(buf, false);
                    write_bool(buf, false);
                }
                Some((tmin, tmax)) => {
                    write_bool(buf, true);
                    write_double(buf, *tmin);
                    write_bool(buf, true);
                    write_double(buf, *tmax);
                }
            }
        }
        AsmClass::EllipseCurve { head, origin, normal, major_axis, ratio, unknown } => {
            write_ref(buf, *head);
            write_position(buf, origin);
            write_vector(buf, normal);
            write_vector(buf, major_axis);
            write_double(buf, *ratio);
            for b in unknown {
                write_bool(buf, *b);
            }
        }
        AsmClass::PlaneSurface { head, origin, normal, u_direction, unknown } => {
            write_ref(buf, *head);
            write_position(buf, origin);
            write_vector(buf, normal);
            write_vector(buf, u_direction);
            for b in unknown {
                write_bool(buf, *b);
            }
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
            write_ref(buf, *head);
            write_position(buf, apex);
            write_vector(buf, axis);
            write_vector(buf, major_axis);
            write_double(buf, *ratio);
            for b in unknown {
                write_bool(buf, *b);
            }
            write_double(buf, *cos_angle);
            write_double(buf, *sin_angle);
            write_double(buf, *major_radius);
            write_bool(buf, *unknown_sense);
            for (flag, value) in v_ranges {
                write_bool(buf, *flag);
                write_double(buf, *value);
            }
        }
        AsmClass::Pcurve { head, kind, surface, inline, tolerances } => {
            write_ref(buf, *head);
            write_int(buf, *kind);
            match surface {
                Some(r) => write_ref(buf, *r),
                None => write_tokens(buf, inline),
            }
            for t in tolerances {
                write_double(buf, *t);
            }
        }
        AsmClass::SplineSurface { head, sense, net, tail } => {
            write_ref(buf, *head);
            write_bool(buf, *sense);
            write_subtype(buf, net);
            write_tokens(buf, tail);
        }
        AsmClass::IntcurveCurve { head, sense, body } => {
            write_ref(buf, *head);
            write_bool(buf, *sense);
            write_tokens(buf, body);
        }
        AsmClass::NameAttrib { head, owner, flags, text } => {
            for r in head {
                write_ref(buf, *r);
            }
            write_ref(buf, *owner);
            for f in flags {
                write_enum(buf, *f);
            }
            write_short_string(buf, tags::STRING, text);
        }
    }
}

// ============================================================================
// Decoder
// ============================================================================

/// A decode failure: what and where (the byte offset in the input).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct AsmSabError {
    /// The kind of failure.
    pub kind: AsmSabErrorKind,
    /// The byte offset the failure was detected at.
    pub at: usize,
}

/// The kinds of decode failure.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum AsmSabErrorKind {
    /// The data does not start with the `ASM BinaryFile4` magic.
    InvalidMagic,
    /// The data ends mid-record.
    UnexpectedEof,
    /// A tag other than the grammar's was read where `expected` was due.
    UnexpectedTag {
        /// What the grammar prescribes there.
        expected: &'static str,
        /// The tag byte found.
        found: u8,
    },
    /// The header's reference-width word is not 4.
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
    /// The end-marker lineage was malformed.
    BadEndMarker,
}

impl std::fmt::Display for AsmSabError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{:?} at byte {}", self.kind, self.at)
    }
}

impl std::error::Error for AsmSabError {}

/// Reads `ASM BinaryFile4` bytes into an [`AsmModel`] — the emitter's
/// inverse. Decoding is structural: the class grammar's fields per the
/// validated spec, subtype-block interiors preserved exactly as typed
/// tokens. A stream whose class is outside the captured grammar refuses
/// with [`AsmSabErrorKind::UnknownClass`] (no fallback decoding).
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
    /// [`SabReader::read_with_consumed`](super::SabReader).
    pub fn read_with_consumed(data: &[u8]) -> Result<(AsmModel, usize), AsmSabError> {
        let mut p = Parser { data, pos: 0 };
        let model = p.model()?;
        Ok((model, p.pos))
    }
}

struct Parser<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Parser<'_> {
    fn peek(&self) -> Result<u8, AsmSabError> {
        self.data
            .get(self.pos)
            .copied()
            .ok_or_else(|| self.err(AsmSabErrorKind::UnexpectedEof))
    }

    fn u8(&mut self) -> Result<u8, AsmSabError> {
        let v = self.peek()?;
        self.pos += 1;
        Ok(v)
    }

    fn bytes(&mut self, n: usize) -> Result<&[u8], AsmSabError> {
        if self.pos + n > self.data.len() {
            return Err(self.err(AsmSabErrorKind::UnexpectedEof));
        }
        let s = &self.data[self.pos..self.pos + n];
        self.pos += n;
        Ok(s)
    }

    fn u32_le(&mut self) -> Result<u32, AsmSabError> {
        Ok(u32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    fn i32_le(&mut self) -> Result<i32, AsmSabError> {
        Ok(i32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
    }

    fn f64_le(&mut self) -> Result<f64, AsmSabError> {
        Ok(f64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
    }

    fn expect(&mut self, tag: u8, what: &'static str) -> Result<(), AsmSabError> {
        let at = self.pos;
        let found = self.u8()?;
        if found != tag {
            return Err(AsmSabError {
                kind: AsmSabErrorKind::UnexpectedTag { expected: what, found },
                at,
            });
        }
        Ok(())
    }

    /// A `0x07`/`0x0D`/`0x0E` string: tag + u8 length + bytes.
    fn short_string(&mut self, what: &'static str) -> Result<String, AsmSabError> {
        let at = self.pos;
        let tag = self.u8()?;
        if tag != tags::STRING && tag != tags::ENTITY_TYPE && tag != tags::SUBTYPE {
            return Err(AsmSabError {
                kind: AsmSabErrorKind::UnexpectedTag { expected: what, found: tag },
                at,
            });
        }
        let len = self.u8()? as usize;
        let bytes = self.bytes(len)?;
        String::from_utf8(bytes.to_vec())
            .map_err(|_| self.err(AsmSabErrorKind::BadString))
    }

    fn string(&mut self) -> Result<String, AsmSabError> {
        self.expect(tags::STRING, "string").and_then(|_| {
            let len = self.u8()? as usize;
            let bytes = self.bytes(len)?;
            String::from_utf8(bytes.to_vec()).map_err(|_| self.err(AsmSabErrorKind::BadString))
        })
    }

    fn reference(&mut self) -> Result<AsmRef, AsmSabError> {
        self.expect(tags::POINTER, "reference")?;
        self.i32_le()
    }

    fn integer(&mut self) -> Result<i32, AsmSabError> {
        self.expect(tags::INTEGER, "integer")?;
        self.i32_le()
    }

    fn boolean(&mut self) -> Result<bool, AsmSabError> {
        match self.peek()? {
            ASM_TRUE => {
                self.pos += 1;
                Ok(true)
            }
            ASM_FALSE => {
                self.pos += 1;
                Ok(false)
            }
            found => Err(AsmSabError {
                kind: AsmSabErrorKind::UnexpectedTag { expected: "boolean", found },
                at: self.pos,
            }),
        }
    }

    fn position(&mut self) -> Result<[f64; 3], AsmSabError> {
        self.expect(tags::POSITION, "position")?;
        Ok([
            self.f64_le()?,
            self.f64_le()?,
            self.f64_le()?,
        ])
    }

    fn vector(&mut self) -> Result<[f64; 3], AsmSabError> {
        self.expect(tags::DIRECTION, "vector")?;
        Ok([
            self.f64_le()?,
            self.f64_le()?,
            self.f64_le()?,
        ])
    }

    fn double(&mut self) -> Result<f64, AsmSabError> {
        self.expect(tags::DOUBLE, "double")?;
        self.f64_le()
    }

    fn enum_value(&mut self) -> Result<u32, AsmSabError> {
        self.expect(tags::ENUM, "enum")?;
        self.u32_le()
    }

    fn refs(&mut self, n: usize) -> Result<Vec<AsmRef>, AsmSabError> {
        (0..n).map(|_| self.reference()).collect()
    }

    fn bools(&mut self, n: usize) -> Result<Vec<bool>, AsmSabError> {
        (0..n).map(|_| self.boolean()).collect()
    }

    /// One generic token; subtype opens consume through their paired close.
    fn token(&mut self) -> Result<AsmToken, AsmSabError> {
        Ok(match self.peek()? {
            tags::CHARACTER => {
                self.pos += 1;
                AsmToken::Char(self.u8()?)
            }
            tags::SHORT => {
                self.pos += 1;
                AsmToken::Short(i16::from_le_bytes(self.bytes(2)?.try_into().unwrap()))
            }
            tags::INTEGER => AsmToken::Int(self.integer()?),
            tags::FLOAT => {
                self.pos += 1;
                AsmToken::Float(f32::from_le_bytes(self.bytes(4)?.try_into().unwrap()))
            }
            tags::DOUBLE => AsmToken::Double(self.double()?),
            tags::STRING => AsmToken::String(self.string()?),
            ASM_FALSE => {
                self.pos += 1;
                AsmToken::False
            }
            ASM_TRUE => {
                self.pos += 1;
                AsmToken::True
            }
            tags::POINTER => AsmToken::Ref(self.reference()?),
            tags::ENTITY_TYPE => AsmToken::Ident(self.short_string("payload identifier")?),
            tags::POSITION => AsmToken::Position(self.position()?),
            tags::DIRECTION => AsmToken::Vector(self.vector()?),
            tags::ENUM => AsmToken::Enum(self.enum_value()?),
            tags::UV => {
                self.pos += 1;
                AsmToken::Vector2([
                    self.f64_le()?,
                    self.f64_le()?,
                ])
            }
            tags::INTEGER64 => {
                self.pos += 1;
                AsmToken::Int64(i64::from_le_bytes(self.bytes(8)?.try_into().unwrap()))
            }
            tags::SUBTYPE_START => AsmToken::Subtype(self.subtype()?),
            tags::SUBTYPE_END => {
                return Err(self.err(AsmSabErrorKind::UnbalancedSubtype));
            }
            found => {
                return Err(AsmSabError {
                    kind: AsmSabErrorKind::UnexpectedTag { expected: "token", found },
                    at: self.pos,
                });
            }
        })
    }

    /// An open subtype block: `0x0F`, `0x0D` name, tokens, paired `0x10`.
    fn subtype(&mut self) -> Result<AsmSubtype, AsmSabError> {
        self.expect(tags::SUBTYPE_START, "subtype open")?;
        let name = self.short_string("subtype name")?;
        let mut tokens = Vec::new();
        loop {
            match self.peek()? {
                tags::SUBTYPE_END => {
                    self.pos += 1;
                    return Ok(AsmSubtype { name, tokens });
                }
                tags::END_OF_RECORD => {
                    return Err(self.err(AsmSabErrorKind::UnterminatedSubtype));
                }
                _ => tokens.push(self.token()?),
            }
        }
    }

    /// Tokens through the record terminator (not consumed).
    fn tokens_to_record_end(&mut self) -> Result<Vec<AsmToken>, AsmSabError> {
        let mut tokens = Vec::new();
        while self.peek()? != tags::END_OF_RECORD {
            tokens.push(self.token()?);
        }
        Ok(tokens)
    }

    /// A lineage: `0x0E`-prefixed parts, then the final `0x0D` part.
    fn lineage(&mut self) -> Result<Vec<String>, AsmSabError> {
        let mut parts = Vec::new();
        loop {
            let at = self.pos;
            match self.u8()? {
                tags::SUBTYPE => parts.push(self.length_string()?),
                tags::ENTITY_TYPE => {
                    parts.push(self.length_string()?);
                    return Ok(parts);
                }
                found => {
                    return Err(AsmSabError {
                        kind: AsmSabErrorKind::UnexpectedTag { expected: "lineage", found },
                        at,
                    });
                }
            }
        }
    }

    fn length_string(&mut self) -> Result<String, AsmSabError> {
        let len = self.u8()? as usize;
        let bytes = self.bytes(len)?;
        String::from_utf8(bytes.to_vec()).map_err(|_| self.err(AsmSabErrorKind::BadString))
    }

    fn err(&self, kind: AsmSabErrorKind) -> AsmSabError {
        AsmSabError { kind, at: self.pos }
    }

    fn model(&mut self) -> Result<AsmModel, AsmSabError> {
        if !self.data.starts_with(ASM_MAGIC) {
            return Err(self.err(AsmSabErrorKind::InvalidMagic));
        }
        self.pos = ASM_MAGIC.len();
        let mut header = AsmHeader::default();
        for word in &mut header.words {
            *word = self.u32_le()?;
        }
        if header.words[3] != 4 {
            return Err(AsmSabError {
                kind: AsmSabErrorKind::UnsupportedRefWidth(header.words[3]),
                at: self.pos,
            });
        }
        header.product_id = self.string()?;
        header.product_version = self.string()?;
        header.timestamp = self.string()?;
        for t in &mut header.tolerances {
            *t = self.double()?;
        }

        let mut entities = Vec::new();
        loop {
            let lineage = self.lineage()?;
            if lineage == ["End", "of", "ASM", "data"] {
                self.expect(0x40, "end marker tag")?;
                let end_word = self.u32_le()?;
                if end_word != ASM_END_WORD {
                    return Err(AsmSabError {
                        kind: AsmSabErrorKind::EndWordMismatch(end_word),
                        at: self.pos,
                    });
                }
                header.end_word = end_word;
                break;
            }
            let attribute = self.reference()?;
            // The reserved prefix long: −1 in all 8326 corpus records.
            let at = self.pos;
            let reserved = self.integer()?;
            if reserved != -1 {
                return Err(AsmSabError {
                    kind: AsmSabErrorKind::UnexpectedTag { expected: "reserved long -1", found: 0x04 },
                    at,
                });
            }
            let class = self.class(&lineage)?;
            self.expect(tags::END_OF_RECORD, "end of record")?;
            entities.push(AsmEntity { attribute, class });
        }
        Ok(AsmModel { header, entities })
    }

    fn class(&mut self, lineage: &[String]) -> Result<AsmClass, AsmSabError> {
        let name = lineage.join("-");
        let class = match name.as_str() {
            "asmheader" => AsmClass::AsmHeader { version: self.string()? },
            "body" => {
                let head = self.reference()?;
                let first_lump = self.reference()?;
                let tail = self.refs(2)?;
                AsmClass::Body { head, first_lump, tail: tail.try_into().unwrap() }
            }
            "lump" => AsmClass::Lump {
                head: self.reference()?,
                next_lump: self.reference()?,
                shell: self.reference()?,
                body: self.reference()?,
            },
            "shell" => {
                let head = self.refs(3)?;
                let first_face = self.reference()?;
                let mid = self.reference()?;
                let lump = self.reference()?;
                AsmClass::Shell { head: head.try_into().unwrap(), first_face, mid, lump }
            }
            "face" => {
                let prev = self.reference()?;
                let next = self.reference()?;
                let first_loop = self.reference()?;
                let shell = self.reference()?;
                let mid = self.reference()?;
                let surface = self.reference()?;
                let sense = self.boolean()?;
                let side = self.boolean()?;
                // Spline faces carry a third trailing bool.
                let third_sense = match self.peek()? {
                    ASM_TRUE => {
                        self.pos += 1;
                        Some(true)
                    }
                    ASM_FALSE => {
                        self.pos += 1;
                        Some(false)
                    }
                    _ => None,
                };
                AsmClass::Face { prev, next, first_loop, shell, mid, surface, sense, side, third_sense }
            }
            "loop" => {
                let head = self.refs(2)?;
                let first_coedge = self.reference()?;
                let face = self.reference()?;
                AsmClass::Loop { head: head.try_into().unwrap(), first_coedge, face }
            }
            "coedge" | "tcoedge-coedge" => {
                let head = self.reference()?;
                let next = self.reference()?;
                let prev = self.reference()?;
                let partner = self.reference()?;
                let edge = self.reference()?;
                let sense = self.boolean()?;
                let loop_ = self.reference()?;
                let subtype_id = self.integer()?;
                let pcurve = self.reference()?;
                let extension = self.tokens_to_record_end()?;
                AsmClass::Coedge {
                    tolerant: name == "tcoedge-coedge",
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
                let head = self.reference()?;
                let start_vertex = self.reference()?;
                let start_param = self.double()?;
                let end_vertex = self.reference()?;
                let end_param = self.double()?;
                let coedge = self.reference()?;
                let curve = self.reference()?;
                let sense = self.boolean()?;
                let marker = self.string()?;
                let extension = self.tokens_to_record_end()?;
                AsmClass::Edge {
                    tolerant: name == "tedge-edge",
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
                let head = self.reference()?;
                let edge = self.reference()?;
                let subtype_id = self.integer()?;
                let point = self.reference()?;
                let extension = self.tokens_to_record_end()?;
                AsmClass::Vertex {
                    tolerant: name == "tvertex-vertex",
                    head,
                    edge,
                    subtype_id,
                    point,
                    extension,
                }
            }
            "point" => {
                let head = self.reference()?;
                let position = self.position()?;
                AsmClass::Point { head, position }
            }
            "straight-curve" => {
                let head = self.reference()?;
                let origin = self.position()?;
                let direction = self.vector()?;
                // The bounds flags: a populated (true) first flag carries
                // the parameter range (`true f64 true f64` on the wire);
                // an unbounded line writes `false false`.
                let bounded = self.boolean()?;
                let parameter_range = if bounded {
                    let tmin = self.double()?;
                    if !self.boolean()? {
                        return Err(self.err(AsmSabErrorKind::UnexpectedTag {
                            expected: "boolean true",
                            found: ASM_FALSE,
                        }));
                    }
                    let tmax = self.double()?;
                    Some((tmin, tmax))
                } else if self.boolean()? {
                    return Err(self.err(AsmSabErrorKind::UnexpectedTag {
                        expected: "boolean false",
                        found: ASM_TRUE,
                    }));
                } else {
                    None
                };
                AsmClass::StraightCurve { head, origin, direction, parameter_range }
            }
            "ellipse-curve" => {
                let head = self.reference()?;
                let origin = self.position()?;
                let normal = self.vector()?;
                let major_axis = self.vector()?;
                let ratio = self.double()?;
                let unknown = self.bools(2)?;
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
                let head = self.reference()?;
                let origin = self.position()?;
                let normal = self.vector()?;
                let u_direction = self.vector()?;
                let unknown = self.bools(5)?;
                AsmClass::PlaneSurface {
                    head,
                    origin,
                    normal,
                    u_direction,
                    unknown: unknown.try_into().unwrap(),
                }
            }
            "cone-surface" => {
                let head = self.reference()?;
                let apex = self.position()?;
                let axis = self.vector()?;
                let major_axis = self.vector()?;
                let ratio = self.double()?;
                let unknown = self.bools(2)?;
                let cos_angle = self.double()?;
                let sin_angle = self.double()?;
                let major_radius = self.double()?;
                let unknown_sense = self.boolean()?;
                let mut v_ranges = [(false, 0.0); 4];
                for slot in &mut v_ranges {
                    *slot = (self.boolean()?, self.double()?);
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
                let head = self.reference()?;
                let kind = self.integer()?;
                // Reference form: the surface ref follows. Inline form: the
                // surface is carried in the record, with the two tolerance
                // doubles as the record's final fields.
                if self.peek()? == tags::POINTER {
                    let surface = Some(self.reference()?);
                    let tolerances = [self.double()?, self.double()?];
                    AsmClass::Pcurve { head, kind, surface, inline: Vec::new(), tolerances }
                } else {
                    let mut inline = self.tokens_to_record_end()?;
                    let tolerance = |tokens: &mut Vec<AsmToken>| {
                        tokens.pop().and_then(|t| match t {
                            AsmToken::Double(v) => Some(v),
                            _ => None,
                        })
                    };
                    let Some(t2) = tolerance(&mut inline) else {
                        return Err(self.err(AsmSabErrorKind::UnexpectedTag {
                            expected: "tolerance double",
                            found: tags::END_OF_RECORD,
                        }));
                    };
                    let Some(t1) = tolerance(&mut inline) else {
                        return Err(self.err(AsmSabErrorKind::UnexpectedTag {
                            expected: "tolerance double",
                            found: tags::END_OF_RECORD,
                        }));
                    };
                    AsmClass::Pcurve { head, kind, surface: None, inline, tolerances: [t1, t2] }
                }
            }
            "spline-surface" => {
                let head = self.reference()?;
                let sense = self.boolean()?;
                let AsmToken::Subtype(net) = self.token()? else {
                    return Err(self.err(AsmSabErrorKind::UnexpectedTag {
                        expected: "subtype block",
                        found: self.data[self.pos],
                    }));
                };
                let tail = self.tokens_to_record_end()?;
                AsmClass::SplineSurface { head, sense, net, tail }
            }
            "intcurve-curve" => {
                let head = self.reference()?;
                let sense = self.boolean()?;
                let body = self.tokens_to_record_end()?;
                AsmClass::IntcurveCurve { head, sense, body }
            }
            "name_attrib-gen-attrib" => {
                let head = self.refs(2)?;
                let owner = self.reference()?;
                let mut flags = [0u32; 4];
                for flag in &mut flags {
                    *flag = self.enum_value()?;
                }
                let text = self.string()?;
                AsmClass::NameAttrib { head: head.try_into().unwrap(), owner, flags, text }
            }
            _ => return Err(self.err(AsmSabErrorKind::UnknownClass(name))),
        };
        Ok(class)
    }
}
