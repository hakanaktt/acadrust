//! Sample line groups, sample lines and their sections.

use super::alignment::{rewritable, rewrite_with};
use super::default_styles::{ensure_section_styles, KEY_SECTION_STYLES};
use super::intersection::qualify_civil_removal;
use super::label_group_edit::same_record_bits;
use super::profile::identifier;
use super::site::default_style_of;
use super::support::*;
use super::tree::{ensure_point_tree, style, Component, Style, DEFAULT_STYLE_ID, KEY_STYLES, POINT_STYLE_KEYS};
use crate::classes::ToolsetEntity;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::objects::ProxyPayload;
use crate::types::{Color, Handle};
use crate::CadDocument;

/// Style tree key of the sample line style collection.
const KEY_SAMPLE_LINE_STYLES: i32 = 0xCD5;
/// The class word after the class head (both records).
const WORD_GROUP: i32 = 0x4000_0353;
const WORD_LINE: i32 = 0x4000_8353;
/// The geometry stamp key (`BL 2`, two values; written as 0).
const STAMP: i32 = 0x0B00_1081;

/// The runs of a group record before its line count and after its section
/// sources (the same in WL10 to WL13 and WX12: no to three lines, no or
/// one source).
const GROUP_HEAD: &str = "01000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000101010011010100110101001";
const GROUP_TAIL: &str = "10101110101000000000000000000000000000000000000000000000000000100100101000000000000000000000000000000000000000000000000000000000100100101000000000000000000000000000000000000000000000000000000000100100101000000000000000000000000000000000000000000000000000000000101100101000000000000000000000000000000000000000000000000000000000101100101000000000000000000011110101010100001011111000000100";
/// After `BL 1`, a section source of a group (a TIN surface; WX12).
const SOURCE_RUN: &str = "10000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001001";
/// The run that closes a sample line record after its section and section
/// view counts.
const LINE_TAIL: &str = "110101000111111111111111111111111111111110011111111111111111111111111111111100001011111000000100";
/// The application's save form of a line record: after the schema word, 6
/// tag bits and a 275-bit run (the record's word, its GUID and the kind's
/// constants; one word in the run is the application's save stamp) before
/// the station. The run is not derived from typed input — the record keeps
/// it as its own.
const APP_PREFIX_BITS: usize = 6 + 275;
/// The group's texts after its name (the same in every sample).
const GROUP_TEXTS: [&str; 7] = ["", "", "0", "0", "", "", ""];
/// A group plot's constant values (the same in every sample, WX21 to
/// WX23 and WG01 to WG12): eight `BD 0`, `B 0`, `BD -30`, `BD 30`, `B 0`,
/// `BD 40`; then after its count (3) 16 zero bytes and `PLOT_TAIL`.
const PLOT_VALUES: [f64; 3] = [-30.0, 30.0, 40.0];
/// The count a group plot stores after `PLOT_VALUES`: 3 whatever its views
/// and sources (WG01 to WG12, SM02, SM10a to SM13a).
pub(super) const PLOT_COUNT: i32 = 3;
const PLOT_TAIL: &str = "0100001001010101010100100000001011010101010101010101";

/// A group plot of a group's section views: its index (1 up), the group
/// plot style, the point it was placed at and its count (3 in every
/// sample, whatever its views).
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) struct Plot {
    pub index: i32,
    pub style: u64,
    pub origin: crate::types::Vector3,
    pub count: i32,
}

pub(super) fn arch(doc: &CadDocument, h: Handle) -> Option<&ToolsetEntity> {
    match doc.get_entity(h)? {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a),
            _ => None,
        },
        _ => None,
    }
}

fn head(w: &mut DwgMergedWriter, word: i32) {
    for v in [80, 0, 80, 80, 0, 0x1002_5F04, word] {
        w.write_bit_long(v);
    }
}

/// A sample line group (`AECC_SAMPLE_LINE_GROUP`, an entity in model
/// space):
///
/// ```text
/// BL 80, 0, 80, 80, 0, BL 0x10025F04, BL 0x40000353, 4 bits 0101,
/// RC 1, the geometry stamp (BL 2, BL 0, BL 0), GROUP_HEAD, BL n lines,
/// BL k section sources, k x {BL 1, SOURCE_RUN}, 2 bits 10, BL p group
/// plots, p x {BL index, 3BD origin, PLOT_VALUES, BL 3, 16 zero bytes,
/// PLOT_TAIL}, GROUP_TAIL after its first four bits
/// references: soft 0, hard owner 0, alignment (hard), hard 0, the lines
///   (soft, by station), per source {section style, surface} (soft), per
///   plot {group plot style (hard), soft 0, hard 0}, soft 0 x 3, sample
///   line style, label style (hard)
/// texts: "AeccImpSampleLineGroup", "", name, "", per source {"0", "",
///   ""}, per plot {"", "", ""}, "", "0", "0", "", "", ""
/// ```
///
/// The groups of WL10 to WL13 are reproduced bit for bit apart from the
/// stamp, and so are the groups with plots of WX21 to WX23 and WG01.
#[expect(clippy::string_slice, reason = "`GROUP_TAIL` is a constant bit string of '0' and '1'")]
pub(super) fn write_group(doc: &mut CadDocument, g: &Group) -> Result<Handle, DxfError> {
    let mut refs = vec![soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0), hard_pointer(g.alignment), hard_pointer(0)];
    refs.extend(g.lines.iter().map(|l| soft_pointer(*l)));
    for (style, surface) in &g.sources {
        refs.extend([soft_pointer(*style), soft_pointer(*surface)]);
    }
    for p in &g.plots {
        refs.extend([hard_pointer(p.style), soft_pointer(0), hard_pointer(0)]);
    }
    refs.extend([soft_pointer(0), soft_pointer(0), soft_pointer(0), hard_pointer(g.line_style), hard_pointer(g.label_style)]);
    let mut strings = vec!["AeccImpSampleLineGroup".to_string(), String::new(), g.name.clone(), String::new()];
    for _ in &g.sources {
        strings.extend(["0".to_string(), String::new(), String::new()]);
    }
    for _ in &g.plots {
        strings.extend([String::new(), String::new(), String::new()]);
    }
    strings.extend(GROUP_TEXTS[1..].iter().map(|s| s.to_string()));
    put_entity(
        doc,
        "AECC_SAMPLE_LINE_GROUP",
        g.common.clone(),
        |w| {
            head(w, WORD_GROUP);
            bits(w, "0101");
            bits(w, "00000001");
            for v in [STAMP, 2, 0, 0] {
                w.write_bit_long(v);
            }
            bits(w, GROUP_HEAD);
            w.write_bit_long(g.lines.len() as i32);
            w.write_bit_long(g.sources.len() as i32);
            for _ in &g.sources {
                w.write_bit_long(1);
                bits(w, SOURCE_RUN);
            }
            bits(w, &GROUP_TAIL[..2]);
            w.write_bit_long(g.plots.len() as i32);
            for p in &g.plots {
                w.write_bit_long(p.index);
                for v in [p.origin.x, p.origin.y, p.origin.z] {
                    w.write_bit_double(v);
                }
                for _ in 0..8 {
                    w.write_bit_double(0.0);
                }
                w.write_bit(false);
                w.write_bit_double(PLOT_VALUES[0]);
                w.write_bit_double(PLOT_VALUES[1]);
                w.write_bit(false);
                w.write_bit_double(PLOT_VALUES[2]);
                w.write_bit_long(p.count);
                w.write_bytes(&[0; 16]);
                bits(w, PLOT_TAIL);
            }
            bits(w, &GROUP_TAIL[4..]);
        },
        Body { refs, strings },
    )
}

/// A sample line (`AECC_SAMPLE_LINE`), in the layout this crate writes or
/// in the application's save form:
///
/// ```text
/// both forms: BL 80, 0, 80, 80, 0, BL 0x10025F04, then
/// create form: BL 0x40008353, 4 bits 0010, RC 0, 120 zero bits,
///   3BD 0 (origin), 9 BD (identity), BD station,
/// save form:   6 tag bits, 275 bits (the record's word, GUID and the
///   kind's constants), BD station,
/// both: the vertices left of the alignment, then those right of it, each
///   side `BL n, n x {BD 0, BD offset (left negative), BD station less
///   the line's}` from the alignment outwards,
///   BL sections, BL section views, then the closing run (the create
///   form's LINE_TAIL; a line with all its vertices on one side: its
///   first bit, BL 1, its bits after the first three; the save form's
///   run is the record's own)
/// references: soft 0, hard owner 0, hard 0, soft 0 per vertex, style,
///   group (hard), the sections, the section views (soft)
/// texts: "AeccImpSampleLine", "", name, ""
/// ```
///
/// The line's station is where it crosses the alignment. The lines of WL11
/// to WL13 (stations 50, 80 and 20) and of LV00 to LV02 (three and four
/// vertices, stations away from the line's) equal the samples' records bit
/// for bit, and so do the one-sided lines of LV03 and LW01 to LW04 (left
/// or right, two or three vertices, square or skewed to the alignment).
/// The save form is known from the application's own edit of
/// Sections-Project-Objects' SL-05 (station 500 to 512.5, saved by the
/// application): its prefix is not derived from typed input, the record
/// keeps it as its own, and the edit changes only the station after it.
#[expect(clippy::string_slice, reason = "`LINE_TAIL` is a constant bit string of '0' and '1'")]
pub(super) fn write_line(doc: &mut CadDocument, l: &Line) -> Result<Handle, DxfError> {
    let (name, station) = (l.name.as_str(), l.station);
    let mut refs = vec![soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0), hard_pointer(0)];
    refs.extend(l.sides.iter().flatten().map(|_| soft_pointer(0)));
    refs.extend([hard_pointer(l.style), hard_pointer(l.group)]);
    refs.extend(l.sections.iter().chain(&l.views).map(|h| soft_pointer(*h)));
    let strings = ["AeccImpSampleLine", "", name, ""].iter().map(|s| s.to_string()).collect();
    put_entity(
        doc,
        "AECC_SAMPLE_LINE",
        l.common.clone(),
        |w| {
            if let Some(prefix) = &l.app {
                // The application's save form: the head without the class
                // word, then the record's own prefix.
                for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                    w.write_bit_long(v);
                }
                bits(w, prefix);
            } else {
                head(w, l.word);
                bits(w, "0010");
                bits(w, "00000000");
                bits(w, &"0".repeat(120));
                for v in [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
                    w.write_bit_double(v);
                }
            }
            w.write_bit_double(station);
            for side in &l.sides {
                w.write_bit_long(side.len() as i32);
                for (offset, delta) in side {
                    w.write_bit_double(0.0);
                    w.write_bit_double(*offset);
                    w.write_bit_double(*delta);
                }
            }
            w.write_bit_long(l.sections.len() as i32);
            w.write_bit_long(l.views.len() as i32);
            if let Some(tail) = &l.tail {
                // The save form: both sides hold vertices (the reader
                // refuses a one-sided record), the closing run is the
                // record's own.
                bits(w, tail);
                return;
            }
            if l.sides.iter().any(|s| s.is_empty()) {
                bits(w, &LINE_TAIL[..1]);
                w.write_bit_long(1);
                bits(w, &LINE_TAIL[3..]);
            } else {
                bits(w, LINE_TAIL);
            }
        },
        Body { refs, strings },
    )
}

/// The default sample line style: the users and dates, plan components 0
/// (visible) and 1, model components 0 and 1 (hidden), ByLayer color and
/// lineweight, linetype ByBlock; no class data. With these the collection
/// (style tree key 0xCD5) and its default style (id 30) equal WL13's
/// records apart from the dates and the users.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the style record it writes, as the other style writers take them")]
fn line_style(doc: &mut CadDocument, handle: Handle, owner: Handle, id: i32, children: &[(i32, Handle)], own: u64, layer: u64, by_block: u64) -> Result<(), DxfError> {
    let c = |index: i32, visible: bool| Component { index, visible, color: Color::ByLayer, lineweight: -1, linetype: by_block, scale: 1.0 };
    let lists = [vec![c(0, true), c(1, false)], vec![c(0, false), c(1, false)], Vec::new(), Vec::new()];
    let st = Style { name: "", dxf: "AECC_SAMPLE_LINE_STYLE", id, children, keys: &POINT_STYLE_KEYS, own, pointer_table: &[], lists, class_refs: Vec::new() };
    style(doc, handle, owner, st, layer, |_| {})
}

/// Writes the sample line style collection and its default style when the
/// drawing lacks them.
fn ensure_line_style_tree(doc: &mut CadDocument) -> Result<(), DxfError> {
    if root_node(doc, KEY_STYLES).is_none() && !ensure_point_tree(doc)? {
        return Err(invalid("drawing has a civil tree without a style tree"));
    }
    let styles = root_node(doc, KEY_STYLES).ok_or_else(|| invalid("drawing has no style tree"))?;
    let tree = read_node(doc, styles).ok_or_else(|| invalid("style tree cannot be read"))?;
    if tree.children.iter().any(|c| c.0 == KEY_SAMPLE_LINE_STYLES) {
        return Ok(());
    }
    let layer = doc.layers.get("0").map(|l| l.handle.value()).ok_or_else(|| invalid("drawing has no layer 0"))?;
    let by_block = doc.line_types.get("ByBlock").map(|l| l.handle.value()).ok_or_else(|| invalid("drawing lacks the ByBlock linetype"))?;
    let [head, default] = [(); 2].map(|_| doc.allocate_handle());
    line_style(doc, head, styles, KEY_SAMPLE_LINE_STYLES, &[(DEFAULT_STYLE_ID, default)], default.value(), layer, by_block)?;
    line_style(doc, default, head, DEFAULT_STYLE_ID, &[], 0, layer, by_block)?;
    add_node_child(doc, styles, KEY_SAMPLE_LINE_STYLES, head, "")
}

/// The default sample line label style. A group without one opens with
/// AUDIT errors (E-L2: the application reports the group's null label
/// style), so a drawing without the label node gets the default label
/// styles.
fn label_style(doc: &CadDocument) -> Option<u64> {
    super::labels::default_label_style(doc, super::labels::SAMPLE_LINE_LABELS)
}

fn common(doc: &CadDocument, handle: Handle, layer: Option<&str>) -> Result<EntityCommon, DxfError> {
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    Ok(EntityCommon { handle, owner_handle: doc.header.model_space_block_handle, layer: layer.into(), layer_handle: Some(layer_handle), ..EntityCommon::default() })
}

/// Adds an empty sample line group `name` to `alignment` on `layer` (layer
/// "0" when `None`), with the default sample line style and label style.
/// The alignment must be one this crate writes (it is written again with
/// the group in its list) and the drawing must have the default sample
/// line label style; a drawing without a sample line style gets the
/// default one.
pub fn add_sample_line_group(doc: &mut CadDocument, alignment: Handle, name: &str, layer: Option<&str>) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("a sample line group needs a name"));
    }
    let (written, profiles) = rewritable(doc, alignment, |h| identifier(doc, h)).ok_or_else(|| invalid("the alignment is not one this crate writes"))?;
    super::labels::ensure_label_styles(doc)?;
    let label = label_style(doc).ok_or_else(|| invalid("drawing has no sample line label style"))?;
    ensure_line_style_tree(doc)?;
    let line_style = default_style_of(doc, KEY_SAMPLE_LINE_STYLES).ok_or_else(|| invalid("drawing has no sample line styles"))?;
    let handle = doc.allocate_handle();
    let c = common(doc, handle, layer)?;
    let mut groups = written.groups.clone();
    groups.push(handle.value());
    rewrite_with(doc, alignment, written, &profiles, &profiles, None, &groups)?;
    write_group(doc, &Group { common: c, name: name.to_string(), alignment: alignment.value(), lines: Vec::new(), sources: Vec::new(), plots: Vec::new(), line_style, label_style: label })
}

/// A sample line as written.
#[derive(Clone, PartialEq)]
pub(super) struct Line {
    pub(super) common: EntityCommon,
    /// The class word (kept when the line is written again).
    pub(super) word: i32,
    pub(super) name: String,
    pub(super) station: f64,
    /// The vertices left and right of the alignment as (offset, left
    /// negative; station less the line's), from the alignment outwards.
    pub(super) sides: [Vec<(f64, f64)>; 2],
    /// The application's save-form prefix (the record's word, the tag
    /// bits, its GUID and the kind's constants), carried as the record's
    /// own; `None` for the layout this crate writes.
    pub(super) app: Option<String>,
    /// The application's save-form closing run (after the section and
    /// section-view counts — the create form's constant tail run with a
    /// record-private value inside), carried as the record's own; `None`
    /// with `app`.
    pub(super) tail: Option<String>,
    pub(super) style: u64,
    pub(super) group: u64,
    pub(super) sections: Vec<u64>,
    pub(super) views: Vec<u64>,
}

/// A group as written: its record's alignment, lines, section sources
/// `(section style, surface)`, group plots, styles and name.
pub(super) struct Group {
    pub common: EntityCommon,
    pub name: String,
    pub alignment: u64,
    pub lines: Vec<u64>,
    pub sources: Vec<(u64, u64)>,
    pub plots: Vec<Plot>,
    pub line_style: u64,
    pub label_style: u64,
}

/// The group plots of a group record in the layout [`write_group`]
/// writes (its constant values as in every sample), `None` otherwise.
#[expect(
    clippy::float_cmp_const,
    reason = "a plot matches the default one only bit for bit"
)]
fn plots_of(a: &ToolsetEntity) -> Option<Vec<(i32, crate::types::Vector3, i32)>> {
    let tail = u64::from_str_radix(PLOT_TAIL, 2).ok()?;
    a.section_view_group_plots()?
        .into_iter()
        .map(|p| (p.extra == [0.0; 8] && p.values == PLOT_VALUES && p.flags == [false; 2] && p.id == [0; 16] && p.tail == tail).then_some((p.index, p.origin, p.count)))
        .collect()
}

pub(super) fn read_group(doc: &CadDocument, group: Handle) -> Option<Group> {
    let Some(EntityType::Extended(x)) = doc.get_entity(group) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    (a.dxf_name == "AECC_SAMPLE_LINE_GROUP").then_some(())?;
    let plots = plots_of(a)?;
    let refs = a.typed_handles();
    (refs.len() >= 9 + 3 * plots.len()).then_some(())?;
    let middle: Vec<u64> = refs[4..refs.len() - 5 - 3 * plots.len()].iter().map(|r| r.0).collect();
    let plot_refs: Vec<u64> = refs[refs.len() - 5 - 3 * plots.len()..refs.len() - 5].iter().map(|r| r.0).collect();
    let is_line = |h: u64| arch(doc, Handle::new(h)).is_some_and(|l| l.dxf_name == "AECC_SAMPLE_LINE");
    let n = middle.iter().take_while(|h| is_line(**h)).count();
    let rest = &middle[n..];
    rest.len().is_multiple_of(2).then_some(())?;
    let sources: Vec<(u64, u64)> = rest.chunks(2).map(|c| (c[0], c[1])).collect();
    let strings = a.decode().strings;
    let mut want = vec![String::new()];
    for _ in &sources {
        want.extend(["0".to_string(), String::new(), String::new()]);
    }
    for _ in &plots {
        want.extend([String::new(), String::new(), String::new()]);
    }
    want.extend(GROUP_TEXTS[1..].iter().map(|s| s.to_string()));
    (strings.len() == 3 + want.len() && strings[3..] == want[..]).then_some(())?;
    Some(Group {
        common: x.common.clone(),
        name: strings[2].clone(),
        alignment: refs[2].0,
        lines: middle[..n].to_vec(),
        sources,
        plots: plots.iter().zip(plot_refs.chunks(3)).map(|((index, origin, count), r)| Plot { index: *index, style: r[0], origin: *origin, count: *count }).collect(),
        line_style: refs[refs.len() - 2].0,
        label_style: refs[refs.len() - 1].0,
    })
}

/// A sample line record read back (see [`write_line`]) — the layout this
/// crate writes or the application's save form —, `None` for another
/// record.
pub(super) fn read_line(doc: &CadDocument, line: Handle) -> Option<Line> {
    let Some(EntityType::Extended(x)) = doc.get_entity(line) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    (a.dxf_name == "AECC_SAMPLE_LINE").then_some(())?;
    let (data, start, end) = a.main_stream()?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    for _ in 0..6 {
        b.bit_long()?;
    }
    let after_schema = b.pos;
    let word = b.bit_long()?;
    let mut app = None;
    if word == WORD_LINE {
        // The layout this crate writes: 4 bits, RC 0, 120 bits, the
        // origin and the identity (12 BD), then the station.
        b.skip(4 + 8 + 120)?;
        for _ in 0..12 {
            b.bit_double()?;
        }
    } else {
        // The application's save form: its word, 6 tag bits and a
        // 275-bit run before the station, carried as the record's own.
        b.pos = after_schema;
        b.skip(APP_PREFIX_BITS)?;
        app = Some(bits_between(data, after_schema, after_schema + APP_PREFIX_BITS));
    }
    let station = b.bit_double()?;
    let mut sides = [Vec::new(), Vec::new()];
    for side in &mut sides {
        for _ in 0..b.bit_long()? {
            (b.bit_double()? == 0.0).then_some(())?;
            side.push((b.bit_double()?, b.bit_double()?));
        }
    }
    let (n, m) = (usize::try_from(b.bit_long()?).ok()?, usize::try_from(b.bit_long()?).ok()?);
    let mut tail = None;
    if app.is_some() {
        // The save form closes with the both-sides run (a one-sided
        // record keeps another form and is not mapped): the run after
        // the counts, carried as the record's own.
        sides.iter().all(|s| !s.is_empty()).then_some(())?;
        let tail_at = b.pos;
        tail = Some(bits_between(data, tail_at, tail_at + b.remaining()));
    }
    let refs = a.typed_handles();
    let at = 3 + sides.iter().map(Vec::len).sum::<usize>();
    (refs.len() == at + 2 + n + m).then_some(())?;
    let name = a.decode().strings.get(2)?.clone();
    Some(Line {
        common: x.common.clone(),
        word,
        name,
        station,
        sides,
        app,
        tail,
        style: refs[at].0,
        group: refs[at + 1].0,
        sections: refs[at + 2..at + 2 + n].iter().map(|r| r.0).collect(),
        views: refs[at + 2 + n..].iter().map(|r| r.0).collect(),
    })
}

/// The bits of `data` from `start` to `end` as `0`/`1`.
fn bits_between(data: &[u8], start: usize, end: usize) -> String {
    (start..end.min(data.len() * 8))
        .map(|i| char::from(b'0' + ((data[i / 8] >> (7 - i % 8)) & 1)))
        .collect()
}

pub(super) fn station(doc: &CadDocument, line: u64) -> Option<f64> {
    read_line(doc, Handle::new(line)).map(|l| l.station)
}

/// A sample line group as the application's save form of the record keeps
/// it — its alignment and its lines (the leading `AECC_SAMPLE_LINE`
/// references after the alignment, in the record's order, station order in
/// every sample). The record is never written here: its sources, plots and
/// label tags are the application's save state and are not mapped, so an
/// update over such a group must keep every line in the recorded order.
/// `None` for a group [`read_group`] maps or for another record.
fn application_group(doc: &CadDocument, group: Handle) -> Option<(u64, Vec<u64>)> {
    let Some(EntityType::Extended(x)) = doc.get_entity(group) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    (a.dxf_name == "AECC_SAMPLE_LINE_GROUP").then_some(())?;
    let refs = a.typed_handles();
    (refs.len() >= 4).then_some(())?;
    let is_line = |h: u64| arch(doc, Handle::new(h)).is_some_and(|l| l.dxf_name == "AECC_SAMPLE_LINE");
    let n = refs[4..].iter().take_while(|r| is_line(r.0)).count();
    Some((refs[2].0, refs[4..4 + n].iter().map(|r| r.0).collect()))
}

/// Adds a sample line `name` to `group` at `station`, reaching `left` to
/// the left of the alignment and `right` to its right (both distances, at
/// least one positive), on `layer` (layer "0" when `None`). The group is
/// written again with the line among its lines (kept in station order).
pub fn add_sample_line(doc: &mut CadDocument, group: Handle, name: &str, station_value: f64, left: f64, right: f64, layer: Option<&str>) -> Result<Handle, DxfError> {
    if !(left >= 0.0 && right >= 0.0 && left + right > 0.0) {
        return Err(invalid("a sample line needs non-negative offsets"));
    }
    add_sample_line_through(doc, group, name, station_value, &[(station_value, -left), (station_value, right)], layer)
}

/// Adds a sample line `name` to `group` through `vertices` (station,
/// offset; the offset negative left of the alignment), crossing the
/// alignment at `station`, on `layer` (layer "0" when `None`). A line
/// with all its vertices on one side (two or more) stands at the station
/// of its vertex nearest the alignment, as the application places one.
/// The group is written again with the line among its lines (kept in
/// station order).
pub fn add_sample_line_through(doc: &mut CadDocument, group: Handle, name: &str, station_value: f64, vertices: &[(f64, f64)], layer: Option<&str>) -> Result<Handle, DxfError> {
    let finite = vertices.iter().all(|v| v.0.is_finite() && v.1.is_finite());
    // The side is the offset's sign (-0 is left).
    let left = |v: &&(f64, f64)| v.1.is_sign_negative();
    if name.is_empty() || !station_value.is_finite() || !finite || vertices.len() < 2 || vertices.iter().any(|v| v.1 == 0.0) {
        return Err(invalid("a sample line needs a name, a station and two or more vertices off the alignment"));
    }
    let one_side = vertices.iter().all(|v| left(&v)) || !vertices.iter().any(|v| left(&v));
    if one_side && vertices.iter().min_by(|a, b| a.1.abs().total_cmp(&b.1.abs())).is_some_and(|v| v.0 != station_value) {
        return Err(invalid("a one-sided sample line stands at the station of its vertex nearest the alignment"));
    }
    let side = |left_side: bool| {
        let mut v: Vec<(f64, f64)> = vertices.iter().filter(|v| v.1.is_sign_negative() == left_side).map(|v| (v.1, v.0 - station_value)).collect();
        v.sort_by(|a, b| a.0.abs().total_cmp(&b.0.abs()));
        v
    };
    let sides = [side(true), side(false)];
    let g = read_group(doc, group).ok_or_else(|| invalid("the group is not one this crate writes"))?;
    let al = arch(doc, Handle::new(g.alignment)).ok_or_else(|| invalid("the group's alignment is missing"))?;
    let start = al.alignment_start_station().ok_or_else(|| invalid("the alignment has no start station"))?;
    // The length is the elements' length — an arc counts as its arc, not
    // its chord (Sections-Project-Objects SL19: the group's last line
    // stands at the alignment's arc length 1729.048573328; the chord sum,
    // 1729.048554, refused it as off the alignment).
    let length = super::corridor::alignment_length(al);
    if station_value < start - 1e-9 || station_value > start + length + 1e-9 {
        return Err(invalid("the station is off the alignment"));
    }
    if !g.sources.is_empty() {
        return Err(invalid("the group samples sources; adding lines to it is not written"));
    }
    let mut lines: Vec<(f64, u64)> = g.lines.iter().map(|l| Some((station(doc, *l)?, *l))).collect::<Option<Vec<_>>>().ok_or_else(|| invalid("a line of the group cannot be read"))?;
    let handle = doc.allocate_handle();
    let c = common(doc, handle, layer)?;
    let line = Line { common: c, word: WORD_LINE, name: name.to_string(), station: station_value, sides, app: None, tail: None, style: g.line_style, group: group.value(), sections: Vec::new(), views: Vec::new() };
    write_line(doc, &line)?;
    let at = lines.partition_point(|l| l.0 <= station_value);
    lines.insert(at, (station_value, handle.value()));
    let ordered: Vec<u64> = lines.iter().map(|l| l.1).collect();
    write_group(doc, &Group { lines: ordered, ..g })?;
    Ok(handle)
}

/// The class word of a section record.
const WORD_SECTION: i32 = 0x4000_8354;
/// The run that closes a section record after its counts (WX12).
const SECTION_TAIL: &str = "000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001000001011111000000100";

/// A section (`AECC_SECTION`, an entity in model space) as the
/// application writes it before it samples the source:
///
/// ```text
/// BL 80, 0, 80, 80, 0, BL 0x10025F04, BL 0x40008354, 4 bits 0010, RC 0,
/// 120 zero bits, 3BD 0, 9 BD identity, BL 0, BL 0, BL 1, BL 0, BL 0,
/// SECTION_TAIL
/// references: soft 0, hard owner 0, section style, sample line (hard),
///   source (soft)
/// texts: "AeccImpSection", "", name, ""
/// ```
///
/// WX12's section equals this record bit for bit.
fn write_section(doc: &mut CadDocument, common: EntityCommon, name: &str, style: u64, line: u64, source: u64) -> Result<Handle, DxfError> {
    let refs = vec![soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0), hard_pointer(style), hard_pointer(line), soft_pointer(source)];
    let strings = ["AeccImpSection", "", name, ""].iter().map(|s| s.to_string()).collect();
    put_entity(
        doc,
        "AECC_SECTION",
        common,
        |w| {
            head(w, WORD_SECTION);
            bits(w, "0010");
            bits(w, "00000000");
            bits(w, &"0".repeat(120));
            for v in [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0] {
                w.write_bit_double(v);
            }
            for v in [0, 0, 1, 0, 0] {
                w.write_bit_long(v);
            }
            bits(w, SECTION_TAIL);
        },
        Body { refs, strings },
    )
}

/// Makes the TIN surface `surface` a sampled section source of `group`
/// and adds a section of it to each of the group's lines, named "<group> -
/// <line> - <surface>(1)", with the drawing's default section style. The
/// sections are written as the application writes them before it samples
/// the surface: they hold no section points until the application
/// updates them. Returns the sections in the group's line order.
pub fn add_sections(doc: &mut CadDocument, group: Handle, surface: Handle) -> Result<Vec<Handle>, DxfError> {
    let mut g = read_group(doc, group).ok_or_else(|| invalid("the group is not one this crate writes"))?;
    let s = arch(doc, surface).filter(|s| s.dxf_name == "AECC_TIN_SURFACE").ok_or_else(|| invalid("the source is not a TIN surface"))?;
    if g.sources.iter().any(|(_, h)| *h == surface.value()) {
        return Err(invalid("the group samples the surface already"));
    }
    let surface_name = s.decode().strings.get(2).cloned().unwrap_or_default();
    ensure_section_styles(doc)?;
    let style = default_style_of(doc, KEY_SECTION_STYLES).ok_or_else(|| invalid("drawing has no section styles"))?;
    let mut lines = g.lines.iter().map(|l| read_line(doc, Handle::new(*l))).collect::<Option<Vec<_>>>().ok_or_else(|| invalid("a line of the group cannot be read"))?;
    let mut out = Vec::new();
    for line in &mut lines {
        let handle = doc.allocate_handle();
        let c = EntityCommon { handle, layer_handle: line.common.layer_handle, layer: line.common.layer.clone(), owner_handle: line.common.owner_handle, ..EntityCommon::default() };
        write_section(doc, c, &format!("{} - {} - {}(1)", g.name, line.name, surface_name), style, line.common.handle.value(), surface.value())?;
        line.sections.push(handle.value());
        write_line(doc, line)?;
        out.push(handle);
    }
    g.sources.push((style, surface.value()));
    write_group(doc, &g)?;
    Ok(out)
}

/// One sample line's edit: which of its station and swath widths to set
/// (`None` keeps the recorded value).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct SampleLineUpdate {
    /// The line (one of the group's).
    pub line: Handle,
    /// The station where the line crosses its alignment.
    pub station: Option<f64>,
    /// The swath widths left and right of the alignment (distances, at
    /// least one positive).
    pub swath: Option<(f64, f64)>,
}

/// The class body bits of an Arch record (after its version word) as
/// `0`/`1`.
fn body_bits(a: &ToolsetEntity) -> Option<String> {
    let (data, start, end) = a.main_stream()?;
    let mut bits = String::with_capacity(end - start);
    for i in start..end {
        bits.push(char::from(b'0' + ((data[i / 8] >> (7 - i % 8)) & 1)));
    }
    Some(bits)
}

/// A record's class body bits, references and texts (what [`qualifies`]
/// compares).
#[derive(PartialEq)]
struct Snapshot {
    bits: String,
    refs: Vec<(u64, u8)>,
    texts: Vec<String>,
}

/// A record's class body bits, references and texts.
fn snapshot(doc: &CadDocument, handle: Handle) -> Option<Snapshot> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return None;
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return None;
    };
    Some(Snapshot { bits: body_bits(a)?, refs: a.typed_handles(), texts: a.decode().strings })
}

/// Writes `record` over its own handle and accepts only a bit-for-bit
/// reproduction (the update writer's qualification: the edited record is
/// written only over one this crate reproduces exactly). The record
/// reads back unchanged on a refusal, so a failed update leaves the
/// drawing's bits as they were.
fn qualifies(
    doc: &mut CadDocument,
    handle: Handle,
    record: impl FnOnce(&mut CadDocument) -> Result<(), DxfError>,
) -> Result<(), DxfError> {
    let before =
        snapshot(doc, handle).ok_or_else(|| invalid("the record is not one this crate reads"))?;
    record(doc)?;
    let after =
        snapshot(doc, handle).ok_or_else(|| invalid("the record is not one this crate reads"))?;
    (before == after)
        .then_some(())
        .ok_or_else(|| invalid("the record does not re-encode bit for bit"))
}

/// Moves the sample lines of an existing `group`: each
/// [`SampleLineUpdate`] sets its line's station and/or its swath widths,
/// the application's in-place edit of such a line. Both record forms are
/// written — the layout this crate writes and the application's save
/// form.
///
/// The map (the AutoCAD 2027 tutorial corpus, 893 sample lines: 19 over
/// an alignment with curves in Sections-Project-Objects.dwg, the twin
/// groups of Mass Haul-1/2, the 91-line groups of the Sections,
/// Earthworks and Plan Production drawings; and the application's own
/// edit of Sections-Project-Objects' SL-05, station 500 to 512.5, saved
/// by the application): a line's record holds its station in one BD —
/// after the origin and identity in the create form, after 6 tag bits
/// and a 275-bit run (the record's word, GUID and the kind's constants)
/// in the save form — and its swath in its side vertices' offsets.
/// Every corpus line is one vertex per side at its group's width (30,
/// 100, 150 or 300, left negative) with the vertex deltas 0 whatever
/// the station, and two groups over the same corridor differ only in
/// that width — so a station edit is that one word and a width edit is
/// the two offsets. The application's own edit proves the save form's
/// rule: its edited record differs from its source in the station word
/// alone; the 275-bit run keeps the record's own bits, the save stamp
/// among them (a word the application re-seeds per save, not per edit —
/// its edited line's stamp keeps its old slot), so the run is carried
/// as the record's own and never derived. The group keeps its lines in
/// station order (the order of its references in every corpus record
/// and this crate's create form), so a moved line is written back into
/// that order. A station is an arc length: the bound is the alignment's
/// arc length (Sections-Project-Objects' SL-17.30 stands at
/// 1729.048573328, past the chord bound).
///
/// Every updated line qualifies first — it reads back and re-encodes
/// bit for bit — and, for a group this crate writes, the group
/// qualifies the same way, all before anything is written. The rewrite
/// keeps the line's name, word, style, group, sections and section
/// views, its vertices' station deltas (the line moves along the
/// alignment; its shape keeps its vertices' station offsets) and its
/// handle, layer and graphic data; the group keeps everything but its
/// line order.
///
/// A group the application saved (its save form: sources, plots and
/// label tags that are the application's save state, not mapped) is
/// never written: its edited lines keep the recorded reference order,
/// and a move that would reorder the group's references is refused
/// before any line is written.
///
/// Refused, by name: a `group` that is not one this crate reads or
/// (this crate's form) does not re-encode bit for bit; an update whose
/// line is not of the group; a line updated twice; a line whose record
/// is not one this crate writes or does not re-encode bit for bit; a
/// station that is not finite or is off the alignment (the arc-aware
/// bound); a station move of a one-sided line (it stands at the station
/// of its vertex nearest the alignment); a reorder of an
/// application-saved group's references; swath widths that are not
/// finite, negative, or both zero; a width edit of a line whose sides
/// do not hold exactly one vertex each (a through-line's widths follow
/// its vertices; a one-sided line has no swath on its empty side).
///
/// Not claimed: the application's save stamp (the word it re-seeds per
/// save inside the 275-bit run — an edited record re-encoded here keeps
/// the source's stamp, the application's own save re-seeds it), the
/// group-side records of an application-saved group on its own save
/// (the application refreshes data in its group records this crate does
/// not map), the re-sampling of the sections a moved line stands for (a
/// section written here holds no points; the application re-samples on
/// its next update) and section views' placements.
pub fn set_sample_line_stations(
    doc: &mut CadDocument,
    group: Handle,
    updates: &[SampleLineUpdate],
) -> Result<(), DxfError> {
    if updates.is_empty() {
        return Ok(());
    }
    let owned = read_group(doc, group);
    let (alignment, lines, application) = match &owned {
        Some(g) => (g.alignment, g.lines.clone(), None),
        None => {
            let (alignment, lines) = application_group(doc, group)
                .ok_or_else(|| invalid("the sample line group is not one this crate writes"))?;
            (alignment, lines.clone(), Some(lines))
        }
    };
    // The typed inputs, against the records as they are: every refusal
    // fires before anything is written.
    let mut seen = Vec::new();
    let mut edits: Vec<(Handle, Line, Line)> = Vec::new();
    for u in updates {
        if seen.contains(&u.line) {
            return Err(invalid("the same sample line is updated twice"));
        }
        seen.push(u.line);
        lines
            .iter()
            .find(|&&l| l == u.line.value())
            .ok_or_else(|| invalid("the line is not of the group"))?;
        let l = read_line(doc, u.line).ok_or_else(|| invalid("the line's record is not one this crate writes"))?;
        let mut line = l.clone();
        if let Some(s) = u.station {
            if !s.is_finite() {
                return Err(invalid("the station is not a finite number"));
            }
            if line.sides.iter().any(|side| side.is_empty()) {
                return Err(invalid("a one-sided sample line stands at the station of its vertex nearest the alignment"));
            }
            let al =
                arch(doc, Handle::new(alignment)).ok_or_else(|| invalid("the group's alignment is missing"))?;
            let start = al
                .alignment_start_station()
                .ok_or_else(|| invalid("the alignment has no start station"))?;
            // The length is the elements' length — an arc counts as its
            // arc, not its chord (see [`add_sample_line_through`]).
            let length = super::corridor::alignment_length(al);
            if s < start - 1e-9 || s > start + length + 1e-9 {
                return Err(invalid("the station is off the alignment"));
            }
            line.station = s;
        }
        if let Some((left, right)) = u.swath {
            if !left.is_finite()
                || !right.is_finite()
                || !(left >= 0.0 && right >= 0.0 && left + right > 0.0)
            {
                return Err(invalid(
                    "a sample line needs finite non-negative swath widths, at least one positive",
                ));
            }
            if line.sides.iter().any(|side| side.len() != 1) {
                return Err(invalid("the line's sides do not hold exactly one vertex each (a through-line's widths follow its vertices; a one-sided line has no swath on its empty side)"));
            }
            line.sides[0][0].0 = -left;
            line.sides[1][0].0 = right;
        }
        edits.push((u.line, l, line));
    }
    // Every changed line qualifies on its own record before any edit is
    // written, so a refusal of a later line leaves the earlier ones as
    // they were.
    let edits: Vec<_> = edits.into_iter().filter(|(_, l, line)| line != l).collect();
    if let Some(lines) = application {
        if edits.is_empty() {
            return Ok(());
        }
        // The application's save form of the group is not written here
        // (its sources, plots and label tags are the application's save
        // state): the edited lines must stay in the group's recorded
        // order. The check runs before any line is written, so a refusal
        // leaves the drawing as it was.
        let moved = |l: u64| {
            edits.iter().find(|(h, _, _)| h.value() == l).map(|(_, _, line)| line.station)
        };
        let mut order: Vec<(f64, usize)> = lines
            .iter()
            .enumerate()
            .map(|(i, &l)| {
                moved(l)
                    .or_else(|| station(doc, l))
                    .map(|s| (s, i))
                    .ok_or_else(|| invalid("a line of the group cannot be read"))
            })
            .collect::<Result<Vec<_>, _>>()?;
        order.sort_by(|a, b| a.0.total_cmp(&b.0));
        let ordered: Vec<u64> = order.iter().map(|(_, i)| lines[*i]).collect();
        if ordered != lines {
            return Err(invalid("moving a line across its neighbours reorders the group's references, and the application's save form of the group is not written here"));
        }
        for (handle, l, _) in &edits {
            qualifies(doc, *handle, |doc| write_line(doc, l).map(|_| ()))?;
        }
        for (_, _, line) in &edits {
            write_line(doc, line)?;
        }
        return Ok(());
    }
    let g = owned.expect("the group form was decided above");
    // The group qualifies: written back as it is, it reproduces its
    // record bit for bit.
    qualifies(doc, group, |doc| write_group(doc, &g).map(|_| ()))?;
    for (handle, l, _) in &edits {
        qualifies(doc, *handle, |doc| write_line(doc, l).map(|_| ()))?;
    }
    for (_, _, line) in &edits {
        write_line(doc, line)?;
    }
    // The group's lines stay in station order (stable: equal stations
    // keep their relative order).
    let mut order: Vec<(f64, usize)> = g
        .lines
        .iter()
        .enumerate()
        .map(|(i, &l)| {
            station(doc, l)
                .map(|s| (s, i))
                .ok_or_else(|| invalid("a line of the group cannot be read"))
        })
        .collect::<Result<Vec<_>, _>>()?;
    order.sort_by(|a, b| a.0.total_cmp(&b.0));
    let ordered: Vec<u64> = order.iter().map(|(_, i)| g.lines[*i]).collect();
    write_group(
        doc,
        &Group {
            lines: ordered,
            ..g
        },
    )?;
    Ok(())
}

/// The grade-break labeling class a corridor section's section view
/// hangs its labels from.
const SECTION_GRADEBREAK_LABELING: &str = "AECC_SECTION_GRADEBREAK_LABEL_GROUP";

/// The repairs of a section deletion: each naming survivor's handle,
/// the parsed common and record to write back, and the rebuilt bytes
/// with their handle bits.
type SectionRepairs = Vec<(Handle, EntityCommon, ToolsetEntity, Vec<u8>, i64)>;

/// The packed sections count a surviving sample line carries, as a bit
/// offset within its payload with the current value, or `None` when the
/// record is not a sample line or its layout cannot be walked there
/// (see `sample_lines::sections_count_at`; the reader self-aligns, so a
/// record it cannot walk leaves no count to patch).
fn sections_count_slot(data: &ToolsetEntity) -> Option<(usize, i32)> {
    let (stream, start, end) = if data.dxf_name == "AECC_SAMPLE_LINE" {
        data.main_stream()?
    } else {
        return None;
    };
    crate::classes::aec::civil::sample_lines::sections_count_at(stream, start, end)
}

/// Decrements the packed `BL` at the payload's bit offset `at` by `by`,
/// in place, keeping the form the bytes already use: the tag-1 byte
/// form holds a count in 1..=255, the tag-0 raw-long form a larger one;
/// the tag-2 zero form has nothing to take from. A count that would go
/// negative or change form (below 256 out of the long form) is refused
/// with the payload untouched — the caller then writes the record with
/// the count the record's own bytes carry.
fn decrement_packed_count(payload: &mut ProxyPayload, at: usize, by: i32) -> bool {
    if by <= 0 {
        return false;
    }
    let bytes = payload.data();
    let bits: Vec<bool> = bytes
        .iter()
        .flat_map(|b| (0..8).rev().map(move |i| (b >> i) & 1 == 1))
        .collect();
    // The widest form (tag + raw long) bounds every read below.
    if bits.len() < at + 2 + 32 {
        return false;
    }
    let value = |v: &[bool], from: usize, n: usize| {
        v[from..from + n]
            .iter()
            .fold(0u32, |acc, &bit| (acc << 1) | bit as u32)
    };
    let put = |v: &mut [bool], from: usize, n: usize, x: u64| {
        for (i, bit) in v[from..from + n].iter_mut().enumerate() {
            *bit = (x >> (n - 1 - i)) & 1 == 1;
        }
    };
    let mut out = bits.clone();
    match value(&bits, at, 2) {
        0 => {
            // Raw long, little-endian over the four bytes after the tag.
            let mut old = [0u8; 4];
            for (k, byte) in old.iter_mut().enumerate() {
                *byte = value(&bits, at + 2 + k * 8, 8) as u8;
            }
            let Some(new) = i32::from_le_bytes(old).checked_sub(by) else {
                return false;
            };
            if !(256..=i32::MAX).contains(&new) {
                return false;
            }
            let word = u32::from_le_bytes(new.to_le_bytes());
            for k in 0..4 {
                put(&mut out, at + 2 + k * 8, 8, u64::from((word >> (k * 8)) & 0xff));
            }
        }
        1 => {
            let new = i32::from(value(&bits, at + 2, 8) as u8).checked_sub(by);
            let Some(new) = new else {
                return false;
            };
            if !(0..=255).contains(&new) {
                return false;
            }
            put(&mut out, at + 2, 8, new as u64);
        }
        _ => return false,
    }
    let packed: Vec<u8> = out
        .chunks(8)
        .map(|chunk| chunk.iter().enumerate().fold(0u8, |acc, (i, &bit)| acc | ((bit as u8) << (7 - i))))
        .collect();
    *payload = ProxyPayload::from_bits(&packed, payload.bit_count);
    true
}


/// The item list of a section view (`AECC_GRAPH_SECTION_VIEW`), as the
/// count's bit offset, the items' bit offset and the count within the
/// payload, or `None` when the record is not a section view or its
/// layout cannot be walked there (see
/// `section::section_view_items_at`; the reader self-aligns, so a
/// record it cannot walk leaves no items to splice).
fn sections_view_slot(data: &ToolsetEntity) -> Option<(usize, usize)> {
    let (stream, start, end) = if data.dxf_name == "AECC_GRAPH_SECTION_VIEW" {
        data.main_stream()?
    } else {
        return None;
    };
    crate::classes::aec::civil::section::section_view_items_at(stream, start, end).map(|(c, i, _)| (c, i))
}

/// Splices a section view's per-section item list: removes the five-bit
/// item of each removed section (the ranks in `ranks`, the order the
/// sections sit in the record's `section, 0, 0` triplets) and decrements
/// the packed count by their number, keeping the form the bytes already
/// use. A count that would go negative or change form is refused with
/// the payload untouched — the caller then writes the record with the
/// items the record's own bytes carry.
fn splice_section_view_items(
    payload: &mut ProxyPayload,
    count_at: usize,
    items_at: usize,
    ranks: &[usize],
) -> bool {
    let by = i32::try_from(ranks.len()).unwrap_or(i32::MAX);
    if by <= 0 {
        return false;
    }
    let bytes = payload.data();
    let mut bits: Vec<bool> = bytes
        .iter()
        .flat_map(|b| (0..8).rev().map(move |i| (b >> i) & 1 == 1))
        .collect();
    // The widest form (tag + raw long) bounds the count rewrite below.
    if bits.len() < count_at + 2 + 32 {
        return false;
    }
    let value = |v: &[bool], from: usize, n: usize| {
        v[from..from + n]
            .iter()
            .fold(0u32, |acc, &bit| (acc << 1) | bit as u32)
    };
    let put = |v: &mut [bool], from: usize, n: usize, x: u64| {
        for (i, bit) in v[from..from + n].iter_mut().enumerate() {
            *bit = (x >> (n - 1 - i)) & 1 == 1;
        }
    };
    match value(&bits, count_at, 2) {
        0 => {
            let mut old = [0u8; 4];
            for (k, byte) in old.iter_mut().enumerate() {
                *byte = value(&bits, count_at + 2 + k * 8, 8) as u8;
            }
            let Some(new) = i32::from_le_bytes(old).checked_sub(by) else {
                return false;
            };
            if !(256..=i32::MAX).contains(&new) {
                return false;
            }
            let word = u32::from_le_bytes(new.to_le_bytes());
            for k in 0..4 {
                put(&mut bits, count_at + 2 + k * 8, 8, u64::from((word >> (k * 8)) & 0xff));
            }
        }
        1 => {
            let Some(new) = i32::from(value(&bits, count_at + 2, 8) as u8).checked_sub(by) else {
                return false;
            };
            if !(0..=255).contains(&new) {
                return false;
            }
            put(&mut bits, count_at + 2, 8, new as u64);
        }
        _ => return false,
    }
    // The items go with the count: each rank's five bits, the highest
    // rank first so the lower ranks' offsets stay put.
    let mut ranks: Vec<usize> = ranks.to_vec();
    ranks.sort_unstable();
    for rank in ranks.iter().rev() {
        let at = items_at + rank * 5;
        if at + 5 > bits.len() {
            return false;
        }
        bits.drain(at..at + 5);
    }
    let packed: Vec<u8> = bits
        .chunks(8)
        .map(|chunk| chunk.iter().enumerate().fold(0u8, |acc, (i, &bit)| acc | ((bit as u8) << (7 - i))))
        .collect();
    let bit_count = payload.bit_count - u32::try_from(5 * ranks.len()).unwrap_or(u32::MAX);
    *payload = ProxyPayload::from_bits(&packed, bit_count);
    true
}

/// The records that name any handle in `removed` back, and their
/// repairs: every arch entity that is not one of the removed ones is
/// written again without the entries — the removed handles' slots, and
/// with a removed section's slot the two null soft slots that follow it
/// when the holder keeps the section as a section view's per-section
/// triplet (the capture's `AECC_GRAPH_SECTION_VIEW` carries each
/// section as `section, 0, 0`; the sample line keeps a single slot). A
/// dropped reactor entry goes with the rest. Every record qualifies by
/// a bit-for-bit re-encode before anything is written (all-or-nothing).
fn section_repairs(doc: &CadDocument, removed: &[u64]) -> Result<SectionRepairs, DxfError> {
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
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw0, _) = writer.encode_aec_entity_with_references(&common, &data, |_| {})?;
        if !same_record_bits(&raw0, data.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
            return Err(invalid(
                "a record that names the section back does not re-encode bit for bit",
            ));
        }
        common.reactors.retain(|r| !removed.contains(&r.value()));
        // The sample line's own sections count goes with its spliced
        // slots: the application's rewrite decrements the packed `BL`
        // by the removed sections the record named (the capture's byte
        // 401: 4 to 3). Every other class's payload rides along
        // untouched, as before.
        let count_slot = sections_count_slot(&data);
        let mut count_refused = false;
        let (raw, bits) =
            writer.encode_aec_entity_with_reference_edits(&common, &data, |refs, _, payload| {
                let mut gone: Vec<bool> = refs.iter().map(|r| removed.contains(&r.handle.value())).collect();
                let taken = gone.iter().filter(|g| **g).count().try_into().unwrap_or(0);
                // The view's per-section entry: a removed section's slot is
                // followed by two null soft slots, and they go with it.
                for i in 0..gone.len() {
                    if gone[i]
                        && refs[i + 1..].len() >= 2
                        && refs[i + 1].handle.value() == 0
                        && refs[i + 2].handle.value() == 0
                    {
                        gone[i + 1] = true;
                        gone[i + 2] = true;
                    }
                }
                // The section view's own per-section items go with its
                // spliced triplets: the application removes each removed
                // section's five-bit item and decrements the packed count
                // with them (the capture's byte 388: the count 4 to 3 and
                // the item list 18/18/26/18 to 18/26/18). A section's rank
                // is its triplet's order among the record's soft-pointer
                // sections (the stream's code 4).
                let mut view_refused = false;
                let mut view_ranks: Vec<usize> = Vec::new();
                if data.dxf_name == "AECC_GRAPH_SECTION_VIEW" {
                    let mut seen: usize = 0;
                    for (i, r) in refs.iter().enumerate() {
                        // A section triplet opens with its soft-pointer
                        // slot (the stream's code 4; the code-5 slots are
                        // the graph's other pointers).
                        let triplet = r.kind == crate::objects::ProxyReferenceKind::SoftPointer
                            && r.handle.value() != 0
                            && refs[i + 1..].len() >= 2
                            && refs[i + 1].handle.value() == 0
                            && refs[i + 2].handle.value() == 0;
                        if triplet {
                            if gone[i] {
                                view_ranks.push(seen);
                            }
                            seen += 1;
                        }
                    }
                }
                if !view_ranks.is_empty() {
                    match sections_view_slot(&data) {
                        Some((count_at, items_at)) => {
                            if !splice_section_view_items(payload, count_at, items_at, &view_ranks) {
                                view_refused = true;
                            }
                        }
                        None => view_refused = true,
                    }
                }
                let mut kept = Vec::new();
                for (r, g) in refs.iter().zip(gone.iter()) {
                    if !g {
                        kept.push(*r);
                    }
                }
                *refs = kept;
                if let Some((at, _)) = count_slot {
                    if taken > 0 && !decrement_packed_count(payload, at, taken) {
                        count_refused = true;
                    }
                }
                if view_refused {
                    count_refused = true;
                }
            })?;
        if count_refused {
            return Err(invalid(
                "a packed sections count or section view item list is not in a form this crate splices",
            ));
        }
        repairs.push((handle, common, data, raw, bits));
    }
    Ok(repairs)
}

/// Writes the collected repairs back: the rebuilt records' bytes, their
/// handle bits and source version, and the parsed common (whose
/// reactor list the repair filtered).
fn write_section_repairs(doc: &mut CadDocument, repairs: SectionRepairs) {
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

/// Removes the section `section` the way the application's own deletion
/// does (the entdel capture's d13section pair, `ENTDEL_d13section_1.dwg`
/// → `ENTDEL_d13section_2.dwg`, the deletion of the sampled section
/// `SLG-1 - SL-1 - EG(1)`, handle `12F1`): the section's record goes,
/// and the two records that named it back are written again without it —
/// its slot leaves the sample line's reference stream, and its whole
/// per-section entry (its slot and the two null soft slots after it)
/// leaves the section view's. The sample line's packed sections count
/// goes with its slots: the rewrite decrements the bit-packed `BL` by
/// the removed sections the record named (the capture's byte 401,
/// `11` → `0d`), keeping the form the bytes already use. Every record
/// qualifies by a bit-for-bit re-encode before anything moves
/// (all-or-nothing). No object is removed (the capture's object census
/// stays 4240).
///
/// TWO named differences stay, each pinned by the proof test
/// (`tests/rt_section_delete_cap.rs`):
/// 1. the application rewrites the section view's graph payload (947
///    bytes move from byte 388 on, its per-section entries re-laid);
///    the crate's re-encode repairs the reference stream and carries
///    the payload as it was (the parsed records agree — twenty-seven
///    slots to the application's twenty-four);
/// 2. the application's network part catalog def node `102A`'s bytes
///    change (it names no deleted handle — an app-only rewrite); an
///    AECC *object* repair the crate's object writer has no re-encode
///    for, so the rebuilt drawing keeps the before bytes.
///
/// Refused, by name: a `section` that is not a civil record; a record
/// of another class; a record (the section's, a naming survivor's) that
/// is not one this crate re-encodes bit for bit — nothing is removed or
/// written until every record qualifies (all-or-nothing).
pub fn remove_section(doc: &mut CadDocument, section: Handle) -> Result<(), DxfError> {
    let erased = section.value();
    qualify_civil_removal(doc, section, "AECC_SECTION", "section")?;
    let repairs = section_repairs(doc, &[erased])?;
    if doc.remove_entity(section).is_none() {
        return Err(invalid("the section was not found"));
    }
    write_section_repairs(doc, repairs);
    Ok(())
}

/// Removes the corridor section `section` the way the application's own
/// deletion does (the entdel capture's d13sectioncorridor pair,
/// `ENTDEL_d13sectioncorridor_1.dwg` → `ENTDEL_d13sectioncorridor_2.dwg`,
/// the deletion of the corridor section
/// `SLG-1 - SL-1 - Corridor - (1)(2)`, handle `12F3`): the section's
/// record goes with its grade-break labeling — every
/// `AECC_SECTION_GRADEBREAK_LABEL_GROUP` that names it back (the
/// capture's `14BD`, which names the section and the section view) is
/// removed too, and nobody names the labeling back — and the two
/// records that named the section back are written again without it
/// (the same repairs as [`remove_section`]'s: the sample line's slot,
/// the section view's whole per-section entry). Every record qualifies
/// by a bit-for-bit re-encode before anything moves (all-or-nothing).
/// No object is removed (the capture's object census stays 4240). The
/// same TWO named differences as the section's stay, pinned by the
/// proof test (`tests/rt_section_corridor_delete_cap.rs`): the section
/// view's graph payload re-pack, and the catalog def node's app-only
/// rewrite.
///
/// Refused, by name: a `section` that is not a civil record; a record
/// of another class; a labeling that names the section back of another
/// class; a record (the section's, a labeling's, a naming survivor's)
/// that is not one this crate re-encodes bit for bit — nothing is
/// removed or written until every record qualifies (all-or-nothing).
pub fn remove_section_corridor(doc: &mut CadDocument, section: Handle) -> Result<(), DxfError> {
    let erased = section.value();
    qualify_civil_removal(doc, section, "AECC_SECTION_CORRIDOR", "corridor section")?;
    let labelings: Vec<Handle> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a)
                    if a.dxf_name == SECTION_GRADEBREAK_LABELING
                        && a.typed_handles().iter().any(|(r, _)| *r == erased) =>
                {
                    Some(x.common.handle)
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    for labeling in &labelings {
        qualify_civil_removal(
            doc,
            *labeling,
            SECTION_GRADEBREAK_LABELING,
            "the corridor section's grade-break labeling",
        )?;
    }
    let mut removed = vec![erased];
    removed.extend(labelings.iter().map(|h| h.value()));
    let repairs = section_repairs(doc, &removed)?;
    if doc.remove_entity(section).is_none() {
        return Err(invalid("the corridor section was not found"));
    }
    for labeling in &labelings {
        if doc.remove_entity(*labeling).is_none() {
            return Err(invalid(
                "the corridor section's grade-break labeling was not found",
            ));
        }
    }
    write_section_repairs(doc, repairs);
    Ok(())
}

/// The line labeling class a sample line's per-line entries hang from
/// (one `line, group` slot pair per line).
const SAMPLE_LINE_LABELING: &str = "AECC_SAMPLELINE_LABELING";

/// The classes that go with a deleted sample line (the entdel capture's
/// d12sampleline census: the line's three sections, its corridor
/// section, its section view and the two labelings hanging off the view
/// and the corridor section; none survives its naming).
const SAMPLE_LINE_CASCADE: [&str; 5] = [
    "AECC_SECTION",
    "AECC_SECTION_CORRIDOR",
    "AECC_GRAPH_SECTION_VIEW",
    "AECC_SECTIONDATABAND_LABELGROUP",
    SECTION_GRADEBREAK_LABELING,
];

/// The classes that go with a deleted sample line group (the entdel
/// capture's d12samplelinegroup census: the group's lines, the lines'
/// labeling, and the sections and corridor sections sampled by the
/// lines; none survives its naming).
const SAMPLE_LINE_GROUP_CASCADE: [&str; 4] = [
    "AECC_SAMPLE_LINE",
    SAMPLE_LINE_LABELING,
    "AECC_SECTION",
    "AECC_SECTION_CORRIDOR",
];

/// The naming cascade of a civil delete: the entities of `classes` that
/// name `seed` back in their reference streams or reactors, plus,
/// transitively, the entities of `classes` that name any of them back
/// (the capture's closure: the labelings name the section view and the
/// corridor section the line's naming pulls in). Returns the members'
/// handles with their classes for the per-record qualification.
fn naming_cascade(doc: &CadDocument, seed: u64, classes: &[&str], what: &str) -> Result<Vec<(u64, String)>, DxfError> {
    let mut removed = vec![seed];
    loop {
        let mut grew = false;
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            let handle = x.common.handle.value();
            if removed.contains(&handle) || !classes.contains(&a.dxf_name.as_str()) {
                continue;
            }
            let names = a.typed_handles().iter().any(|(r, _)| removed.contains(r))
                || x.common.reactors.iter().any(|r| removed.contains(&r.value()));
            if names {
                removed.push(handle);
                grew = true;
            }
        }
        if !grew {
            break;
        }
    }
    removed
        .into_iter()
        .skip(1)
        .map(|handle| match doc.get_entity(Handle::new(handle)) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => Ok((handle, a.dxf_name.clone())),
                _ => Err(invalid(&format!("a record of the {what}'s cascade is not a civil record"))),
            },
            Some(_) => Err(invalid(&format!("a record of the {what}'s cascade is not a civil record"))),
            None => Err(invalid(&format!("a record of the {what}'s cascade was not found"))),
        })
        .collect()
}

/// The records that name any handle in `removed` back, and their
/// repairs in the application's own per-holder style: a naming sample
/// line group drops the removed line's slot from its reference stream,
/// and a naming line labeling drops the line's whole entry — its slot
/// and the group slot after it (the capture's `12EC`, 111 slots to 110,
/// and `12EE`, 186 to 184). A dropped reactor entry goes with the rest.
/// A naming record of any other class is refused by name. Every record
/// qualifies by a bit-for-bit re-encode before anything is written
/// (all-or-nothing).
fn sample_line_repairs(doc: &CadDocument, removed: &[u64]) -> Result<SectionRepairs, DxfError> {
    let mut survivors: Vec<(Handle, EntityCommon, ToolsetEntity)> = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if removed.contains(&x.common.handle.value()) {
            continue;
        }
        let names = a.typed_handles().iter().any(|(r, _)| removed.contains(r))
            || x.common.reactors.iter().any(|r| removed.contains(&r.value()));
        if !names {
            continue;
        }
        if a.dxf_name != "AECC_SAMPLE_LINE_GROUP" && a.dxf_name != SAMPLE_LINE_LABELING {
            return Err(invalid(&format!(
                "a record of {} names the sample line's family back",
                a.dxf_name
            )));
        }
        survivors.push((x.common.handle, x.common.clone(), a.clone()));
    }
    let mut repairs = Vec::new();
    for (handle, mut common, data) in survivors {
        let entries = data.dxf_name == SAMPLE_LINE_LABELING;
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw0, _) = writer.encode_aec_entity_with_references(&common, &data, |_| {})?;
        if !same_record_bits(&raw0, data.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
            return Err(invalid(
                "a record that names the sample line's family back does not re-encode bit for bit",
            ));
        }
        common.reactors.retain(|r| !removed.contains(&r.value()));
        let (raw, bits) = writer.encode_aec_entity_with_references(&common, &data, |refs| {
            let mut kept = Vec::new();
            let mut skip_next = false;
            for r in refs.iter() {
                if skip_next {
                    // The labeling's per-line entry: the group slot after
                    // the removed line's slot goes with it.
                    skip_next = false;
                    continue;
                }
                if removed.contains(&r.handle.value()) {
                    skip_next = entries;
                    continue;
                }
                kept.push(*r);
            }
            *refs = kept;
        })?;
        repairs.push((handle, common, data, raw, bits));
    }
    Ok(repairs)
}

/// Removes the sample line `line` the way the application's own deletion
/// does (the entdel capture's d12sampleline pair,
/// `ENTDEL_d12sampleline_1.dwg` → `ENTDEL_d12sampleline_2.dwg`, the
/// deletion of the line `SL-01`, handle `12EF`): the line's record goes,
/// and with it the naming closure — the three sections, the corridor
/// section and the section view that name the line back, and the two
/// labelings that name the view and the corridor section (the capture's
/// eight records: sections 273→270, the view 53→52, corridor sections
/// 91→90 and each labeling 53→52). The surviving records that named a
/// deleted handle back are written again in the application's own
/// per-holder style: the owning group drops the line's slot (twelve
/// slots to eleven, `12EC`) and the line's labeling drops the line's
/// whole entry — its slot and the group slot after it (186 slots to 184,
/// `12EE`). Nobody names a deleted handle back afterwards and no object
/// ever did (the object census stays). Every record qualifies by a
/// bit-for-bit re-encode before anything moves (all-or-nothing).
///
/// THREE named differences stay, each pinned by the proof test
/// (`tests/rt_sample_line_delete_cap.rs`):
/// 1. the application's rewrite of the group splices the packed handle
///    region in place (its counts patched, 1247 bytes staying 1247);
///    the crate's re-encode re-packs the region, so the rebuilt record
///    differs from the application's in 63 bytes from byte 24 through
///    byte 401 (the parsed records agree — twelve slots to eleven);
/// 2. the application's rewrite of the labeling also rewrites its body
///    payload with the line's entry (2660 → 2636 bytes where the
///    crate's re-encode lands at 2654; the parsed records agree — the
///    entry gone);
/// 3. the application's root settings node `B8` drops the line's entry
///    (12408 → 12365 bytes) — an AECC *object* repair the crate's
///    object writer has no reference-edit re-encode for, so the rebuilt
///    drawing keeps the before bytes (the node still names the deleted
///    line back).
///
/// Refused, by name: a `line` that is not a civil record; a record of
/// another class; a cascade member outside the cascade classes; a
/// naming record of any other class (the capture knows the group and
/// the labeling alone); a record (the line's, a cascade member's, a
/// naming survivor's) that is not one this crate re-encodes bit for bit
/// — nothing is removed or written until every record qualifies
/// (all-or-nothing).
pub fn remove_sample_line(doc: &mut CadDocument, line: Handle) -> Result<(), DxfError> {
    let erased = line.value();
    qualify_civil_removal(doc, line, "AECC_SAMPLE_LINE", "sample line")?;
    let cascade = naming_cascade(doc, erased, &SAMPLE_LINE_CASCADE, "sample line")?;
    for (handle, class) in &cascade {
        qualify_civil_removal(doc, Handle::new(*handle), class, "a record of the sample line's cascade")?;
    }
    let mut removed = vec![erased];
    removed.extend(cascade.iter().map(|(h, _)| *h));
    let repairs = sample_line_repairs(doc, &removed)?;
    if doc.remove_entity(line).is_none() {
        return Err(invalid("the sample line was not found"));
    }
    for (handle, _) in &cascade {
        if doc.remove_entity(Handle::new(*handle)).is_none() {
            return Err(invalid("a record of the sample line's cascade was not found"));
        }
    }
    write_section_repairs(doc, repairs);
    Ok(())
}

/// Removes the sample line group `group` the way the application's own
/// deletion does (the entdel capture's d12samplelinegroup pair,
/// `ENTDEL_d12samplelinegroup_1.dwg` → `ENTDEL_d12samplelinegroup_2.dwg`,
/// the deletion of the group `SLG-1`, handle `1389`): the group's record
/// goes, and with it the naming closure — the group's 32 lines and the
/// lines' labeling that name it back, and the 64 sections and 32
/// corridor sections the lines' naming pulls in (the capture's 130
/// records: lines 164→132, sections 460→396, corridor sections 164→132,
/// labelings 2→1; the section views stay, the drawing's belong to the
/// other group's lines). No surviving record names a deleted handle
/// back (the other group's and labeling's entries name their own
/// family), no entity record moves beyond the cascade, and no object is
/// removed (the object census stays). Every record qualifies by a
/// bit-for-bit re-encode before anything moves (all-or-nothing).
///
/// ONE named difference stays, pinned by the proof test
/// (`tests/rt_sample_line_group_delete_cap.rs`): the application's root
/// settings node `B8` drops the group's entry (13015 → 12297 bytes) —
/// an AECC *object* repair the crate's object writer has no
/// reference-edit re-encode for, so the rebuilt drawing keeps the
/// before bytes (the node still names the deleted group back).
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class; a cascade member outside the cascade classes; a
/// naming record of any other class; a record (the group's, a cascade
/// member's) that is not one this crate re-encodes bit for bit —
/// nothing is removed or written until every record qualifies
/// (all-or-nothing).
pub fn remove_sample_line_group(doc: &mut CadDocument, group: Handle) -> Result<(), DxfError> {
    let erased = group.value();
    qualify_civil_removal(doc, group, "AECC_SAMPLE_LINE_GROUP", "sample line group")?;
    let cascade = naming_cascade(doc, erased, &SAMPLE_LINE_GROUP_CASCADE, "sample line group")?;
    for (handle, class) in &cascade {
        qualify_civil_removal(doc, Handle::new(*handle), class, "a record of the sample line group's cascade")?;
    }
    let mut removed = vec![erased];
    removed.extend(cascade.iter().map(|(h, _)| *h));
    let repairs = sample_line_repairs(doc, &removed)?;
    if doc.remove_entity(group).is_none() {
        return Err(invalid("the sample line group was not found"));
    }
    for (handle, _) in &cascade {
        if doc.remove_entity(Handle::new(*handle)).is_none() {
            return Err(invalid("a record of the sample line group's cascade was not found"));
        }
    }
    write_section_repairs(doc, repairs);
    Ok(())
}

/// Writes the group's record again with one text more than the create
/// form keeps, so [`read_group`] refuses it and the update writer treats
/// it as the application's save form.
#[cfg(test)]
fn application_form_group(doc: &mut CadDocument, g: Handle) {
    let group = read_group(doc, g).unwrap();
    assert!(group.sources.is_empty() && group.plots.is_empty());
    let mut refs = vec![soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0), hard_pointer(group.alignment), hard_pointer(0)];
    refs.extend(group.lines.iter().map(|&l| soft_pointer(l)));
    refs.extend([soft_pointer(0), soft_pointer(0), soft_pointer(0), hard_pointer(group.line_style), hard_pointer(group.label_style)]);
    let mut strings = vec!["AeccImpSampleLineGroup".to_string(), String::new(), group.name.clone(), String::new()];
    strings.push("saved".to_string());
    let common = group.common;
    put_entity(
        doc,
        "AECC_SAMPLE_LINE_GROUP",
        common,
        |w| {
            head(w, WORD_GROUP);
            bits(w, "0101");
            bits(w, "00000001");
            for v in [STAMP, 2, 0, 0] {
                w.write_bit_long(v);
            }
            bits(w, GROUP_HEAD);
            w.write_bit_long(2);
            w.write_bit_long(0);
            bits(w, &GROUP_TAIL[..2]);
            w.write_bit_long(0);
            bits(w, &GROUP_TAIL[4..]);
        },
        Body { refs, strings },
    )
    .unwrap();
}

/// Writes `h`'s sample line record in the application's save form (the
/// tests'): the head without the class word, a carried 281-bit prefix
/// whose first word is the application's line word, then the station, the
/// sides, the counts and `tail`, with the record's references and texts.
#[cfg(test)]
fn app_form_line(doc: &mut CadDocument, h: Handle, station: f64, left: &[(f64, f64)], right: &[(f64, f64)], tail: &str) {
    use std::fmt::Write as _;
    let l = read_line(doc, h).unwrap();
    let mut prefix = String::from("00");
    for b in 0x4000_813Du32.to_le_bytes() {
        write!(prefix, "{b:08b}").unwrap();
    }
    prefix.push_str(&"0100110101".repeat(24));
    prefix.push_str("0100110");
    assert_eq!(prefix.len(), APP_PREFIX_BITS);
    let sides = [left.to_vec(), right.to_vec()];
    let mut refs = vec![soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0), hard_pointer(0)];
    refs.extend(sides.iter().flatten().map(|_| soft_pointer(0)));
    refs.extend([hard_pointer(l.style), hard_pointer(l.group)]);
    refs.extend(l.sections.iter().chain(&l.views).map(|&v| soft_pointer(v)));
    let strings = ["AeccImpSampleLine", "", l.name.as_str(), ""].iter().map(|s| s.to_string()).collect();
    let sections = l.sections.len();
    let views = l.views.len();
    put_entity(
        doc,
        "AECC_SAMPLE_LINE",
        l.common.clone(),
        |w| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                w.write_bit_long(v);
            }
            bits(w, &prefix);
            w.write_bit_double(station);
            for side in &sides {
                w.write_bit_long(side.len() as i32);
                for (offset, delta) in side {
                    w.write_bit_double(0.0);
                    w.write_bit_double(*offset);
                    w.write_bit_double(*delta);
                }
            }
            w.write_bit_long(sections as i32);
            w.write_bit_long(views as i32);
            bits(w, tail);
        },
        Body { refs, strings },
    )
    .unwrap();
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2};

    #[test]
    fn groups_keep_their_lines_by_station() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        // A new drawing has the default label styles.
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        add_sample_line(&mut doc, g, "X", 150.0, 5.0, 5.0, None).unwrap_err();
        add_sample_line(&mut doc, g, "X", 50.0, -5.0, 5.0, None).unwrap_err();
        let a = add_sample_line(&mut doc, g, "SL1", 50.0, 10.0, 10.0, None).unwrap();
        let b = add_sample_line(&mut doc, g, "SL2", 80.0, 20.0, 15.0, None).unwrap();
        let c = add_sample_line(&mut doc, g, "SL3", 20.0, 7.0, 5.0, None).unwrap();
        let path = std::env::temp_dir().join(format!("civil-sample-lines-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let group = read_group(&back, g).unwrap();
        assert_eq!(group.lines, vec![c.value(), a.value(), b.value()]);
        let label = super::super::labels::default_label_style(&back, super::super::labels::SAMPLE_LINE_LABELS).unwrap();
        assert_eq!(group.label_style, label);
        assert_eq!(object(&back, Handle::new(label)).unwrap().decode().strings.last().map(String::as_str), Some("AeccDbSampleLine"));
        assert_eq!(station(&back, b.value()), Some(80.0));
        // The public reader takes the layout the codec writes too.
        assert_eq!([a, b, c].map(|h| arch(&back, h).unwrap().sample_line_station()), [Some(50.0), Some(80.0), Some(20.0)]);
        assert_eq!(arch(&back, a).unwrap().decode().strings[2], "SL1");
        // The alignment lists the group after its own references.
        assert_eq!(arch(&back, al).unwrap().typed_handles().last().map(|r| r.0), Some(g.value()));
        let style = default_style_of(&back, KEY_SAMPLE_LINE_STYLES).unwrap();
        assert_eq!(group.line_style, style);
    }

    #[test]
    fn lines_run_through_their_vertices() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        // Both vertices on one side: at the nearest vertex's station.
        add_sample_line_through(&mut doc, g, "X", 40.0, &[(45.0, 5.0), (55.0, 15.0)], None).unwrap_err();
        let one = add_sample_line_through(&mut doc, g, "SL0", 45.0, &[(45.0, 5.0), (55.0, 15.0)], None).unwrap();
        assert_eq!(read_line(&doc, one).unwrap().sides, [vec![], vec![(5.0, 0.0), (15.0, 10.0)]]);
        let line = add_sample_line_through(&mut doc, g, "SL1", 40.0, &[(38.0, -12.0), (40.0, -4.0), (42.0, 6.0), (41.0, 14.0)], None).unwrap();
        let l = read_line(&doc, line).unwrap();
        assert_eq!(l.sides, [vec![(-4.0, 0.0), (-12.0, -2.0)], vec![(6.0, 2.0), (14.0, 1.0)]]);
        // One soft 0 per vertex before the style.
        assert_eq!(arch(&doc, line).unwrap().typed_handles().len(), 3 + 4 + 2);
    }

    #[test]
    fn sections_join_their_lines_and_group() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let a = add_sample_line(&mut doc, g, "SL1", 50.0, 10.0, 10.0, None).unwrap();
        let b = add_sample_line(&mut doc, g, "SL2", 20.0, 5.0, 5.0, None).unwrap();
        let p = |x: f64, y: f64| crate::types::Vector3::new(x, y, 10.0 + x / 10.0);
        let surface = crate::classes::aec::civil::add_tin_surface(&mut doc, "S1", &[p(-10.0, -40.0), p(110.0, -40.0), p(110.0, 40.0), p(-10.0, 40.0)], None).unwrap();
        add_sections(&mut doc, g, al).unwrap_err();
        let made = add_sections(&mut doc, g, surface).unwrap();
        add_sections(&mut doc, g, surface).unwrap_err();
        let path = std::env::temp_dir().join(format!("civil-sections-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let group = read_group(&back, g).unwrap();
        assert_eq!(group.lines, vec![b.value(), a.value()]);
        // The drawing gets the default section style.
        let section_style = Handle::new(default_style_of(&back, KEY_SECTION_STYLES).unwrap());
        assert_eq!(object(&back, section_style).unwrap().dxf_name, "AECC_SECTION_STYLE");
        assert_eq!(group.sources, vec![(section_style.value(), surface.value())]);
        // Sections follow the group's line order: SL2 (station 20), SL1.
        assert_eq!(read_line(&back, b).unwrap().sections, vec![made[0].value()]);
        assert_eq!(read_line(&back, a).unwrap().sections, vec![made[1].value()]);
        let s = arch(&back, made[1]).unwrap();
        assert_eq!(s.decode().strings[2], "SLG1 - SL1 - S1(1)");
        assert_eq!(s.typed_handles().iter().map(|r| r.0).collect::<Vec<_>>(), vec![0, 0, section_style.value(), a.value(), surface.value()]);
        // A group that samples a source takes no more lines.
        add_sample_line(&mut doc, g, "SL3", 70.0, 5.0, 5.0, None).unwrap_err();
    }

    #[test]
    fn the_last_line_stands_at_the_arcs_length() {
        // Sections-Project-Objects SL19: the group's last line stands at
        // the alignment's arc length; the chord sum is shorter and the
        // station check refused it as off the alignment.
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment_with_curves(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0), v(200.0, 60.0)], &[crate::classes::aec::civil::VertexCurve::Arc(80.0)], None).unwrap();
        let a = arch(&doc, al).unwrap();
        let arc = |c: f64, k: f64| if k.abs() < 1e-12 { c } else { 2.0 / k.abs() * (c * k.abs() / 2.0).min(1.0).asin() };
        let len: f64 = a.alignment_pieces_with_curvature().iter().map(|(_, k, p)| p.windows(2).map(|w| arc(w[0].distance(&w[1]), *k)).sum::<f64>()).sum();
        let chord: f64 = a.alignment_pieces().iter().map(|(_, p)| p.windows(2).map(|w| w[0].distance(&w[1])).sum::<f64>()).sum();
        assert!(len - chord > 1e-6);
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        // A line at the arc length stands (the chord sum refused it).
        add_sample_line(&mut doc, g, "SL1", len, 5.0, 5.0, None).unwrap();
        add_sample_line(&mut doc, g, "SL2", len + 1.0, 5.0, 5.0, None).unwrap_err();
    }

    #[test]
    fn stations_move_and_the_group_keeps_station_order() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(
            &mut doc,
            "AL1",
            &[v(0.0, 0.0), v(100.0, 0.0)],
            None,
        )
        .unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let a = add_sample_line(&mut doc, g, "SL1", 50.0, 10.0, 10.0, None).unwrap();
        let b = add_sample_line(&mut doc, g, "SL2", 80.0, 20.0, 15.0, None).unwrap();
        let c = add_sample_line(&mut doc, g, "SL3", 20.0, 7.0, 5.0, None).unwrap();
        let upd = |line: Handle, station: f64| {
            [SampleLineUpdate {
                line,
                station: Some(station),
                swath: None,
            }]
        };
        // The line must be one of the group's.
        assert!(set_sample_line_stations(&mut doc, g, &upd(al, 40.0)).is_err());
        // The station is off the alignment, or not a number.
        assert!(set_sample_line_stations(&mut doc, g, &upd(a, 150.0)).is_err());
        assert!(set_sample_line_stations(&mut doc, g, &upd(a, f64::NAN)).is_err());
        // The same line twice is refused.
        let mut twice = upd(a, 40.0).to_vec();
        twice.push(upd(a, 41.0)[0]);
        assert!(set_sample_line_stations(&mut doc, g, &twice).is_err());
        // The move across a neighbour re-sorts the group's references.
        set_sample_line_stations(&mut doc, g, &upd(b, 30.0)).unwrap();
        let l = read_line(&doc, b).unwrap();
        assert_eq!(l.station, 30.0);
        assert_eq!(l.sides, [vec![(-20.0, 0.0)], vec![(15.0, 0.0)]]);
        assert_eq!(
            read_group(&doc, g).unwrap().lines,
            vec![c.value(), b.value(), a.value()]
        );
        // The move to the far end.
        set_sample_line_stations(&mut doc, g, &upd(b, 95.0)).unwrap();
        assert_eq!(
            read_group(&doc, g).unwrap().lines,
            vec![c.value(), a.value(), b.value()]
        );
    }

    #[test]
    fn swath_edits_move_the_side_offsets() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(
            &mut doc,
            "AL1",
            &[v(0.0, 0.0), v(100.0, 0.0)],
            None,
        )
        .unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let a = add_sample_line(&mut doc, g, "SL1", 50.0, 10.0, 15.0, None).unwrap();
        let upd = |swath: Option<(f64, f64)>| {
            [SampleLineUpdate {
                line: a,
                station: None,
                swath,
            }]
        };
        // Negative, both zero, not finite.
        assert!(set_sample_line_stations(&mut doc, g, &upd(Some((-5.0, 5.0)))).is_err());
        assert!(set_sample_line_stations(&mut doc, g, &upd(Some((0.0, 0.0)))).is_err());
        assert!(set_sample_line_stations(&mut doc, g, &upd(Some((f64::NAN, 5.0)))).is_err());
        set_sample_line_stations(&mut doc, g, &upd(Some((25.0, 5.0)))).unwrap();
        let l = read_line(&doc, a).unwrap();
        assert_eq!(l.station, 50.0);
        assert_eq!(l.sides, [vec![(-25.0, 0.0)], vec![(5.0, 0.0)]]);
    }

    #[test]
    fn a_zero_change_update_rewrites_the_records_bit_for_bit() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(
            &mut doc,
            "AL1",
            &[v(0.0, 0.0), v(100.0, 0.0)],
            None,
        )
        .unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let a = add_sample_line(&mut doc, g, "SL1", 20.0, 10.0, 10.0, None).unwrap();
        let b = add_sample_line(&mut doc, g, "SL2", 80.0, 20.0, 15.0, None).unwrap();
        let path =
            std::env::temp_dir().join(format!("civil-slstat-zero-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let raw =
            |doc: &CadDocument, h: Handle| arch(doc, h).unwrap().raw_dwg_data.clone().unwrap();
        let before = [g, a, b].map(|h| raw(&back, h));
        let updates = [
            SampleLineUpdate {
                line: a,
                station: Some(20.0),
                swath: Some((10.0, 10.0)),
            },
            SampleLineUpdate {
                line: b,
                station: None,
                swath: None,
            },
        ];
        set_sample_line_stations(&mut back, g, &updates).unwrap();
        assert_eq!([g, a, b].map(|h| raw(&back, h)), before);
        // And again on the rewritten records (idempotence twice over).
        set_sample_line_stations(&mut back, g, &updates).unwrap();
        assert_eq!([g, a, b].map(|h| raw(&back, h)), before);
    }

    #[test]
    fn a_station_and_width_edit_roundtrips() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment_with_curves(
            &mut doc,
            "AL1",
            &[v(0.0, 0.0), v(100.0, 0.0), v(200.0, 60.0)],
            &[crate::classes::aec::civil::VertexCurve::Arc(80.0)],
            None,
        )
        .unwrap();
        let a = arch(&doc, al).unwrap();
        let arc = |c: f64, k: f64| {
            if k.abs() < 1e-12 {
                c
            } else {
                2.0 / k.abs() * (c * k.abs() / 2.0).min(1.0).asin()
            }
        };
        let len: f64 = a
            .alignment_pieces_with_curvature()
            .iter()
            .map(|(_, k, p)| {
                p.windows(2)
                    .map(|w| arc(w[0].distance(&w[1]), *k))
                    .sum::<f64>()
            })
            .sum();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let s1 = add_sample_line(&mut doc, g, "SL1", 0.0, 10.0, 10.0, None).unwrap();
        // The arc-aware bound holds for the update too.
        assert!(set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate {
                line: s1,
                station: Some(len + 1.0),
                swath: None
            }]
        )
        .is_err());
        set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate {
                line: s1,
                station: Some(len),
                swath: Some((25.0, 12.0)),
            }],
        )
        .unwrap();
        let path =
            std::env::temp_dir().join(format!("civil-slstat-edit-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let l = read_line(&back, s1).unwrap();
        assert_eq!(l.station, len);
        assert_eq!(l.sides, [vec![(-25.0, 0.0)], vec![(12.0, 0.0)]]);
        assert_eq!(read_group(&back, g).unwrap().lines, vec![s1.value()]);
    }

    #[test]
    fn one_sided_and_through_lines_take_the_named_refusals_and_sections_stay() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(
            &mut doc,
            "AL1",
            &[v(0.0, 0.0), v(100.0, 0.0)],
            None,
        )
        .unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let one =
            add_sample_line_through(&mut doc, g, "SL0", 45.0, &[(45.0, 5.0), (55.0, 15.0)], None)
                .unwrap();
        // A one-sided line stands at its nearest vertex's station: its
        // station is not a separate edit, and it has no swath on its
        // empty side.
        assert!(set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate {
                line: one,
                station: Some(50.0),
                swath: None
            }]
        )
        .is_err());
        assert!(set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate {
                line: one,
                station: None,
                swath: Some((5.0, 5.0))
            }]
        )
        .is_err());
        let thru = add_sample_line_through(
            &mut doc,
            g,
            "SL1",
            40.0,
            &[(38.0, -12.0), (40.0, -4.0), (42.0, 6.0), (41.0, 14.0)],
            None,
        )
        .unwrap();
        // A through-line's widths follow its vertices.
        assert!(set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate {
                line: thru,
                station: None,
                swath: Some((5.0, 5.0))
            }]
        )
        .is_err());
        // Its station moves; the vertices' station deltas are kept.
        set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate {
                line: thru,
                station: Some(42.0),
                swath: None,
            }],
        )
        .unwrap();
        let l = read_line(&doc, thru).unwrap();
        assert_eq!(l.station, 42.0);
        assert_eq!(
            l.sides,
            [
                vec![(-4.0, 0.0), (-12.0, -2.0)],
                vec![(6.0, 2.0), (14.0, 1.0)]
            ]
        );
        // A group that samples a source: its lines move, its sections
        // keep their records (the re-sampling is the application's).
        let p = |x: f64, y: f64| crate::types::Vector3::new(x, y, 10.0 + x / 10.0);
        let surface = crate::classes::aec::civil::add_tin_surface(
            &mut doc,
            "S1",
            &[
                p(-10.0, -40.0),
                p(110.0, -40.0),
                p(110.0, 40.0),
                p(-10.0, 40.0),
            ],
            None,
        )
        .unwrap();
        let g2 = add_sample_line_group(&mut doc, al, "SLG2", None).unwrap();
        let s1 = add_sample_line(&mut doc, g2, "SL1", 30.0, 10.0, 10.0, None).unwrap();
        let s2 = add_sample_line(&mut doc, g2, "SL2", 60.0, 10.0, 10.0, None).unwrap();
        let sections = add_sections(&mut doc, g2, surface).unwrap();
        let before = sections
            .iter()
            .map(|&h| arch(&doc, h).unwrap().raw_dwg_data.clone().unwrap())
            .collect::<Vec<_>>();
        set_sample_line_stations(
            &mut doc,
            g2,
            &[SampleLineUpdate {
                line: s1,
                station: Some(70.0),
                swath: None,
            }],
        )
        .unwrap();
        assert_eq!(
            read_group(&doc, g2).unwrap().lines,
            vec![s2.value(), s1.value()]
        );
        assert_eq!(
            sections
                .iter()
                .map(|&h| arch(&doc, h).unwrap().raw_dwg_data.clone().unwrap())
                .collect::<Vec<_>>(),
            before
        );
    }

    /// A group the application saved (here: the group's record with one
    /// text more than the create form keeps, so [`read_group`] refuses
    /// it) is never written: a station move within the line's neighbours
    /// updates the line alone, and a move across them is the named
    /// refusal that leaves every record as it was.
    #[test]
    fn an_application_saved_group_is_never_written() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(
            &mut doc,
            "AL1",
            &[v(0.0, 0.0), v(100.0, 0.0)],
            None,
        )
        .unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let a = add_sample_line(&mut doc, g, "SL1", 20.0, 10.0, 10.0, None).unwrap();
        let b = add_sample_line(&mut doc, g, "SL2", 80.0, 10.0, 10.0, None).unwrap();
        application_form_group(&mut doc, g);
        assert!(read_group(&doc, g).is_none());
        assert_eq!(
            application_group(&doc, g).unwrap(),
            (al.value(), vec![a.value(), b.value()])
        );
        let raw = |doc: &CadDocument, h: Handle| arch(doc, h).unwrap().raw_dwg_data.clone().unwrap();
        let before: Vec<_> = [g, a, b].map(|h| raw(&doc, h)).to_vec();
        // The move within the neighbours: the line alone is written.
        set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate { line: a, station: Some(50.0), swath: None }],
        )
        .unwrap();
        assert_eq!(station(&doc, a.value()), Some(50.0));
        assert_eq!(raw(&doc, g), before[0], "the group's record must stay");
        assert_eq!(raw(&doc, b), before[2], "the other line's record must stay");
        assert_ne!(raw(&doc, a), before[1]);
        // The move across the neighbours: the named refusal, nothing
        // written.
        let before: Vec<_> = [g, a, b].map(|h| raw(&doc, h)).to_vec();
        let err = set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate { line: a, station: Some(90.0), swath: None }],
        )
        .expect_err("a move across the neighbours must refuse");
        assert!(
            err.to_string().contains("the application's save form of the group"),
            "the refusal names the group's save form: {err}"
        );
        assert_eq!(before, [g, a, b].map(|h| raw(&doc, h)).to_vec());
        // A zero-change update touches nothing either.
        set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate { line: a, station: Some(50.0), swath: None }],
        )
        .unwrap();
        assert_eq!(before, [g, a, b].map(|h| raw(&doc, h)).to_vec());
    }

    /// The maintainer's all-or-nothing rule: an update whose LAST line is
    /// refused writes nothing — the earlier lines' and the group's
    /// records stay exactly as they were.
    #[test]
    fn a_refusal_of_the_last_line_leaves_every_record_as_it_was() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(
            &mut doc,
            "AL1",
            &[v(0.0, 0.0), v(100.0, 0.0)],
            None,
        )
        .unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let a = add_sample_line(&mut doc, g, "SL1", 20.0, 10.0, 10.0, None).unwrap();
        let b = add_sample_line(&mut doc, g, "SL2", 50.0, 10.0, 10.0, None).unwrap();
        let c = add_sample_line(&mut doc, g, "SL3", 80.0, 10.0, 10.0, None).unwrap();
        let raw = |doc: &CadDocument, h: Handle| arch(doc, h).unwrap().raw_dwg_data.clone().unwrap();
        let before: Vec<_> = [g, a, b, c].map(|h| raw(&doc, h)).to_vec();
        let upd = |line: Handle, s: f64| {
            SampleLineUpdate {
                line,
                station: Some(s),
                swath: None,
            }
        };
        // The last line's station is off the alignment; the first two
        // would have been written by now under a write-as-you-qualify
        // order.
        let err = set_sample_line_stations(&mut doc, g, &[upd(a, 40.0), upd(b, 45.0), upd(c, 150.0)])
            .expect_err("the last line must refuse");
        assert!(err.to_string().contains("off the alignment"), "{err}");
        assert_eq!(before, [g, a, b, c].map(|h| raw(&doc, h)).to_vec());
        // The same with a not-a-number station.
        let err = set_sample_line_stations(&mut doc, g, &[upd(a, 40.0), upd(b, 45.0), upd(c, f64::NAN)])
            .expect_err("the last line must refuse");
        assert!(err.to_string().contains("not a finite number"), "{err}");
        assert_eq!(before, [g, a, b, c].map(|h| raw(&doc, h)).to_vec());
    }

    /// The corpus sample lines (the AutoCAD 2027 Civil Tutorials
    /// Drawings, env-gated behind `SLSTAT_CORPUS_DIR`; no corpus byte
    /// ships in the tree): all 893 are the application's save form, all
    /// decode through the reader and re-encode bit for bit, every group
    /// is the application's save form too (the create-form reader
    /// refuses it) and keeps its lines in station order, a zero-change
    /// update over a group leaves every record untouched, a station move
    /// within the line's neighbours updates the line alone (the group's
    /// records are not written), and a move across the neighbours is the
    /// named refusal and leaves everything as it was. The decode census
    /// (one vertex per side, deltas 0, the group's width) is the earlier
    /// one, unchanged.
    #[test]
    fn the_corpus_save_form_decodes_reencodes_and_updates_in_place() {
        let Some(dir) = std::env::var_os("SLSTAT_CORPUS_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let (mut records, mut moved, mut reorder_refused) = (0usize, 0usize, 0usize);
        for name in [
            "Earthworks-1.dwg",
            "Earthworks-2.dwg",
            "Mass Haul-1.dwg",
            "Mass Haul-2.dwg",
            "Plan Production-Section Sheets-Create.dwg",
            "Sections-Data-Band.dwg",
            "Sections-Grade-Label.dwg",
            "Sections-Project-Objects.dwg",
            "Sections-Views-Create.dwg",
        ] {
            let doc = DwgReader::from_file(dir.join(name))
                .unwrap()
                .read()
                .unwrap();
            // The groups of the drawing: the application's save form.
            let mut groups = Vec::new();
            for e in doc.entities() {
                let EntityType::Extended(x) = e else {
                    continue;
                };
                let ExtendedEntityData::Civil(a) = &x.data else {
                    continue;
                };
                if a.dxf_name != "AECC_SAMPLE_LINE_GROUP" {
                    continue;
                }
                let h = x.common.handle;
                assert!(
                    read_group(&doc, h).is_none(),
                    "{name}: the create-form reader must refuse the application's group"
                );
                let (alignment, lines) = application_group(&doc, h)
                    .unwrap_or_else(|| panic!("{name}: the application's group does not decode"));
                assert!(
                    arch(&doc, Handle::new(alignment)).is_some(),
                    "{name}: the group's alignment"
                );
                let stations: Vec<f64> = lines
                    .iter()
                    .map(|&l| {
                        station(&doc, l)
                            .unwrap_or_else(|| panic!("{name}: a line of the group does not decode"))
                    })
                    .collect();
                assert!(
                    stations.windows(2).all(|w| w[0] <= w[1]),
                    "{name}: the group's lines are not in station order"
                );
                groups.push((h, lines));
            }
            assert!(!groups.is_empty(), "{name}: no sample line group");
            let raw =
                |doc: &CadDocument, h: Handle| arch(doc, h).unwrap().raw_dwg_data.clone().unwrap();
            let all = |doc: &CadDocument| -> Vec<(Handle, Vec<u8>)> {
                groups
                    .iter()
                    .flat_map(|(g, ls)| std::iter::once(*g).chain(ls.iter().map(|&l| Handle::new(l))))
                    .map(|h| (h, raw(doc, h)))
                    .collect()
            };
            for e in doc.entities() {
                let EntityType::Extended(x) = e else {
                    continue;
                };
                let ExtendedEntityData::Civil(a) = &x.data else {
                    continue;
                };
                if a.dxf_name != "AECC_SAMPLE_LINE" {
                    continue;
                }
                let v = a
                    .sample_line_vertices()
                    .unwrap_or_else(|| panic!("{name}: a corpus sample line does not decode"));
                assert_eq!(v.left.len() + v.right.len(), 2, "{name}: a corpus line's sides");
                assert_eq!(
                    (v.left[0].1, v.right[0].1),
                    (0.0, 0.0),
                    "{name}: a corpus line's vertex deltas"
                );
                assert!(
                    [30.0, 100.0, 150.0, 300.0].contains(&-v.left[0].0),
                    "{name}: a corpus line's width"
                );
                assert!(
                    v.right[0].0 > 0.0 && v.left[0].0 < 0.0,
                    "{name}: a corpus line's sides' sides"
                );
                // The record re-encodes bit for bit (the qualification:
                // the same body bits, references and texts).
                let l = read_line(&doc, x.common.handle)
                    .unwrap_or_else(|| panic!("{name}: the save form does not decode"));
                assert!(l.app.is_some(), "{name}: the record is not the save form");
                let mut probe = doc.clone();
                write_line(&mut probe, &l).unwrap();
                let snap = |d: &CadDocument, h: Handle| {
                    let a = arch(d, h).unwrap();
                    (
                        body_bits(a).unwrap(),
                        a.typed_handles(),
                        a.decode().strings,
                    )
                };
                assert_eq!(
                    snap(&probe, x.common.handle),
                    snap(&doc, x.common.handle),
                    "{name}: the save form does not re-encode bit for bit"
                );
                records += 1;
            }
            for (group, lines) in &groups {
                // A zero-change update over the application's group: no
                // record changes.
                let mut probe = doc.clone();
                let before = all(&probe);
                let updates: Vec<SampleLineUpdate> = lines
                    .iter()
                    .map(|&l| SampleLineUpdate { line: Handle::new(l), station: None, swath: None })
                    .collect();
                set_sample_line_stations(&mut probe, *group, &updates)
                    .unwrap_or_else(|e| panic!("{name}: a zero-change update refused: {e}"));
                assert_eq!(before, all(&probe), "{name}: a zero-change update changed records");
                // A station move within the line's neighbours updates the
                // line alone; the groups' records are not written.
                let stations: Vec<f64> =
                    lines.iter().map(|&l| station(&doc, l).unwrap()).collect();
                let Some(index) = (0..lines.len().saturating_sub(1))
                    .find(|&i| stations[i + 1] - stations[i] > 2.0)
                else {
                    continue;
                };
                let (line, to) = (Handle::new(lines[index]), stations[index] + 1.0);
                let mut probe = doc.clone();
                set_sample_line_stations(
                    &mut probe,
                    *group,
                    &[SampleLineUpdate { line, station: Some(to), swath: None }],
                )
                .unwrap_or_else(|e| panic!("{name}: an in-place move refused: {e}"));
                assert_eq!(station(&probe, line.value()), Some(to), "{name}: the moved line");
                let after = all(&probe);
                for (h, bytes) in all(&doc) {
                    if h == line {
                        continue;
                    }
                    assert_eq!(
                        after.iter().find(|(g, _)| *g == h).unwrap().1,
                        bytes,
                        "{name}: a record the move must not touch changed"
                    );
                }
                moved += 1;
                // The same move across the next neighbour (to between
                // it and the one after): the named refusal, and no
                // record changes.
                let mut probe = doc.clone();
                let before = all(&probe);
                if index + 2 >= lines.len() {
                    continue;
                }
                let across = (stations[index + 1] + stations[index + 2]) / 2.0;
                let err = set_sample_line_stations(
                    &mut probe,
                    *group,
                    &[SampleLineUpdate {
                        line,
                        station: Some(across),
                        swath: None,
                    }],
                )
                .expect_err("{name}: a move across the neighbours must refuse");
                println!("  {name}: the reorder refusal: {err}");
                assert_eq!(before, all(&probe), "{name}: the refused move changed records");
                reorder_refused += 1;
            }
        }
        assert_eq!(records, 893);
        assert!(moved > 0, "no in-place move checked");
        assert!(reorder_refused > 0, "no reorder refusal checked");
    }

    /// The captured one-edit update (the bridge drill: the application's
    /// own edit of Sections-Project-Objects' SL-05, handle 0x68E8, station
    /// 500 to 512.5, saved by the application; env-gated behind
    /// `SLFORM_EVIDENCE_DIR`, no capture byte ships in the tree): the
    /// writer's edit of the source record equals the application's own
    /// edited record except the save stamp (the word the application
    /// re-seeds per save), every other record of the drawing keeps its
    /// bits (the application's own save refreshes its group records — not
    /// claimed), and the edited record's station word is the typed one.
    #[test]
    fn the_captured_one_edit_update_equals_the_applications_own_record() {
        let Some(dir) = std::env::var_os("SLFORM_EVIDENCE_DIR") else {
            return;
        };
        let dir = std::path::PathBuf::from(dir);
        let mut doc = DwgReader::from_file(dir.join("spo_copy.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let edited = DwgReader::from_file(dir.join("spo_edit.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let (group, line) = (Handle::new(0x65F5), Handle::new(0x68E8));
        assert_eq!(read_line(&doc, line).unwrap().station, 500.0);
        assert_eq!(read_line(&edited, line).unwrap().station, 512.5);
        assert!(application_group(&doc, group).is_some());
        let raw = |doc: &CadDocument, h: Handle| arch(doc, h).unwrap().raw_dwg_data.clone().unwrap();
        let others: Vec<(Handle, Vec<u8>)> = doc
            .entities()
            .filter_map(|e| match e {
                EntityType::Extended(x)
                    if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_SAMPLE_LINE" || a.dxf_name == "AECC_SAMPLE_LINE_GROUP") =>
                {
                    Some(x.common.handle)
                }
                _ => None,
            })
            .map(|h| (h, raw(&doc, h)))
            .collect();
        set_sample_line_stations(
            &mut doc,
            group,
            &[SampleLineUpdate { line, station: Some(512.5), swath: None }],
        )
        .unwrap_or_else(|e| panic!("the captured edit refused: {e}"));
        // Our edited record against the application's: differing bits
        // confined to the save stamp (the body's bits 70 to 85, the word
        // the application re-seeds per save).
        let bits = |d: &CadDocument| {
            let a = arch(d, line).unwrap();
            let (data, start, end) = a.main_stream().unwrap();
            (start..end)
                .map(|i| (data[i / 8] >> (7 - i % 8)) & 1)
                .collect::<Vec<_>>()
        };
        let (ours, theirs) = (bits(&doc), bits(&edited));
        assert_eq!(ours.len(), theirs.len());
        let diffs: Vec<usize> = (0..ours.len()).filter(|&i| ours[i] != theirs[i]).collect();
        assert!(
            diffs.iter().all(|i| (70..86).contains(i)),
            "differing bits outside the save stamp: {diffs:?}"
        );
        assert!(!diffs.is_empty(), "the save stamp is expected to differ");
        // The group and the other 18 lines keep their bits (the writer
        // never writes the application's save form of the group).
        for (h, before) in &others {
            if *h == line {
                continue;
            }
            assert_eq!(raw(&doc, *h), *before, "a record the edit must not touch changed");
        }
        // The typed station is the record's station.
        assert_eq!(read_line(&doc, line).unwrap().station, 512.5);
        // The application's own save refreshed its group records (not
        // claimed here).
        assert_ne!(raw(&edited, group), raw(&doc, group));
    }

    /// An application-form record built by hand in the save-form shape:
    /// it decodes, a zero-change update leaves it untouched, the
    /// captured edit (the station word alone) applies, a width edit
    /// moves the offsets, and a one-sided record is the named refusal.
    #[test]
    fn an_application_save_form_record_roundtrips_and_takes_the_edit() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(
            &mut doc,
            "AL1",
            &[v(0.0, 0.0), v(2000.0, 0.0)],
            None,
        )
        .unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let a = add_sample_line(&mut doc, g, "SL-05", 500.0, 300.0, 300.0, None).unwrap();
        app_form_line(&mut doc, a, 500.0, &[(-300.0, 0.0)], &[(300.0, 0.0)], LINE_TAIL);
        let l = read_line(&doc, a).unwrap();
        assert!(l.app.is_some());
        assert_eq!(l.station, 500.0);
        assert_eq!(l.sides, [vec![(-300.0, 0.0)], vec![(300.0, 0.0)]]);
        let raw = |doc: &CadDocument, h: Handle| arch(doc, h).unwrap().raw_dwg_data.clone().unwrap();
        let before = raw(&doc, a);
        // A zero-change update leaves the record untouched.
        set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate { line: a, station: None, swath: None }],
        )
        .unwrap();
        assert_eq!(raw(&doc, a), before);
        let before = body_bits(arch(&doc, a).unwrap()).unwrap();
        // The captured edit: the station word alone.
        set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate { line: a, station: Some(512.5), swath: None }],
        )
        .unwrap();
        assert_eq!(read_line(&doc, a).unwrap().station, 512.5);
        // The edit changed the station word alone: the carried prefix and
        // everything from the sides on are the record's own bits.
        let body = |doc: &CadDocument| body_bits(arch(doc, a).unwrap()).unwrap();
        let after = body(&doc);
        assert_eq!(after.len(), before.len());
        assert_eq!(&after[..349], &before[..349], "the carried prefix changed");
        assert_eq!(&after[415..], &before[415..], "the sides changed");
        assert_ne!(&after[349..415], &before[349..415], "the station word did not move");
        // A width edit moves the offsets, the deltas stay.
        set_sample_line_stations(
            &mut doc,
            g,
            &[SampleLineUpdate { line: a, station: None, swath: Some((250.0, 320.0)) }],
        )
        .unwrap();
        assert_eq!(
            read_line(&doc, a).unwrap().sides,
            [vec![(-250.0, 0.0)], vec![(320.0, 0.0)]]
        );
        // A one-sided save-form record is not mapped (its closing run is
        // another form).
        let b = add_sample_line(&mut doc, g, "SL-06", 600.0, 300.0, 300.0, None).unwrap();
        app_form_line(&mut doc, b, 600.0, &[], &[(300.0, 0.0)], LINE_TAIL);
        assert!(read_line(&doc, b).is_none());
    }
}
