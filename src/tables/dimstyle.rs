//! Dimension style table entry

use super::TableEntry;
use crate::types::{Color, Handle};

/// A dimension style table entry (analogous to the reference DimensionStyle)
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct DimStyle {
    /// Unique handle
    pub handle: Handle,
    /// Style name
    pub name: String,
    #[cfg_attr(feature = "serde", serde(default))]
    pub xref_reference: bool,
    #[cfg_attr(feature = "serde", serde(default))]
    pub xref_resolved: bool,
    #[cfg_attr(feature = "serde", serde(default))]
    pub xref_dependent: bool,
    #[cfg_attr(feature = "serde", serde(default))]
    pub xref_handle: Handle,

    // ─── Dimension line ───
    /// Dimension line color (DIMCLRD, code 176)
    pub dimclrd: i16,
    /// DWG true-color override for DIMCLRD; DXF exposes only the ACI field.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimclrd_true_color: Option<Color>,
    /// Dimension line extension (DIMDLE, code 46)
    pub dimdle: f64,
    /// Dimension line increment for continuation (DIMDLI, code 43)
    pub dimdli: f64,
    /// Dimension line gap (DIMGAP, code 147)
    pub dimgap: f64,
    /// Dimension line weight (DIMLWD, code 371)
    pub dimlwd: i16,
    /// Suppress first dimension line (DIMSD1, code 281)
    pub dimsd1: bool,
    /// Suppress second dimension line (DIMSD2, code 282)
    pub dimsd2: bool,

    // ─── Extension line ───
    /// Extension line color (DIMCLRE, code 177)
    pub dimclre: i16,
    /// DWG true-color override for DIMCLRE.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimclre_true_color: Option<Color>,
    /// Extension line extension (DIMEXE, code 44)
    pub dimexe: f64,
    /// Extension line offset (DIMEXO, code 42)
    pub dimexo: f64,
    /// Extension line weight (DIMLWE, code 372)
    pub dimlwe: i16,
    /// Suppress first extension line (DIMSE1, code 75)
    pub dimse1: bool,
    /// Suppress second extension line (DIMSE2, code 76)
    pub dimse2: bool,
    /// Fixed extension line length (DIMFXL, code 49)
    pub dimfxl: f64,
    /// Fixed extension line length on (DIMFXLON, code 290)
    pub dimfxlon: bool,

    // ─── Arrows ───
    /// Arrow size (DIMASZ, code 41)
    pub dimasz: f64,
    /// Arrow block handle (DIMBLK, code 342)
    pub dimblk: Handle,
    /// First arrow block handle (DIMBLK1, code 343)
    pub dimblk1: Handle,
    /// Second arrow block handle (DIMBLK2, code 344)
    pub dimblk2: Handle,
    /// Leader arrow block handle (DIMLDRBLK, code 341)
    pub dimldrblk: Handle,
    /// R13/R14 arrow block names, before these references became handles.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimblk_name: String,
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimblk1_name: String,
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimblk2_name: String,
    /// Separate arrow blocks (DIMSAH, code 173)
    pub dimsah: bool,
    /// Center mark size (DIMCEN, code 141)
    pub dimcen: f64,
    /// Tick size (DIMTSZ, code 142)
    pub dimtsz: f64,

    // ─── Text ───
    /// Dimension text color (DIMCLRT, code 178)
    pub dimclrt: i16,
    /// DWG true-color override for DIMCLRT.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimclrt_true_color: Option<Color>,
    /// Text height (DIMTXT, code 140)
    pub dimtxt: f64,
    /// Text horizontal alignment / justification (DIMJUST, code 280)
    pub dimjust: i16,
    /// Text vertical alignment (DIMTAD, code 77)
    pub dimtad: i16,
    /// Text vertical position (DIMTVP, code 145)
    pub dimtvp: f64,
    /// Text inside horizontal (DIMTIH, code 73)
    pub dimtih: bool,
    /// Text outside horizontal (DIMTOH, code 74)
    pub dimtoh: bool,
    /// Text inside extensions (DIMTIX, code 174)
    pub dimtix: bool,
    /// Suppress outside extensions (DIMSOXD, code 175)
    pub dimsoxd: bool,
    /// Text background fill mode (DIMTFILL, code 69)
    pub dimtfill: i16,
    /// Text background fill color (DIMTFILLCLR, code 70)
    pub dimtfillclr: i16,
    /// DWG true-color override for DIMTFILLCLR.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimtfillclr_true_color: Option<Color>,
    /// Text movement (DIMTMOVE, code 279)
    pub dimtmove: i16,
    /// Text direction (DIMTXTDIRECTION, code 295)
    pub dimtxtdirection: bool,
    /// R2010+ alternate measurement zero-factor and suffix.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimaltmzf: f64,
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimaltmzs: String,
    /// R2010+ primary measurement zero-factor and suffix.
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimmzf: f64,
    #[cfg_attr(feature = "serde", serde(default))]
    pub dimmzs: String,
    /// Text style handle (DIMTXSTY, code 340)
    pub dimtxsty_handle: Handle,
    /// Text style name
    pub dimtxsty: String,

    // ─── Scale / units ───
    /// Dimension scale factor (DIMSCALE, code 40)
    pub dimscale: f64,
    /// Linear scale factor (DIMLFAC, code 144)
    pub dimlfac: f64,
    /// Linear unit format (DIMLUNIT, code 277)
    pub dimlunit: i16,
    /// Decimal places (DIMDEC, code 271)
    pub dimdec: i16,
    /// Rounding (DIMRND, code 45)
    pub dimrnd: f64,
    /// Decimal separator (DIMDSEP, code 278)
    pub dimdsep: i16,
    /// Zero handling (DIMZIN, code 78)
    pub dimzin: i16,

    // ─── Angular ───
    /// Angular unit format (DIMAUNIT, code 275)
    pub dimaunit: i16,
    /// Angular decimal places (DIMADEC, code 179)
    pub dimadec: i16,
    /// Angular zero handling (DIMAZIN, code 79)
    pub dimazin: i16,

    // ─── Alternate units ───
    /// Alternate unit dimensioning on (DIMALT, code 170)
    pub dimalt: bool,
    /// Alternate unit scale factor (DIMALTF, code 143)
    pub dimaltf: f64,
    /// Alternate unit decimal places (DIMALTD, code 171)
    pub dimaltd: i16,
    /// Alternate unit format (DIMALTU, code 273)
    pub dimaltu: i16,
    /// Alternate unit tolerance decimal places (DIMALTTD, code 274)
    pub dimalttd: i16,
    /// Alternate unit rounding (DIMALTRND, code 148)
    pub dimaltrnd: f64,
    /// Alternate unit suffix (DIMAPOST, code 4)
    pub dimapost: String,
    /// Alternate unit zero handling (DIMALTZ, code 285)
    pub dimaltz: i16,
    /// Alternate unit tolerance zero handling (DIMALTTZ, code 286)
    pub dimalttz: i16,

    // ─── Tolerances ───
    /// Generate tolerances (DIMTOL, code 71)
    pub dimtol: bool,
    /// Limits generation (DIMLIM, code 72)
    pub dimlim: bool,
    /// Plus tolerance (DIMTP, code 47)
    pub dimtp: f64,
    /// Minus tolerance (DIMTM, code 48)
    pub dimtm: f64,
    /// Tolerance decimal places (DIMTDEC, code 272)
    pub dimtdec: i16,
    /// Tolerance scale factor (DIMTFAC, code 146)
    pub dimtfac: f64,
    /// Tolerance alignment (DIMTOLJ, code 283)
    pub dimtolj: i16,
    /// Tolerance zero handling (DIMTZIN, code 284)
    pub dimtzin: i16,

    // ─── Fit ───
    /// Text/arrow fit (DIMATFIT, code 289)
    pub dimatfit: i16,
    /// Text outside flow line (DIMTOFL, code 172)
    pub dimtofl: bool,
    /// Cursor update (DIMUPT, code 288)
    pub dimupt: bool,
    /// Dimension fit (DIMFIT, code 287) — obsolete
    pub dimfit: i16,

    // ─── Formatting ───
    /// Postfix (DIMPOST, code 3)
    pub dimpost: String,
    /// Fraction format (DIMFRAC, code 276)
    pub dimfrac: i16,
    /// Arc length symbol position (DIMARCSYM, code 90)
    pub dimarcsym: i16,
    /// Jogged radius angle (DIMJOGANG, code 50)
    pub dimjogang: f64,

    // ─── Linetype handles ───
    /// Dimension line linetype handle (code 345)
    pub dimltex_handle: Handle,
    /// Extension line 1 linetype handle (code 346)
    pub dimltex1_handle: Handle,
    /// Extension line 2 linetype handle (code 347)
    pub dimltex2_handle: Handle,

    /// Obsolete DIMUNIT (code 270)
    pub dimunit: i16,
    /// Annotative: dimensions using this style scale with the annotation scale.
    /// Persisted as XDATA under the `AcadAnnotative` application:
    /// `AnnotativeData { 1 <flag> }`.
    pub annotative: bool,
}

impl DimStyle {
    /// Create a new dimension style
    pub fn new(name: impl Into<String>) -> Self {
        DimStyle {
            handle: Handle::NULL,
            name: name.into(),
            xref_reference: false,
            xref_resolved: false,
            xref_dependent: false,
            xref_handle: Handle::NULL,
            // Dimension line
            dimclrd: 0,
            dimclrd_true_color: None,
            dimdle: 0.0,
            dimdli: 3.75,
            dimgap: 0.625,
            dimlwd: -2, // ByBlock
            dimsd1: false,
            dimsd2: false,
            // Extension line
            dimclre: 0,
            dimclre_true_color: None,
            dimexe: 1.25,
            dimexo: 0.625,
            dimlwe: -2, // ByBlock
            dimse1: false,
            dimse2: false,
            dimfxl: 1.0,
            dimfxlon: false,
            // Arrows
            dimasz: 0.18,
            dimblk: Handle::NULL,
            dimblk1: Handle::NULL,
            dimblk2: Handle::NULL,
            dimldrblk: Handle::NULL,
            dimblk_name: String::new(),
            dimblk1_name: String::new(),
            dimblk2_name: String::new(),
            dimsah: true,
            dimcen: 0.09,
            dimtsz: 0.0,
            // Text
            dimclrt: 0,
            dimclrt_true_color: None,
            dimtxt: 0.18,
            dimjust: 0,
            dimtad: 1, // Above
            dimtvp: 0.0,
            dimtih: false,
            dimtoh: false,
            dimtix: false,
            dimsoxd: false,
            dimtfill: 0,
            dimtfillclr: 0,
            dimtfillclr_true_color: None,
            dimtmove: 0,
            dimtxtdirection: false,
            dimaltmzf: 100.0,
            dimaltmzs: String::new(),
            dimmzf: 100.0,
            dimmzs: String::new(),
            dimtxsty_handle: Handle::NULL,
            dimtxsty: "Standard".to_string(),
            // Scale/units
            dimscale: 1.0,
            dimlfac: 1.0,
            dimlunit: 2,
            dimdec: 2,
            dimrnd: 0.0,
            dimdsep: 46, // '.'
            dimzin: 8,
            // Angular
            dimaunit: 0,
            dimadec: 0,
            dimazin: 0,
            // Alternate units
            dimalt: false,
            dimaltf: 25.4,
            dimaltd: 3,
            dimaltu: 2,
            dimalttd: 3,
            dimaltrnd: 0.0,
            dimapost: String::new(),
            dimaltz: 0,
            dimalttz: 0,
            // Tolerances
            dimtol: false,
            dimlim: false,
            dimtp: 0.0,
            dimtm: 0.0,
            dimtdec: 2,
            dimtfac: 1.0,
            dimtolj: 0,
            dimtzin: 8,
            // Fit
            dimatfit: 3,
            dimtofl: false,
            dimupt: false,
            dimfit: 0,
            // Formatting
            dimpost: "<>".to_string(),
            dimfrac: 0,
            dimarcsym: 0,
            dimjogang: std::f64::consts::FRAC_PI_4,
            // Linetype handles
            dimltex_handle: Handle::NULL,
            dimltex1_handle: Handle::NULL,
            dimltex2_handle: Handle::NULL,
            // Obsolete
            dimunit: 2,
            annotative: false,
        }
    }

    /// This style with a dimension's own overrides applied.
    ///
    /// AutoCAD and BricsCAD store what differs on one dimension from its style
    /// in the dimension's extended data: application `ACAD`, a string
    /// `DSTYLE`, then a `{ ... }` group of (DIMSTYLE group code, value) pairs.
    /// Returns `None` when the dimension carries no such group. Codes this
    /// does not model are skipped, as is DIMTXSTY (340): the text style is
    /// used by name, which takes the document to resolve.
    pub fn with_overrides(&self, xdata: &crate::xdata::ExtendedData) -> Option<DimStyle> {
        use crate::xdata::XDataValue;
        let record = xdata.get_record("ACAD")?;
        let start = record
            .values
            .iter()
            .position(|v| matches!(v, XDataValue::String(s) if s.eq_ignore_ascii_case("DSTYLE")))?;
        let mut values = record.values[start + 1..].iter();
        if !matches!(values.next(), Some(XDataValue::ControlString(s)) if s == "{") {
            return None;
        }
        let mut style = self.clone();
        while let Some(code) = values.next() {
            let code = match code {
                XDataValue::ControlString(s) if s == "}" => break,
                XDataValue::Integer16(c) => *c,
                _ => continue,
            };
            let Some(value) = values.next() else { break };
            let real = match value {
                XDataValue::Real(v) | XDataValue::Distance(v) | XDataValue::ScaleFactor(v) => {
                    Some(*v)
                }
                _ => None,
            };
            let int = match value {
                XDataValue::Integer16(v) => Some(*v),
                XDataValue::Integer32(v) => i16::try_from(*v).ok(),
                _ => None,
            };
            match value {
                XDataValue::String(text) => {
                    match code {
                        3 => style.dimpost = text.clone(),
                        4 => style.dimapost = text.clone(),
                        _ => {}
                    }
                    continue;
                }
                XDataValue::Handle(handle) => {
                    match code {
                        341 => style.dimldrblk = *handle,
                        342 => style.dimblk = *handle,
                        343 => style.dimblk1 = *handle,
                        344 => style.dimblk2 = *handle,
                        345 => style.dimltex_handle = *handle,
                        346 => style.dimltex1_handle = *handle,
                        347 => style.dimltex2_handle = *handle,
                        _ => {}
                    }
                    continue;
                }
                _ => {}
            }
            match (code, real, int) {
                (40, Some(v), _) => style.dimscale = v,
                (41, Some(v), _) => style.dimasz = v,
                (42, Some(v), _) => style.dimexo = v,
                (43, Some(v), _) => style.dimdli = v,
                (44, Some(v), _) => style.dimexe = v,
                (45, Some(v), _) => style.dimrnd = v,
                (46, Some(v), _) => style.dimdle = v,
                (47, Some(v), _) => style.dimtp = v,
                (48, Some(v), _) => style.dimtm = v,
                (49, Some(v), _) => style.dimfxl = v,
                (50, Some(v), _) => style.dimjogang = v,
                (140, Some(v), _) => style.dimtxt = v,
                (141, Some(v), _) => style.dimcen = v,
                (142, Some(v), _) => style.dimtsz = v,
                (143, Some(v), _) => style.dimaltf = v,
                (144, Some(v), _) => style.dimlfac = v,
                (145, Some(v), _) => style.dimtvp = v,
                (146, Some(v), _) => style.dimtfac = v,
                (147, Some(v), _) => style.dimgap = v,
                (148, Some(v), _) => style.dimaltrnd = v,
                (69, _, Some(v)) => style.dimtfill = v,
                (70, _, Some(v)) => {
                    style.dimtfillclr = v;
                    style.dimtfillclr_true_color = None;
                }
                (71, _, Some(v)) => style.dimtol = v != 0,
                (72, _, Some(v)) => style.dimlim = v != 0,
                (73, _, Some(v)) => style.dimtih = v != 0,
                (74, _, Some(v)) => style.dimtoh = v != 0,
                (75, _, Some(v)) => style.dimse1 = v != 0,
                (76, _, Some(v)) => style.dimse2 = v != 0,
                (77, _, Some(v)) => style.dimtad = v,
                (78, _, Some(v)) => style.dimzin = v,
                (79, _, Some(v)) => style.dimazin = v,
                (90, _, Some(v)) => style.dimarcsym = v,
                (170, _, Some(v)) => style.dimalt = v != 0,
                (171, _, Some(v)) => style.dimaltd = v,
                (172, _, Some(v)) => style.dimtofl = v != 0,
                (173, _, Some(v)) => style.dimsah = v != 0,
                (174, _, Some(v)) => style.dimtix = v != 0,
                (175, _, Some(v)) => style.dimsoxd = v != 0,
                (176, _, Some(v)) => {
                    style.dimclrd = v;
                    style.dimclrd_true_color = None;
                }
                (177, _, Some(v)) => {
                    style.dimclre = v;
                    style.dimclre_true_color = None;
                }
                (178, _, Some(v)) => {
                    style.dimclrt = v;
                    style.dimclrt_true_color = None;
                }
                (179, _, Some(v)) => style.dimadec = v,
                (271, _, Some(v)) => style.dimdec = v,
                (272, _, Some(v)) => style.dimtdec = v,
                (273, _, Some(v)) => style.dimaltu = v,
                (274, _, Some(v)) => style.dimalttd = v,
                (275, _, Some(v)) => style.dimaunit = v,
                (276, _, Some(v)) => style.dimfrac = v,
                (277, _, Some(v)) => style.dimlunit = v,
                (278, _, Some(v)) => style.dimdsep = v,
                (279, _, Some(v)) => style.dimtmove = v,
                (280, _, Some(v)) => style.dimjust = v,
                (281, _, Some(v)) => style.dimsd1 = v != 0,
                (282, _, Some(v)) => style.dimsd2 = v != 0,
                (283, _, Some(v)) => style.dimtolj = v,
                (284, _, Some(v)) => style.dimtzin = v,
                (285, _, Some(v)) => style.dimaltz = v,
                (286, _, Some(v)) => style.dimalttz = v,
                (287, _, Some(v)) => style.dimfit = v,
                (288, _, Some(v)) => style.dimupt = v != 0,
                (289, _, Some(v)) => style.dimatfit = v,
                (290, _, Some(v)) => style.dimfxlon = v != 0,
                (295, _, Some(v)) => style.dimtxtdirection = v != 0,
                (371, _, Some(v)) => style.dimlwd = v,
                (372, _, Some(v)) => style.dimlwe = v,
                _ => {}
            }
        }
        Some(style)
    }

    /// Create the standard dimension style
    pub fn standard() -> Self {
        Self::new("Standard")
    }

    /// The built-in values used for DIMSTYLE groups that a DXF leaves out.
    ///
    /// Writers may omit groups equal to the format's imperial defaults, so a
    /// reader must start from those, not from the metric values [`Self::new`]
    /// uses for freshly created styles. The differences affect zero
    /// suppression, text orientation, precision, placement and line offsets.
    pub fn dxf_defaults(name: impl Into<String>) -> Self {
        DimStyle {
            dimdli: 0.38,
            dimgap: 0.09,
            dimexe: 0.18,
            dimexo: 0.0625,
            dimsah: false,
            dimtad: 0,
            dimtih: true,
            dimtoh: true,
            dimdec: 4,
            dimtdec: 4,
            dimzin: 0,
            dimtzin: 0,
            dimaltd: 2,
            dimalttd: 2,
            dimtolj: 1,
            ..Self::new(name)
        }
    }
}

impl TableEntry for DimStyle {
    fn handle(&self) -> Handle {
        self.handle
    }

    fn set_handle(&mut self, handle: Handle) {
        self.handle = handle;
    }

    fn name(&self) -> &str {
        &self.name
    }

    fn set_name(&mut self, name: String) {
        self.name = name;
    }

    fn is_standard(&self) -> bool {
        self.name == "Standard"
    }
}
