//! A grading style's Center Marker, Slope Patterns and Display settings
//! (`AECC_GRADING_STYLE`: settings keys, then component lists, plan then
//! model; see [`crate::classes::aec::civil::style`]).
//!
//! Keys (measured): 0x0D030301 the center marker's size type (0
//! percentage of screen, 1 plotted size, 2 fixed size), 0x02030302 the
//! percentage of screen (a fraction), 0x02030303 the plotted size,
//! 0x02030304 the fixed size, 0x10030401 the slope pattern style (a
//! reference, none while slope patterns are off), 0x03030403 slope range
//! (a byte), 0x02030404 and 0x02030405 its minimum and maximum slope (rise
//! over run). Components, in plan and in model: center marker, daylight
//! line, projection lines, internal edges, solid shading, slope pattern.

use super::parcel_style::{reference_index, write_style, KeyEdit, ParcelStyleComponent, ParcelStyleSettings, Piece};
use super::support::*;
use crate::classes::aec::civil::alignment::KeyValue;
use crate::classes::aec::civil::style::spans;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

const SIZE_TYPE: u32 = 0x0D03_0301;
const PERCENT: u32 = 0x0203_0302;
const PLOTTED: u32 = 0x0203_0303;
const FIXED: u32 = 0x0203_0304;
const SLOPE_PATTERN: u32 = 0x1003_0401;
const SLOPE_RANGE: u32 = 0x0303_0403;
const SLOPE_MIN: u32 = 0x0203_0404;
const SLOPE_MAX: u32 = 0x0203_0405;

/// The name Create New gives a grading style (measured).
pub const NEW_GRADING_STYLE: &str = "New Grading Style";

/// A grading style's settings outside its Information.
#[derive(Debug, Clone, PartialEq)]
pub struct GradingStyleSettings {
    /// The center marker's size type: 0 percentage of screen, 1 plotted
    /// size, 2 fixed size.
    pub size_type: i32,
    /// The percentage of screen as a fraction (0.02 for 2%).
    pub percent: f64,
    /// The plotted size in drawing units of paper (metres in a metric
    /// drawing: 0.041667 reads 41.67mm).
    pub plotted: f64,
    pub fixed: f64,
    /// The slope pattern style; none while slope patterns are off.
    pub slope_pattern: Handle,
    pub slope_range: bool,
    /// The slope range's ends as rise over run (1/6 reads 6.00:1).
    pub slope_min: f64,
    pub slope_max: f64,
    /// Components by list: 0 plan, 1 model.
    pub lists: Vec<Vec<ParcelStyleComponent>>,
}

/// A grading style's settings (see [`GradingStyleSettings`]); the
/// collection record reads too (the settings a new style starts from).
pub fn grading_style_settings(doc: &CadDocument, style: Handle) -> Option<GradingStyleSettings> {
    let o = object(doc, style).filter(|o| o.dxf_name == "AECC_GRADING_STYLE")?;
    let (data, start, end) = o.main_stream()?;
    let s = spans(data, start, end)?;
    let d = o.decode();
    let key = |k: u32| s.keys.iter().find(|x| x.0 == k).map(|x| &x.1);
    let num = |k: u32| match key(k) {
        Some(KeyValue::Double(v)) => *v,
        _ => 0.0,
    };
    let mut lists = vec![Vec::new(); 2];
    for (k, c) in s.components.iter().enumerate() {
        let t = d.handles.get(s.refs + 3 * k..s.refs + 3 * k + 3)?;
        lists.get_mut(c.list)?.push(ParcelStyleComponent { visible: c.visible, color: c.color, layer: Handle::new(t[0]), linetype: Handle::new(t[1]), lineweight: c.lineweight, linetype_scale: c.linetype_scale });
    }
    Some(GradingStyleSettings {
        size_type: match key(SIZE_TYPE) {
            Some(KeyValue::Long(v)) => *v,
            _ => 0,
        },
        percent: num(PERCENT),
        plotted: num(PLOTTED),
        fixed: num(FIXED),
        slope_pattern: reference_index(&s.keys, s.header, SLOPE_PATTERN).and_then(|i| d.handles.get(i)).map_or(Handle::new(0), |h| Handle::new(*h)),
        slope_range: matches!(key(SLOPE_RANGE), Some(KeyValue::Byte(1))),
        slope_min: num(SLOPE_MIN),
        slope_max: num(SLOPE_MAX),
        lists,
    })
}

/// Writes `settings` to the grading style `style` (its components: as
/// many, in the same lists, as the style has), the last modifier `user`
/// at `now` (UTC seconds since 1970). Measured on the application's own
/// edits: the size type, slope patterns on (the style "Basic" referred)
/// and the last modifier and its time; the record's other contents stand.
pub fn set_grading_style_settings(doc: &mut CadDocument, style: Handle, settings: &GradingStyleSettings, user: &str, now: f64) -> Result<(), DxfError> {
    if object(doc, style).map(|o| o.dxf_name.as_str()) != Some("AECC_GRADING_STYLE") {
        return Err(invalid("not a grading style this crate writes"));
    }
    let sizes = [settings.percent, settings.plotted, settings.fixed];
    if !(0..=2).contains(&settings.size_type) || sizes.iter().any(|v| !(v.is_finite() && *v > 0.0)) {
        return Err(invalid("the marker size must be a number above 0"));
    }
    if ![settings.slope_min, settings.slope_max].iter().all(|v| v.is_finite() && *v > 0.0) {
        return Err(invalid("the slope range must be slopes above 0"));
    }
    let st = ParcelStyleSettings {
        observe_fill: false,
        fill_distance: 0.0,
        name_template: String::new(),
        marker_style: Handle::new(0),
        lists: settings.lists.iter().map(|l| l.iter().map(|c| (*c, None)).collect()).collect(),
    };
    let extra = [
        (SIZE_TYPE, KeyEdit::Field(Piece::Long(settings.size_type))),
        (PERCENT, KeyEdit::Field(Piece::Double(settings.percent))),
        (PLOTTED, KeyEdit::Field(Piece::Double(settings.plotted))),
        (FIXED, KeyEdit::Field(Piece::Double(settings.fixed))),
        (SLOPE_RANGE, KeyEdit::Field(Piece::Byte(u8::from(settings.slope_range)))),
        (SLOPE_MIN, KeyEdit::Field(Piece::Double(settings.slope_min))),
        (SLOPE_MAX, KeyEdit::Field(Piece::Double(settings.slope_max))),
        (SLOPE_PATTERN, KeyEdit::Ref(settings.slope_pattern)),
    ];
    write_style(doc, style, &st, None, &extra, user, now)
}

/// A grading style made new (Create New) in the collection of `source`,
/// the style selected when it is made, as the application writes one
/// (measured): no description, made and last changed by `user` at `now`,
/// the collection's components, the marker at 2% of the screen (plotted
/// and fixed sizes 2), no slope pattern and no slope range (6.00:1 to
/// 0.50:1).
pub fn add_new_grading_style(doc: &mut CadDocument, source: Handle, name: &str, user: &str, now: f64) -> Result<Handle, DxfError> {
    let collection = object(doc, source).filter(|o| o.dxf_name == "AECC_GRADING_STYLE").map(|o| o.owner).ok_or_else(|| invalid("not a grading style this crate copies"))?;
    let defaults = grading_style_settings(doc, collection).ok_or_else(|| invalid("the grading style collection cannot be read"))?;
    let style = super::site::add_parcel_style(doc, source, name, "", user, user, now)?;
    let settings = GradingStyleSettings { size_type: 0, percent: 0.02, plotted: 2.0, fixed: 2.0, slope_pattern: Handle::new(0), slope_range: false, slope_min: 1.0 / 6.0, slope_max: 2.0, lists: defaults.lists };
    set_grading_style_settings(doc, style, &settings, user, now)?;
    Ok(style)
}
