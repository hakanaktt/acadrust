//! Profile views and the profile label groups a view shows.

use super::super::profile::ProfileViewFrame;
use super::alignment::{rewritable, rewrite_with_views};
use super::label_group_edit::same_record_bits;
use super::profile::identifier;
use super::site::default_style_of;
use super::support::*;
use super::bands::{BandKind, ProfileViewBand, Resolved};
use super::tree::{ensure_point_tree, style, Component, Shared, Style, Value as StyleValue, DEFAULT_STYLE_ID, KEY_STYLES};
use crate::classes::aec::civil::alignment::KeyValue;
use crate::classes::aec::civil::style::{view_key, view_settings_from};
use crate::classes::aec::civil::{ProfileViewStyleSettings, ProfileViewTicks};
use crate::classes::ToolsetEntity;
use crate::classes::aec::civil::ProfilePiece;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::types::{Color, DxfVersion, Handle, Vector2};
use crate::CadDocument;

/// Style tree key of the profile view style collection.
const KEY_PROFILE_VIEW_STYLES: i32 = 53;
/// Style tree key of the profile label set collection.
const KEY_PROFILE_LABEL_SETS: i32 = 96;

/// The two class words after `BL 80` and two bits `11` that every graph
/// record of the samples holds.
const GRAPH_WORDS: [i32; 2] = [357_877_592, 142_348_576];
/// The graph keys: empty lists (types 0x0C, 0x0B and 0x19, `BL 0`) and
/// the byte key 0x0301BA08 = 1.
const GRAPH_KEYS: [u32; 6] = [0x0C01_BA06, 0x0C01_BA05, 0x0B01_BA07, 0x0301_BA08, 0x1901_BA0A, 0x0C01_BA04];
/// The view's range word, stored twice: the same in every view with an
/// automatic range, plus [`USER_STATIONS`] and [`USER_ELEVATIONS`] for a
/// user-specified station or elevation range.
const VIEW_RANGE_WORD: u32 = 0x8000_0420;
const USER_STATIONS: u32 = 0x1000;
const USER_ELEVATIONS: u32 = 0x2000;
/// The title the default view style gives a view: the parent alignment's
/// name through a format code.
const TITLE: &str = "Profile View of  <[67194883(2449)]>";
/// Vertical exaggeration of the default view style.
const VERTICAL_SCALE: f64 = 10.0;
/// The view style key holding the vertical exaggeration (VS11 to VS13).
const KEY_EXAGGERATION: u32 = view_key::EXAGGERATION;
/// Text ids this crate gives the view styles it adds (the first one, then
/// one more than the highest in the collection).
const FIRST_STYLE_TEXT_ID: u32 = 0x8003_0001;
/// The default range: the stations extend this far before the
/// alignment's start and past its end; the elevations, rounded out to
/// [`ELEVATION_STEP`], this far below and above the profiles.
const STATION_MARGIN: f64 = 200.0;
/// The automatic stations are rounded out to this step (an alignment
/// ending at 211.12 gives a view to 500, PB04).
const STATION_STEP: f64 = 100.0;
const ELEVATION_STEP: f64 = 10.0;
const ELEVATION_MARGIN: f64 = 20.0;

/// A value of the view's graph record that follows its range.
#[derive(Clone, Copy)]
enum Value {
    Width,
    HalfWidth,
    Height,
    HalfHeight,
    StationMin,
    StationMax,
    ElevationMin,
    ElevationMax,
    Fixed(f64),
}

impl Value {
    fn of(self, f: &ProfileViewFrame) -> f64 {
        let (w, h) = (f.station_max - f.station_min, f.elevation_max - f.elevation_min);
        match self {
            Value::Width => w,
            Value::HalfWidth => w / 2.0,
            Value::Height => h,
            Value::HalfHeight => h / 2.0,
            Value::StationMin => f.station_min,
            Value::StationMax => f.station_max,
            Value::ElevationMin => f.elevation_min,
            Value::ElevationMax => f.elevation_max,
            Value::Fixed(v) => v,
        }
    }
}

/// A piece of the view's graph record after the vertical scale.
enum Piece {
    /// A constant run (the same in every sample).
    Bits(&'static str),
    /// A `BD` from the view's range.
    Value(Value),
    /// The view title (`BL` byte count, UTF-16 with its terminator).
    Title,
    /// An axis title in the same form.
    Text(&'static str),
    /// `BL` the number of network parts drawn in the view.
    Parts,
}

/// The graph record after the vertical scale: the graph's title and
/// frame, then its four axes (left and right titled "Elevation", bottom
/// and top titled "Station": lengths, tick spacings and title positions
/// from the range, a title offset of 1/12 and height of 1/48, the left
/// title turned 270 degrees), the range again and four values 10. The
/// constant runs are the default view style's settings: WV01 to WV04
/// differ only in the values named here.
// ponytail: the runs between the values are not split into fields; name
// them once a view with other graph settings is written.
const GRAPH: &[Piece] = &[
    Piece::Bits("10100000010000000000100000000000000000"),
    Piece::Title,
    Piece::Bits("10"),
    Piece::Value(Value::HalfWidth),
    Piece::Value(Value::Height),
    Piece::Bits("1010"),
    Piece::Value(Value::Fixed(1.0 / 6.0)),
    Piece::Bits("10"),
    Piece::Value(Value::Fixed(1.0 / 12.0)),
    Piece::Bits("10100100001000"),
    Piece::Value(Value::StationMin),
    Piece::Value(Value::ElevationMin),
    Piece::Bits("10"),
    Piece::Value(Value::StationMin),
    Piece::Value(Value::ElevationMin),
    Piece::Bits("10"),
    Piece::Value(Value::StationMax),
    Piece::Value(Value::ElevationMax),
    Piece::Bits("100100000110010000000110101010"),
    Piece::Value(Value::Height),
    Piece::Bits("1010"),
    Piece::Value(Value::Height),
    Piece::Bits("101010100100000100"),
    Piece::Text("Elevation"),
    Piece::Bits("1010"),
    Piece::Value(Value::HalfHeight),
    Piece::Bits("10"),
    Piece::Value(Value::Fixed(-1.0 / 12.0)),
    Piece::Bits("1010"),
    Piece::Value(Value::Fixed(1.0 / 48.0)),
    Piece::Bits("10"),
    Piece::Value(Value::Fixed(4.712389)),
    Piece::Bits("0100001000010000001010101010101010101010101010010000001000000000000000001010101010101010101001000001010100000100"),
    Piece::Value(Value::Width),
    Piece::Bits("101010"),
    Piece::Value(Value::Height),
    Piece::Bits("1010"),
    Piece::Value(Value::Height),
    Piece::Bits("101010100100000100"),
    Piece::Text("Elevation"),
    Piece::Bits("10"),
    Piece::Value(Value::Width),
    Piece::Value(Value::HalfHeight),
    Piece::Bits("10"),
    Piece::Value(Value::Fixed(1.0 / 12.0)),
    Piece::Bits("1010"),
    Piece::Value(Value::Fixed(1.0 / 48.0)),
    Piece::Bits("100001001010110110000001001001001101111110110010000111111001001111110100001000010000100010"),
    Piece::Value(Value::Height),
    Piece::Bits("10"),
    Piece::Value(Value::Width),
    Piece::Bits("1010"),
    Piece::Value(Value::Width),
    Piece::Bits("10101010100100000100"),
    Piece::Text("Station"),
    Piece::Bits("10"),
    Piece::Value(Value::HalfWidth),
    Piece::Value(Value::Height),
    Piece::Bits("1010"),
    Piece::Value(Value::Fixed(1.0 / 12.0)),
    Piece::Bits("10"),
    Piece::Value(Value::Fixed(1.0 / 48.0)),
    Piece::Bits("10100100001000010001000010101010101010101010101010010000001000000000000000001010101010101010101001000001010100100000101010"),
    Piece::Value(Value::Width),
    Piece::Bits("1010"),
    Piece::Value(Value::Width),
    Piece::Bits("10101010100100000100"),
    Piece::Text("Station"),
    Piece::Bits("10"),
    Piece::Value(Value::HalfWidth),
    Piece::Bits("101010"),
    Piece::Value(Value::Fixed(-1.0 / 12.0)),
    Piece::Bits("10"),
    Piece::Value(Value::Fixed(1.0 / 48.0)),
    Piece::Bits("10100100000010"),
    Piece::Value(Value::StationMin),
    Piece::Value(Value::ElevationMin),
    Piece::Bits("10"),
    Piece::Value(Value::StationMin),
    Piece::Value(Value::ElevationMin),
    Piece::Bits("10"),
    Piece::Value(Value::StationMax),
    Piece::Value(Value::ElevationMax),
    Piece::Bits("100101010100"),
    Piece::Value(Value::Fixed(10.0)),
    Piece::Value(Value::Fixed(10.0)),
    Piece::Value(Value::Fixed(10.0)),
    Piece::Value(Value::Fixed(10.0)),
    Piece::Bits("1010"),
    Piece::Parts,
    Piece::Bits("10101010010000000110010000001010010000001110010000010010100001011111000000100"),
];

/// A network part drawn in a profile view
/// (`AECC_GRAPH_PROFILE_NETWORK_PART`, in model space): a constant run
/// (DU01, DW01: every one the same); references soft 0 and the part
/// (hard); texts "AeccImpGraphProfileNetworkPart", "", "". The view lists
/// it among its items and at the end of its references.
pub(super) fn write_drawn_part(doc: &mut CadDocument, common: EntityCommon, part: u64) -> Result<Handle, DxfError> {
    const RUN: &str = "01010100001001010100000101010000100000000100010111110000001000010000010010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001011111000000100";
    let strings = ["AeccImpGraphProfileNetworkPart", "", ""].iter().map(|s| s.to_string()).collect();
    put_entity(doc, "AECC_GRAPH_PROFILE_NETWORK_PART", common, |w| bits(w, RUN), Body { refs: vec![soft_pointer(0), hard_pointer(part)], strings })
}

pub(super) fn text(w: &mut DwgMergedWriter, s: &str) {
    let mut bytes: Vec<u8> = s.encode_utf16().flat_map(u16::to_le_bytes).collect();
    bytes.extend([0, 0]);
    w.write_bit_long(bytes.len() as i32);
    w.write_bytes(&bytes);
}

pub(super) fn point(w: &mut DwgMergedWriter, p: Vector2) {
    w.write_bit_double(p.x);
    w.write_bit_double(p.y);
    w.write_bit_double(0.0);
}

/// A profile a view draws: its record and its style.
struct Shown {
    handle: u64,
    style: u64,
}

/// The profile view record (`AECC_PROFILE_VIEW`):
///
/// ```text
/// BL 80, 2 bits 11, the class words, BL 5, BL 6, the graph keys,
/// BL 0 (byte form), 121 zero bits
/// 3BD origin, 9 BD (identity), BD 1
/// RC n profiles, n x 5 bits (11001 the first, 10000 the next ones)
/// BL 0, B 1, 3BD origin, BL 2, BL text id
/// 3BD min, 3BD min, 3BD max, twice (station, elevation, 0)
/// BL 528, the title (BL byte count, UTF-16), BL 0
/// 7 BD (half width, height, 0, 0, 1/6, 0, 1/12)
/// BL 0, 0, 8, 1, 2, text id
/// 3BD origin, BD 0, 0, 0, 1, BD vertical scale, then [`GRAPH`]
/// references: soft 0, hard owner 0, style (hard), alignment (hard), per
///   profile {profile (soft), its style (hard), hard 0}, hard 0 x 4,
///   soft 0, hard 0
/// texts: "", "", name, "", name, ""
/// ```
///
/// Written with the samples' origins, ranges and profiles the record
/// equals theirs bit for bit.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn write_view(doc: &mut CadDocument, common: EntityCommon, name: &str, frame: &ProfileViewFrame, user: (bool, bool), style: u64, alignment: Handle, profiles: &[Shown], bands: &[Resolved], parts: &[u64]) -> Result<Handle, DxfError> {
    let word = (VIEW_RANGE_WORD | if user.0 { USER_STATIONS } else { 0 } | if user.1 { USER_ELEVATIONS } else { 0 }) as i32;
    let mut refs: Vec<Ref> = bands.iter().map(|_| hard_pointer(0)).collect();
    refs.extend([soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0), hard_pointer(style), hard_pointer(alignment.value())]);
    for p in profiles {
        refs.extend([soft_pointer(p.handle), hard_pointer(p.style), hard_pointer(0)]);
    }
    for g in parts {
        refs.extend([soft_pointer(*g), hard_pointer(0), hard_pointer(0)]);
    }
    for b in bands {
        refs.extend([hard_pointer(b.style), soft_pointer(b.band.data_source.map_or(0, |h| h.value())), hard_pointer(alignment.value()), hard_pointer(b.profile1), hard_pointer(b.profile2)]);
    }
    refs.extend([hard_pointer(0), hard_pointer(0), hard_pointer(0), hard_pointer(0), soft_pointer(0), hard_pointer(0)]);
    refs.extend(parts.iter().map(|g| soft_pointer(*g)));
    let strings = ["", "", name, "", name, ""].iter().map(|s| s.to_string()).collect();
    let origin = frame.origin;
    let lo = Vector2::new(frame.station_min, frame.elevation_min);
    let hi = Vector2::new(frame.station_max, frame.elevation_max);
    put_entity(
        doc,
        "AECC_PROFILE_VIEW",
        common,
        |w| {
            w.write_bit_long(80);
            bits(w, "11");
            for v in GRAPH_WORDS {
                w.write_bit_long(v);
            }
            w.write_bit_long(5);
            w.write_bit_long(GRAPH_KEYS.len() as i32);
            for k in GRAPH_KEYS {
                w.write_bit_long(k as i32);
                let values = super::bands::key_values(k, bands);
                match k >> 24 {
                    3 => bits(w, "00000001"),
                    0x0C => {
                        w.write_bit_long(values.len() as i32);
                        values.iter().for_each(|v| w.write_bit_double(*v));
                    }
                    _ => {
                        w.write_bit_long(values.len() as i32);
                        values.iter().for_each(|v| w.write_bit_long(*v as i32));
                    }
                }
            }
            bl_byte(w, 0);
            bits(w, &"0".repeat(121));
            point(w, origin);
            for v in [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0] {
                w.write_bit_double(v);
            }
            bits(w, &format!("{:08b}", profiles.len() + parts.len()));
            for i in 0..profiles.len() + parts.len() {
                bits(w, if i == 0 { "11001" } else { "10000" });
            }
            w.write_bit_long(bands.len() as i32);
            super::bands::write_items(w, bands);
            w.write_bit(true);
            point(w, origin);
            w.write_bit_long(2);
            w.write_bit_long(word);
            for p in [lo, lo, hi, lo, lo, hi] {
                point(w, p);
            }
            w.write_bit_long(528);
            text(w, TITLE);
            w.write_bit_long(0);
            for v in [(hi.x - lo.x) / 2.0, hi.y - lo.y, 0.0, 0.0, 1.0 / 6.0, 0.0, 1.0 / 12.0] {
                w.write_bit_double(v);
            }
            for v in [0, 0, 8, 1, 2, word] {
                w.write_bit_long(v);
            }
            point(w, origin);
            for v in [0.0, 0.0, 0.0, 1.0, frame.vertical_scale] {
                w.write_bit_double(v);
            }
            for piece in GRAPH {
                match piece {
                    Piece::Bits(b) => bits(w, b),
                    Piece::Value(v) => w.write_bit_double(v.of(frame)),
                    Piece::Title => text(w, TITLE),
                    Piece::Text(t) => text(w, t),
                    Piece::Parts => w.write_bit_long(parts.len() as i32),
                }
            }
        },
        Body { refs, strings },
    )
}

/// The run every profile label group opens with (the four kinds share it).
/// The run band label groups open with too.
pub(super) const GROUP_HEADER: &str = HEADER;
const HEADER: &str = "01010100001001010100000101010000100000000100010111110000001000010000010010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000101010000010101000000000000000000000010111110000001000011111111111111111111111100000000010";
/// A label of a line label group, before and after its tangent's entity
/// id (`BL`).
const LINE: (&str, &str) = ("010000001100000110101111111100000000000110100000000000001100001111110000000000000000100000000000000000000000000000000000000000000000000011100000001111110000110001111111000000000000000001", "000000000100000000100010000000000000000000000100000010000011000111111100000000000000000100000110101111111100000000000110101010");
/// A label of a crest or sag curve label group, around its curve's id.
const CURVE: (&str, &str) = ("01000000100000011010111111110000000000011010000000000000110100111111000000000000000001", "000000000100000001000010000000000000000000000100000010000011010011111100000000000000000100000110101111111100000000000110101010");
/// The two labels of a PVI label group: at the profile's start (around its
/// first tangent's id) and at its end (around its last tangent's id).
const PVI_START: (&str, &str) = ("01000000110000110011111111000000000000000001", "0000011010111111110000000000011010000000000000110010111111000000000000000001100000000001000000001100100000000000000000000001000000110000110010111111000000000000000001000011001111111100000000000000000100000110101111111100000000000110101010");
const PVI_END: (&str, &str) = ("01000000110000011010111111110000000000011010000000000000110011111111000000000000000001100000110010111111000000000000000001", "0000000001000000001100100000000000000000000001000000110000110010111111000000000000000001000011001111111100000000000000000100000110101111111100000000000110101010");
/// What follows the labels, by kind of group.
const LINE_END: &str = "0100000001000001001010110100000000000000111101010001010100000001000000000000000000000000000000000000000000000000001100000000111111101000010101010101010101010101010101010101010101010101101101010011111100010101010101010101010101010101010101010101010101110001010011111111110100101010000010101000000000000000000000010111110000001000001011111000000100";
const CURVE_END: &str = "0100000001000001001110110100000000000000111101010001010100000001000000000000000000000000000000000000000000000000001100000000111111101000010101010101010101010101010101010101010101010101101101010011111100010101010101010101010101010101010101010101010101110001010011111111110100101010000010101000000000000000000000010111110000001000001011111000000100";
const PVI_END_GROUP: &str = "01000000010000010100101101000000000000001111010100010101000000010000000000000000000000000000000000000000000000000011000000001111110000000000000000000000000000000000000000000000000001011001010000001000010101010101010101010101010101010101010101010101101101010011111100010101010101010101010101010101010101010101010101110001010011111111110100101010000010101000000000000000000000010111110000001000001011111000000100";

/// The profile label groups a view gets for each profile.
#[derive(Clone, Copy)]
enum Group {
    Line,
    Pvi,
    Sag,
    Crest,
}

impl Group {
    const ALL: [Group; 4] = [Group::Line, Group::Pvi, Group::Sag, Group::Crest];

    fn dxf(self) -> &'static str {
        match self {
            Group::Line => "AECC_VALIGNMENT_LINE_LABEL_GROUP",
            Group::Pvi => "AECC_VALIGNMENT_PVI_LABEL_GROUP",
            Group::Sag => "AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP",
            Group::Crest => "AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP",
        }
    }

    fn class_text(self) -> &'static str {
        match self {
            Group::Line => "AeccImpVAlignmentLineLabeling",
            Group::Pvi => "AeccImpVAlignmentPVILabeling",
            Group::Sag => "AeccImpVAlignmentSagCurveLabeling",
            Group::Crest => "AeccImpVAlignmentCrestCurveLabeling",
        }
    }

    /// Index of the group's label style among the profile label set's
    /// references (line, PVI, sag curve, crest curve after a null one).
    fn style_index(self) -> usize {
        match self {
            Group::Line => 1,
            Group::Pvi => 2,
            Group::Sag => 3,
            Group::Crest => 4,
        }
    }
}

/// A profile label group (an entity in model space):
///
/// ```text
/// HEADER, BL n, n labels (the kind's template around the labelled
/// entity's id), the kind's end
/// references: soft 0, soft 0, profile (soft), label style (hard), view
///   (soft), per label {profile (hard), view (soft)}
/// texts: the kind's class text, four empty texts
/// ```
///
/// The groups of WV01, WV02 and WV03 (two and four line labels, the PVI
/// labels, none to two curve labels) are reproduced bit for bit.
fn write_group(doc: &mut CadDocument, common: EntityCommon, kind: Group, ids: &[i32], profile: u64, style: u64, view: u64) -> Result<Handle, DxfError> {
    let mut refs = vec![soft_pointer(0), soft_pointer(0), soft_pointer(profile), hard_pointer(style), soft_pointer(view)];
    for _ in ids {
        refs.extend([hard_pointer(profile), soft_pointer(view)]);
    }
    let mut strings = vec![kind.class_text().to_string()];
    strings.extend((0..4).map(|_| String::new()));
    put_entity(
        doc,
        kind.dxf(),
        common,
        |w| {
            bits(w, HEADER);
            w.write_bit_long(ids.len() as i32);
            for (i, id) in ids.iter().enumerate() {
                let (before, after) = match kind {
                    Group::Line => LINE,
                    Group::Sag | Group::Crest => CURVE,
                    Group::Pvi if i == 0 => PVI_START,
                    Group::Pvi => PVI_END,
                };
                bits(w, before);
                w.write_bit_long(*id);
                bits(w, after);
            }
            bits(
                w,
                match kind {
                    Group::Line => LINE_END,
                    Group::Pvi => PVI_END_GROUP,
                    Group::Sag | Group::Crest => CURVE_END,
                },
            );
        },
        Body { refs, strings },
    )
}

/// The settings of the application's default profile view style, in
/// stored order: the graph's title, axes, ticks, grid and annotation
/// settings (the 16 keys of type 0x10 refer to the text style "Standard";
/// the type 0x18 texts are label format codes).
#[expect(clippy::approx_constant, reason = "1.5707963 is the angle as the application stores it; FRAC_PI_2 would write different bytes")]
fn view_style_keys() -> Vec<(u32, StyleValue)> {
    vec![
        (0x1001_6114, StyleValue::Reference(Shared::Standard)),
        (0x1001_6301, StyleValue::Reference(Shared::Standard)),
        (0x0301_9001, StyleValue::Byte(0)),
        (0x0301_650A, StyleValue::Byte(0)),
        (0x0D01_6429, StyleValue::Long(2)),
        (0x0901_6320, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0201_630C, StyleValue::Double(100.0)),
        (0x0201_620D, StyleValue::Double(1.0 / 48.0)),
        (0x0201_610E, StyleValue::Double(2.5)),
        (0x0101_600F, StyleValue::Long(3)),
        (0x1801_640A, StyleValue::Wide("<[33607712(2097|2474|2387|2433|2593|2609|2657|2674|2689|2706|2721|2707|2803|2817)]>")),
        (0x0D01_6228, StyleValue::Long(2)),
        (0x0D01_6327, StyleValue::Long(2)),
        (0x0301_6507, StyleValue::Byte(1)),
        (0x0D01_6426, StyleValue::Long(5)),
        (0x0201_6408, StyleValue::Double(1.0 / 120.0)),
        (0x0201_631A, StyleValue::Double(0.0)),
        (0x1801_630B, StyleValue::Wide("<[33607712(2097|2474|2387|2433|2593|2609|2657|2674|2689|2706|2721|2707|2803|2817)]>")),
        (0x0201_6309, StyleValue::Double(1.0 / 240.0)),
        (0x0101_600C, StyleValue::Long(2)),
        (0x0400_1008, StyleValue::Text("")),
        (0x1801_610A, StyleValue::Wide("<[33652743(2097|2387|2433|2593|2609|2657|2803|2817)]>")),
        (0x0202_1124, StyleValue::Double(1.0 / 120.0)),
        (0x0D01_6500, StyleValue::Long(8)),
        (0x0D01_6412, StyleValue::Long(5)),
        (0x0901_621B, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0201_6207, StyleValue::Double(1.0 / 48.0)),
        (0x0D01_6203, StyleValue::Long(1)),
        (0x0201_6108, StyleValue::Double(1.0 / 120.0)),
        (0x0201_6009, StyleValue::Double(1.0 / 48.0)),
        (0x1001_6419, StyleValue::Reference(Shared::Standard)),
        (0x0301_6501, StyleValue::Byte(0)),
        (0x0201_6424, StyleValue::Double(1.0 / 120.0)),
        (0x0201_6413, StyleValue::Double(0.0)),
        (0x0901_6416, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0D01_6310, StyleValue::Long(5)),
        (0x0201_6215, StyleValue::Double(0.0)),
        (0x0D01_6211, StyleValue::Long(5)),
        (0x0D01_6112, StyleValue::Long(5)),
        (0x0201_6017, StyleValue::Double(2.0)),
        (0x1001_6119, StyleValue::Reference(Shared::Standard)),
        (0x1801_6302, StyleValue::Wide("Station")),
        (0x0901_6204, StyleValue::Point([1.0 / 12.0, 0.0, 0.0])),
        (0x0201_6113, StyleValue::Double(4.712389)),
        (0x0901_6116, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0D01_6010, StyleValue::Long(5)),
        (0x0201_6014, StyleValue::Double(0.0)),
        (0x0400_1010, StyleValue::Text("")),
        (0x0100_1017, StyleValue::Long(53)),
        (0x1001_6314, StyleValue::Reference(Shared::Standard)),
        (0x0301_650C, StyleValue::Byte(1)),
        (0x0201_640D, StyleValue::Double(1.0 / 48.0)),
        (0x0201_631F, StyleValue::Double(0.0)),
        (0x0201_630E, StyleValue::Double(25.0)),
        (0x0201_620F, StyleValue::Double(1.0 / 120.0)),
        (0x0901_6003, StyleValue::Point([0.0, 1.0 / 6.0, 0.0])),
        (0x0101_6011, StyleValue::Long(2)),
        (0x1002_111E, StyleValue::Reference(Shared::Standard)),
        (0x1001_6201, StyleValue::Reference(Shared::Standard)),
        (0x0301_6509, StyleValue::Byte(1)),
        (0x0D01_6428, StyleValue::Long(2)),
        (0x0D01_6505, StyleValue::Long(0)),
        (0x0D01_6329, StyleValue::Long(2)),
        (0x0201_620C, StyleValue::Double(10.0)),
        (0x0201_610D, StyleValue::Double(1.0 / 48.0)),
        (0x0101_600E, StyleValue::Long(2)),
        (0x1801_630A, StyleValue::Wide("<[33607712(2097|2474|2387|2433|2593|2609|2657|2674|2689|2706|2721|2707|2803|2817)]>")),
        (0x1001_641E, StyleValue::Reference(Shared::Standard)),
        (0x0D01_6227, StyleValue::Long(2)),
        (0x0D01_6128, StyleValue::Long(2)),
        (0x0301_6506, StyleValue::Byte(1)),
        (0x0D01_6502, StyleValue::Long(32)),
        (0x0901_641B, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0201_6407, StyleValue::Double(1.0 / 48.0)),
        (0x0D01_6403, StyleValue::Long(1)),
        (0x0D01_6326, StyleValue::Long(5)),
        (0x0201_6308, StyleValue::Double(1.0 / 120.0)),
        (0x0201_621A, StyleValue::Double(0.0)),
        (0x1801_620B, StyleValue::Wide("<[33652743(2097|2387|2433|2593|2609|2657|2803|2817)]>")),
        (0x0201_6209, StyleValue::Double(1.0 / 240.0)),
        (0x0201_600B, StyleValue::Double(1.0 / 12.0)),
        (0x0D01_6007, StyleValue::Long(1)),
        (0x1802_1125, StyleValue::Wide("<[33640457(2097|2387|2433|2593|2609|2657|2803|2817)]>")),
        (0x0D02_1129, StyleValue::Long(2)),
        (0x0202_1123, StyleValue::Double(1.0 / 240.0)),
        (0x0301_6503, StyleValue::Byte(1)),
        (0x0201_6415, StyleValue::Double(0.0)),
        (0x0D01_6411, StyleValue::Long(5)),
        (0x0D01_6312, StyleValue::Long(5)),
        (0x0901_611B, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0201_6107, StyleValue::Double(1.0 / 48.0)),
        (0x0D01_6103, StyleValue::Long(1)),
        (0x1801_600A, StyleValue::Wide("Profile View of  <[67194883(2449)]>")),
        (0x0301_6008, StyleValue::Byte(0)),
        (0x0201_6019, StyleValue::Double(2.0)),
        (0x1801_6425, StyleValue::Wide("<[33607712(2097|2474|2387|2433|2593|2609|2657|2674|2689|2706|2721|2707|2803|2817)]>")),
        (0x1001_6319, StyleValue::Reference(Shared::Standard)),
        (0x0D02_1126, StyleValue::Long(5)),
        (0x0201_6423, StyleValue::Double(1.0 / 240.0)),
        (0x0901_6404, StyleValue::Point([0.0, -0.08333333333333333, 0.0])),
        (0x0201_6324, StyleValue::Double(1.0 / 120.0)),
        (0x0201_6313, StyleValue::Double(0.0)),
        (0x0901_6316, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0D01_6210, StyleValue::Long(5)),
        (0x0201_6115, StyleValue::Double(0.0)),
        (0x0D01_6111, StyleValue::Long(5)),
        (0x0201_6016, StyleValue::Double(0.0)),
        (0x0902_1120, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0201_640F, StyleValue::Double(1.0 / 120.0)),
        (0x1801_6202, StyleValue::Wide("Elevation")),
        (0x0901_6104, StyleValue::Point([-0.08333333333333333, 0.0, 0.0])),
        (0x0201_6013, StyleValue::Double(0.0)),
        (0x1600_101F, StyleValue::Time),
        (0x1001_6214, StyleValue::Reference(Shared::Standard)),
        (0x1001_6401, StyleValue::Reference(Shared::Standard)),
        (0x0301_650B, StyleValue::Byte(1)),
        (0x0901_6420, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0201_640C, StyleValue::Double(100.0)),
        (0x0201_630D, StyleValue::Double(1.0 / 48.0)),
        (0x0201_620E, StyleValue::Double(2.5)),
        (0x0201_610F, StyleValue::Double(1.0 / 120.0)),
        (0x1001_6101, StyleValue::Reference(Shared::Standard)),
        (0x1001_6002, StyleValue::Reference(Shared::Standard)),
        (0x0301_6508, StyleValue::Byte(0)),
        (0x0D01_6427, StyleValue::Long(2)),
        (0x0D01_6328, StyleValue::Long(2)),
        (0x0D01_6504, StyleValue::Long(1)),
        (0x0201_641A, StyleValue::Double(0.0)),
        (0x1801_640B, StyleValue::Wide("<[33607712(2097|2474|2387|2433|2593|2609|2657|2674|2689|2706|2721|2707|2803|2817)]>")),
        (0x0201_6409, StyleValue::Double(1.0 / 240.0)),
        (0x0201_610C, StyleValue::Double(10.0)),
        (0x0101_600D, StyleValue::Long(2)),
        (0x0400_101A, StyleValue::Text("AeccDbGraphProfile")),
        (0x1801_620A, StyleValue::Wide("<[33652743(2097|2387|2433|2593|2609|2657|2803|2817)]>")),
        (0x1001_631E, StyleValue::Reference(Shared::Standard)),
        (0x0D01_6127, StyleValue::Long(2)),
        (0x0901_631B, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0201_6307, StyleValue::Double(1.0 / 48.0)),
        (0x0D01_6303, StyleValue::Long(1)),
        (0x0201_6208, StyleValue::Double(1.0 / 120.0)),
        (0x0201_611A, StyleValue::Double(0.0)),
        (0x1801_610B, StyleValue::Wide("<[33652743(2097|2387|2433|2593|2609|2657|2803|2817)]>")),
        (0x0201_6109, StyleValue::Double(1.0 / 240.0)),
        (0x0D01_6006, StyleValue::Long(0)),
        (0x0201_600A, StyleValue::Double(2.0)),
        (0x0D01_6410, StyleValue::Long(5)),
        (0x0201_6315, StyleValue::Double(0.0)),
        (0x0D01_6311, StyleValue::Long(5)),
        (0x0D01_6212, StyleValue::Long(5)),
        (0x0201_6018, StyleValue::Double(2.0)),
        (0x1801_6325, StyleValue::Wide("<[33607712(2097|2474|2387|2433|2593|2609|2657|2674|2689|2706|2721|2707|2803|2817)]>")),
        (0x1001_6219, StyleValue::Reference(Shared::Standard)),
        (0x0202_111F, StyleValue::Double(0.0)),
        (0x1801_6402, StyleValue::Wide("Station")),
        (0x0201_6323, StyleValue::Double(1.0 / 240.0)),
        (0x0901_6304, StyleValue::Point([0.0, 1.0 / 12.0, 0.0])),
        (0x0201_6213, StyleValue::Double(1.5707963)),
        (0x0901_6216, StyleValue::Point([0.0, 0.0, 0.0])),
        (0x0D01_6110, StyleValue::Long(5)),
        (0x0201_6015, StyleValue::Double(0.0)),
        (0x1001_6414, StyleValue::Reference(Shared::Standard)),
        (0x0201_641F, StyleValue::Double(0.0)),
        (0x0201_640E, StyleValue::Double(25.0)),
        (0x0201_630F, StyleValue::Double(1.0 / 120.0)),
        (0x1801_6102, StyleValue::Wide("Elevation")),
        (0x0101_6012, StyleValue::Long(2)),
        (0x0201_6001, StyleValue::Double(10.0)),
        (0x1600_101E, StyleValue::Time),
    ]
}

/// The plan components of the default profile view style: `(index,
/// visible, color index)`, 256 for ByLayer; lineweight and linetype
/// ByBlock, linetype scale 1.
const VIEW_STYLE_COMPONENTS: [(i32, bool, u16); 36] = [(0, true, 4), (1, true, 3), (2, true, 3), (3, true, 3), (4, false, 3), (5, true, 3), (6, true, 3), (7, true, 3), (8, true, 3), (9, true, 3), (10, false, 3), (11, true, 3), (12, true, 3), (13, true, 2), (14, true, 2), (15, true, 2), (16, false, 2), (17, true, 2), (18, true, 2), (19, true, 2), (20, true, 2), (21, true, 2), (22, false, 2), (23, true, 2), (24, true, 2), (37, true, 9), (38, false, 8), (39, true, 9), (40, false, 8), (44, true, 4), (47, true, 2), (48, true, 2), (49, true, 2), (50, true, 2), (53, false, 6), (54, true, 256)];

/// A profile view style (`AECC_PROFILE_VIEW_STYLE`): the style layout of
/// `tree.rs` with [`view_style_keys`] and the plan components
/// [`VIEW_STYLE_COMPONENTS`], no class data. With these the collection
/// (style tree key 53, listing the default style) and the default style
/// (id 30) equal WV01's records apart from the dates and the users.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn view_style(doc: &mut CadDocument, handle: Handle, owner: Handle, id: i32, children: &[(i32, Handle)], own: u64, layer: u64, by_block: u64) -> Result<(), DxfError> {
    view_style_named(doc, handle, owner, id, "", &ProfileViewStyleSettings::default(), children, own, layer, by_block)
}

/// The application's default profile view style settings (the values of
/// [`view_style_keys`]; text styles 0, the drawing's "Standard").
impl Default for ProfileViewStyleSettings {
    fn default() -> Self {
        let keys = view_style_keys();
        let get = |key: u32| match keys.iter().find(|(k, _)| *k == key)?.1 {
            StyleValue::Double(v) => Some(KeyValue::Double(v)),
            StyleValue::Long(v) => Some(KeyValue::Long(v)),
            StyleValue::Byte(v) => Some(KeyValue::Byte(v)),
            StyleValue::Point(p) => Some(KeyValue::Vector(p)),
            StyleValue::Wide(t) => Some(KeyValue::Text(t.to_string())),
            _ => None,
        };
        view_settings_from(&get, &|_| Some(0)).expect("the default profile view style holds every setting")
    }
}

/// The keys of `settings` (see [`view_key`]): a text style 0 is the
/// drawing's "Standard".
fn view_settings_values(s: &ProfileViewStyleSettings) -> Vec<(u32, StyleValue)> {
    use view_key::*;
    let style_of = |h: u64| StyleValue::Reference(if h == 0 { Shared::Standard } else { Shared::Record(h) });
    let point = |p: [f64; 2]| StyleValue::Point([p[0], p[1], 0.0]);
    let flag = |b: bool| StyleValue::Byte(u8::from(b));
    let t = &s.title;
    let mut out = vec![
        (EXAGGERATION, StyleValue::Double(s.vertical_exaggeration)),
        (RIGHT_TO_LEFT, flag(s.right_to_left)),
        (TITLE_TEXT, StyleValue::WideString(t.text.clone())),
        (TITLE_STYLE, style_of(t.text_style)),
        (TITLE_OFFSET, point(t.offset)),
        (TITLE_LOCATION, StyleValue::Long(t.location)),
        (TITLE_JUSTIFICATION, StyleValue::Long(t.justification)),
        (TITLE_BORDER, flag(t.border)),
        (TITLE_BORDER_GAP, StyleValue::Double(t.border_gap)),
        (TITLE_HEIGHT, StyleValue::Double(t.text_height)),
    ];
    for (keys, values) in [(PADDING, s.grid.padding), (AXIS_OFFSET, s.grid.axis_offset)] {
        out.extend(keys.into_iter().zip(values).map(|(k, v)| (k, StyleValue::Double(v))));
    }
    for (keys, l) in GRID_LINES.into_iter().zip([s.grid.horizontal, s.grid.vertical]) {
        out.extend(keys.into_iter().zip([l.omit_in_padding, l.clip_to_highest_profile, l.clip]).map(|(k, v)| (k, flag(v))));
    }
    for (g, a) in (1..).zip([&s.left, &s.right, &s.top, &s.bottom]) {
        if let Some(k) = SHOW[g as usize - 1] {
            out.push((k, flag(a.show_ticks_and_labels)));
        }
        let at = |ty: u32, item: u32| axis(ty, g, item);
        let tt = &a.title;
        out.extend([
            (at(0x18, TITLE[0]), StyleValue::WideString(tt.text.clone())),
            (at(0x10, TITLE[1]), style_of(tt.text_style)),
            (at(0x0D, TITLE[2]), StyleValue::Long(tt.location)),
            (at(0x09, TITLE[3]), point(tt.offset)),
            (at(0x02, TITLE[4]), StyleValue::Double(tt.text_height)),
            (at(0x02, TITLE[5]), StyleValue::Double(tt.rotation)),
        ]);
        let ticks: [(Option<&ProfileViewTicks>, [u32; 8]); 3] = [(Some(&a.major), TICKS[0]), (Some(&a.minor), TICKS[1]), (a.geometry.as_ref().filter(|_| g >= 3), TICKS[2])];
        for (k, items) in ticks.into_iter().filter_map(|(k, items)| Some((k?, items))) {
            if items[0] != 0 {
                out.push((at(0x02, items[0]), StyleValue::Double(k.interval)));
            }
            out.extend([
                (at(0x02, items[1]), StyleValue::Double(k.size)),
                (at(0x02, items[2]), StyleValue::Double(k.text_height)),
                (at(0x18, items[3]), StyleValue::WideString(k.label.clone())),
                (at(0x10, items[4]), style_of(k.text_style)),
                (at(0x09, items[5]), point(k.offset)),
                (at(0x02, items[6]), StyleValue::Double(k.rotation)),
                (at(0x0D, items[7]), StyleValue::Long(k.justification)),
            ]);
        }
    }
    out
}

/// [`view_style`] named `name` (with a text id) with `settings`.
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
fn view_style_named(doc: &mut CadDocument, handle: Handle, owner: Handle, id: i32, name: &str, settings: &ProfileViewStyleSettings, children: &[(i32, Handle)], own: u64, layer: u64, by_block: u64) -> Result<(), DxfError> {
    let plan = VIEW_STYLE_COMPONENTS
        .iter()
        .map(|&(index, visible, color)| Component {
            index,
            visible,
            color: if color == 256 { Color::ByLayer } else { Color::Index(color as u8) },
            lineweight: -2,
            linetype: by_block,
            scale: 1.0,
        })
        .collect();
    let mut values = view_settings_values(settings);
    let keys: Vec<(u32, StyleValue)> = view_style_keys()
        .into_iter()
        .map(|(key, value)| match values.iter().position(|(k, _)| *k == key) {
            Some(i) => values.swap_remove(i),
            None => (key, value),
        })
        .collect();
    let st = Style { name, dxf: "AECC_PROFILE_VIEW_STYLE", id, children, keys: &keys, own, pointer_table: &[], lists: [plan, Vec::new(), Vec::new(), Vec::new()], class_refs: Vec::new() };
    style(doc, handle, owner, st, layer, |_| {})
}

/// Writes the profile view style collection and its default style when
/// the drawing lacks them (and the point tree of a drawing without a
/// style tree).
fn ensure_view_style_tree(doc: &mut CadDocument) -> Result<(), DxfError> {
    if root_node(doc, KEY_STYLES).is_none() && !ensure_point_tree(doc)? {
        return Err(invalid("drawing has a civil tree without a style tree"));
    }
    let styles = root_node(doc, KEY_STYLES).ok_or_else(|| invalid("drawing has no style tree"))?;
    let tree = read_node(doc, styles).ok_or_else(|| invalid("style tree cannot be read"))?;
    if tree.children.iter().any(|c| c.0 == KEY_PROFILE_VIEW_STYLES) {
        return Ok(());
    }
    let layer = doc.layers.get("0").map(|l| l.handle.value()).ok_or_else(|| invalid("drawing has no layer 0"))?;
    let by_block = doc.line_types.get("ByBlock").map(|l| l.handle.value()).ok_or_else(|| invalid("drawing lacks the ByBlock linetype"))?;
    let [head, default] = [(); 2].map(|_| doc.allocate_handle());
    view_style(doc, head, styles, KEY_PROFILE_VIEW_STYLES, &[(DEFAULT_STYLE_ID, default)], default.value(), layer, by_block)?;
    view_style(doc, default, head, DEFAULT_STYLE_ID, &[], 0, layer, by_block)?;
    add_node_child(doc, styles, KEY_PROFILE_VIEW_STYLES, head, "")
}

fn arch(doc: &CadDocument, h: u64) -> Option<&ToolsetEntity> {
    match doc.get_entity(Handle::new(h))? {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a),
            _ => None,
        },
        _ => None,
    }
}

/// The ids a profile's four groups label: its tangents (link order), its
/// first and last tangent (the PVI labels), its sag curves and its crest
/// curves. A curve is a crest where the grade falls across it.
fn labelled(profile: &ToolsetEntity) -> [Vec<i32>; 4] {
    let ids = profile.profile_entity_ids();
    let tangents: Vec<i32> = ids.iter().filter(|e| !e.1).map(|e| e.0).collect();
    let grades: Vec<f64> = profile
        .profile_pieces()
        .iter()
        .filter(|p| p.0 == ProfilePiece::Tangent)
        .map(|(_, p)| (p[p.len() - 1].y - p[0].y) / (p[p.len() - 1].x - p[0].x))
        .collect();
    let (mut sag, mut crest) = (Vec::new(), Vec::new());
    let mut seen = 0;
    for (id, curve, _) in &ids {
        if !curve {
            seen += 1;
            continue;
        }
        // Between the tangent before (`seen - 1`) and the one after.
        match (grades.get(seen.max(1) - 1), grades.get(seen)) {
            (Some(a), Some(b)) if b > a => sag.push(*id),
            _ => crest.push(*id),
        }
    }
    let ends = match (tangents.first(), tangents.last()) {
        (Some(a), Some(b)) => vec![*a, *b],
        _ => Vec::new(),
    };
    [tangents, ends, sag, crest]
}

/// The range a new view gives the alignment and its profiles (see
/// [`STATION_MARGIN`]); WV01 (alignment 0-100, profile 10-20: -200-300,
/// -10-40) and WV03 (0-300, 2-24.5: -200-500, -20-50).
fn default_range(alignment: &ToolsetEntity, profiles: &[&ToolsetEntity], origin: Vector2, stations: Option<(f64, f64)>, vertical_scale: f64) -> Option<ProfileViewFrame> {
    let start = alignment.alignment_start_station()?;
    let length: f64 = alignment.alignment_pieces().iter().map(|(_, p)| p.windows(2).map(|w| w[0].distance(&w[1])).sum::<f64>()).sum();
    let (s0, s1) = stations.unwrap_or((((start - STATION_MARGIN) / STATION_STEP).floor() * STATION_STEP, ((start + length + STATION_MARGIN) / STATION_STEP).ceil() * STATION_STEP));
    // The elevations of the profiles within the shown stations: their
    // segments clipped to the station range.
    let (mut lo, mut hi) = (f64::INFINITY, f64::NEG_INFINITY);
    for line in profiles.iter().flat_map(|p| p.profile_polylines()) {
        for w in line.windows(2) {
            let (a, b) = (w[0], w[1]);
            let (x0, x1) = (a.x.max(s0), b.x.min(s1));
            if x0 > x1 {
                continue;
            }
            for x in [x0, x1] {
                let y = if b.x == a.x { a.y } else { a.y + (b.y - a.y) * (x - a.x) / (b.x - a.x) };
                lo = lo.min(y);
                hi = hi.max(y);
            }
        }
    }
    (lo.is_finite() && hi.is_finite()).then_some(())?;
    Some(ProfileViewFrame {
        origin,
        station_min: s0,
        station_max: s1,
        elevation_min: (lo / ELEVATION_STEP).floor() * ELEVATION_STEP - ELEVATION_MARGIN,
        elevation_max: (hi / ELEVATION_STEP).ceil() * ELEVATION_STEP + ELEVATION_MARGIN,
        vertical_scale,
    })
}

/// The vertical exaggeration a profile view style holds.
fn exaggeration_of(doc: &CadDocument, style: u64) -> Option<f64> {
    let o = object(doc, Handle::new(style)).filter(|o| o.dxf_name == "AECC_PROFILE_VIEW_STYLE")?;
    let (data, start, end) = fields_of(o)?;
    let mut b = super::super::bits::Bits::new(data, start, end);
    b.bit_long()?;
    let n = b.bit_long()?;
    for _ in 0..n {
        b.bit_long()?;
    }
    (b.bit_long()? == 0 && b.bit_long()? == 0 && b.bit()?).then_some(())?;
    for _ in 0..b.bits_value(8)? {
        if let (KEY_EXAGGERATION, KeyValue::Double(v)) = crate::classes::aec::civil::alignment::read_key(&mut b)? {
            return (v.is_finite() && v > 0.0).then_some(v);
        }
    }
    None
}

/// Adds a profile view style `name` to the drawing: the default style's
/// settings with vertical exaggeration `exaggeration`, under a text id in
/// the profile view style collection (written with the default style when
/// the drawing lacks it).
pub fn add_profile_view_style(doc: &mut CadDocument, name: &str, exaggeration: f64) -> Result<Handle, DxfError> {
    add_profile_view_style_with(doc, name, &ProfileViewStyleSettings { vertical_exaggeration: exaggeration, ..Default::default() })
}

/// [`add_profile_view_style`] with every setting given (start from
/// `ProfileViewStyleSettings::default()`, the application's default
/// style). Text styles are handles of the drawing's text styles, 0 for
/// "Standard"; the top and left/right axes' geometry ticks are not
/// written (the top axis has no tick switch, the side axes no geometry
/// ticks).
pub fn add_profile_view_style_with(doc: &mut CadDocument, name: &str, settings: &ProfileViewStyleSettings) -> Result<Handle, DxfError> {
    let axes = [&settings.left, &settings.right, &settings.top, &settings.bottom];
    if name.is_empty() || !(settings.vertical_exaggeration.is_finite() && settings.vertical_exaggeration > 0.0) {
        return Err(invalid("a profile view style needs a name and a positive vertical exaggeration"));
    }
    if axes.iter().any(|a| !(a.major.interval > 0.0 && a.minor.interval > 0.0)) {
        return Err(invalid("profile view style tick intervals must be positive"));
    }
    let styles = [settings.title.text_style].into_iter().chain(axes.iter().flat_map(|a| [a.title.text_style, a.major.text_style, a.minor.text_style].into_iter().chain(a.geometry.as_ref().map(|g| g.text_style))));
    for h in styles.collect::<Vec<_>>() {
        if h != 0 && !doc.text_styles.iter().any(|t| t.handle.value() == h) {
            return Err(invalid("a profile view style text style is not a text style of the drawing"));
        }
    }
    ensure_view_style_tree(doc)?;
    let styles = root_node(doc, KEY_STYLES).ok_or_else(|| invalid("drawing has no style tree"))?;
    let head = read_node(doc, styles).and_then(|t| t.children.iter().find(|c| c.0 == KEY_PROFILE_VIEW_STYLES).map(|c| Handle::new(c.1))).ok_or_else(|| invalid("drawing has no profile view styles"))?;
    let collection = read_node(doc, head).ok_or_else(|| invalid("profile view style collection cannot be read"))?;
    if collection.names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err(invalid("a profile view style of that name exists"));
    }
    let id = collection.children.iter().map(|c| c.0 as u32).filter(|k| *k & 0xFFFF_0000 == FIRST_STYLE_TEXT_ID & 0xFFFF_0000).max().map_or(FIRST_STYLE_TEXT_ID, |k| k + 1);
    let layer = doc.layers.get("0").map(|l| l.handle.value()).ok_or_else(|| invalid("drawing has no layer 0"))?;
    let by_block = doc.line_types.get("ByBlock").map(|l| l.handle.value()).ok_or_else(|| invalid("drawing lacks the ByBlock linetype"))?;
    let handle = doc.allocate_handle();
    view_style_named(doc, handle, head, id as i32, name, settings, &[], 0, layer, by_block)?;
    add_node_child(doc, head, id as i32, handle, name)?;
    Ok(handle)
}

/// Adds a profile view of `alignment` showing all its profiles, its lower
/// left corner at `origin`, on `layer` (layer "0" when `None`), with the
/// drawing's default profile view style and the default range (stations
/// 200 before the alignment's start to 200 past its end, the profiles'
/// elevations rounded out to 10 with 20 more below and above). When the
/// drawing has a default profile label set, each profile gets its four
/// label groups (lines, PVIs, sag and crest curves) in the view. The
/// alignment must be one this crate writes (it is written again with the
/// view in its list) and have a profile. A drawing without a profile
/// view style gets the default one.
pub fn add_profile_view(doc: &mut CadDocument, alignment: Handle, name: &str, origin: Vector2, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_profile_view_with_range(doc, alignment, name, origin, None, None, layer)
}

/// [`add_profile_view`] with user-specified ranges: `stations` (start,
/// end) and `elevations` (minimum, maximum) replace the automatic ones
/// when given; the automatic elevations then come from the profiles
/// within the given stations. The view's range word records which range
/// the user gave.
pub fn add_profile_view_with_range(doc: &mut CadDocument, alignment: Handle, name: &str, origin: Vector2, stations: Option<(f64, f64)>, elevations: Option<(f64, f64)>, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_profile_view_with_style(doc, alignment, name, origin, None, stations, elevations, layer)
}

/// [`add_profile_view_with_range`] with the profile view style `style`
/// (the drawing's default when `None`); the view takes its vertical
/// exaggeration.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_profile_view_with_style(doc: &mut CadDocument, alignment: Handle, name: &str, origin: Vector2, style: Option<Handle>, stations: Option<(f64, f64)>, elevations: Option<(f64, f64)>, layer: Option<&str>) -> Result<Handle, DxfError> {
    add_view(doc, alignment, name, origin, style, stations, elevations, &[], layer)
}

/// [`add_profile_view_with_style`] with `bands` (below the view first, in
/// the given order, then those above), each drawn with the drawing's
/// default band style of its kind (a drawing without band styles gets the
/// default ones) and given its label group. Only profile data bands are
/// written above the view.
pub fn add_profile_view_with_bands(doc: &mut CadDocument, alignment: Handle, name: &str, origin: Vector2, style: Option<Handle>, bands: &[ProfileViewBand], layer: Option<&str>) -> Result<Handle, DxfError> {
    add_view(doc, alignment, name, origin, style, None, None, bands, layer)
}

#[expect(clippy::too_many_arguments, reason = "the shared body of several public functions, which pass their arguments through")]
fn add_view(doc: &mut CadDocument, alignment: Handle, name: &str, origin: Vector2, style: Option<Handle>, stations: Option<(f64, f64)>, elevations: Option<(f64, f64)>, bands: &[ProfileViewBand], layer: Option<&str>) -> Result<Handle, DxfError> {
    // A geometry band item holds the band's number in four bits.
    if bands.len() > 15 {
        return Err(invalid("a profile view holds at most 15 bands"));
    }
    if bands.iter().any(|b| !(b.weeding.is_finite() && b.weeding >= 0.0)) {
        return Err(invalid("a band's weeding is a finite length, zero or more"));
    }
    if bands.iter().any(|b| !(b.gap.is_finite() && b.gap >= 0.0)) {
        return Err(invalid("a band gap is a finite length, zero or more"));
    }
    if name.is_empty() {
        return Err(invalid("a profile view needs a name"));
    }
    if !origin.x.is_finite() || !origin.y.is_finite() {
        return Err(invalid("a profile view needs a finite origin"));
    }
    let (written, profiles) = rewritable(doc, alignment, |h| identifier(doc, h)).ok_or_else(|| invalid("the alignment is not one this crate writes"))?;
    if profiles.is_empty() {
        return Err(invalid("the alignment has no profile"));
    }
    let a = arch(doc, alignment.value()).ok_or_else(|| invalid("alignment not found"))?;
    let shown: Vec<&ToolsetEntity> = profiles.iter().filter_map(|p| arch(doc, p.handle)).collect();
    if stations.is_some_and(|(lo, hi)| !(lo.is_finite() && hi.is_finite() && lo < hi)) {
        return Err(invalid("a station range runs from a lower to a higher finite station"));
    }
    let style = match style {
        Some(s) => Some((s.value(), exaggeration_of(doc, s.value()).ok_or_else(|| invalid("not a profile view style"))?)),
        None => None,
    };
    let mut frame = default_range(a, &shown, origin, stations, style.map_or(VERTICAL_SCALE, |s| s.1)).ok_or_else(|| invalid("the profiles have no elevations within the stations"))?;
    if let Some((lo, hi)) = elevations {
        if !(lo.is_finite() && hi.is_finite() && lo < hi) {
            return Err(invalid("an elevation range runs from a lower to a higher finite elevation"));
        }
        (frame.elevation_min, frame.elevation_max) = (lo, hi);
    }
    let list: Vec<Shown> = profiles.iter().zip(&shown).map(|(p, a)| Shown { handle: p.handle, style: a.typed_handles().get(11).map_or(0, |r| r.0) }).collect();
    let labels: Vec<[Vec<i32>; 4]> = shown.iter().map(|p| labelled(p)).collect();
    ensure_view_style_tree(doc)?;
    super::labels::ensure_label_styles(doc)?;
    let style = match style {
        Some(s) => s.0,
        None => default_style_of(doc, KEY_PROFILE_VIEW_STYLES).ok_or_else(|| invalid("drawing has no profile view styles"))?,
    };
    if !bands.is_empty() {
        super::band_styles::ensure_band_styles(doc)?;
    }
    let first = list[0].handle;
    let mut resolved = Vec::new();
    for b in bands.iter().filter(|b| !b.top).chain(bands.iter().filter(|b| b.top)) {
        let profile = |p: Option<Handle>| p.map_or(Ok(first), |p| if list.iter().any(|s| s.handle == p.value()) { Ok(p.value()) } else { Err(invalid("a band's profile is not a profile of the alignment")) });
        let style = default_style_of(doc, b.kind.style_key()).ok_or_else(|| invalid("drawing has no band style of that kind"))?;
        if let Some(source) = b.data_source {
            let group = || super::sample_lines::read_group(doc, source).is_some_and(|g| g.alignment == alignment.value());
            let network = || super::network::read_network(doc, source).is_some();
            let fits = match b.kind {
                BandKind::SectionalData => group(),
                BandKind::PipeNetwork => network(),
                _ => false,
            };
            fits.then_some(()).ok_or_else(|| invalid("a band's data source is a sample line group of the view's alignment (sectional data) or a gravity pipe network (pipe network)"))?;
        }
        resolved.push(Resolved { band: b.clone(), style, profile1: profile(b.profile1)?, profile2: profile(b.profile2.or(b.profile1))? });
    }
    let label_styles = default_style_of(doc, KEY_PROFILE_LABEL_SETS).and_then(|set| object(doc, Handle::new(set))).map(|o| o.decode().handles);
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let common = |handle: Handle| EntityCommon { handle, owner_handle: owner, layer: layer.into(), layer_handle: Some(layer_handle), ..EntityCommon::default() };
    let handle = doc.allocate_handle();
    let mut groups = Vec::new();
    if let Some(styles) = &label_styles {
        for (p, ids) in list.iter().zip(&labels) {
            for (kind, ids) in Group::ALL.into_iter().zip(ids) {
                if let Some(s) = styles.get(kind.style_index()).copied().filter(|s| *s != 0) {
                    groups.push((doc.allocate_handle(), kind, ids.clone(), p.handle, s));
                }
            }
        }
    }
    let mut views = written.views.clone();
    views.push(handle.value());
    rewrite_with_views(doc, alignment, written, &profiles, &profiles, Some(&views))?;
    // The parts of the pipe network bands' networks are drawn in the
    // view: each network once, its pipes then its structures (DU01).
    let mut parts: Vec<u64> = Vec::new();
    for b in resolved.iter().filter(|b| b.band.kind == BandKind::PipeNetwork) {
        if let Some(n) = b.band.data_source.and_then(|n| super::network::read_network(doc, n)) {
            for h in n.pipes.iter().chain(&n.structures) {
                if !parts.contains(h) {
                    parts.push(*h);
                }
            }
        }
    }
    let mut drawn = Vec::new();
    for part in &parts {
        let h = doc.allocate_handle();
        drawn.push(write_drawn_part(doc, common(h), *part)?.value());
    }
    write_view(doc, common(handle), name, &frame, (stations.is_some(), elevations.is_some()), style, alignment, &list, &resolved, &drawn)?;
    for (h, kind, ids, profile, s) in groups {
        write_group(doc, common(h), kind, &ids, profile, s, handle.value())?;
    }
    // A band that hides its labels has no label group (BVPD-SL, BVHG-SL).
    for (i, b) in resolved.iter().enumerate().filter(|(_, b)| b.band.show_labels) {
        let h = doc.allocate_handle();
        super::bands::write_group(doc, common(h), b, i as i32 + 1, handle.value(), &frame, alignment)?;
    }
    Ok(handle)
}

/// A typed update of one band row of an existing profile view's bands
/// table (see [`set_profile_view_band`]); a `None` member leaves it as
/// the record holds it.
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProfileViewBandUpdate {
    /// A band style of the row's kind (the class of the style the row
    /// holds now).
    pub style: Option<Handle>,
    /// Profiles of the view's alignment.
    pub profile1: Option<Handle>,
    /// Profiles of the view's alignment.
    pub profile2: Option<Handle>,
}

/// Replaces one band row's style and profile references in an existing
/// profile view's bands table: the application's band edit that gives a
/// row another band style of its kind or reads other profiles of the
/// view's alignment. The row is named by its number in the record's
/// stored order (see
/// [`ToolsetEntity::profile_view_bands`](crate::classes::ToolsetEntity::profile_view_bands);
/// the application's display order, bottom bands first, differs). The
/// record's other contents stand: its name, style and graph, its rows'
/// private fields and band ids, and the row order the record keeps
/// (moving rows to another place in the record is
/// [`set_profile_view_band_rows`]'s edit; the application's save form
/// re-orders rows beside such an edit too, and the bands' identity,
/// styles and profiles are the same). The row's label group is
/// not re-laid by this writer: a band restyled in the application re-lays
/// its group, and the drawing re-lays the labels when it reopens.
///
/// Only a view whose record and references are the layout this crate
/// writes is updated (a view whose graph draws network parts holds more
/// references). The style must be a band style of the row's kind, and the
/// profiles profiles of the view's alignment.
pub fn set_profile_view_band(doc: &mut CadDocument, view: Handle, row: usize, update: &ProfileViewBandUpdate) -> Result<(), DxfError> {
    let refused = || invalid("not a profile view this crate writes");
    if update.style.is_some_and(|s| s.value() == 0) {
        return Err(invalid("a band style is a style of the drawing"));
    }
    for p in [update.profile1, update.profile2].into_iter().flatten() {
        if p.value() == 0 {
            return Err(invalid("a band reads a profile of the drawing"));
        }
    }
    let a = super::network::aec_entity(doc, view).filter(|a| a.dxf_name == "AECC_PROFILE_VIEW").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut refs = a.typed_handles();
    let rows = super::super::profile::view_band_rows(data, start, end, &refs).ok_or_else(refused)?;
    if row >= rows.len() {
        return Err(invalid("the view has no band row of that number"));
    }
    let alignment = refs[rows.len() + 3].0;
    for p in [update.profile1, update.profile2].into_iter().flatten() {
        let profile = super::network::aec_entity(doc, p).filter(|a| a.dxf_name == "AECC_PROFILE").ok_or_else(|| invalid("not a profile of the drawing"))?;
        if profile.typed_handles().get(12).map(|r| r.0) != Some(alignment) {
            return Err(invalid("the band's profile is not a profile of the view's alignment"));
        }
    }
    if let Some(style) = update.style {
        let kind = |h: u64| object(doc, Handle::new(h)).map(|o| o.dxf_name.clone());
        let Some(current) = kind(rows[row].style).filter(|d| d.starts_with("AECC_PROFILE_VIEW_") && d.ends_with("_BAND_STYLE")) else {
            return Err(invalid("the row's kind cannot be established (its style is not a band style)"));
        };
        if kind(style.value()).as_deref() != Some(current.as_str()) {
            return Err(invalid("the band's style is not a band style of the row's kind"));
        }
    }
    let base = refs.len() - 6 - 5 * rows.len();
    let slot = base + 5 * row;
    if let Some(s) = update.style {
        refs[slot].0 = s.value();
    }
    if let Some(p) = update.profile1 {
        refs[slot + 3].0 = p.value();
    }
    if let Some(p) = update.profile2 {
        refs[slot + 4].0 = p.value();
    }
    let dxf = a.dxf_name.clone();
    let strings = a.decode().strings;
    let common = doc.get_entity(view).ok_or_else(refused)?.common().clone();
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs: refs.into_iter().map(super::network::typed).collect(), strings })?;
    Ok(())
}

/// A typed update of the members one band row of an existing profile
/// view carries itself (see [`set_profile_view_band_rows`]); a `None`
/// member leaves it as the record holds it.
#[cfg_attr(not(test), expect(dead_code, reason = "not exported from `civil::create` yet; its tests call it"))]
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProfileViewBandRowValues {
    /// Gap between the view (or the band before) and the band.
    pub gap: Option<f64>,
    /// The stored label intervals (the view grid's where the
    /// application saved a grid-matched view).
    pub major_interval: Option<f64>,
    pub minor_interval: Option<f64>,
}

/// A typed update of an existing profile view's band rows: their order
/// in the record and the members each row carries itself (the gap, the
/// stored label intervals). The rows are named by their number in the
/// record's stored order (see
/// [`ToolsetEntity::profile_view_bands`](crate::classes::ToolsetEntity::profile_view_bands);
/// the application's display order, bottom bands first, differs); the
/// order is the new sequence as their current numbers. A row moved
/// carries everything that belongs to it: its private fields and band
/// id, and its label group and band references — the application's
/// re-ordered saves keep the rows' identity this way (the bands dialog's
/// moves). A row's style and profile references are
/// [`set_profile_view_band`]'s edit; a row's label flags and the bands'
/// label groups are not re-laid by this writer (the drawing re-lays the
/// labels when it reopens).
///
/// Only a view whose record and references are the layout this crate
/// writes is updated. The order must be a permutation of the rows'
/// numbers, and a value must be given for every row (an empty update
/// with the record's own values rewrites the record bit for bit).
#[cfg_attr(not(test), expect(dead_code, reason = "not exported from `civil::create` yet; its tests call it"))]
pub fn set_profile_view_band_rows(doc: &mut CadDocument, view: Handle, update: &ProfileViewBandRowsUpdate) -> Result<(), DxfError> {
    let refused = || invalid("not a profile view this crate writes");
    for v in update.rows.iter().flat_map(|r| [r.gap, r.major_interval, r.minor_interval].into_iter().flatten()) {
        if !v.is_finite() {
            return Err(invalid("a band row's gap and intervals are finite numbers"));
        }
    }
    let a = super::network::aec_entity(doc, view).filter(|a| a.dxf_name == "AECC_PROFILE_VIEW").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let refs = a.typed_handles();
    let rows = super::super::profile::view_band_rows(data, start, end, &refs).ok_or_else(refused)?;
    let spans = super::super::profile::view_band_row_spans(data, start, end).ok_or_else(refused)?;
    if update.rows.len() != rows.len() {
        return Err(invalid("the update carries values for every band row"));
    }
    let order: Vec<usize> = update.order.clone().unwrap_or_else(|| (0..rows.len()).collect());
    let mut sorted = order.clone();
    sorted.sort_unstable();
    if sorted != (0..rows.len()).collect::<Vec<usize>>() {
        return Err(invalid("the rows' order is a permutation of the rows' numbers"));
    }
    // The record: the head, the rows in the new order (each row's
    // members, its private run and id lists, its id word and intervals),
    // the tail.
    let at = |p: usize| bits[p - start];
    let dxf = a.dxf_name.clone();
    let strings = a.decode().strings;
    let common = doc.get_entity(view).ok_or_else(refused)?.common().clone();
    let nb = rows.len();
    let base = refs.len() - 6 - 5 * nb;
    let mut next = refs.clone();
    for (i, j) in order.iter().enumerate() {
        next[i] = refs[*j];
        for k in 0..5 {
            next[base + 5 * i + k] = refs[base + 5 * j + k];
        }
    }
    let refs = next;
    put_entity(doc, &dxf, common, |w| {
        (start..spans.first().map_or(end, |s| s.start)).for_each(|p| w.write_bit(at(p)));
        for j in &order {
            let s = &spans[*j];
            let v = &update.rows[*j];
            w.write_bit_double(v.gap.unwrap_or(s.gap));
            w.write_bit_long(s.flags);
            w.write_bit_double(s.weeding);
            w.write_bit_long(s.stagger);
            w.write_bit_double(s.height);
            (s.run_at..s.lists_end).for_each(|p| w.write_bit(at(p)));
            w.write_bit_long(s.id);
            w.write_bit_double(v.major_interval.unwrap_or(s.major));
            w.write_bit_double(v.minor_interval.unwrap_or(s.minor));
        }
        (spans.last().map_or(end, |s| s.end)..end).for_each(|p| w.write_bit(at(p)));
    }, Body { refs: refs.into_iter().map(super::network::typed).collect(), strings })?;
    Ok(())
}

/// The rows' update [`set_profile_view_band_rows`] applies.
#[cfg_attr(not(test), expect(dead_code, reason = "not exported from `civil::create` yet; its tests call it"))]
#[derive(Debug, Clone, PartialEq, Default)]
pub struct ProfileViewBandRowsUpdate {
    /// The rows' new order as their current numbers (a permutation);
    /// `None` keeps the record's order.
    pub order: Option<Vec<usize>>,
    /// One per row, in the record's stored order.
    pub rows: Vec<ProfileViewBandRowValues>,
}

/// Renames an existing profile view: the typed edit of the name the
/// record keeps in its two name slots. The view's graph and its title
/// (a format code of the view style) stand; the drawing's other records
/// name the view by its handle and do not change.
pub fn set_profile_view_name(doc: &mut CadDocument, view: Handle, name: &str) -> Result<(), DxfError> {
    if name.trim().is_empty() {
        return Err(invalid("a profile view needs a name"));
    }
    let refused = || invalid("not a profile view this crate writes");
    let a = super::network::aec_entity(doc, view).filter(|a| a.dxf_name == "AECC_PROFILE_VIEW").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut strings = a.decode().strings;
    if strings.len() <= 4 || strings[2] != strings[4] {
        return Err(invalid("the view's name is not in the record's name slots"));
    }
    strings[2] = name.to_string();
    strings[4] = name.to_string();
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(view).ok_or_else(refused)?.common().clone();
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(super::network::typed).collect();
    put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    Ok(())
}

/// Sets an existing profile view style's vertical exaggeration, the
/// application's style edit (the style content editor's
/// `GraphStyle.VerticalExaggeration`), captured against Civil 3D 2027:
/// the style record's exaggeration setting is the edit, and every view
/// on the style whose stored vertical scale is the style's old
/// exaggeration — a scale the view has not set by hand — is re-saved
/// with the new one, the way the application's own save carried the
/// edit into its view. The record's other settings keys stand (the
/// application's save additionally re-orders its settings keys, its
/// save form, which this writer does not claim; the views' other
/// contents, per-save churn included, stand).
///
/// The style must read as a profile view style this crate writes (its
/// settings keys, the exaggeration among them a stored number), and
/// every view on the style must be one this crate writes. All the
/// records qualify before anything is written.
pub fn set_profile_view_style_vertical_exaggeration(doc: &mut CadDocument, style: Handle, exaggeration: f64) -> Result<(), DxfError> {
    let refused = || invalid("not a profile view style this crate writes");
    // A view's stored vertical scale reads only when positive, so a zero
    // or negative value would leave every following view unreadable.
    if !exaggeration.is_finite() || exaggeration <= 0.0 {
        return Err(invalid("a vertical exaggeration is a finite positive number"));
    }
    let o = object(doc, style).ok_or_else(refused)?.clone();
    if o.dxf_name != "AECC_PROFILE_VIEW_STYLE" {
        return Err(refused());
    }
    let (data, start, end) = o.main_stream().ok_or_else(refused)?;
    let keys = crate::classes::aec::civil::style::spans(data, start, end).ok_or_else(refused)?.keys;
    let Some((_, old, vs, ve)) = keys.into_iter().find(|k| k.0 == KEY_EXAGGERATION && matches!(k.1, KeyValue::Double(_))) else {
        return Err(invalid("the style's settings do not read as this crate writes them"));
    };
    #[expect(clippy::unreachable, reason = "the key was found above by its `Double` value")]
    let KeyValue::Double(old) = old else { unreachable!() };
    // The views on the style: their bands tables and frames read, and
    // each holds its scale where the frame stores it.
    let mut on_style = Vec::new();
    for h in doc.entities().filter_map(|e| match e {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PROFILE_VIEW" => Some(x.common.handle),
            _ => None,
        },
        _ => None,
    }).collect::<Vec<_>>() {
        let refused = || invalid("a view on the style is not a profile view this crate writes");
        let a = super::network::aec_entity(doc, h).filter(|a| a.dxf_name == "AECC_PROFILE_VIEW").ok_or_else(refused)?;
        let (data, start, end) = a.main_stream().ok_or_else(refused)?;
        let refs = a.typed_handles();
        let rows = super::super::profile::view_band_rows(data, start, end, &refs).ok_or_else(refused)?;
        // The style: the view's third reference after its label groups.
        if refs.get(rows.len() + 2).map(|r| r.0) != Some(style.value()) {
            continue;
        }
        let (scale, at, to) = super::super::profile::view_vertical_scale_span(data, start, end).ok_or_else(refused)?;
        if scale == old {
            let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
            let dxf = a.dxf_name.clone();
            let strings = a.decode().strings;
            let common = doc.get_entity(h).ok_or_else(refused)?.common().clone();
            on_style.push((h, bits, at - start, to - start, dxf, strings, common, refs));
        }
    }
    // The style record: its raw bits with the exaggeration re-encoded in
    // place (the record's own words, CRC-free bit surgery; a zero-change
    // update is the identity).
    let raw = o.raw_dwg_data.as_deref().ok_or_else(refused)?;
    let mut bits: Vec<bool> = (0..raw.len() * 8).map(|p| raw[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let version = o.raw_dwg_version.unwrap_or(DxfVersion::AC1032);
    let mut w = crate::io::dwg::dwg_stream_writers::bit_writer::DwgBitWriter::new(crate::io::dwg::dwg_version::DwgVersion::from_dxf_version(version).unwrap_or(crate::io::dwg::dwg_version::DwgVersion::AC15), version);
    w.write_bit_double(exaggeration);
    let n = w.position_in_bits() as usize;
    let fresh: Vec<bool> = w.into_bytes().iter().flat_map(|b| (0..8).rev().map(move |i| b >> i & 1 == 1)).take(n).collect();
    bits.splice(vs..ve, fresh);
    let mut patched = vec![0u8; (bits.len() + 7) / 8];
    for (i, b) in bits.iter().enumerate() {
        patched[i / 8] |= u8::from(*b) << (7 - i % 8);
    }
    let mut styled = o;
    styled.raw_dwg_data = Some(patched);
    doc.objects.insert(style, crate::objects::ObjectType::Civil(styled));
    for (_h, bits, at, to, dxf, strings, common, refs) in on_style {
        put_entity(doc, &dxf, common, |w| {
            bits[..at].iter().for_each(|b| w.write_bit(*b));
            w.write_bit_double(exaggeration);
            bits[to..].iter().for_each(|b| w.write_bit(*b));
        }, Body { refs: refs.into_iter().map(super::network::typed).collect(), strings })?;
    }
    Ok(())
}


/// The record fields of a profile view that follow its view style: the
/// bit spans (within the class body) of the vertical scale, the two
/// frame points (lo and hi, each stored twice), the head's half width,
/// height and title y offset, the graph tail's range pieces, and the
/// tail's title y offset slot.
struct StyleSpans {
    scale: (usize, usize),
    scale_value: f64,
    lo: (f64, f64),
    hi: (f64, f64),
    frame: [(usize, usize); 6],
    half_width: (usize, usize),
    height: (usize, usize),
    title_offset: (usize, usize),
    tail: Vec<((usize, usize), Value, f64)>,
    tail_title_offset: (usize, usize),
    /// The record's other spans: everything the reassignment leaves
    /// alone, between the fields it rewrites.
    #[cfg_attr(not(test), expect(dead_code, reason = "the tests check that a reassignment leaves these spans alone"))]
    kept: Vec<(usize, usize)>,
}

/// The one `Fixed` slot of [`GRAPH`] that follows the style (the title's
/// y offset, 1/6 in the default style); the other `Fixed` slots hold
/// values the reassignment leaves alone.
fn title_offset_slot() -> usize {
    GRAPH.iter().position(|p| matches!(p, Piece::Value(Value::Fixed(_)))).expect("the graph tail holds the title's fixed offset")
}

/// Walks a view record the way [`write_view`] lays it out and returns
/// the spans of its style-following fields. The record must hold the
/// automatic range word and the frame in the application's save form
/// (lo, lo, hi twice, z zero); `None` outside the grammar.
fn view_style_spans(data: &[u8], start: usize, end: usize) -> Option<StyleSpans> {
    let mut b = super::super::bits::Bits::new(data, start, end);
    b.bit_long()?; // BL 80
    b.skip(2)?;
    b.bit_long()?;
    b.bit_long()?;
    b.bit_long()?; // BL 5
    let keys = b.bit_long()?;
    for _ in 0..keys {
        let k = b.bit_long()? as u32;
        match k >> 24 {
            3 => b.skip(8)?,
            0x0C => {
                let n = b.bit_long()?;
                for _ in 0..n {
                    b.bit_double()?;
                }
            }
            _ => {
                let n = b.bit_long()?;
                for _ in 0..n {
                    b.bit_long()?;
                }
            }
        }
    }
    b.skip(10)?; // the byte-form BL 0
    b.skip(121)?; // zero bits
    for _ in 0..3 {
        b.bit_double()?; // origin
    }
    for _ in 0..10 {
        b.bit_double()?; // the identity and its scale
    }
    let items = b.bits_value(8)?;
    b.skip(5 * items as usize)?;
    let bands = b.bit_long()?;
    for _ in 0..bands {
        b.bit_double()?; // gap
        b.bit_long()?; // flags
        b.bit_double()?; // weeding
        b.bit_long()?; // stagger
        b.bit_double()?; // stagger line height
        b.skip(258)?;
        for _ in 0..2 {
            let n = b.bit_long()?;
            for _ in 0..n {
                b.bit_long()?;
            }
        }
        b.bit_long()?; // the band id
        b.bit_double()?; // major interval
        b.bit_double()?; // minor interval
    }
    b.bit()?;
    for _ in 0..3 {
        b.bit_double()?; // origin again
    }
    b.bit_long()?; // BL 2
    let word = b.bit_long()?;
    (word == VIEW_RANGE_WORD as i32).then_some(())?;
    let mut frame = [(0, 0); 6];
    let mut points = Vec::new();
    for span in frame.iter_mut() {
        let at = b.pos;
        let x = b.bit_double()?;
        let y = b.bit_double()?;
        let z = b.bit_double()?;
        *span = (at, b.pos);
        points.push((x, y, z));
    }
    // The application's save form: lo, lo, hi twice, z zero.
    let (lo, hi) = ((points[0].0, points[0].1), (points[2].0, points[2].1));
    let paired = [points[1], points[3], points[4]].iter().all(|p| (p.0, p.1) == lo)
        && (points[5].0, points[5].1) == hi
        && points.iter().all(|p| p.2 == 0.0);
    paired.then_some(())?;
    b.bit_long()?; // BL 528
    let title = b.bit_long()?;
    (0..=4096).contains(&title).then_some(())?;
    b.skip(8 * title as usize)?;
    b.bit_long()?; // BL 0
    let mut head = Vec::new();
    for _ in 0..7 {
        let at = b.pos;
        let v = b.bit_double()?;
        head.push((at, b.pos, v));
    }
    for _ in 0..6 {
        b.bit_long()?;
    }
    for _ in 0..3 {
        b.bit_double()?; // origin once more
    }
    for _ in 0..4 {
        b.bit_double()?;
    }
    let scale_at = b.pos;
    let scale_value = b.bit_double()?;
    let scale = (scale_at, b.pos);
    let slot = title_offset_slot();
    let mut tail = Vec::new();
    let mut tail_title_offset = None;
    for (i, piece) in GRAPH.iter().enumerate() {
        match piece {
            Piece::Bits(run) => b.skip(run.len())?,
            Piece::Title | Piece::Text(_) => {
                let n = b.bit_long()?;
                (0..=4096).contains(&n).then_some(())?;
                b.skip(8 * n as usize)?;
            }
            Piece::Parts => {
                b.bit_long()?;
            }
            Piece::Value(v) => {
                let at = b.pos;
                let value = b.bit_double()?;
                if i == slot {
                    tail_title_offset = Some((at, b.pos));
                }
                tail.push(((at, b.pos), *v, value));
            }
        }
    }
    (b.pos == end).then_some(())?;
    // The record's other spans: the gaps between the fields the
    // reassignment rewrites.
    let mut rewritten: Vec<(usize, usize)> = vec![scale, (head[0].0, head[0].1), (head[1].0, head[1].1), (head[4].0, head[4].1), tail_title_offset.unwrap()];
    rewritten.extend(frame);
    rewritten.extend(tail.iter().filter(|(_, k, _)| !matches!(k, Value::Fixed(_))).map(|(sp, _, _)| *sp));
    rewritten.sort_by_key(|(a, _)| *a);
    let mut kept = Vec::new();
    let mut at = start;
    for (a, z) in rewritten {
        if a > at {
            kept.push((at, a));
        }
        at = at.max(z);
    }
    if end > at {
        kept.push((at, end));
    }
    Some(StyleSpans {
        scale,
        scale_value,
        lo,
        hi,
        frame,
        half_width: (head[0].0, head[0].1),
        height: (head[1].0, head[1].1),
        title_offset: (head[4].0, head[4].1),
        tail,
        tail_title_offset: tail_title_offset?,
        kept,
    })
}

/// Assigns an existing profile view another profile view style, the
/// application's style edit picked from the style picker, captured
/// against Civil 3D 2027 (the view "Major Grids" → "Full Grid"): the
/// view's style reference is the edit, and the record's graph follows
/// the style's grid — the automatic range re-pads the data extent with
/// the style's paddings measured in its axes' major intervals (the
/// policy [`default_range`] applies for the default style, its margins
/// 2 × 100 and 2 × 10), the title's y offset follows the style's title
/// offset, and the vertical scale follows the new style's exaggeration
/// where it followed the old one (the rule of
/// [`set_profile_view_style_vertical_exaggeration`]). The record's
/// other contents stand: its graph-key order (the application's save
/// alternates it save by save, both orders captured beside one edit),
/// its band rows and the title text every style involved shares, its
/// graph's bit runs and axis pieces (the two captured styles' axis
/// titles and tick sizes agree; a style that differs there is refused,
/// the pieces' per-style form is not captured), and its bands' label
/// groups (a re-styled band re-lays its group in the application; the
/// drawing re-lays the labels when it reopens).
///
/// The view must be one this crate writes, on an automatic station and
/// elevation range, whose title offset follows its current style, and
/// the new style must be a profile view style this crate reads whose
/// title text, text height and border gap and axis titles equal the
/// current style's. The written fields read back through
/// [`ToolsetEntity::profile_view_frame`](crate::classes::ToolsetEntity::profile_view_frame)
/// (a positive vertical scale, lo below hi, finite points) and the
/// span walk this writer shares with its qualification; the writer
/// refuses what they cannot read. All the record qualifies before
/// anything is written; a reassignment of the style the view already
/// carries re-encodes the record unchanged.
pub fn set_profile_view_style(doc: &mut CadDocument, view: Handle, style: Handle) -> Result<(), DxfError> {
    let refused = || invalid("not a profile view this crate writes");
    if style.value() == 0 {
        return Err(invalid("a profile view style is a style of the drawing"));
    }
    let picked = object(doc, style).filter(|o| o.dxf_name == "AECC_PROFILE_VIEW_STYLE").ok_or_else(refused)?.clone();
    let new = picked.profile_view_style_settings().ok_or_else(|| invalid("the style's settings do not read as this crate writes them"))?;
    if !(new.vertical_exaggeration.is_finite() && new.vertical_exaggeration > 0.0) {
        return Err(invalid("the style's vertical exaggeration is a positive number"));
    }
    if new.right_to_left {
        return Err(invalid("a style that runs its stations right to left is not mapped"));
    }
    let a = super::network::aec_entity(doc, view).filter(|a| a.dxf_name == "AECC_PROFILE_VIEW").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut typed = a.typed_handles();
    let rows = super::super::profile::view_band_rows(data, start, end, &typed).ok_or_else(refused)?;
    let held = typed.get(rows.len() + 2).map(|r| r.0).ok_or_else(refused)?;
    let current = object(doc, Handle::new(held)).filter(|o| o.dxf_name == "AECC_PROFILE_VIEW_STYLE").ok_or_else(refused)?.clone();
    let cur = current.profile_view_style_settings().ok_or_else(|| invalid("the view's style settings do not read as this crate writes them"))?;
    if cur.title.text != new.title.text {
        return Err(invalid("a style whose title text differs is not mapped (the title text pieces stand)"));
    }
    if cur.title.text_height != new.title.text_height || cur.title.border_gap != new.title.border_gap {
        return Err(invalid("a style whose title text height or border gap differs is not mapped (the value the record holds beside the title offset follows neither in the captures)"));
    }
    if [&cur.left.title, &cur.right.title, &cur.top.title, &cur.bottom.title] != [&new.left.title, &new.right.title, &new.top.title, &new.bottom.title] {
        return Err(invalid("a style whose axis titles differ is not mapped (their text, offset, height and rotation pieces stand)"));
    }
    let interval = |v: f64| v.is_finite() && v > 0.0;
    let (bmaj, lmaj) = (cur.bottom.major.interval, cur.left.major.interval);
    if !interval(bmaj) || !interval(lmaj) || !interval(new.bottom.major.interval) || !interval(new.left.major.interval) {
        return Err(invalid("the styles' axis intervals are positive numbers"));
    }
    let padding = |p: &[f64; 4]| p.iter().all(|v| v.is_finite() && *v >= 0.0);
    if !padding(&cur.grid.padding) || !padding(&new.grid.padding) {
        return Err(invalid("the styles' grid paddings are non-negative numbers"));
    }
    let spans = view_style_spans(data, start, end).ok_or_else(refused)?;
    if !(spans.lo.0.is_finite() && spans.lo.1.is_finite() && spans.hi.0.is_finite() && spans.hi.1.is_finite()) {
        return Err(invalid("the view's range is finite numbers"));
    }
    if !(spans.scale_value.is_finite() && spans.scale_value > 0.0) {
        return Err(invalid("the view's vertical scale is a positive number"));
    }
    // The record's title offset follows its current style (the
    // application's save form; a view laid out by hand is refused).
    let offset = cur.title.offset[1];
    let at = |span: (usize, usize)| {
        let mut b = super::super::bits::Bits::new(data, start, end);
        b.skip(span.0 - start)?;
        b.bit_double()
    };
    let (Some(head_offset), Some(tail_offset)) = (at(spans.title_offset), at(spans.tail_title_offset)) else {
        return Err(refused());
    };
    if head_offset != offset || tail_offset != offset {
        return Err(invalid("the view's title offset does not follow its style"));
    }
    // The data extent the current frame pads, rounded out to the axes'
    // major intervals the way [`default_range`] rounds; the new frame
    // pads it with the new style's paddings.
    let down = |v: f64, step: f64| (v / step).floor() * step;
    let up = |v: f64, step: f64| (v / step).ceil() * step;
    let station0 = down(spans.lo.0 + cur.grid.padding[0] * bmaj, bmaj);
    let station1 = up(spans.hi.0 - cur.grid.padding[1] * bmaj, bmaj);
    let elevation0 = down(spans.lo.1 + cur.grid.padding[2] * lmaj, lmaj);
    let elevation1 = up(spans.hi.1 - cur.grid.padding[3] * lmaj, lmaj);
    let frame = ProfileViewFrame {
        origin: Vector2::ZERO,
        station_min: station0 - new.grid.padding[0] * new.bottom.major.interval,
        station_max: station1 + new.grid.padding[1] * new.bottom.major.interval,
        elevation_min: elevation0 - new.grid.padding[2] * new.left.major.interval,
        elevation_max: elevation1 + new.grid.padding[3] * new.left.major.interval,
        vertical_scale: spans.scale_value,
    };
    // The scale follows the style where it followed the old one.
    let scale = if spans.scale_value == cur.vertical_exaggeration { new.vertical_exaggeration } else { spans.scale_value };
    if !(frame.station_min < frame.station_max && frame.elevation_min < frame.elevation_max && scale.is_finite() && scale > 0.0) {
        return Err(invalid("the reassigned range does not read back (the frame reader holds a positive scale and lo below hi)"));
    }
    let offset_y = new.title.offset[1];
    let lo = Vector2::new(frame.station_min, frame.elevation_min);
    let hi = Vector2::new(frame.station_max, frame.elevation_max);
    let dxf = a.dxf_name.clone();
    let strings = a.decode().strings;
    let common = doc.get_entity(view).ok_or_else(refused)?.common().clone();
    typed[rows.len() + 2].0 = style.value();
    let refs: Vec<Ref> = typed.into_iter().map(super::network::typed).collect();
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let rel = |(a, z): (usize, usize)| (a - start, z - start);
    // The record re-encoded: the untouched spans verbatim, the style
    // fields from the new style's values. The edits are disjoint; one
    // pass writes them in order.
    let mut edits: Vec<((usize, usize), Box<dyn Fn(&mut DwgMergedWriter)>)> = vec![
        (rel(spans.half_width), Box::new(move |w: &mut DwgMergedWriter| w.write_bit_double((hi.x - lo.x) / 2.0))),
        (rel(spans.height), Box::new(move |w: &mut DwgMergedWriter| w.write_bit_double(hi.y - lo.y))),
        (rel(spans.title_offset), Box::new(move |w: &mut DwgMergedWriter| w.write_bit_double(offset_y))),
        (rel(spans.scale), Box::new(move |w: &mut DwgMergedWriter| w.write_bit_double(scale))),
        (rel(spans.tail_title_offset), Box::new(move |w: &mut DwgMergedWriter| w.write_bit_double(offset_y))),
    ];
    for (i, span) in spans.frame.into_iter().enumerate() {
        let p = if i % 3 == 2 { hi } else { lo };
        edits.push((rel(span), Box::new(move |w: &mut DwgMergedWriter| point(w, p))));
    }
    for (span, kind, _) in &spans.tail {
        if matches!(kind, Value::Fixed(_)) {
            continue; // the fixed slots the reassignment leaves alone
        }
        let value = kind.of(&frame);
        edits.push((rel(*span), Box::new(move |w: &mut DwgMergedWriter| w.write_bit_double(value))));
    }
    edits.sort_by_key(|((a, _), _)| *a);
    put_entity(doc, &dxf, common, |w| {
        let mut at = 0usize;
        for ((a, z), write) in &edits {
            bits[at..*a].iter().for_each(|b| w.write_bit(*b));
            write(w);
            at = *z;
        }
        bits[at..].iter().for_each(|b| w.write_bit(*b));
    }, Body { refs, strings })?;
    Ok(())
}


/// The record class of the profile data band labeling that goes with a
/// profile view: the entdel capture's d3 pair (the application's own
/// deletion of the profile view `First Street1`, handle `493D`) moves
/// `AeccDbGraphProfile` 2→1 AND `AeccDbProfileDataBandLabeling` 2→1 —
/// the labeling whose record names the view back goes with it.
const PROFILE_VIEW_DATA_BAND_LABELING: &str = "AECC_PROFILEDATABAND_LABELGROUP";

/// Qualifies one civil record for a removal: a present arch entity of
/// `dxf` whose whole record (references included) re-encodes bit for
/// bit — the erase writers' all-or-nothing bound ("one this crate
/// reads" where the class has no typed reader of its own).
pub(super) fn qualify_civil_removal(doc: &CadDocument, handle: Handle, dxf: &str, what: &str) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid(&format!("{what} was not found")));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid(&format!("the record is not a {what}")));
    };
    if a.dxf_name != dxf {
        return Err(invalid(&format!("the record is not a {what}")));
    }
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw0, _) = writer.encode_aec_entity_with_references(&x.common, a, |_| {})?;
    if !same_record_bits(&raw0, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
        return Err(invalid(&format!("the {what} does not re-encode bit for bit")));
    }
    Ok(())
}

/// Removes the profile view `view` (one this crate re-encodes) the way
/// the application's own deletion does (the entdel capture's d3 pair,
/// `ENTDEL_d3_1.dwg` → `ENTDEL_d3_2.dwg`): the view's record goes, and
/// the profile data band labeling record that names it back goes with
/// it — the capture's census cascade (`AeccDbGraphProfile` 2→1,
/// `AeccDbProfileDataBandLabeling` 2→1; the sibling view `4949` and its
/// own labeling `494A` carry byte for bit). The surviving records that
/// named the view back are written again with the references that name
/// it dropped from their streams — the parent alignment `4926`'s hard
/// pointer to the view leaves its reference stream, and no entity of
/// the rebuilt drawing names the deleted view or labeling back. TWO
/// named differences stay, asserted as the gaps (the proof test pins
/// both): the application's d3_2 also re-encodes a field of the
/// alignment's main stream (its payload byte 672: `90 19` → `A9`,
/// 947 → 943 bytes) that the crate's alignment reader does not map
/// (`alignment_superelevation` returns `None` for this vintage, so the
/// typed rewrite is refused and a guessed bit splice is not made), and
/// the application's after-file repaired the root settings node `8C`
/// (an AECC *object*: three hard-pointer references to the view are
/// dropped, 10304 → 10283 bytes), while the crate's object writer has
/// no reference-edit re-encode yet — completing either repair is a
/// reader/`src/io/` change, outside this lane's file set.
///
/// Refused, by name: a `view` that is not a civil record; a record of
/// another class; a record (the view's, a labeling's, a naming
/// survivor's) that is not one this crate re-encodes bit for bit —
/// nothing is removed or written until every record qualifies
/// (all-or-nothing).
pub fn remove_profile_view(doc: &mut CadDocument, view: Handle) -> Result<(), DxfError> {
    let version = doc.version;
    let erased = view.value();
    qualify_civil_removal(doc, view, "AECC_PROFILE_VIEW", "profile view")?;
    // The cascade's labelings and the naming survivors, collected
    // first (the scan's borrow ends before anything is written).
    let mut labelings: Vec<Handle> = Vec::new();
    let mut survivors: Vec<(Handle, EntityCommon, ToolsetEntity)> = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if x.common.handle.value() == erased || !a.typed_handles().iter().any(|(h, _)| *h == erased) {
            continue;
        }
        if a.dxf_name == PROFILE_VIEW_DATA_BAND_LABELING {
            labelings.push(x.common.handle);
        } else {
            survivors.push((x.common.handle, x.common.clone(), a.clone()));
        }
    }
    for h in &labelings {
        qualify_civil_removal(doc, *h, PROFILE_VIEW_DATA_BAND_LABELING, "the profile view's band labeling")?;
    }
    // The naming survivors' repairs, all-or-nothing: each qualifying
    // record is written again with the references that name the erased
    // view dropped (the reference stream and its handle entry — the
    // crate's re-encode path), and every record qualifies before
    // anything is removed or written.
    let mut repairs: Vec<(Handle, ToolsetEntity, Vec<u8>, i64)> = Vec::new();
    for (handle, common, data) in survivors {
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw0, _) = writer.encode_aec_entity_with_references(&common, &data, |_| {})?;
        if !same_record_bits(&raw0, data.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
            return Err(invalid("a record that names the profile view back does not re-encode bit for bit"));
        }
        let (raw, bits) = writer.encode_aec_entity_with_references(&common, &data, |refs| {
            refs.retain(|r| r.handle.value() != erased);
        })?;
        repairs.push((handle, data, raw, bits));
    }
    if doc.remove_entity(view).is_none() {
        return Err(invalid("the profile view was not found"));
    }
    for labeling in labelings {
        if doc.remove_entity(labeling).is_none() {
            return Err(invalid("the profile view's band labeling was not found"));
        }
    }
    for (handle, mut data, raw, bits) in repairs {
        let Some(EntityType::Extended(x)) = doc.get_entity_mut(handle) else {
            continue;
        };
        let ExtendedEntityData::Civil(a) = &mut x.data else {
            continue;
        };
        data.raw_dwg_data = Some(raw);
        data.dwg_handle_bits = bits;
        data.dwg_source_version = Some(version);
        *a = data;
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};

    fn entity(doc: &CadDocument, h: Handle) -> ToolsetEntity {
        arch(doc, h.value()).cloned().unwrap()
    }

    /// The class-body bits, typed references and strings of an entity.
    fn record(doc: &CadDocument, h: Handle) -> (Vec<bool>, Vec<(u64, u8)>, Vec<String>) {
        let a = entity(doc, h);
        let reader = crate::classes::aec::decode::open_entity(&a).unwrap();
        let start = usize::try_from(reader.position_in_bits()).unwrap();
        let len = usize::try_from(reader.main_remaining_bits()).unwrap();
        let data = a.raw_dwg_data.as_deref().unwrap();
        let bits: Vec<bool> = (start..start + len).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
        (bits, a.typed_handles(), a.decode().strings)
    }

    fn round_trip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("civil-view-{tag}-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    #[test]
    fn a_new_drawing_gets_a_view_with_the_default_style_and_range() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        add_profile_view(&mut doc, al, "PV", v(0.0, -100.0), None).unwrap_err();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)], &[0.0], None).unwrap();
        add_profile_view(&mut doc, al, "", v(0.0, -100.0), None).unwrap_err();
        let first = add_profile_view(&mut doc, al, "PV - (1)", v(0.0, -100.0), None).unwrap();
        let second = add_profile_view(&mut doc, al, "PV - (2)", v(50.0, -300.0), None).unwrap();
        let back = round_trip(&doc, "new");
        let frame = entity(&back, first).profile_view_frame().unwrap();
        assert_eq!(frame, ProfileViewFrame { origin: v(0.0, -100.0), station_min: -200.0, station_max: 300.0, elevation_min: -10.0, elevation_max: 40.0, vertical_scale: 10.0 });
        assert_eq!(entity(&back, second).profile_view_frame().unwrap().origin, v(50.0, -300.0));
        // The alignment lists its views after its profile, oldest first.
        let refs: Vec<u64> = entity(&back, al).typed_handles()[7..].iter().map(|r| r.0).collect();
        assert_eq!(refs, vec![first.value(), second.value()]);
        let style = default_style_of(&back, KEY_PROFILE_VIEW_STYLES).unwrap();
        assert_eq!(object(&back, Handle::new(style)).unwrap().dxf_name, "AECC_PROFILE_VIEW_STYLE");
        assert_eq!(entity(&back, first).typed_handles()[2].0, style);
        // A new drawing gets the default profile label set: four label
        // groups per view.
        let groups = back.entities().filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name.contains("LABEL_GROUP")))).count();
        assert_eq!(groups, 8);
    }

    #[test]
    fn views_with_bands_read_their_frame_back() {
        use super::super::bands::{BandKind, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)], &[0.0], None).unwrap();
        let bands: Vec<ProfileViewBand> = [BandKind::ProfileData, BandKind::VerticalGeometry, BandKind::HorizontalGeometry].into_iter().map(ProfileViewBand::new).collect();
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &bands, None).unwrap();
        let back = round_trip(&doc, "bands");
        // Each band item opens with its gap (a BD, not 0 here).
        let frame = entity(&back, view).profile_view_frame().unwrap();
        assert_eq!((frame.origin, frame.station_min, frame.station_max), (v(0.0, -100.0), -200.0, 300.0));
    }

    /// Superelevation, sectional data and pipe network bands below the
    /// view and geometry bands above it get their style collections and an
    /// empty label group each (labels for the geometry bands).
    #[test]
    fn views_take_every_band_kind_above_and_below() {
        use super::super::bands::{BandKind, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(100.0, 15.0)], &[], None).unwrap();
        let mut bands: Vec<ProfileViewBand> = [BandKind::Superelevation, BandKind::SectionalData, BandKind::PipeNetwork, BandKind::VerticalGeometry, BandKind::HorizontalGeometry].into_iter().map(ProfileViewBand::new).collect();
        bands[3].top = true;
        bands[4].top = true;
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &bands, None).unwrap();
        let back = round_trip(&doc, "kinds");
        assert!(entity(&back, view).profile_view_frame().is_some());
        let groups: Vec<String> = back.entities().filter_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name.ends_with("BAND_LABELGROUP") => Some(a.dxf_name.clone()),
                _ => None,
            },
            _ => None,
        }).collect();
        assert_eq!(groups.len(), 5);
        assert!(groups.iter().any(|g| g == "AECC_SECTIONALDTABAND_LABELGROUP"));
    }

    /// A band that hides its labels gets no label group; weeding and
    /// stagger are written into the item and the group.
    #[test]
    fn bands_hiding_their_labels_have_no_group() {
        use super::super::bands::{BandKind, BandStagger, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(100.0, 15.0)], &[], None).unwrap();
        let mut shown = ProfileViewBand::new(BandKind::ProfileData);
        shown.weeding = 50.0;
        shown.stagger = BandStagger::Left;
        let mut hidden = ProfileViewBand::new(BandKind::HorizontalGeometry);
        hidden.show_labels = false;
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &[shown, hidden], None).unwrap();
        let back = round_trip(&doc, "hidden");
        assert!(entity(&back, view).profile_view_frame().is_some());
        let groups = back.entities().filter(|e| matches!(e, EntityType::Extended(x) if matches!(&x.data, ExtendedEntityData::Civil(a) if a.dxf_name.ends_with("BAND_LABELGROUP")))).count();
        assert_eq!(groups, 1);
        let mut bad = ProfileViewBand::new(BandKind::ProfileData);
        bad.weeding = -1.0;
        add_profile_view_with_bands(&mut doc, al, "PV2", v(0.0, -300.0), None, &[bad], None).unwrap_err();
    }

    #[test]
    fn views_take_a_style_with_its_vertical_exaggeration() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)], &[0.0], None).unwrap();
        add_profile_view_style(&mut doc, "VS5", 0.0).unwrap_err();
        let s5 = add_profile_view_style(&mut doc, "VS5", 5.0).unwrap();
        let s20 = add_profile_view_style(&mut doc, "VS20", 20.0).unwrap();
        add_profile_view_style(&mut doc, "vs5", 3.0).unwrap_err();
        add_profile_view_with_style(&mut doc, al, "PV", v(0.0, 0.0), Some(al), None, None, None).unwrap_err();
        let view = add_profile_view_with_style(&mut doc, al, "PV5", v(0.0, -100.0), Some(s5), None, None, None).unwrap();
        let back = round_trip(&doc, "styles");
        assert_eq!((exaggeration_of(&back, s5.value()), exaggeration_of(&back, s20.value())), (Some(5.0), Some(20.0)));
        assert_eq!(entity(&back, view).typed_handles()[2].0, s5.value());
        assert_eq!(entity(&back, view).profile_view_frame().unwrap().vertical_scale, 5.0);
        // The collection lists both under text ids, after the default.
        let styles = read_node(&back, root_node(&back, KEY_STYLES).unwrap()).unwrap();
        let head = styles.children.iter().find(|c| c.0 == KEY_PROFILE_VIEW_STYLES).unwrap().1;
        let collection = read_node(&back, Handle::new(head)).unwrap();
        assert_eq!(collection.names, ["VS5", "VS20"]);
        assert_eq!(object(&back, s5).unwrap().decode().strings[..2], ["VS5".to_string(), String::new()]);
    }

    #[test]
    fn styles_take_every_setting() {
        let defaults = ProfileViewStyleSettings::default();
        // The default settings write the default style's keys unchanged.
        let keys = view_style_keys();
        for (k, v) in view_settings_values(&defaults) {
            let (_, d) = keys.iter().find(|(key, _)| *key == k).unwrap();
            assert_eq!(format!("{:?}", style_value(&v)), format!("{:?}", style_value(d)), "{k:08X}");
        }
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let mut s = defaults.clone();
        s.right_to_left = true;
        s.title.text = "Long view".into();
        s.title.border = true;
        s.grid.padding = [1.0, 2.0, 3.0, 4.0];
        s.grid.vertical.clip = false;
        s.left.show_ticks_and_labels = false;
        s.bottom.major.interval = 50.0;
        s.bottom.minor.label = "<[33607712(2097)]>".into();
        s.right.title.location = 2;
        s.top.geometry.as_mut().unwrap().justification = 0;
        s.top.title.text_style = doc.text_styles.get("Standard").unwrap().handle.value() + 1_000_000;
        add_profile_view_style_with(&mut doc, "S", &s).unwrap_err();
        s.top.title.text_style = 0;
        s.left.minor.interval = 0.0;
        add_profile_view_style_with(&mut doc, "S", &s).unwrap_err();
        s.left.minor.interval = 2.5;
        let h = add_profile_view_style_with(&mut doc, "S", &s).unwrap();
        let back = round_trip(&doc, "settings");
        let read = object(&back, h).unwrap().profile_view_style_settings().unwrap();
        let standard = back.text_styles.get("Standard").unwrap().handle.value();
        assert_eq!(read.top.title.text_style, standard);
        s.title.text_style = standard;
        for a in [&mut s.left, &mut s.right, &mut s.top, &mut s.bottom] {
            a.title.text_style = standard;
            for t in [Some(&mut a.major), Some(&mut a.minor), a.geometry.as_mut()].into_iter().flatten() {
                t.text_style = standard;
            }
        }
        assert_eq!(read, s);
    }

    fn style_value(v: &StyleValue) -> Option<KeyValue> {
        match v {
            StyleValue::Double(v) => Some(KeyValue::Double(*v)),
            StyleValue::Long(v) => Some(KeyValue::Long(*v)),
            StyleValue::Byte(v) => Some(KeyValue::Byte(*v)),
            StyleValue::Point(p) => Some(KeyValue::Vector(*p)),
            StyleValue::Wide(t) => Some(KeyValue::Text(t.to_string())),
            StyleValue::WideString(t) => Some(KeyValue::Text(t.clone())),
            StyleValue::Reference(r) => Some(KeyValue::Long(match r {
                Shared::Standard => 0,
                _ => -1,
            })),
            _ => None,
        }
    }

    #[test]
    fn views_get_label_groups_from_the_default_label_set() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(300.0, 0.0)], None).unwrap();
        let pvis = [v(0.0, 10.0), v(100.0, 20.0), v(200.0, 5.0), v(300.0, 15.0)];
        let p = crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &pvis, &[40.0, 30.0], None).unwrap();
        // The default label set a new drawing gets refers to the line, PVI,
        // sag and crest curve label styles after a null reference.
        let view = add_profile_view(&mut doc, al, "PV", v(0.0, -100.0), None).unwrap();
        let back = round_trip(&doc, "labels");
        let set = default_style_of(&back, KEY_PROFILE_LABEL_SETS).unwrap();
        let styles: Vec<u64> = object(&back, Handle::new(set)).unwrap().decode().handles[1..5].to_vec();
        let ids = entity(&back, p).profile_entity_ids();
        let tangents: Vec<i32> = ids.iter().filter(|e| !e.1).map(|e| e.0).collect();
        let curves: Vec<i32> = ids.iter().filter(|e| e.1).map(|e| e.0).collect();
        let group = |dxf: &str| {
            back.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Civil(a) if a.dxf_name == dxf => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        let line = group("AECC_VALIGNMENT_LINE_LABEL_GROUP");
        assert_eq!(line.label_entity_ids(), tangents);
        assert_eq!(line.typed_handles()[2..5].iter().map(|r| r.0).collect::<Vec<_>>(), vec![p.value(), styles[0], view.value()]);
        // The PVI labels sit at the profile's ends; the first curve (grade
        // falling) is a crest, the second a sag.
        let pvi = group("AECC_VALIGNMENT_PVI_LABEL_GROUP");
        assert_eq!(pvi.typed_handles().len(), 5 + 2 * 2);
        assert_eq!(group("AECC_VALIGNMENT_CRESTCURVE_LABEL_GROUP").label_entity_ids(), vec![curves[0]]);
        assert_eq!(group("AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP").label_entity_ids(), vec![curves[1]]);
        assert_eq!(group("AECC_VALIGNMENT_SAGCURVE_LABEL_GROUP").typed_handles()[3].0, styles[2]);
    }

    #[test]
    fn views_keep_a_user_range() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(300.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(150.0, 45.0), v(300.0, 12.0)], &[0.0], None).unwrap();
        add_profile_view_with_range(&mut doc, al, "X", v(0.0, 0.0), Some((50.0, 50.0)), None, None).unwrap_err();
        add_profile_view_with_range(&mut doc, al, "X", v(0.0, 0.0), None, Some((5.0, f64::NAN)), None).unwrap_err();
        let a = add_profile_view_with_range(&mut doc, al, "A", v(0.0, -200.0), Some((0.0, 60.0)), None, None).unwrap();
        let b = add_profile_view_with_range(&mut doc, al, "B", v(400.0, -200.0), Some((-20.0, 320.0)), Some((-5.5, 30.25)), None).unwrap();
        let back = round_trip(&doc, "range");
        let fa = entity(&back, a).profile_view_frame().unwrap();
        // Elevations 10 to 24 within stations 0 to 60: 10..30, 20 more each side.
        assert_eq!((fa.station_min, fa.station_max, fa.elevation_min, fa.elevation_max), (0.0, 60.0, -10.0, 50.0));
        let fb = entity(&back, b).profile_view_frame().unwrap();
        assert_eq!((fb.origin, fb.station_min, fb.station_max, fb.elevation_min, fb.elevation_max), (v(400.0, -200.0), -20.0, 320.0, -5.5, 30.25));
    }

    /// A view with bands reads its rows back: the typed members of each
    /// row, its band style and the profiles it reads, in the record's
    /// stored row order.
    #[test]
    fn band_rows_read_back_the_view_bands() {
        use super::super::bands::{BandKind, BandStagger, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        let p = crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)], &[0.0], None).unwrap();
        let mut shown = ProfileViewBand::new(BandKind::ProfileData);
        shown.top = true;
        let mut hidden = ProfileViewBand::new(BandKind::VerticalGeometry);
        hidden.show_labels = false;
        hidden.stagger = BandStagger::Right;
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &[hidden, shown], None).unwrap();
        let rows = entity(&doc, view).profile_view_bands().unwrap();
        assert_eq!(rows.len(), 2);
        // The stored row order is the create order: the vertical geometry
        // band first, the profile data band above the view second.
        assert!(!rows[0].top && rows[1].top);
        assert!(!rows[0].show_labels && rows[0].stagger == 2);
        assert!(rows[1].show_labels && rows[1].label_at_start && rows[1].label_at_end);
        for row in &rows {
            assert_eq!(row.profile1, p.value());
            assert_eq!(row.profile2, p.value());
            assert!(row.style != 0);
            assert_eq!(row.weeding, 100.0);
        }
        // A view without bands reads no rows; an entity of another class
        // reads none.
        let view2 = add_profile_view(&mut doc, al, "PV2", v(0.0, -300.0), None).unwrap();
        assert!(entity(&doc, view2).profile_view_bands().unwrap().is_empty());
        assert!(entity(&doc, al).profile_view_bands().is_none());
    }

    /// A band row update changes the row's style and profile references
    /// and nothing else: the record's bits stand, the other rows and the
    /// view's other references stand, and the update survives a file
    /// roundtrip.
    #[test]
    fn a_band_row_updates_its_style_and_profiles_in_place() {
        use super::super::bands::{BandKind, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        let p1 = crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)], &[0.0], None).unwrap();
        let p2 = crate::classes::aec::civil::add_profile(&mut doc, al, "P2", &[v(0.0, 12.0), v(100.0, 18.0)], &[], None).unwrap();
        let bands = [ProfileViewBand::new(BandKind::ProfileData), ProfileViewBand::new(BandKind::HorizontalGeometry)];
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &bands, None).unwrap();
        // A second data band style of the drawing (the default set writes
        // two; the style tree lists the first).
        let first = entity(&doc, view).profile_view_bands().unwrap()[0].style;
        let other = Handle::new(doc.objects.iter().find_map(|(h, o)| match o {
            crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_PROFILE_VIEW_DATA_BAND_STYLE" && h.value() != first => Some(h.value()),
            _ => None,
        }).expect("the drawing has a second data band style"));
        let before = record(&doc, view);
        let rows = entity(&doc, view).profile_view_bands().unwrap();
        assert_ne!(rows[0].style, other.value());
        set_profile_view_band(&mut doc, view, 0, &ProfileViewBandUpdate { style: Some(other), profile1: Some(p2), profile2: None }).unwrap();
        let after = entity(&doc, view).profile_view_bands().unwrap();
        assert_eq!(after[0].style, other.value());
        assert_eq!(after[0].profile1, p2.value());
        assert_eq!(after[0].profile2, p1.value());
        assert_eq!(&after[1], &rows[1]);
        // The record's class body is untouched: only references changed.
        let after_record = record(&doc, view);
        assert_eq!(after_record.0, before.0);
        assert_eq!(after_record.2, before.2);
        assert_ne!(after_record.1, before.1);
        // The update survives a file roundtrip.
        let back = round_trip(&doc, "band-update");
        let rows = entity(&back, view).profile_view_bands().unwrap();
        assert_eq!(rows[0].style, other.value());
        assert_eq!(rows[0].profile1, p2.value());
    }

    #[test]
    fn band_row_updates_refuse_out_of_form_inputs() {
        use super::super::bands::{BandKind, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        let al2 = crate::classes::aec::civil::add_alignment(&mut doc, "AL2", &[v(0.0, 500.0), v(600.0, 500.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(100.0, 15.0)], &[], None).unwrap();
        let p2 = crate::classes::aec::civil::add_profile(&mut doc, al2, "Q1", &[v(0.0, 10.0), v(100.0, 15.0)], &[], None).unwrap();
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &[ProfileViewBand::new(BandKind::ProfileData)], None).unwrap();
        let styles = read_node(&doc, Handle::new(read_node(&doc, root_node(&doc, KEY_STYLES).unwrap()).unwrap().children.iter().find(|c| c.0 == super::super::band_styles::KEY_VERTICAL_GEOMETRY_BANDS).unwrap().1)).unwrap();
        let geometry_style = Handle::new(styles.children[0].1);
        assert!(set_profile_view_band(&mut doc, al, 0, &ProfileViewBandUpdate::default()).is_err());
        assert!(set_profile_view_band(&mut doc, view, 1, &ProfileViewBandUpdate::default()).is_err());
        // A vertical geometry band style is not a data band style.
        assert!(set_profile_view_band(&mut doc, view, 0, &ProfileViewBandUpdate { style: Some(geometry_style), ..Default::default() }).is_err());
        // A profile of another alignment is refused; so is a non-profile.
        assert!(set_profile_view_band(&mut doc, view, 0, &ProfileViewBandUpdate { profile1: Some(p2), ..Default::default() }).is_err());
        assert!(set_profile_view_band(&mut doc, view, 0, &ProfileViewBandUpdate { profile1: Some(al), ..Default::default() }).is_err());
        assert!(set_profile_view_band(&mut doc, view, 0, &ProfileViewBandUpdate { style: Some(Handle::new(0)), ..Default::default() }).is_err());
        // A refused update leaves every reference as it was.
        let rows = entity(&doc, view).profile_view_bands().unwrap();
        assert!(set_profile_view_band(&mut doc, view, 0, &ProfileViewBandUpdate { profile1: Some(p2), profile2: Some(p2), ..Default::default() }).is_err());
        assert_eq!(entity(&doc, view).profile_view_bands().unwrap(), rows);
        // The rename writer refuses other classes and empty names.
        assert!(set_profile_view_name(&mut doc, al, "X").is_err());
        assert!(set_profile_view_name(&mut doc, view, " ").is_err());
    }

    /// A zero-change update rewrites the record bit for bit, straight and
    /// through a file roundtrip; so does a rename to the same name.
    #[test]
    fn a_zero_change_update_rewrites_the_record_bit_for_bit() {
        use super::super::bands::{BandKind, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(100.0, 15.0)], &[], None).unwrap();
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &[ProfileViewBand::new(BandKind::ProfileData)], None).unwrap();
        let before = record(&doc, view);
        set_profile_view_band(&mut doc, view, 0, &ProfileViewBandUpdate::default()).unwrap();
        assert_eq!(record(&doc, view), before);
        set_profile_view_name(&mut doc, view, "PV").unwrap();
        assert_eq!(record(&doc, view), before);
        let back = round_trip(&doc, "zero-change");
        assert_eq!(record(&back, view), before);
    }

    /// Renaming a view changes its two name slots and nothing else.
    #[test]
    fn renaming_a_view_changes_its_name_slots() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(100.0, 15.0)], &[], None).unwrap();
        let view = add_profile_view(&mut doc, al, "PV - (1)", v(0.0, -100.0), None).unwrap();
        set_profile_view_name(&mut doc, view, "PV - (2)").unwrap();
        let strings = entity(&doc, view).decode().strings;
        assert_eq!(strings[2], "PV - (2)");
        assert_eq!(strings[4], "PV - (2)");
        let back = round_trip(&doc, "rename");
        assert_eq!(entity(&back, view).decode().strings[2], "PV - (2)");
        let frame = entity(&back, view).profile_view_frame().unwrap();
        assert_eq!(frame.origin, v(0.0, -100.0));
    }

    /// The captured application stages (env `PVBANDS_DIR`; no capture byte
    /// ships in the tree): every stage's view decodes its band rows and a
    /// zero-change update re-encodes the record bit for bit, straight and
    /// through a file roundtrip.
    #[test]
    fn pvbands_the_captured_views_decode_and_reencode_bit_for_bit() {
        let Some(dir) = std::env::var_os("PVBANDS_DIR") else { return };
        for stage in ["stage0", "stage_a", "stage_b", "stage_c", "stage_d", "stage_e"] {
            let path = std::path::Path::new(&dir).join(format!("{stage}.dwg"));
            let mut doc = DwgReader::from_file(&path).unwrap().read().unwrap();
            let view = doc.entities().find_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PROFILE_VIEW" => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            }).unwrap_or_else(|| panic!("{stage}: no profile view"));
            let rows = entity(&doc, view).profile_view_bands().unwrap_or_else(|| panic!("{stage}: rows unreadable"));
            assert!(!rows.is_empty(), "{stage}");
            let before = record(&doc, view);
            let name = entity(&doc, view).decode().strings[2].clone();
            for r in 0..rows.len() {
                set_profile_view_band(&mut doc, view, r, &ProfileViewBandUpdate::default()).unwrap();
            }
            set_profile_view_name(&mut doc, view, &name).unwrap();
            assert_eq!(record(&doc, view), before, "{stage}");
            let back = round_trip(&doc, stage);
            assert_eq!(record(&back, view), before, "{stage}");
            assert_eq!(entity(&back, view).profile_view_bands().unwrap(), rows, "{stage}");
        }
    }

    /// The captured single edits (see the lane runlog): an update with the
    /// application's typed inputs gives, per band id, the application's
    /// edited row — the application's save form re-orders the record's
    /// private rows beside the edit, this writer keeps the record's own
    /// order.
    #[test]
    fn pvbands_a_band_update_equals_the_application_s_edited_row() {
        let Some(dir) = std::env::var_os("PVBANDS_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let open = |name: &str| DwgReader::from_file(&dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        let view_of = |doc: &CadDocument| doc.entities().find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PROFILE_VIEW" => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        }).unwrap();
        // Rows keyed by the record's band id word.
        let keyed = |doc: &CadDocument, h: Handle| entity(doc, h).profile_view_bands().unwrap().into_iter().map(|r| (r.id, r)).collect::<std::collections::BTreeMap<i32, _>>();
        // stage_d → stage_e: the vertical geometry band reads FG. Beside
        // the edit the application's save form re-saves each row's minor
        // interval per the view's grid (10 → 5, the "Full Grid" matching)
        // and clears the label-at flags of the geometry rows they do not
        // use — members this writer does not claim.
        let (d, e) = (open("stage_d"), open("stage_e"));
        let (vd, ve) = (view_of(&d), view_of(&e));
        let e_rows = keyed(&e, ve);
        let target = e_rows.values().find(|r| r.id == 5).unwrap();
        let fg = target.profile1;
        let mut doc = d;
        let before = keyed(&doc, vd);
        set_profile_view_band(&mut doc, vd, 0, &ProfileViewBandUpdate { profile1: Some(Handle::new(fg)), profile2: Some(Handle::new(fg)), ..Default::default() }).unwrap();
        // The updated record: the edited row's profiles equal the
        // application's, per band id; the other rows' stand.
        let after = keyed(&doc, vd);
        assert_eq!(after.len(), before.len());
        for (id, row) in &after {
            let app = &e_rows[id];
            if *id == 5 {
                assert_eq!((row.style, row.profile1, row.profile2), (app.style, app.profile1, app.profile2), "stage_e edited row");
            } else {
                assert_eq!((row.style, row.profile1, row.profile2), (before[id].style, before[id].profile1, before[id].profile2), "stage_e untouched row {id}");
            }
            assert_eq!((row.top, row.show_labels, row.gap, row.weeding, row.stagger, row.stagger_height, row.major_interval), (app.top, app.show_labels, app.gap, app.weeding, app.stagger, app.stagger_height, app.major_interval), "stage_e row {id}");
        }
        assert_eq!(record(&doc, vd).2, record(&e, ve).2, "stage_e strings");
        // stage_a → stage_b: the bottom band takes the "Stations" style.
        let (a, b) = (open("stage_a"), open("stage_b"));
        let (va, vb) = (view_of(&a), view_of(&b));
        let stations = keyed(&b, vb)[&1].style;
        let mut doc = a;
        let before = keyed(&doc, va);
        // stage_a's stored row order: the profile data band first (its id
        // word is 1).
        set_profile_view_band(&mut doc, va, 0, &ProfileViewBandUpdate { style: Some(Handle::new(stations)), ..Default::default() }).unwrap();
        let after = keyed(&doc, va);
        for (id, row) in &after {
            if *id == 1 {
                assert_eq!(row, &keyed(&b, vb)[id], "stage_b edited row");
            } else {
                assert_eq!(row, &before[id], "stage_b untouched row {id}");
            }
        }
    }

    /// The style content edit: a zero-change update re-encodes the
    /// style's and its views' records bit for bit, and the edit carries
    /// the value into the style's settings and every view on the style
    /// whose scale followed it; the views not on the style stand.
    #[test]
    fn the_style_exaggeration_edit_carries_its_value() {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)], &[0.0], None).unwrap();
        let style = add_profile_view_style(&mut doc, "VS10", 10.0).unwrap();
        let other = add_profile_view_style(&mut doc, "VS20", 20.0).unwrap();
        let first = add_profile_view_with_style(&mut doc, al, "PV1", v(0.0, -100.0), Some(style), None, None, None).unwrap();
        let second = add_profile_view_with_style(&mut doc, al, "PV2", v(50.0, -300.0), Some(style), None, None, None).unwrap();
        let aside = add_profile_view_with_style(&mut doc, al, "PV3", v(100.0, -500.0), Some(other), None, None, None).unwrap();
        // Zero change: the records return.
        let before = (record_obj(&doc, style), record(&doc, first), record(&doc, second));
        set_profile_view_style_vertical_exaggeration(&mut doc, style, 10.0).unwrap();
        assert_eq!(record_obj(&doc, style), before.0, "the style's bits returned");
        assert_eq!(record(&doc, first), before.1, "the view's bits returned");
        assert_eq!(record(&doc, second), before.2, "the second view's bits returned");
        let back = round_trip(&doc, "exag-zero");
        assert_eq!(record_obj(&back, style), before.0, "the roundtrip keeps the style");
        assert_eq!(record(&back, first), before.1, "the roundtrip keeps the view");
        // The edit: the settings read the new value, the rest stands;
        // both views on the style follow, the view on the other does not.
        let settings = object(&doc, style).unwrap().profile_view_style_settings().unwrap();
        set_profile_view_style_vertical_exaggeration(&mut doc, style, 5.0).unwrap();
        let after = object(&doc, style).unwrap().profile_view_style_settings().unwrap();
        assert_eq!(after.vertical_exaggeration, 5.0, "the style's settings");
        assert_eq!(ProfileViewStyleSettings { vertical_exaggeration: 5.0, ..settings.clone() }, after, "the style's other settings stand");
        assert_eq!(entity(&doc, first).profile_view_frame().unwrap().vertical_scale, 5.0, "the view follows");
        assert_eq!(entity(&doc, second).profile_view_frame().unwrap().vertical_scale, 5.0, "the second view follows");
        assert_eq!(entity(&doc, aside).profile_view_frame().unwrap().vertical_scale, 20.0, "the view on the other style stands");
        let back = round_trip(&doc, "exag");
        assert_eq!(object(&back, style).unwrap().profile_view_style_settings().unwrap().vertical_exaggeration, 5.0, "the roundtrip keeps the value");
        assert_eq!(entity(&back, first).profile_view_frame().unwrap().vertical_scale, 5.0, "the roundtrip keeps the view's scale");
        // Refusals.
        assert!(set_profile_view_style_vertical_exaggeration(&mut doc, style, f64::NAN).is_err(), "finite");
        assert!(set_profile_view_style_vertical_exaggeration(&mut doc, style, 0.0).is_err(), "positive");
        assert!(set_profile_view_style_vertical_exaggeration(&mut doc, al, 5.0).is_err(), "not a profile view style");
        assert!(set_profile_view_style_vertical_exaggeration(&mut doc, first, 5.0).is_err(), "not a style");
    }

    /// The captured application save (env `PVSTYLE_DIR`; no capture byte
    /// ships in the tree): the style's exaggeration set 10 → 5 through
    /// the application's typed API on the tutorial drawing, before and
    /// after. A zero-change update re-encodes the captured style and view
    /// records bit for bit, straight and through a file roundtrip, and
    /// the edit carries the application's values.
    #[test]
    fn capnight_the_style_exaggeration_edit_qualifies_and_carries() {
        let Some(dir) = std::env::var_os("PVSTYLE_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let open = |name: &str| DwgReader::from_file(&dir.join(name)).unwrap().read().unwrap();
        let before = open("pvstyle.bak");
        // The captured drawing's 'Major Grids' style and its one view.
        let (style, view) = captured_style_and_view(&before);
        let old = object(&before, style).unwrap().profile_view_style_settings().unwrap().vertical_exaggeration;
        // Zero change on the captured records (byte identity in memory;
        // the file writer re-encodes style objects, so the roundtrip is
        // checked on the value).
        let style_bits = record_obj(&before, style);
        let view_bits = record(&before, view);
        let mut doc = before;
        set_profile_view_style_vertical_exaggeration(&mut doc, style, old).unwrap();
        assert_eq!(record_obj(&doc, style), style_bits, "the style's bits returned");
        assert_eq!(record(&doc, view), view_bits, "the view's bits returned");
        let back = round_trip(&doc, "capnight-zero");
        assert_eq!(object(&back, style).unwrap().profile_view_style_settings().unwrap().vertical_exaggeration, old, "the roundtrip keeps the value");
        assert_eq!(record(&back, view), view_bits, "the roundtrip keeps the view");
        // The application's edit: 10 → 5.
        let mut doc = open("pvstyle.bak");
        set_profile_view_style_vertical_exaggeration(&mut doc, style, 5.0).unwrap();
        let settings = object(&doc, style).unwrap().profile_view_style_settings().unwrap();
        assert_eq!(settings.vertical_exaggeration, 5.0, "the edited style");
        let after = open("pvstyle.dwg");
        let app = object(&after, style).unwrap().profile_view_style_settings().unwrap();
        assert_eq!(ProfileViewStyleSettings { vertical_exaggeration: 5.0, ..settings.clone() }, ProfileViewStyleSettings { vertical_exaggeration: 5.0, ..app }, "the application's other settings stand (its save re-orders the record's keys; not claimed)");
        assert_eq!(entity(&doc, view).profile_view_frame().unwrap().vertical_scale, 5.0, "the view followed the style");
    }

    /// A captured drawing's edited profile view style ('Major Grids')
    /// and the view on it.
    fn captured_style_and_view(doc: &CadDocument) -> (Handle, Handle) {
        let style = doc.objects.iter().find_map(|(h, o)| match o {
            crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_PROFILE_VIEW_STYLE" && a.decode().strings.first().map(String::as_str) == Some("Major Grids") => Some(*h),
            _ => None,
        }).unwrap();
        let view = doc.entities().find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PROFILE_VIEW" => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        }).unwrap();
        (style, view)
    }

    /// A style record's raw bytes (the writer patches the record's own
    /// bytes, so the zero-change check is byte identity).
    fn record_obj(doc: &CadDocument, h: Handle) -> Vec<u8> {
        object(doc, h).unwrap().raw_dwg_data.clone().unwrap()
    }

    /// The view of a captured stage drawing (the drawing's one profile
    /// view).
    fn view_of(doc: &CadDocument) -> Handle {
        doc.entities().find_map(|e| match e {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_PROFILE_VIEW" => Some(x.common.handle),
                _ => None,
            },
            _ => None,
        }).unwrap()
    }

    /// The captured application stages (env `PVBANDS_DIR`; no capture
    /// byte ships in the tree): a zero-change rows update re-encodes
    /// every stage's record bit for bit, straight and through a file
    /// roundtrip.
    #[test]
    fn pvbands_a_zero_change_rows_update_rewrites_bit_for_bit() {
        let Some(dir) = std::env::var_os("PVBANDS_DIR") else { return };
        for stage in ["stage0", "stage_a", "stage_b", "stage_c", "stage_d", "stage_e"] {
            let mut doc = DwgReader::from_file(&std::path::Path::new(&dir).join(format!("{stage}.dwg"))).unwrap().read().unwrap();
            let view = view_of(&doc);
            let rows = entity(&doc, view).profile_view_bands().unwrap();
            let before = record(&doc, view);
            let update = ProfileViewBandRowsUpdate { order: None, rows: vec![ProfileViewBandRowValues::default(); rows.len()] };
            set_profile_view_band_rows(&mut doc, view, &update).unwrap();
            assert_eq!(record(&doc, view), before, "{stage}");
            let back = round_trip(&doc, &format!("rows-{stage}"));
            assert_eq!(record(&back, view), before, "{stage} roundtrip");
            assert_eq!(entity(&back, view).profile_view_bands().unwrap(), rows, "{stage}");
        }
    }

    /// The captured re-ordered saves (see the lane runlog): moving a band
    /// to another row of the record with the rows update and the typed
    /// style or profile edit of the moved band gives the application's
    /// re-ordered record — the rows and the view's references, and the
    /// record's strings.
    #[test]
    fn pvbands_the_rows_update_equals_the_application_s_reordered_rows() {
        let Some(dir) = std::env::var_os("PVBANDS_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let open = |name: &str| DwgReader::from_file(&dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        // stage_a → stage_b: the bottom band (row 0) moves to the
        // record's last row and takes the "Stations" style.
        let (a, b) = (open("stage_a"), open("stage_b"));
        let (va, vb) = (view_of(&a), view_of(&b));
        let target = entity(&b, vb).profile_view_bands().unwrap()[3].style;
        let mut doc = a;
        set_profile_view_band(&mut doc, va, 0, &ProfileViewBandUpdate { style: Some(Handle::new(target)), ..Default::default() }).unwrap();
        set_profile_view_band_rows(&mut doc, va, &ProfileViewBandRowsUpdate { order: Some(vec![1, 2, 3, 0]), rows: vec![ProfileViewBandRowValues::default(); 4] }).unwrap();
        assert_eq!(entity(&doc, va).profile_view_bands().unwrap(), entity(&b, vb).profile_view_bands().unwrap(), "stage_b rows");
        assert_eq!(record(&doc, va).1, record(&b, vb).1, "stage_b references");
        assert_eq!(record(&doc, va).2, record(&b, vb).2, "stage_b strings");
        // stage_d → stage_e: the bottom band (row 3) moves back to the
        // record's first row; the vertical geometry band reads FG; the
        // application's grid-matched save re-stores every row's minor
        // interval per the view grid (10 → 5) and clears the label-at
        // flags of the geometry rows it does not use — members this
        // writer does not claim beside the order.
        let (d, e) = (open("stage_d"), open("stage_e"));
        let (vd, ve) = (view_of(&d), view_of(&e));
        let e_rows = entity(&e, ve).profile_view_bands().unwrap();
        let fg = e_rows[1].profile1;
        let mut doc = d;
        set_profile_view_band(&mut doc, vd, 0, &ProfileViewBandUpdate { profile1: Some(Handle::new(fg)), profile2: Some(Handle::new(fg)), ..Default::default() }).unwrap();
        set_profile_view_band_rows(&mut doc, vd, &ProfileViewBandRowsUpdate { order: Some(vec![3, 0, 1, 2]), rows: vec![ProfileViewBandRowValues { gap: None, major_interval: None, minor_interval: Some(5.0) }; 4] }).unwrap();
        let ours = entity(&doc, vd).profile_view_bands().unwrap();
        for (i, (ours, app)) in ours.iter().zip(&e_rows).enumerate() {
            if i == 0 {
                assert_eq!(ours, app, "stage_e moved band");
            } else {
                let (lat_s, lat_e) = (ours.label_at_start, ours.label_at_end);
                assert_eq!(*ours, crate::classes::aec::civil::profile::ProfileViewBandRow { label_at_start: lat_s, label_at_end: lat_e, ..app.clone() }, "stage_e row {i}");
            }
            assert_eq!(ours.minor_interval, 5.0, "stage_e row {i} minor");
        }
        assert_eq!(record(&doc, vd).1, record(&e, ve).1, "stage_e references");
        assert_eq!(record(&doc, vd).2, record(&e, ve).2, "stage_e strings");
    }

    /// The rows update refuses out-of-form inputs before it writes.
    #[test]
    fn band_rows_updates_refuse_out_of_form_inputs() {
        use super::super::bands::{BandKind, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)], &[0.0], None).unwrap();
        let bands: Vec<ProfileViewBand> = [BandKind::ProfileData, BandKind::VerticalGeometry, BandKind::HorizontalGeometry].into_iter().map(ProfileViewBand::new).collect();
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &bands, None).unwrap();
        let rows = |n: usize| ProfileViewBandRowsUpdate { order: None, rows: vec![ProfileViewBandRowValues::default(); n] };
        assert!(set_profile_view_band_rows(&mut doc, view, &rows(2)).is_err(), "a value for every row");
        assert!(set_profile_view_band_rows(&mut doc, al, &rows(3)).is_err(), "not a profile view");
        let mut short = rows(3);
        short.order = Some(vec![0, 1]);
        assert!(set_profile_view_band_rows(&mut doc, view, &short).is_err(), "a permutation");
        let mut twice = rows(3);
        twice.order = Some(vec![0, 0, 1]);
        assert!(set_profile_view_band_rows(&mut doc, view, &twice).is_err(), "a permutation of all rows");
        let mut bad = rows(3);
        bad.rows[0].gap = Some(f64::NAN);
        assert!(set_profile_view_band_rows(&mut doc, view, &bad).is_err(), "finite values");
    }

    /// Moving rows and back with the rows update returns the record's
    /// bits; the moved rows carry their private fields, band ids, styles
    /// and profiles; a row's gap and intervals move to the new values.
    #[test]
    fn band_rows_move_and_their_members_change_in_place() {
        use super::super::bands::{BandKind, ProfileViewBand};
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(50.0, 20.0), v(100.0, 15.0)], &[0.0], None).unwrap();
        let bands: Vec<ProfileViewBand> = [BandKind::ProfileData, BandKind::VerticalGeometry, BandKind::HorizontalGeometry].into_iter().map(ProfileViewBand::new).collect();
        let view = add_profile_view_with_bands(&mut doc, al, "PV", v(0.0, -100.0), None, &bands, None).unwrap();
        let before = record(&doc, view);
        let rows = entity(&doc, view).profile_view_bands().unwrap();
        let ids: Vec<i32> = rows.iter().map(|r| r.id).collect();
        // The bottom band to the record's last row.
        set_profile_view_band_rows(&mut doc, view, &ProfileViewBandRowsUpdate { order: Some(vec![1, 2, 0]), rows: vec![ProfileViewBandRowValues::default(); 3] }).unwrap();
        let moved = entity(&doc, view).profile_view_bands().unwrap();
        let ids_moved: Vec<i32> = moved.iter().map(|r| r.id).collect();
        assert_eq!(ids_moved, vec![ids[1], ids[2], ids[0]], "the rows carry their band ids");
        assert_eq!(moved[2], crate::classes::aec::civil::profile::ProfileViewBandRow { id: ids[0], ..rows[0].clone() }, "the moved row carries its members");
        // The label group references follow the rows (checked in the
        // captured reorder test: this crate's geometry bands hide their
        // labels, their label group references are 0).
        let refs: Vec<(u64, u8)> = entity(&doc, view).typed_handles();
        assert_eq!((refs[0].0, refs[1].0, refs[2].0), (0, 0, 0), "this crate's geometry bands hide their labels");
        // The gap and the intervals of a row.
        set_profile_view_band_rows(&mut doc, view, &ProfileViewBandRowsUpdate { order: None, rows: vec![ProfileViewBandRowValues::default(), ProfileViewBandRowValues { gap: Some(0.0125), major_interval: Some(20.0), minor_interval: Some(10.0) }, ProfileViewBandRowValues::default()] }).unwrap();
        let changed = entity(&doc, view).profile_view_bands().unwrap();
        assert_eq!((changed[1].gap, changed[1].major_interval, changed[1].minor_interval), (0.0125, 20.0, 10.0), "the new values");
        assert_eq!((changed[1].weeding, changed[1].stagger, changed[1].id, changed[1].style), (moved[1].weeding, moved[1].stagger, moved[1].id, moved[1].style), "the row's other members stand");
        // Back: the rows and the record's bits return.
        set_profile_view_band_rows(&mut doc, view, &ProfileViewBandRowsUpdate { order: Some(vec![2, 0, 1]), rows: vec![ProfileViewBandRowValues::default(), ProfileViewBandRowValues { gap: Some(rows[1].gap), major_interval: Some(rows[1].major_interval), minor_interval: Some(rows[1].minor_interval) }, ProfileViewBandRowValues::default()] }).unwrap();
        assert_eq!(entity(&doc, view).profile_view_bands().unwrap(), rows, "the rows returned");
        assert_eq!(record(&doc, view), before, "the record's bits returned");
        let back = round_trip(&doc, "move");
        assert_eq!(record(&back, view), before, "the roundtrip keeps the moved record");
    }

    /// A drawing whose alignment and profiles sit on the grid: the view
    /// holds the default style, whose automatic range reads -200–600 and
    /// 70–130 (the data extent 0–400 and 90–110, padded 2 × 100 and
    /// 2 × 10).
    fn grid_doc() -> (CadDocument, Handle, Handle, Handle) {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(400.0, 0.0)], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P1", &[v(0.0, 100.0), v(100.0, 104.0), v(250.0, 98.0), v(400.0, 108.0)], &[40.0, 0.0], None).unwrap();
        crate::classes::aec::civil::add_profile(&mut doc, al, "P2", &[v(0.0, 96.0), v(200.0, 105.0), v(400.0, 102.0)], &[0.0], None).unwrap();
        let view = add_profile_view(&mut doc, al, "PV - (1)", v(0.0, -150.0), None).unwrap();
        let default = Handle::new(default_style_of(&doc, KEY_PROFILE_VIEW_STYLES).unwrap());
        (doc, al, default, view)
    }

    /// The spans a style reassignment leaves alone, relative to the
    /// body start, with the body's bits.
    fn kept_spans(doc: &CadDocument, h: Handle) -> (Vec<(usize, usize)>, Vec<bool>) {
        let a = entity(doc, h);
        let (data, start, end) = a.main_stream().unwrap();
        let s = view_style_spans(data, start, end).unwrap();
        let rel = |(a, z): (usize, usize)| (a - start, z - start);
        let kept: Vec<(usize, usize)> = s.kept.iter().map(|sp| rel(*sp)).collect();
        let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
        (kept, bits)
    }

    /// The application's style edit through code-built forms: the
    /// reassignment of the style a view already carries re-encodes the
    /// record bit for bit, through the file roundtrip too.
    #[test]
    fn a_reassignment_of_the_style_a_view_carries_is_a_zero_change() {
        let (mut doc, _al, default, view) = grid_doc();
        let before = record(&doc, view);
        set_profile_view_style(&mut doc, view, default).unwrap();
        assert_eq!(record(&doc, view), before, "the record returned");
        let back = round_trip(&doc, "style-zero");
        assert_eq!(record(&back, view), before, "the roundtrip keeps the record");
    }

    /// The style edit: the range re-pads the data extent with the new
    /// style's paddings measured in its axes' major intervals, the
    /// title's y offset follows in both its slots, the scale follows
    /// the exaggeration it followed, the style reference is the edit's
    /// one changed reference, and every other changed bit lies in the
    /// style-following spans; the edit is idempotent and turning back
    /// to the first style returns the record's original bits, through
    /// the file roundtrip too.
    #[test]
    fn the_style_edit_re_grids_the_view() {
        let (mut doc, _al, default, view) = grid_doc();
        let before = record(&doc, view);
        let (old_kept, old_bits) = kept_spans(&doc, view);
        let mut full = ProfileViewStyleSettings::default();
        full.grid.padding = [0.0, 0.0, 1.0, 1.0];
        full.title.offset = [0.0, 0.015];
        full.left.minor.interval = 0.5;
        full.bottom.minor.interval = 5.0;
        full.vertical_exaggeration = 5.0;
        let full_grid = add_profile_view_style_with(&mut doc, "Full Grid", &full).unwrap();
        set_profile_view_style(&mut doc, view, full_grid).unwrap();
        // The style reference and the re-gridded range.
        let a = entity(&doc, view);
        let nb = a.profile_view_bands().unwrap().len();
        let new = record(&doc, view);
        let changed_refs: Vec<usize> = before.1.iter().zip(&new.1).enumerate().filter(|(_, (x, y))| x != y).map(|(i, _)| i).collect();
        assert_eq!(changed_refs, vec![nb + 2], "the style reference is the edit's one changed reference");
        assert_eq!(new.1[nb + 2].0, full_grid.value(), "the view carries the picked style");
        assert_eq!(new.2, before.2, "the strings stand");
        assert_eq!(a.profile_view_frame().unwrap(), ProfileViewFrame { origin: Vector2::new(0.0, -150.0), station_min: 0.0, station_max: 400.0, elevation_min: 80.0, elevation_max: 120.0, vertical_scale: 5.0 }, "the range re-padded");
        // The title's y offset follows in both its slots.
        let a = entity(&doc, view);
        let (data, start, end) = a.main_stream().unwrap();
        let s = view_style_spans(data, start, end).unwrap();
        let read = |span: (usize, usize)| {
            let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, end);
            b.skip(span.0 - start).unwrap();
            b.bit_double().unwrap()
        };
        assert_eq!(read(s.title_offset), 0.015, "the head's title offset");
        assert_eq!(read(s.tail_title_offset), 0.015, "the tail's title offset");
        // The spans the edit leaves alone hold the same bits, in both
        // records (their positions shift where the frame's zero doubles
        // encode shorter).
        let (new_kept, new_bits) = kept_spans(&doc, view);
        assert_eq!(old_kept.len(), new_kept.len(), "the kept spans' count stands");
        for (o, n) in old_kept.iter().zip(&new_kept) {
            assert_eq!(o.1 - o.0, n.1 - n.0, "the kept span {o:?}'s length stands");
            assert_eq!(old_bits[o.0..o.1], new_bits[n.0..n.1], "the kept span {o:?}'s bits stand");
        }
        // The edit repeats as a zero change, and turning back returns
        // the record's original bits; the roundtrip keeps both.
        let edited = new.clone();
        set_profile_view_style(&mut doc, view, full_grid).unwrap();
        assert_eq!(record(&doc, view), edited, "the repeated edit returned the record");
        let back = round_trip(&doc, "style-edit");
        assert_eq!(record(&back, view), edited, "the roundtrip keeps the edited record");
        set_profile_view_style(&mut doc, view, default).unwrap();
        assert_eq!(record(&doc, view), before, "the first style returned the record");
        let back = round_trip(&doc, "style-back");
        assert_eq!(record(&back, view), before, "the roundtrip keeps the returned record");
    }

    /// The edit refuses what the captures do not map, by name, and
    /// writes nothing.
    #[test]
    fn the_style_edit_refuses_what_the_captures_do_not_map() {
        let (mut doc, al, _default, view) = grid_doc();
        let v = Vector2::new;
        let before = record(&doc, view);
        let names = ["one", "two", "three", "four", "five", "six"];
        let tweak = |doc: &mut CadDocument, f: &dyn Fn(&mut ProfileViewStyleSettings), name: &str| {
            let mut s = ProfileViewStyleSettings::default();
            s.grid.padding = [0.0, 0.0, 1.0, 1.0];
            s.title.offset = [0.0, 0.015];
            f(&mut s);
            add_profile_view_style_with(doc, name, &s).unwrap()
        };
        let ok = tweak(&mut doc, &|_| (), names[0]);
        // Not a view, not a handle, not a style.
        assert!(matches!(set_profile_view_style(&mut doc, al, ok), Err(_)));
        assert!(matches!(set_profile_view_style(&mut doc, Handle::new(0x999_999), ok), Err(_)));
        assert!(matches!(set_profile_view_style(&mut doc, view, Handle::new(0)), Err(_)));
        assert!(matches!(set_profile_view_style(&mut doc, view, al), Err(_)));
        // A style whose title text, text height, border gap or axis
        // titles differ; one that runs right to left.
        let text = tweak(&mut doc, &|s: &mut ProfileViewStyleSettings| s.title.text = "Other".into(), names[1]);
        assert!(matches!(set_profile_view_style(&mut doc, view, text), Err(_)));
        let height = tweak(&mut doc, &|s: &mut ProfileViewStyleSettings| s.title.text_height = 0.006, names[2]);
        assert!(matches!(set_profile_view_style(&mut doc, view, height), Err(_)));
        let gap = tweak(&mut doc, &|s: &mut ProfileViewStyleSettings| s.title.border_gap = 0.006, names[3]);
        assert!(matches!(set_profile_view_style(&mut doc, view, gap), Err(_)));
        let axis = tweak(&mut doc, &|s: &mut ProfileViewStyleSettings| s.left.title.offset = [-0.03, 0.0], names[4]);
        assert!(matches!(set_profile_view_style(&mut doc, view, axis), Err(_)));
        let right = tweak(&mut doc, &|s: &mut ProfileViewStyleSettings| s.right_to_left = true, names[5]);
        assert!(matches!(set_profile_view_style(&mut doc, view, right), Err(_)));
        // A view whose stations are set by hand does not re-grid.
        let ranged = add_profile_view_with_style(&mut doc, al, "PV - (2)", v(0.0, -300.0), Some(ok), Some((0.0, 400.0)), None, None).unwrap();
        assert!(matches!(set_profile_view_style(&mut doc, ranged, ok), Err(_)));
        assert_eq!(record(&doc, view), before, "the refusals wrote nothing");
    }

}
