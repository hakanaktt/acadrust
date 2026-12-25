//! Corridor feature lines.
//!
//! A corridor body stores its feature lines as groups, one per point code
//! used by the baseline:
//!
//! ```text
//! BL  segment count
//! segment count x { BL n, n x { BD station, BD x, BD y, BD z, B } }
//! ```
//!
//! Points are in world coordinates, one record per corridor station. A
//! corridor with several baselines keeps one such run of groups per
//! baseline, after that baseline's region and station records (see
//! [`walk`]).

use super::bits::Bits;
use crate::io::dwg::dwg_stream_readers::merged_reader::DwgMergedReader;
use crate::types::Vector3;
use std::collections::BTreeMap;
use std::ops::Range;

type Groups = Vec<Vec<Vec<(f64, Vector3)>>>;

/// How a region places stations along horizontal curves (region flags
/// 0x1000 and 0x400; a region written before its corridor was ever saved
/// with a setting holds neither and is read as at increment).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum CurveStations {
    #[default]
    AtIncrement,
    ByCurvature,
    Both,
}

/// How a region places stations along offset target curves (target flags
/// 8 and 16).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TargetCurveStations {
    #[default]
    None,
    AtIncrement,
    ByCurvature,
}

/// Where a region applies its assembly.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RegionFrequency {
    pub along_tangents: f64,
    pub along_curves: f64,
    pub along_spirals: f64,
    pub along_profile_curves: f64,
    pub curves: CurveStations,
    /// Mid-ordinate distance along curves (by curvature).
    pub curve_mid_ordinate: f64,
    pub at_horizontal_geometry_points: bool,
    pub at_superelevation_critical_points: bool,
    pub at_profile_geometry_points: bool,
    pub at_profile_high_low_points: bool,
    pub at_offset_target_geometry_points: bool,
    pub adjacent_to_offset_target_start_end: bool,
    pub along_target_curves: f64,
    pub target_curves: TargetCurveStations,
    pub target_curve_mid_ordinate: f64,
}

impl Default for RegionFrequency {
    /// The application's values for a new region.
    fn default() -> Self {
        Self {
            along_tangents: 25.0,
            along_curves: 25.0,
            along_spirals: 25.0,
            along_profile_curves: 10.0,
            curves: CurveStations::AtIncrement,
            curve_mid_ordinate: 0.1,
            at_horizontal_geometry_points: false,
            at_superelevation_critical_points: false,
            at_profile_geometry_points: false,
            at_profile_high_low_points: false,
            at_offset_target_geometry_points: false,
            adjacent_to_offset_target_start_end: false,
            along_target_curves: 25.0,
            target_curves: TargetCurveStations::None,
            target_curve_mid_ordinate: 0.1,
        }
    }
}

/// What a subassembly target parameter takes: its list in the region's
/// target entry (5, 8 and 9).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum TargetKind {
    /// A surface (one object).
    Surface,
    /// Width or offset: alignments, polylines, feature lines.
    Offset,
    /// Elevation or slope: profiles, feature lines, 3D polylines.
    Elevation,
}

impl TargetKind {
    pub(super) fn list(self) -> usize {
        match self {
            TargetKind::Surface => 5,
            TargetKind::Offset => 8,
            TargetKind::Elevation => 9,
        }
    }
    pub(super) fn of_list(list: usize) -> Option<Self> {
        [TargetKind::Surface, TargetKind::Offset, TargetKind::Elevation].into_iter().find(|k| k.list() == list)
    }
}

/// The objects a region gives one target parameter of one subassembly.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct RegionTarget {
    pub subassembly: u64,
    /// The parameter's logical name (`TargetHA`, `TargetVA`, `TargetDTM`
    /// for stock subassemblies).
    pub name: String,
    pub kind: TargetKind,
    pub objects: Vec<u64>,
    /// Use the farthest of several offset or elevation targets (the
    /// nearest otherwise).
    pub farthest: bool,
}

/// One region of a baseline.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorRegion {
    pub name: String,
    pub assembly: u64,
    pub start: f64,
    pub end: f64,
    pub frequency: RegionFrequency,
    pub targets: Vec<RegionTarget>,
}

/// One baseline of a corridor.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorBaseline {
    pub name: String,
    /// The feature line of a baseline drawn along one (0 otherwise); the
    /// alignment and profile are then the ones made for it.
    pub feature_line: u64,
    pub alignment: u64,
    pub profile: u64,
    pub regions: Vec<CorridorRegion>,
    /// Stations added by hand, with their descriptions, in station order.
    pub stations: Vec<(f64, String)>,
    /// Whether the record holds the baseline's built stations.
    pub built: bool,
}

/// A corridor surface as its corridor record defines it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorSurfaceDefinition {
    pub name: String,
    pub build: bool,
    /// Link codes (in name order) and whether each is added as a breakline.
    pub link_codes: Vec<(String, bool)>,
    /// Feature line codes (in name order) and the flag each carries.
    pub feature_line_codes: Vec<(String, bool)>,
    /// 0 none, 1 top links, 2 bottom links.
    pub overhang_correction: i32,
    /// The TIN surface the corridor builds, its style and its render
    /// material (handles, 0 when unknown).
    pub surface: u64,
    pub style: u64,
    pub render_material: u64,
}

/// A surface boundary or mask (kinds with the 0x40000000 flag hold a
/// polygon: 0x40000002 outside, 0x40000000 or 0x40000001 inside,
/// 0x40000004 mask; 0x80000002 the corridor extents).
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorBoundary {
    pub surface: String,
    pub name: String,
    pub description: String,
    pub kind: u32,
    pub corners: Vec<Vector3>,
    /// Feature line components of a boundary drawn along feature lines.
    pub components: usize,
}

/// What a corridor record defines: its settings, surfaces and baselines.
/// The names of a corridor that holds built stations are read when its
/// record is read whole (their texts follow the built ones); they are empty
/// otherwise.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorDefinition {
    pub name: String,
    pub description: String,
    pub rebuild_automatic: bool,
    /// Regions locked to the alignment's geometry (to stations otherwise).
    pub geometry_lock: bool,
    pub maximum_triangle_side: f64,
    pub surfaces: Vec<CorridorSurfaceDefinition>,
    pub boundaries: Vec<CorridorBoundary>,
    pub baselines: Vec<CorridorBaseline>,
}

/// Feature lines of a corridor per baseline, in stored group order. Each
/// group holds a point code's segments. Empty for an unreadable record.
pub(super) fn baselines(data: &[u8], start: usize, end: usize) -> Vec<Groups> {
    walk(&mut Bits::new(data, start, end)).map(|found| found.groups).unwrap_or_default()
}

/// A point of an applied subassembly at a built station: its codes and
/// where it is, as station, offset and elevation from the baseline (the
/// alignment and the profile).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorPoint {
    pub codes: Vec<String>,
    pub station: f64,
    pub offset: f64,
    pub elevation: f64,
}

/// A link of an applied subassembly: its codes and the points it joins
/// (indices into the subassembly's points).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorLink {
    pub codes: Vec<String>,
    pub points: Vec<usize>,
}

/// A shape of an applied subassembly: its codes and the links that bound
/// it (indices into the subassembly's links).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorShape {
    pub codes: Vec<String>,
    pub links: Vec<usize>,
}

/// A subassembly applied at a built station.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AppliedSubassembly {
    /// The `AECC_SUBASSEMBLY` it applies.
    pub subassembly: u64,
    /// The subassembly it hangs from, 0 for the baseline.
    pub parent: u64,
    /// The index of the parent's point it hangs from.
    pub parent_point: usize,
    pub points: Vec<CorridorPoint>,
    pub links: Vec<CorridorLink>,
    pub shapes: Vec<CorridorShape>,
}

/// A built station of a corridor baseline and the subassemblies applied
/// there.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorSection {
    /// Index of the baseline in the corridor.
    pub baseline: usize,
    /// Index of the region in corridor order.
    pub region: usize,
    pub station: f64,
    pub subassemblies: Vec<AppliedSubassembly>,
}

/// The corridor's built stations with their applied subassemblies. `None`
/// for a record that cannot be read whole: texts or references that do
/// not come out as counted, a link or a shape that names a member the
/// subassembly does not hold, or a subassembly that hangs from one the
/// station does not apply.
pub(super) fn sections(data: &[u8], start: usize, end: usize, strings: &[String], refs: &[u64]) -> Option<Vec<CorridorSection>> {
    let mut w = walk(&mut Bits::new(data, start, end))?;
    if w.unbuilt {
        return Some(Vec::new());
    }
    (strings.len() == w.built_text_end).then_some(())?;
    let outlines = std::mem::take(&mut w.outline_lists);
    w.definition.boundaries = outlines.into_iter().flatten().collect();
    built_references(&mut w, refs);
    let texts = |range: &Range<usize>| strings.get(range.clone()).map(<[String]>::to_vec);
    w.sections.iter().map(|raw| section(raw, &texts, refs)).collect()
}

fn section(raw: &RawSection, texts: &impl Fn(&Range<usize>) -> Option<Vec<String>>, refs: &[u64]) -> Option<CorridorSection> {
    let held = refs.get(raw.first_ref..raw.first_ref.checked_add(raw.refs)?)?;
    let (nodes, mut rest) = held.split_at(2 * raw.nodes.len());
    let mut subassemblies = Vec::with_capacity(raw.bodies.len());
    for body in &raw.bodies {
        let (own, after) = rest.split_at(body.refs);
        rest = after;
        (own[0] != 0 && own[0] == own[1]).then_some(())?;
        // The node that places it: its subassembly, its parent and point.
        let node = nodes.chunks(2).position(|pair| pair[0] == own[0])?;
        let points = body
            .points
            .iter()
            .map(|(codes, [station, offset, elevation])| Some(CorridorPoint { codes: texts(codes)?, station: *station, offset: *offset, elevation: *elevation }))
            .collect::<Option<Vec<_>>>()?;
        let members = |indices: &[i32], within: usize| indices.iter().map(|&i| usize::try_from(i).ok().filter(|i| *i < within)).collect::<Option<Vec<_>>>();
        let links = body.links.iter().map(|(codes, at)| Some(CorridorLink { codes: texts(codes)?, points: members(at, points.len())? })).collect::<Option<Vec<_>>>()?;
        let shapes = body.shapes.iter().map(|(codes, at)| Some(CorridorShape { codes: texts(codes)?, links: members(at, links.len())? })).collect::<Option<Vec<_>>>()?;
        subassemblies.push(AppliedSubassembly {
            subassembly: own[0],
            parent: nodes[2 * node + 1],
            parent_point: usize::try_from(raw.nodes[node].1).ok()?,
            points,
            links,
            shapes,
        });
    }
    // Every point is stored from where its subassembly hangs: the parent's
    // point, placed first, or the baseline.
    let mut placed = vec![false; subassemblies.len()];
    for _ in 0..subassemblies.len() {
        for index in 0..subassemblies.len() {
            if placed[index] {
                continue;
            }
            let (parent, point) = (subassemblies[index].parent, subassemblies[index].parent_point);
            let origin = if parent == 0 {
                Some((0.0, 0.0))
            } else {
                let at = subassemblies.iter().position(|s| s.subassembly == parent)?;
                placed[at].then(|| subassemblies[at].points.get(point).map(|p| (p.offset, p.elevation))).flatten()
            };
            if let Some((offset, elevation)) = origin {
                for p in &mut subassemblies[index].points {
                    p.offset += offset;
                    p.elevation += elevation;
                }
                placed[index] = true;
            }
        }
    }
    placed.iter().all(|p| *p).then_some(CorridorSection { baseline: raw.baseline, region: raw.region, station: raw.station, subassemblies })
}

/// Return groups aligned to the record-wide point-code catalog.
pub(super) fn aligned_baselines(
    data: &[u8], start: usize, end: usize, open_text: impl FnOnce() -> Option<DwgMergedReader>,
) -> Option<Vec<Groups>> {
    let found = walk(&mut Bits::new(data, start, end))?;
    if found.groups.iter().all(|groups| groups.is_empty() || groups.len() == found.codes) {
        return Some(found.groups);
    }
    let mut text = open_text()?;
    align_built_groups(found, &mut text)
}

fn read_corridor_text(reader: &mut DwgMergedReader) -> Option<String> {
    let before = reader.text_remaining_bits();
    let value = reader.try_read_variable_text()?;
    reader.check_error().ok()?;
    (reader.text_remaining_bits() < before).then_some(value)
}

fn align_built_groups(found: Walked, reader: &mut DwgMergedReader) -> Option<Vec<Groups>> {
    (found.built_code_texts.len() == found.groups.len()).then_some(())?;
    let mut text_index = 4 + found.text_keys;
    for _ in 0..text_index {
        read_corridor_text(reader)?;
    }
    let catalog = (0..found.codes).map(|i| Some((read_corridor_text(reader)?, i)))
        .collect::<Option<BTreeMap<_, _>>>()?;
    (catalog.len() == found.codes && !catalog.contains_key("")).then_some(())?;
    text_index += found.codes;

    let mut aligned = Vec::with_capacity(found.groups.len());
    for (span, groups) in found.built_code_texts.into_iter().zip(found.groups) {
        (span.start >= text_index && span.len() == groups.len()).then_some(())?;
        for _ in text_index..span.start {
            read_corridor_text(reader)?;
        }
        let mut slots = vec![None; found.codes];
        for group in groups {
            let code = read_corridor_text(reader)?;
            let index = *catalog.get(&code)?;
            if slots[index].replace(group).is_some() {
                return None;
            }
        }
        aligned.push(slots.into_iter().map(Option::unwrap_or_default).collect());
        text_index = span.end;
    }
    for _ in text_index..found.built_text_end {
        read_corridor_text(reader)?;
    }
    (reader.text_remaining_bits() == 0).then_some(aligned)
}

/// A corridor surface's head after its GUID:
///
/// ```text
/// B, B built, B, BL n (link codes), n x B (the code is added as a breakline)
/// BL 0, BL m (feature line codes), m x B
/// BL overhang correction (0 none, 1 top links, 2 bottom links)
/// ```
///
/// Older files write the link count in its one-byte form (`01 00000nnn`).
fn surface(bits: &mut Bits<'_>) -> Option<CorridorSurfaceDefinition> {
    bits.bit()?;
    let build = bits.bit()?;
    bits.bit()?;
    let codes = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining())?;
    let link_codes = (0..codes).map(|_| Some((String::new(), bits.bit()?))).collect::<Option<_>>()?;
    // BL 0 in every record; a record with another value is not this layout.
    (bits.bit_long()? == 0).then_some(())?;
    let feature_codes = usize::try_from(bits.bit_long()?).ok().filter(|n| *n <= bits.remaining())?;
    let feature_line_codes = (0..feature_codes).map(|_| Some((String::new(), bits.bit()?))).collect::<Option<_>>()?;
    let overhang_correction = bits.bit_long()?;
    Some(CorridorSurfaceDefinition { name: String::new(), build, link_codes, feature_line_codes, overhang_correction, surface: 0, style: 0, render_material: 0 })
}

/// The surfaces' boundaries and masks: `BL n` (one per surface that has
/// any, in surface order), `n x { BL k, k x { BL kind, BL m, items } }`.
/// Kinds with a flag above the low 16 bits hold `m x 3BD` corners:
/// 0x80000002 the corridor extents (its outline in some files, none in
/// others), 0x40000002 an outside and 0x40000000 (0x40000001 in older
/// files) an inside boundary from a polygon, 0x40000004 a mask. Kinds
/// without flags, 2 outside and 1 inside, are drawn along feature lines and
/// hold `m` components:
///
/// ```text
/// BL, BL feature line, B reversed, BD start station, BD end station,
/// B start at the line's start, B end at its end, B, GUID
/// ```
///
/// Returns the boundaries of each list.
fn outlines(bits: &mut Bits<'_>) -> Option<Vec<Vec<CorridorBoundary>>> {
    let mut lists = Vec::new();
    for _ in 0..bits.bit_long()? {
        let mut list = Vec::new();
        for _ in 0..bits.bit_long()? {
            let kind = bits.bit_long()? as u32;
            let m = usize::try_from(bits.bit_long()?).ok().filter(|m| m * 6 <= bits.remaining())?;
            let mut boundary = CorridorBoundary { surface: String::new(), name: String::new(), description: String::new(), kind, corners: Vec::new(), components: 0 };
            if kind < 0x1_0000 {
                for _ in 0..m {
                    bits.bit_long()?;
                    bits.bit_long()?;
                    bits.bit()?;
                    bits.bit_double()?;
                    bits.bit_double()?;
                    bits.skip(3)?;
                    bits.skip(128)?;
                }
                boundary.components = m;
            } else {
                for _ in 0..m {
                    boundary.corners.push(Vector3::new(bits.bit_double()?, bits.bit_double()?, bits.bit_double()?));
                }
            }
            list.push(boundary);
        }
        lists.push(list);
    }
    Some(lists)
}

/// What a corridor without baselines holds after its `RC 32` in place of
/// the layout, the baselines and the closing run (CB01, CB02).
pub(super) const BARE_END: &str = "010101010101010101010100001011111000000100";

/// Corridor keys holding one value per region, in region order.
pub(super) const KEY_ALONG_TARGET_CURVES: u32 = 0x0C04_A621;
pub(super) const KEY_CURVE_MID_ORDINATE: u32 = 0x0C04_A61E;
pub(super) const KEY_TARGET_CURVE_MID_ORDINATE: u32 = 0x0C04_A620;

/// What [`walk`] reads: the feature line groups of each baseline, the
/// definition, and the counts naming it needs.
#[derive(Default)]
struct Walked {
    groups: Vec<Groups>,
    definition: CorridorDefinition,
    /// No baseline holds built stations.
    unbuilt: bool,
    /// Keys whose value is a text (type 0x04).
    text_keys: usize,
    /// Feature line code settings (`BL n` after the 82).
    codes: usize,
    /// Each built baseline's point-code list in the record's text stream.
    built_code_texts: Vec<Range<usize>>,
    /// Number of texts expected through the last built baseline.
    built_text_end: usize,
    outline_lists: Vec<Vec<CorridorBoundary>>,
    /// Per region in corridor order: nodes of each assembly group.
    region_groups: Vec<Vec<usize>>,
    /// Per region in corridor order: the bit position and form (the 2-bit
    /// selector, 0 carrying 64 raw bits) of its start and end station.
    region_stations: Vec<[(usize, u8); 2]>,
    /// Per region: its target entries, each a list of (list, object count)
    /// per target item, `None` for an item that holds no object.
    region_items: Vec<Vec<Vec<Option<(usize, usize, bool)>>>>,
    /// The built stations in record order (see [`station`]).
    sections: Vec<RawSection>,
    /// The head's older form (`RC 32, RC, 2 bits`).
    older: bool,
}

/// A built station as stored: where it is, the assembly's nodes and the
/// applied subassemblies, with the text slots of their codes and the
/// number of references they hold.
#[derive(Default)]
struct RawSection {
    baseline: usize,
    /// Region index in corridor order.
    region: usize,
    station: f64,
    /// Per node, in group order: its group and the index of the parent's
    /// point it hangs from.
    nodes: Vec<(usize, i32)>,
    bodies: Vec<RawBody>,
    /// References the station holds: two per node, then per applied
    /// subassembly two and one per target object.
    refs: usize,
    /// Index of its first reference, filled by [`built_references`].
    first_ref: usize,
}

/// An applied subassembly as stored: its points (station, offset,
/// elevation from where it hangs), links (point indices) and shapes (link
/// indices), each with the text slots of its codes.
#[derive(Default)]
struct RawBody {
    points: Vec<(Range<usize>, [f64; 3])>,
    links: Vec<(Range<usize>, Vec<i32>)>,
    shapes: Vec<(Range<usize>, Vec<i32>)>,
    refs: usize,
}

/// The record read field by field:
///
/// ```text
/// head:     BL 80, 0, 80, 80, 0, BL, BL, 4 bits, RC n, n x key,
///           2 bits, GUID (zero in newer files), 2 bits, RC 82, BL n,
///           n x { 2 bits, BL } (feature line code settings), BL surfaces,
///           surfaces x { GUID, head (see [`surface`]) }, BD maximum
///           triangle side length, outlines (see [`outlines`]),
///           BL 0, B rebuild automatically, B, RC 32, RC layout (older
///           form: RC 32, RC, 2 bits, RC layout), RC baselines (top
///           5 bits), 1 bit, 6 bits region count, BL record count (both of
///           the first baseline's first region)
/// layout:   0x28: regions are locked to the alignment geometry, each region
///           block holds the identifier of an alignment element before its
///           start and its end station; 0x48: locked to stations, it does
///           not
/// baseline: [after the first: 2 bits, BL n, n x BD (the previous
///           baseline's added stations), BL region count, BL record count],
///           regions, then B, GUID, BL n, n x feature line group, B, B, GUID
/// region:   records (see [`station`]), then its block (see [`region`]),
///           which gives the next region's record count, 1 after the last;
///           the block's target entries hold as many lists as the region's
///           last applied subassembly has words, less 8 (10
///           of 18 in the samples)
/// ```
///
/// A corridor that holds no built station (its first record count is 0:
/// not rebuilt since its definition was made) has no records and no
/// feature line groups:
///
/// ```text
/// baseline: [after the first: BL region count, BL 0], region blocks
///           (without their leading B), then BL 0, B 1, 9 bits 000000101,
///           GUID, BL n, n x BD added stations
/// end:      45 bits after the last baseline
/// ```
///
/// The 2027 generator writes the same layout with two differences: an
/// unbuilt region block ends with the region's index (0, 1, 2, ... in
/// region order) where the older files end with 0, and it keeps writing
/// BL 0 before the baseline tail. A baseline whose region count is 0 (its
/// regions were deleted after the corridor was built) ends with a
/// different, so far unmapped tail that carries the baseline's added
/// stations; such a record still gives no definition.
///
/// Keys 0x0C04A621, 0x0C04A61E and 0x0C04A620 hold one double per region
/// in corridor order: the frequency along offset target curves and the mid
/// ordinates along curves and along target curves (written once a region
/// changes one of them; 25, 0.1 and 0.1 without them).
// ponytail: the 4-bit run, the 2-bit runs around the head's GUID (01 before
// it, 01 or 11 after it), the bit after the rebuild flag, the 2 bits
// opening each later built baseline (00, 01, 10 or 11), the low 3 bits of
// the second RC and the bit after it are skipped by length.
fn walk(bits: &mut Bits<'_>) -> Option<Walked> {
    let mut w = Walked::default();
    for want in [80, 0, 80, 80, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    bits.bit_long()?;
    bits.bit_long()?;
    bits.skip(4)?;
    let mut per_region: Vec<(u32, Vec<f64>)> = Vec::new();
    for _ in 0..bits.bits_value(8)? {
        let (key, value) = super::alignment::read_key(bits)?;
        match value {
            super::alignment::KeyValue::Doubles(v) if matches!(key, KEY_ALONG_TARGET_CURVES | KEY_CURVE_MID_ORDINATE | KEY_TARGET_CURVE_MID_ORDINATE) => per_region.push((key, v)),
            _ if key >> 24 == 0x04 => w.text_keys += 1,
            _ => {}
        }
    }
    bits.skip(2 + 128 + 2)?;
    (bits.raw_short_byte()? == 82).then_some(())?;
    w.codes = usize::try_from(bits.bit_long()?).ok()?;
    for _ in 0..w.codes {
        bits.skip(2)?;
        bits.bit_long()?;
    }
    let surfaces = bits.bit_long()?;
    (0..=64).contains(&surfaces).then_some(())?;
    for _ in 0..surfaces {
        bits.skip(128)?;
        w.definition.surfaces.push(surface(bits)?);
    }
    w.definition.maximum_triangle_side = bits.bit_double()?;
    w.outline_lists = outlines(bits)?;
    (bits.bit_long()? == 0).then_some(())?;
    // The bits before the 32 are 01 or 11. Bits 00 are the top of the 32 in
    // the form some records have (written before the corridor was rebuilt;
    // the application writes the other form once it rebuilds the record):
    // `RC 32, RC, 2 bits, RC layout`. The layout is the second RC: the
    // station-locked corridors of two such records hold 0x28, then 0x48.
    let at = bits.pos;
    let older = bits.bits_value(2)? == 0;
    w.older = older;
    bits.pos = at;
    if older {
        (bits.raw_short_byte()? == 32).then_some(())?;
        bits.raw_short_byte()?;
        bits.skip(2)?;
    } else {
        w.definition.rebuild_automatic = bits.bit()?;
        bits.bit()?;
        (bits.raw_short_byte()? == 32).then_some(())?;
    }
    // A corridor without baselines ends here with a run of its own (CB01,
    // CB02).
    if !older {
        let at = bits.pos;
        if BARE_END.bytes().all(|c| bits.bit() == Some(c == b'1')) && bits.remaining() == 0 {
            w.unbuilt = true;
            return Some(w);
        }
        bits.pos = at;
    }
    let guids = match bits.raw_short_byte()? {
        0x28 => true,
        0x48 => false,
        _ => return None,
    };
    w.definition.geometry_lock = guids;
    let baselines = bits.raw_short_byte()? >> 3;
    bits.skip(1)?;
    let mut regions = u32::from(bits.bits_value(6)?);
    let mut records = u32::try_from(bits.bit_long()?).ok()?;
    w.unbuilt = records == 0;
    let mut text_slots = 4 + w.text_keys + w.codes
        + w.definition.surfaces.iter().map(|s| 1 + s.link_codes.len() + s.feature_line_codes.len()).sum::<usize>()
        + w.outline_lists.iter().map(|list| 1 + 2 * list.len()).sum::<usize>();
    for baseline in 0..baselines {
        if baseline > 0 {
            regions = u32::try_from(bits.bit_long()?).ok()?;
            records = u32::try_from(bits.bit_long()?).ok()?;
        }
        let mut line = CorridorBaseline { name: String::new(), feature_line: 0, alignment: 0, profile: 0, regions: Vec::new(), stations: Vec::new(), built: !w.unbuilt };
        for _ in 0..regions {
            let mut words = None;
            for index in 0..records {
                let mut section = RawSection { baseline: usize::from(baseline), region: w.region_groups.len(), ..RawSection::default() };
                words = station(bits, index > 0, &mut text_slots, &mut section)?.or(words);
                w.sections.push(section);
            }
            let (next, found) = region(bits, guids, words, !w.unbuilt, &mut w, &mut text_slots)?;
            line.regions.push(found);
            records = next;
        }
        if w.unbuilt {
            // The count after the last region block is 0 in the older
            // files and the region's index (0, 1, ...) in the 2027 files;
            // the record gives BL 0 either way.
            (bits.bit_long()? == 0).then_some(())?;
            bits.bit()?;
            bits.skip(9 + 128)?;
            line.stations = added_stations(bits)?;
            w.definition.baselines.push(line);
            w.groups.push(Vec::new());
            continue;
        }
        // A last baseline whose regions give no record count has nothing
        // built: no feature line groups follow.
        if records == 0 && baseline + 1 == baselines {
            line.built = false;
            w.definition.baselines.push(line);
            w.groups.push(Vec::new());
            break;
        }
        (records == 1).then_some(())?;
        bits.bit()?;
        bits.skip(128)?;
        let n = usize::try_from(bits.bit_long()?).ok()?;
        (n <= bits.remaining() / 2).then_some(())?;
        w.groups.push((0..n).map(|_| fields_group(bits)).collect::<Option<Groups>>()?);
        let through_codes = text_slots.checked_add(n)?;
        w.built_code_texts.push(text_slots..through_codes);
        let (stations, extra_texts) = built_baseline_tail(bits, baseline + 1 < baselines, guids)?;
        text_slots = through_codes.checked_add(1 + stations.len() + extra_texts)?;
        w.built_text_end = text_slots;
        line.stations = stations;
        w.definition.baselines.push(line);
    }
    // The settings kept in keys, one value per region.
    let all = w.definition.baselines.iter_mut().flat_map(|b| b.regions.iter_mut());
    for (index, region) in all.enumerate() {
        for (key, values) in &per_region {
            if let Some(v) = values.get(index) {
                let f = &mut region.frequency;
                match *key {
                    KEY_ALONG_TARGET_CURVES => f.along_target_curves = *v,
                    KEY_CURVE_MID_ORDINATE => f.curve_mid_ordinate = *v,
                    _ => f.target_curve_mid_ordinate = *v,
                }
            }
        }
    }
    Some(w)
}

/// A baseline ends with `B 1, BL, B`, its identifier and `BL n` added
/// stations: BL 0 and B 0 in the ordinary form, BL 2 in the tagged one. The
/// last baseline has them too. In a corridor locked to its alignments'
/// geometry each added station follows the identifier of its anchor.
///
/// A tagged transition of a corridor that is not marked as locked was seen
/// with BL 2 followed by three identifiers separated by the bit pairs 00
/// and 10: two such stations.
fn built_baseline_tail(bits: &mut Bits<'_>, has_next: bool, guids: bool) -> Option<(Vec<(f64, String)>, usize)> {
    bits.bit()?;
    let tagged = bits.bit_long()? == 2;
    bits.skip(1 + 128)?;
    if !has_next {
        // Records are read whose last baseline ends here.
        let at = bits.pos;
        let stations = built_stations(bits, guids).filter(|s| s.iter().all(|s| s.0.is_finite()));
        if stations.is_none() {
            bits.pos = at;
        }
        return Some((stations.unwrap_or_default(), 0));
    }
    let at = bits.pos;
    if tagged && !guids && bits.bit_long()? == 2 {
        bits.skip(128)?;
        (bits.bits_value(2)? == 0).then_some(())?;
        bits.skip(128)?;
        (bits.bits_value(2)? == 2).then_some(())?;
        bits.skip(128)?;
        // This form stores two texts after the baseline name.
        return Some((Vec::new(), 2));
    }
    bits.pos = at;
    Some((built_stations(bits, guids)?, 0))
}

/// `BL n`, `n x {[identifier of its anchor], BD}`: the added stations of a
/// built baseline.
fn built_stations(bits: &mut Bits<'_>, guids: bool) -> Option<Vec<(f64, String)>> {
    if !guids {
        return added_stations(bits);
    }
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 130 <= bits.remaining())?;
    (0..n)
        .map(|_| {
            bits.skip(128)?;
            Some((bits.bit_double()?, String::new()))
        })
        .collect()
}

/// `BL n, n x BD`: a baseline's added stations (descriptions are texts).
fn added_stations(bits: &mut Bits<'_>) -> Option<Vec<(f64, String)>> {
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 2 <= bits.remaining())?;
    (0..n).map(|_| Some((bits.bit_double()?, String::new()))).collect()
}

/// `BL 80, BL 80, BL 0x04BE0000`, the head of each nested object.
fn object(bits: &mut Bits<'_>) -> Option<()> {
    (bits.bit_long()? == 80).then_some(())?;
    object_rest(bits)
}

fn object_rest(bits: &mut Bits<'_>) -> Option<()> {
    (bits.bit_long()? == 80 && bits.bit_long()? == 0x04BE_0000).then_some(())
}

/// One station: `[after a region's first: B], BD station, GUID, BL, BL, BL,
/// BL`, assembly groups (see [`assembly`]), `BL n`, `n x` applied
/// subassembly (see [`body`]), `BL 19`. Returns the last body's word count.
///
/// The station holds one text, and two per group and per node. Each node's
/// two objects are references in the handle stream: the subassembly and the
/// one it hangs from (null for the baseline), and the node's `BL` is the
/// index of the parent's point it hangs from.
fn station(bits: &mut Bits<'_>, after_first: bool, text_slots: &mut usize, section: &mut RawSection) -> Option<Option<u32>> {
    if after_first {
        bits.bit()?;
    }
    section.station = bits.bit_double()?;
    bits.skip(128)?;
    for _ in 0..4 {
        bits.bit_long()?;
    }
    let groups = assembly(bits)?;
    *text_slots = text_slots.checked_add(1 + assembly_group_texts(&node_counts(&groups)))?;
    for (group, nodes) in groups.iter().enumerate() {
        section.nodes.extend(nodes.iter().map(|&point| (group, point)));
    }
    section.refs = 2 * section.nodes.len();
    let mut words = None;
    let bodies = bits.bit_long()?;
    for index in 0..bodies {
        let mut found = RawBody::default();
        words = Some(body(bits, index + 1 < bodies, text_slots, &mut found)?);
        section.refs = section.refs.checked_add(found.refs)?;
        section.bodies.push(found);
    }
    (bits.bit_long()? == 19).then_some(words)
}

/// The assembly's groups of nodes `object, object, BL point, BD, BD`, each
/// node's point index returned; after a node `BL 80` opens the group's next
/// node (the rest of its first object head follows), `BL 0` ends, any other
/// value up to 79 opens the next group (1, 2 and 3 in the samples).
fn assembly(bits: &mut Bits<'_>) -> Option<Vec<Vec<i32>>> {
    let mut groups = Vec::new();
    loop {
        object(bits)?;
        let mut nodes = Vec::new();
        loop {
            object(bits)?;
            nodes.push(bits.bit_long()?);
            bits.bit_double()?;
            bits.bit_double()?;
            match bits.bit_long()? {
                80 => object_rest(bits)?,
                0 => {
                    groups.push(nodes);
                    return Some(groups);
                }
                1..=79 => break,
                _ => return None,
            }
        }
        groups.push(nodes);
    }
}

fn assembly_group_texts(groups: &[usize]) -> usize {
    groups.iter().map(|&nodes| 2 + 2 * nodes).sum()
}

fn node_counts(groups: &[Vec<i32>]) -> Vec<usize> {
    groups.iter().map(Vec::len).collect()
}

/// `BL n` codes, `n` texts: returns their slots.
fn count_shape_codes(bits: &mut Bits<'_>, text_slots: &mut usize) -> Option<Range<usize>> {
    let codes = usize::try_from(bits.bit_long()?).ok()?;
    let from = *text_slots;
    *text_slots = text_slots.checked_add(codes)?;
    Some(from..*text_slots)
}

/// Words of an applied subassembly before its end.
const WORDS: u32 = 18;

/// One applied subassembly: `object, BL 8, object`, its shape, its parameter
/// set, then 18 words, each a count of target items or `0x8004xxxx` with no
/// items, and `BL -1` (0 when the shape and parameter set are empty).
/// Some stations write `BL 3` before the next applied subassembly; its
/// normal object headers are still required by the following body read.
/// Returns the number of words.
///
/// ```text
/// shape:  BL n, n x { BL codes, BL, BD station, BD offset, BD elevation }
///         BL m, m x { BL codes, B, B, BL k, k x RL point }
///         BL a, a x { BL codes, B, B, BL k, k x RL link, BL }
/// ```
///
/// A point's offset and elevation run from the point it hangs from (see
/// [`station`]). Texts: two for the two objects (the subassembly, each a
/// reference), then the codes of each point, link and shape in that order,
/// one per parameter text, four per target item and one per object it
/// holds (a reference each).
// ponytail: the word list is read as 18 words and its end; every sample
// (all versions, 39084 lists) has 18. A list ending earlier with -1 is still
// read.
fn body(bits: &mut Bits<'_>, has_next_body: bool, text_slots: &mut usize, found: &mut RawBody) -> Option<u32> {
    *text_slots = text_slots.checked_add(2)?;
    found.refs = 2;
    object(bits)?;
    (bits.bit_long()? == 8).then_some(())?;
    object(bits)?;
    for _ in 0..bits.bit_long()? {
        let codes = count_shape_codes(bits, text_slots)?;
        bits.bit_long()?;
        found.points.push((codes, [bits.bit_double()?, bits.bit_double()?, bits.bit_double()?]));
    }
    for areas in [false, true] {
        for _ in 0..bits.bit_long()? {
            let codes = count_shape_codes(bits, text_slots)?;
            bits.bit()?;
            bits.bit()?;
            let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 32 <= bits.remaining())?;
            let members = (0..n).map(|_| bits.raw_long()).collect::<Option<Vec<_>>>()?;
            if areas {
                bits.bit_long()?;
                found.shapes.push((codes, members));
            } else {
                found.links.push((codes, members));
            }
        }
    }
    super::parameters::read_with(bits, &mut || {
        *text_slots = text_slots.checked_add(1)?;
        Some(String::new())
    })?;
    let mut words = 0;
    loop {
        if words == WORDS {
            let tail = bits.bit_long()?;
            return (matches!(tail, -1 | 0) || (tail == 3 && has_next_body)).then_some(words);
        }
        let count = bits.bit_long()?;
        match count {
            -1 => return Some(words),
            0.. => {
                for _ in 0..count {
                    let objects = target(bits)?.map_or(0, |item| item.0);
                    *text_slots = text_slots.checked_add(4 + objects)?;
                    found.refs = found.refs.checked_add(objects)?;
                }
            }
            // ponytail: the low half of the word is skipped (0 or 4 in the
            // samples).
            _ => ((count as u32) >> 16 == 0x8004).then_some(())?,
        }
        words += 1;
    }
}

/// A target item: `BL type, BL 0`, then by the type's low byte, less its
/// 0x20 flag
///
/// ```text
/// 0x12: BL value
/// 0x13: BD value
/// 0x14: nothing (a text in the text stream)
/// 0x15: object
/// 0x17: BL k, k x object, BL option (1 the farthest, 0 the nearest; the
///       type then carries 0x100)
/// ```
///
/// then `B, B choices, [BL n, n x BL], BL index`. Types carry flags above
/// the low byte (0x1015, 0x1017, 0x1117, 0x20001117, 0x1033 in the samples).
/// Returns, for an item holding objects, their count and whether the
/// farthest is used. Its texts: the parameter's name twice, two empty
/// texts and one per object.
fn target(bits: &mut Bits<'_>) -> Option<Option<(usize, bool)>> {
    let kind = bits.bit_long()? & 0xDF;
    (bits.bit_long()? == 0).then_some(())?;
    let mut objects = None;
    match kind {
        0x12 => {
            bits.bit_long()?;
        }
        0x13 => {
            bits.bit_double()?;
        }
        0x14 => {}
        0x15 => {
            object(bits)?;
            objects = Some((1, false));
        }
        0x17 => {
            let n = usize::try_from(bits.bit_long()?).ok()?;
            for _ in 0..n {
                object(bits)?;
            }
            objects = Some((n, bits.bit_long()? == 1));
        }
        _ => return None,
    }
    bits.bit()?;
    if bits.bit()? {
        for _ in 0..bits.bit_long()? {
            bits.bit_long()?;
        }
    }
    bits.bit_long()?;
    Some(objects)
}

/// Names and references of an unbuilt corridor's definition from its texts
/// and references (see [`walk`] for their order):
///
/// ```text
/// texts:      "AeccImpCorridor", "", name, description, one per text key,
///             one per feature line code, per surface its name and its
///             link and feature line codes, per
///             boundary list its surface's name and per boundary its name
///             and description, per baseline {per region {"", per assembly
///             group its name, "" and "", "" per node, the assembly's name,
///             "", per target item its texts, the region's name}, the
///             baseline's name, one description per added station}
/// references: soft 0, style, code set style, one per feature line code,
///             per surface {the surface (soft), style, a reference, render
///             material} (these lead the references of a built record too),
///             one per boundary, per baseline {feature line or 0,
///             alignment, profile, per region {assembly, per node
///             {subassembly, the one it hangs from or 0}, per target entry
///             {subassembly (hard), per target item its objects (soft)}}}
/// ```
fn name(w: &mut Walked, strings: &[String], refs: &[u64]) -> Option<()> {
    let taken = std::cell::Cell::new(0usize);
    let text = || {
        let t = strings.get(taken.get()).cloned();
        taken.set(taken.get() + 1);
        t
    };
    text()?;
    text()?;
    w.definition.name = text()?;
    w.definition.description = text()?;
    for _ in 0..w.text_keys + w.codes {
        text()?;
    }
    for s in &mut w.definition.surfaces {
        s.name = text()?;
        for code in s.link_codes.iter_mut().chain(&mut s.feature_line_codes) {
            code.0 = text()?;
        }
    }
    for list in &mut w.outline_lists {
        let surface = text()?;
        for b in list.iter_mut() {
            b.surface = surface.clone();
            b.name = text()?;
            b.description = text()?;
        }
    }
    let mut refs = refs.iter().copied();
    let mut next = || refs.next();
    for _ in 0..3 + w.codes + 4 * w.definition.surfaces.len() + w.outline_lists.iter().map(Vec::len).sum::<usize>() {
        next()?;
    }
    let mut index = 0;
    for line in &mut w.definition.baselines {
        line.feature_line = next()?;
        line.alignment = next()?;
        line.profile = next()?;
        for region in &mut line.regions {
            text()?;
            for nodes in w.region_groups.get(index)? {
                text()?;
                text()?;
                for _ in 0..2 * nodes {
                    text()?;
                }
            }
            region.assembly = next()?;
            for _ in 0..2 * w.region_groups[index].iter().sum::<usize>() {
                next()?;
            }
            text()?;
            text()?;
            let mut found = region.targets.iter_mut();
            for entry in w.region_items.get(index)? {
                let subassembly = next()?;
                for item in entry {
                    let (list, objects, _) = (*item)?;
                    let name = text()?;
                    for _ in 0..3 + objects {
                        text()?;
                    }
                    let objects = (0..objects).map(|_| next()).collect::<Option<Vec<_>>>()?;
                    if TargetKind::of_list(list).is_some() {
                        let t = found.next()?;
                        (t.subassembly, t.name, t.objects) = (subassembly, name, objects);
                    }
                }
            }
            region.name = text()?;
            index += 1;
        }
        // The 2027 generator repeats the feature line code texts after the
        // last region, before the baseline's name (the older files do not).
        // Which of the two layouts the record holds follows from how many
        // texts are left: the baseline's name plus one text per added
        // station without the codes, their number plus the codes with them.
        // A baseline whose added stations sit in the 2027 tail this reader
        // does not map yet gives no count (`known` below its true number),
        // so the codes are taken whenever more texts remain than the
        // name's alone.
        let remaining = strings.len() - taken.get();
        let known = line.stations.len();
        if remaining > known + 1 {
            for _ in 0..w.codes {
                text()?;
            }
        }
        line.name = text()?;
        for station in &mut line.stations {
            station.1 = text()?;
        }
    }
    let outlines = std::mem::take(&mut w.outline_lists);
    w.definition.boundaries = outlines.into_iter().flatten().collect();
    Some(())
}

/// The definition of a corridor. Names are filled for a corridor that holds
/// no built station.
pub(super) fn definition(data: &[u8], start: usize, end: usize, strings: &[String], refs: &[u64]) -> Option<CorridorDefinition> {
    let mut w = walk(&mut Bits::new(data, start, end))?;
    // The surfaces' references open the stream in built records too.
    let first = 3 + w.codes;
    for (k, s) in w.definition.surfaces.iter_mut().enumerate() {
        if let Some(r) = refs.get(first + 4 * k..first + 4 * k + 4) {
            (s.surface, s.style, s.render_material) = (r[0], r[1], r[3]);
        }
    }
    if w.unbuilt {
        name(&mut w, strings, refs)?;
    } else {
        let outlines = std::mem::take(&mut w.outline_lists);
        w.definition.boundaries = outlines.into_iter().flatten().collect();
        built_references(&mut w, refs);
    }
    Some(w.definition)
}

/// The references of a built record's baselines, laid out as in
/// [`name`] except that each boundary holds one reference more per
/// feature line component (measured: 5 boundaries of 2, 3, 3, 3 and 2
/// components hold 18), that a region's built stations (see [`station`])
/// hold their references before the region's own, and that a head of the
/// older form holds one reference more before the baselines (the
/// assembly, in the one record that has it). A baseline is left as it is
/// from where the references run out.
fn built_references(w: &mut Walked, refs: &[u64]) {
    let boundaries: usize = w.definition.boundaries.iter().map(|b| 1 + b.components).sum();
    let mut at = 3 + w.codes + 4 * w.definition.surfaces.len() + boundaries + usize::from(w.older);
    let next = |at: &mut usize| {
        let found = refs.get(*at).copied();
        *at += 1;
        found
    };
    let mut index = 0;
    for line in &mut w.definition.baselines {
        let (Some(feature_line), Some(alignment), Some(profile)) = (next(&mut at), next(&mut at), next(&mut at)) else { return };
        (line.feature_line, line.alignment, line.profile) = (feature_line, alignment, profile);
        for region in &mut line.regions {
            let (Some(groups), Some(entries)) = (w.region_groups.get(index), w.region_items.get(index)) else { return };
            for section in w.sections.iter_mut().filter(|s| s.region == index) {
                section.first_ref = at;
                at += section.refs;
            }
            let Some(assembly) = next(&mut at) else { return };
            region.assembly = assembly;
            at += 2 * groups.iter().sum::<usize>();
            let mut found = region.targets.iter_mut();
            for entry in entries {
                let Some(subassembly) = next(&mut at) else { return };
                for &(list, objects, _) in entry.iter().flatten() {
                    let Some(objects) = refs.get(at..at + objects).map(<[u64]>::to_vec) else { return };
                    at += objects.len();
                    if TargetKind::of_list(list).is_some() {
                        let Some(t) = found.next() else { return };
                        (t.subassembly, t.objects) = (subassembly, objects);
                    }
                }
            }
            index += 1;
        }
    }
}

/// Where a region's stations sit in the record: the bit position and form
/// (the 2-bit selector; 0 carries 64 raw bits) of each region's start and
/// end station, in corridor order.
pub(super) struct RegionStations {
    /// The record holds no built station (the update writer's form).
    pub unbuilt: bool,
    /// The regions are locked to their alignments' geometry: a station
    /// follows the alignment's anchors, not the record's word.
    pub geometry_lock: bool,
    /// `(bit position, selector form)` of the start and the end station
    /// per region.
    pub stations: Vec<[(usize, u8); 2]>,
}

/// Reads a corridor record for its region-station positions (the update
/// writer's map). `None` for a record that gives no definition.
pub(super) fn region_stations(data: &[u8], start: usize, end: usize) -> Option<RegionStations> {
    let w = walk(&mut Bits::new(data, start, end))?;
    Some(RegionStations { unbuilt: w.unbuilt, geometry_lock: w.definition.geometry_lock, stations: w.region_stations })
}

/// The corridor-wide point codes that have feature lines: the texts
/// after the name, the description and one text per text key.
pub(super) fn point_codes(data: &[u8], start: usize, end: usize, strings: &[String]) -> Option<Vec<String>> {
    let w = walk(&mut Bits::new(data, start, end))?;
    let from = 4 + w.text_keys;
    strings.get(from..from + w.codes).map(<[String]>::to_vec)
}

/// A region's block after its stations, returning the record count it gives
/// for what follows and the region:
///
/// ```text
/// B, GUID (the assembly's identifier), BL, BL, BL, BL, assembly groups,
/// [GUID], BD start station, [GUID], BD end station, 2 bits,
/// BD frequency along tangents, BD along curves, BL flags, BD,
/// BD along spirals, BD along profile curves, GUID (the region's),
/// BL target flags, BL, BL, BL n, n x `lists` target lists (one entry per
/// subassembly with targets, in assembly order), BL m, m x BD station,
/// B, B, B, BL count
/// ```
///
/// Flags: 0x8 at horizontal geometry points, 0x80 at superelevation
/// critical points, 0x400 by curvature and 0x1000 at increment along
/// curves, 0x20000 at profile geometry points, 0x40000 at profile high and
/// low points. Target flags: 1 at offset target geometry points, 4 adjacent
/// to offset target start and end, 8 at increment and 16 by curvature
/// along target curves. A target entry's list 5 holds its surface targets,
/// 8 its offset and 9 its elevation targets.
// ponytail: the 2-bit run is skipped by length (00 in every sample).
fn region(bits: &mut Bits<'_>, guids: bool, words: Option<u32>, lead: bool, w: &mut Walked, text_slots: &mut usize) -> Option<(u32, CorridorRegion)> {
    if lead {
        bits.bit()?;
    }
    bits.skip(128)?;
    for _ in 0..4 {
        bits.bit_long()?;
    }
    let groups = node_counts(&assembly(bits)?);
    *text_slots = text_slots.checked_add(4 + assembly_group_texts(&groups))?;
    w.region_groups.push(groups);
    let mut ends = [0.0; 2];
    let mut ats = [(0usize, 0u8); 2];
    for (end, at) in ends.iter_mut().zip(&mut ats) {
        if guids {
            bits.skip(128)?;
        }
        // The form of the double (see [`Bits::bit_double`]), kept for the
        // update writer's map.
        let form = bits.bits_value(2)?;
        *at = (bits.pos - 2, form);
        *end = match form {
            0 => bits.raw_double()?,
            1 => 1.0,
            2 => 0.0,
            _ => return None,
        };
    }
    w.region_stations.push(ats);
    bits.skip(2)?;
    let mut f = RegionFrequency { along_tangents: bits.bit_double()?, along_curves: bits.bit_double()?, ..RegionFrequency::default() };
    let flags = bits.bit_long()?;
    f.curves = match flags & 0x1400 {
        0x400 => CurveStations::ByCurvature,
        0x1400 => CurveStations::Both,
        _ => CurveStations::AtIncrement,
    };
    f.at_horizontal_geometry_points = flags & 0x8 != 0;
    f.at_superelevation_critical_points = flags & 0x80 != 0;
    f.at_profile_geometry_points = flags & 0x2_0000 != 0;
    f.at_profile_high_low_points = flags & 0x4_0000 != 0;
    bits.bit_double()?;
    f.along_spirals = bits.bit_double()?;
    f.along_profile_curves = bits.bit_double()?;
    bits.skip(128)?;
    let target_flags = bits.bit_long()?;
    f.at_offset_target_geometry_points = target_flags & 1 != 0;
    f.adjacent_to_offset_target_start_end = target_flags & 4 != 0;
    f.target_curves = match target_flags & 0x18 {
        8 => TargetCurveStations::AtIncrement,
        16 => TargetCurveStations::ByCurvature,
        _ => TargetCurveStations::None,
    };
    for _ in 0..2 {
        bits.bit_long()?;
    }
    let entries = bits.bit_long()?;
    // An unbuilt region gives no word count: 18 words, 10 lists.
    let lists = match entries {
        0 => 0,
        _ => words.unwrap_or(WORDS).checked_sub(8)?,
    };
    let mut found = Vec::new();
    let mut items = Vec::new();
    for _ in 0..entries {
        let mut entry = Vec::new();
        for list in 0..lists {
            for _ in 0..bits.bit_long()? {
                let item = target(bits)?;
                *text_slots = text_slots.checked_add(4 + item.map_or(0, |t| t.0))?;
                entry.push(item.map(|(objects, farthest)| (list as usize, objects, farthest)));
                if let (Some(kind), Some((objects, farthest))) = (TargetKind::of_list(list as usize), item) {
                    found.push(RegionTarget { subassembly: 0, name: String::new(), kind, objects: vec![0; objects], farthest });
                }
            }
        }
        items.push(entry);
    }
    w.region_items.push(items);
    for _ in 0..bits.bit_long()? {
        bits.bit_double()?;
    }
    bits.skip(3)?;
    let next = u32::try_from(bits.bit_long()?).ok()?;
    Some((next, CorridorRegion { name: String::new(), assembly: 0, start: ends[0], end: ends[1], frequency: f, targets: found }))
}

/// A feature line group read by its counts: `BL n`, `n x { BL m, m x { BD
/// station, BD x, BD y, BD z, B } }`. The bit marks the last point of a
/// piece: the code stops at the station after it (measured: a cut daylight
/// run of 58 points flagged at 825, 1350 and 1625 is the application's
/// three lines, 0 to 825, 1175 to 1350 and 1575 to 1625), so a run is
/// returned as its pieces. A piece of one point is a station the code
/// appears at alone; it draws no line.
fn fields_group(bits: &mut Bits<'_>) -> Option<Vec<Vec<(f64, Vector3)>>> {
    let n = bits.bit_long()?;
    let mut pieces = Vec::new();
    for _ in 0..n {
        let n = usize::try_from(bits.bit_long()?).ok().filter(|n| n * 9 <= bits.remaining())?;
        let mut piece = Vec::new();
        for _ in 0..n {
            let station = bits.bit_double()?;
            let point = Vector3::new(bits.bit_double()?, bits.bit_double()?, bits.bit_double()?);
            piece.push((station, point));
            if bits.bit()? {
                pieces.push(std::mem::take(&mut piece));
            }
        }
        if !piece.is_empty() {
            pieces.push(piece);
        }
    }
    Some(pieces)
}

/// Feature line groups of every baseline, one after another.
pub(super) fn feature_line_groups(data: &[u8], start: usize, end: usize) -> Vec<Vec<Vec<(f64, Vector3)>>> {
    baselines(data, start, end).into_iter().flatten().collect()
}

/// Every feature line segment of a corridor.
pub(super) fn feature_lines(data: &[u8], start: usize, end: usize) -> Vec<Vec<(f64, Vector3)>> {
    feature_line_groups(data, start, end).into_iter().flatten().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn bits_of(s: &str) -> Vec<u8> {
        let s: Vec<u8> = s.bytes().filter(|b| *b == b'0' || *b == b'1').collect();
        s.chunks(8).map(|c| c.iter().enumerate().fold(0u8, |a, (i, b)| a | ((b - b'0') << (7 - i)))).collect()
    }

    #[test]
    fn reads_a_boundary_along_feature_lines() {
        // One list with one outside boundary (kind 2) of two components:
        // {BL 0, BL 0, B 0, BD 0, BD 0, B 1, B 1, B 0, GUID} and the same
        // on feature line 1, reversed.
        let zeros = "0".repeat(128);
        let s = format!(
            "0100000001 0100000001 0100000010 0100000010 10 10 0 10 10 110 {zeros} 10 0100000001 1 10 10 110 {zeros}"
        );
        let b = bits_of(&s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let mut bits = Bits::new(&b, 0, len);
        let lists = outlines(&mut bits).unwrap();
        assert_eq!((lists.len(), lists[0][0].kind, lists[0][0].components), (1, 2, 2));
        assert_eq!(bits.pos, len);
    }

    #[test]
    fn reads_a_surface_with_two_link_codes_and_an_outline() {
        // B, B built, RC 0x20; two link codes, both breaklines; BL 0, one
        // feature line code; BL 0 overhang; then BL 0 and one list with one
        // extents outline of one corner.
        let s = "0 1 00100000 010 1 1 10 0100000001 1 10 10 01 00000001 01 00000001
                 00 00000010 00000000 00000000 10000000 01 00000001 10 10 10";
        let b = bits_of(s);
        let len = s.bytes().filter(|c| *c == b'0' || *c == b'1').count();
        let mut bits = Bits::new(&b, 0, len);
        let surface = surface(&mut bits).unwrap();
        let flags = |c: &[(String, bool)]| c.iter().map(|c| c.1).collect::<Vec<_>>();
        assert_eq!((surface.build, flags(&surface.link_codes), flags(&surface.feature_line_codes)), (true, vec![true, true], vec![true]));
        assert_eq!(bits.bit_double(), Some(0.0));
        assert_eq!(outlines(&mut bits).unwrap()[0][0].kind, 0x8000_0002);
        assert_eq!(bits.pos, len);
    }

    #[test]
    fn reads_station_with_a_separator_before_the_next_applied_subassembly() {
        let bl80 = "01 01010000";
        let object = format!("{bl80} {bl80} 00 00000000 00000000 10111110 00000100");
        let guid = "0".repeat(128);
        let target_words = "10 ".repeat(18);
        // No points, links, areas or parameters. Each target list is empty.
        let body = format!(
            "{object} 01 00001000 {object} 10 10 10 10 10 01 1010 10 10 10 {target_words}"
        );
        // A station with one assembly node and two applied subassemblies.
        let s = format!(
            "10 {guid} 10 10 10 10 {object} {object} 10 10 10 10 01 00000010
             {body} 01 00000011 {body} 10 01 00010011"
        );
        let data = bits_of(&s);
        let len = s.bytes().filter(|b| *b == b'0' || *b == b'1').count();
        let mut bits = Bits::new(&data, 0, len);
        let (mut texts, mut section) = (0, RawSection::default());
        assert_eq!(station(&mut bits, false, &mut texts, &mut section), Some(Some(18)));
        assert_eq!(bits.pos, len);
        // One text for the station, two for its group and two for its node,
        // two for each applied subassembly.
        assert_eq!(texts, 9);
        assert_eq!((section.nodes, section.bodies.len(), section.refs), (vec![(0, 0)], 2, 6));
    }


    // A built corridor with two baselines and one station and point per baseline.
    fn two_built_baselines(transition: &str) -> Option<Walked> {
        let bl80 = "01 01010000";
        let zero = "10";
        let one = "01 00000001";
        let guid = "0".repeat(128);
        let object = format!("{bl80} {bl80} 00 00000000 00000000 10111110 00000100");
        let assembly = format!("{object} {object} {zero} {zero} {zero} {zero}");
        let station = format!("{zero} {guid} {zero} {zero} {zero} {zero} {assembly} {zero} 01 00010011");
        let region = format!(
            "0 {guid} {zero} {zero} {zero} {zero} {assembly}
             {zero} 01 00 {zero} {zero} {zero} {zero} {zero} {zero}
             {guid} {zero} {zero} {zero} {zero} {zero} 000 {one}"
        );
        let baseline = format!("{station} {region} 0 {guid} {one} {one} {one} {zero} 01 {zero} 01 0");
        let s = format!(
            "{bl80} {zero} {bl80} {bl80} {zero} {zero} {zero} 0000 00000000
             00 {guid} 00 01010010 {one} 00 {zero} {zero} {zero} {zero} {zero}
             01 00100000 01001000 00010000 0 000001 {one}
             {baseline} {transition} {one} {one} {baseline} 1 {zero} 0 {guid}"
        );
        let data = bits_of(&s);
        let end = s.bytes().filter(|b| matches!(b, b'0' | b'1')).count();
        walk(&mut Bits::new(&data, 0, end))
    }

    #[test]
    fn reads_extended_built_baseline_transition() {
        let guid = "0".repeat(128);
        let common = two_built_baselines(&format!("1 10 0 {guid} 10")).unwrap();
        let compact = two_built_baselines(&format!("1 01 00000010 0 {guid} 10")).unwrap();
        assert_eq!(common.groups, compact.groups);
        assert_eq!(common.definition, compact.definition);
    }

    #[test]
    fn reads_built_baseline_transition_with_additional_ids() {
        let guid = "0".repeat(128);
        let first = two_built_baselines(&format!("1 10 0 {guid} 10")).unwrap();
        let extended = two_built_baselines(&format!(
            "1 01 00000010 1 {guid} 01 00000010 {guid} 00 {guid} 10 {guid}"
        )).unwrap();
        assert_eq!(first.groups, extended.groups);
        assert_eq!(first.definition, extended.definition);
        assert!(two_built_baselines(&format!(
            "1 01 00000010 1 {guid} 01 00000010 {guid} 11 {guid} 10 {guid}"
        )).is_none());
    }

    #[test]
    fn reads_assembly_groups_and_a_target() {
        let bl80 = "01 01010000";
        let rest = "00 00000000 00000000 10111110 00000100";
        let object = format!("{bl80} {bl80} {rest}");
        let zeros = "10 10 10";
        // Group 1 with two nodes (BL 80 continues it), BL 1, group 2 with
        // one node, BL 0; then a 0x1017 item with one object, BL 0, B, no
        // choices, BL index 3.
        let s = format!(
            "{object} {object} {zeros} {bl80} {bl80} {rest} {object} {zeros} 01 00000001
             {object} {object} {zeros} 10
             00 00010111 00010000 00000000 00000000 10 01 00000001 {object} 10 0 0 01 00000011"
        );
        let b = bits_of(&s);
        let len = s.bytes().filter(|b| *b == b'0' || *b == b'1').count();
        let mut bits = Bits::new(&b, 0, len);
        assert_eq!(assembly(&mut bits), Some(vec![vec![0, 0], vec![0]]));
        assert_eq!(target(&mut bits), Some(Some((1, false))));
        assert_eq!(bits.pos, len);
    }
}
