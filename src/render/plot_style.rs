//! Plot style tables: what a `.ctb` or `.stb` file makes of the colour and
//! the lineweight of an object when a layout is plotted, or shown with
//! "Display plot styles" on.
//!
//! # The file
//!
//! A plot style table is a text, deflated. The file starts with the line
//! `PIAFILEVERSION_2.0,CTBVER1,compress` (`STBVER1` for a named table), a
//! line break and the name of the codec, `pmzlibcodec`. Twelve bytes follow,
//! three little-endian words (a checksum, the length of the text and the
//! length of the stream), and then a zlib stream. The text is a list of
//! `key=value` lines and of `key{ ... }` groups:
//!
//! ```text
//! description="
//! aci_table_available=TRUE
//! scale_factor=1.0
//! apply_factor=FALSE
//! custom_lineweight_display_units=0
//! aci_table{
//!  0="Color_1
//!  ...
//! }
//! plot_style{
//!  0{
//!   name="Color_1
//!   color=-1
//!   mode_color=-1
//!   color_policy=13
//!   screen=100
//!   lineweight=0
//!   ...
//!  }
//!  ...
//! }
//! custom_lineweight_table{
//!  0=0
//!  1=0.05
//!  ...
//! }
//! ```
//!
//! A string starts with a quotation mark and runs to the end of its line.
//! In a colour-dependent table style `n` is that of colour `n + 1` of the
//! index (the `aci_table` group says so again); in a named table the styles
//! are found by their names, which the objects and layers of a drawing with
//! named plot styles carry (see
//! [`CompileOptions::plot_style_tables`](super::CompileOptions::plot_style_tables)).
//! `color` is -1 for the colour of the object, else an `AcCmEntityColor`
//! word (method byte `0xC2` with red, green and blue, or `0xC3` with a
//! colour of the index). `lineweight` is 0 for the
//! lineweight of the object, else one more than an index into
//! `custom_lineweight_table`, which lists millimetres. `screen` is the ink
//! in percent. Bit 2 of `color_policy` converts the colour to grey.
//!
//! The format is not published; this follows the files AutoCAD writes and
//! the description in the documentation of ezdxf (`acadctb`, MIT).

use std::io::Read;

/// Most text a plot style table may inflate to: real tables are about 30 kB.
const MAX_TEXT: u64 = 8 * 1024 * 1024;

/// One style of a plot style table.
#[derive(Debug, Clone, PartialEq)]
pub struct PlotStyle {
    /// Name of the style: `Color_1` to `Color_255` in a colour-dependent
    /// table.
    pub name: String,
    /// What the style plots with instead of the colour of the object.
    pub color: PlotStyleColor,
    /// Convert the colour to grey (the "Grayscale" setting of the style).
    pub grayscale: bool,
    /// Ink in percent, 0 to 100: 100 plots the colour as it is, less blends
    /// it toward the paper.
    pub screening: u8,
    /// Lineweight in millimetres; `None` keeps the lineweight of the object.
    pub lineweight_mm: Option<f64>,
}

/// The colour a [`PlotStyle`] plots with.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PlotStyleColor {
    /// "Use object color".
    Object,
    /// Black on a light paper and white on a dark one: colour 7 of the
    /// index, which is how the tables AutoCAD installs say "black".
    Contrast,
    /// This colour.
    Rgb([u8; 3]),
}

impl PlotStyle {
    /// A style that changes nothing.
    pub fn object(name: impl Into<String>) -> Self {
        Self {
            name: name.into(),
            color: PlotStyleColor::Object,
            grayscale: false,
            screening: 100,
            lineweight_mm: None,
        }
    }
}

/// A plot style table ([`parse_plot_style_table`], [`Self::builtin`]).
#[derive(Debug, Clone, PartialEq)]
pub struct PlotStyleTable {
    /// `true` for a colour-dependent table (`.ctb`): style `n` belongs to
    /// colour `n + 1` of the index. `false` for a named table (`.stb`).
    pub color_dependent: bool,
    /// The styles, in the order of the file.
    pub styles: Vec<PlotStyle>,
}

/// Why the bytes given to [`parse_plot_style_table`] are no plot style table.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum PlotStyleError {
    /// The file does not start as a plot style table does.
    Header,
    /// The compressed text could not be inflated, or is too large.
    Stream,
    /// The text holds no `plot_style` group.
    NoStyles,
}

impl std::fmt::Display for PlotStyleError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(match self {
            Self::Header => "not a plot style table: unknown header",
            Self::Stream => "plot style table: the compressed text cannot be read",
            Self::NoStyles => "plot style table: no plot styles",
        })
    }
}

impl std::error::Error for PlotStyleError {}

/// Reads a `.ctb` or `.stb` file (the module documentation describes it).
pub fn parse_plot_style_table(bytes: &[u8]) -> Result<PlotStyleTable, PlotStyleError> {
    const MAGIC: &[u8] = b"PIAFILEVERSION_2.0,";
    const CODEC: &[u8] = b"pmzlibcodec";
    if !bytes.starts_with(MAGIC) {
        return Err(PlotStyleError::Header);
    }
    let head = bytes.get(..bytes.len().min(128)).unwrap_or(bytes);
    let codec = head
        .windows(CODEC.len())
        .position(|window| window == CODEC)
        .ok_or(PlotStyleError::Header)?;
    let first_line = head.get(MAGIC.len()..codec).unwrap_or_default();
    let color_dependent = if first_line.starts_with(b"CTBVER") {
        true
    } else if first_line.starts_with(b"STBVER") {
        false
    } else {
        return Err(PlotStyleError::Header);
    };
    // Checksum, length of the text, length of the stream.
    let stream = bytes
        .get(codec + CODEC.len() + 12..)
        .ok_or(PlotStyleError::Stream)?;
    let mut text = Vec::new();
    flate2::read::ZlibDecoder::new(stream)
        .take(MAX_TEXT + 1)
        .read_to_end(&mut text)
        .map_err(|_inflate| PlotStyleError::Stream)?;
    if text.len() as u64 > MAX_TEXT {
        return Err(PlotStyleError::Stream);
    }
    // The names are the only text outside ASCII; a table from a localised
    // AutoCAD writes them in its code page, which the file does not name.
    let text = String::from_utf8_lossy(&text);
    parse_text(&text, color_dependent)
}

/// The value of a line, without the quotation mark a string starts with.
fn value_of(raw: &str) -> &str {
    let raw = raw.trim().trim_end_matches('\0');
    raw.strip_prefix('"').unwrap_or(raw)
}

fn parse_text(text: &str, color_dependent: bool) -> Result<PlotStyleTable, PlotStyleError> {
    struct Raw {
        style: PlotStyle,
        /// One more than the index into the lineweight table; 0 for none.
        lineweight: usize,
    }
    // The groups the line being read lies in, outermost first.
    let mut path: Vec<&str> = Vec::new();
    let mut raw: Vec<Raw> = Vec::new();
    let mut weights: Vec<(usize, f64)> = Vec::new();
    for line in text.lines() {
        let line = line.trim().trim_end_matches('\0');
        if line.is_empty() {
            continue;
        }
        if line == "}" {
            path.pop();
            continue;
        }
        if let Some(name) = line.strip_suffix('{') {
            if path == ["plot_style"] {
                raw.push(Raw {
                    style: PlotStyle::object(String::new()),
                    lineweight: 0,
                });
            }
            path.push(name.trim());
            continue;
        }
        let Some((key, value)) = line.split_once('=') else {
            continue;
        };
        let (key, value) = (key.trim(), value_of(value));
        match path.as_slice() {
            ["plot_style", _] => {
                let Some(entry) = raw.last_mut() else {
                    continue;
                };
                match key {
                    "name" => entry.style.name = value.to_string(),
                    "color" => {
                        if let Ok(word) = value.parse::<i64>() {
                            entry.style.color = style_color(word);
                        }
                    }
                    "color_policy" => {
                        if let Ok(policy) = value.parse::<i64>() {
                            entry.style.grayscale = policy & 2 != 0;
                        }
                    }
                    "screen" => {
                        if let Ok(screen) = value.parse::<f64>() {
                            if screen.is_finite() {
                                entry.style.screening = screen.round().clamp(0.0, 100.0) as u8;
                            }
                        }
                    }
                    "lineweight" => {
                        entry.lineweight = value.parse::<usize>().unwrap_or(0);
                    }
                    _ => {}
                }
            }
            ["custom_lineweight_table"] => {
                if let (Ok(index), Ok(weight)) = (key.parse::<usize>(), value.parse::<f64>()) {
                    if weight.is_finite() && weight >= 0.0 {
                        weights.push((index, weight));
                    }
                }
            }
            _ => {}
        }
    }
    if raw.is_empty() {
        return Err(PlotStyleError::NoStyles);
    }
    let styles = raw
        .into_iter()
        .map(|mut entry| {
            entry.style.lineweight_mm = entry.lineweight.checked_sub(1).and_then(|index| {
                weights
                    .iter()
                    .find(|(at, _)| *at == index)
                    .map(|(_, weight)| *weight)
            });
            entry.style
        })
        .collect();
    Ok(PlotStyleTable {
        color_dependent,
        styles,
    })
}

/// The `color` of a style: -1 is the colour of the object, else a colour
/// word with its method in the high byte.
fn style_color(word: i64) -> PlotStyleColor {
    if word == -1 {
        return PlotStyleColor::Object;
    }
    let word = word as u32;
    let rgb = [(word >> 16) as u8, (word >> 8) as u8, word as u8];
    match word >> 24 {
        0xC2 => PlotStyleColor::Rgb(rgb),
        0xC3 => match word as u8 {
            0 | 7 => PlotStyleColor::Contrast,
            index => crate::types::aci_table::aci_to_rgb(index)
                .map_or(PlotStyleColor::Object, |(r, g, b)| {
                    PlotStyleColor::Rgb([r, g, b])
                }),
        },
        _ => PlotStyleColor::Object,
    }
}

impl PlotStyleTable {
    /// What stands in for a table AutoCAD installs when its file is not at
    /// hand, by its file name (without regard to case, with or without a
    /// folder): `monochrome.ctb` plots every colour of the index black,
    /// `grayscale.ctb` each as its grey, `acad.ctb` as it is, and
    /// `screening 25%.ctb`, `50%`, `75%` and `100%` with that much ink.
    /// These are the documented effects of those tables, not their files:
    /// a table of that name that was edited needs its file. `None` for any
    /// other name, the named tables (`.stb`) included.
    pub fn builtin(name: &str) -> Option<Self> {
        let file = name
            .rsplit(['/', '\\'])
            .next()
            .unwrap_or(name)
            .trim()
            .to_ascii_lowercase();
        let mut style = PlotStyle::object(String::new());
        match file.as_str() {
            "acad.ctb" => {}
            "monochrome.ctb" => style.color = PlotStyleColor::Contrast,
            "grayscale.ctb" => style.grayscale = true,
            _ => {
                let percent = file
                    .strip_prefix("screening ")?
                    .strip_suffix("%.ctb")?
                    .parse::<u8>()
                    .ok()?;
                if percent > 100 {
                    return None;
                }
                style.screening = percent;
            }
        }
        Some(Self {
            color_dependent: true,
            styles: (1..=255)
                .map(|index| PlotStyle {
                    name: format!("Color_{index}"),
                    ..style.clone()
                })
                .collect(),
        })
    }

    /// The style of colour `index` (1 to 255) of a colour-dependent table.
    pub fn for_aci(&self, index: u8) -> Option<&PlotStyle> {
        if !self.color_dependent {
            return None;
        }
        self.styles.get(usize::from(index).checked_sub(1)?)
    }

    /// The style called `name`, without regard to case.
    pub fn named(&self, name: &str) -> Option<&PlotStyle> {
        self.styles
            .iter()
            .find(|style| style.name.eq_ignore_ascii_case(name))
    }
}

/// The table a layout names as `name`: from the caller's `files`, else a
/// file found by `resources` (under the rule of
/// [`CompileOptions::follow_saved_paths`](super::CompileOptions::follow_saved_paths)), else what is known of the tables AutoCAD installs. The
/// error ends the sentence "plot style table NAME ...".
pub(crate) fn load(
    name: &str,
    files: &[(String, std::sync::Arc<[u8]>)],
    resources: &super::resources::Lookup<'_>,
) -> Result<PlotStyleTable, String> {
    let file_name = |path: &str| {
        path.rsplit(['/', '\\'])
            .next()
            .unwrap_or(path)
            .trim()
            .to_lowercase()
    };
    let wanted = file_name(name);
    let parse = |bytes: &[u8]| {
        parse_plot_style_table(bytes).map_err(|error| format!("cannot be used: {error}"))
    };
    if let Some((_, bytes)) = files.iter().find(|(given, _)| file_name(given) == wanted) {
        return parse(bytes);
    }
    if let Some(path) = resources.find(name) {
        if let Ok(bytes) = resources.read(&path) {
            return parse(&bytes);
        }
    }
    PlotStyleTable::builtin(name).ok_or_else(|| "was not found".to_string())
}

impl PlotStyle {
    /// The colour this style plots an object of colour `rgb` with: `aci7` is
    /// set for a colour that is to contrast with the paper (see
    /// [`Style::aci7`](super::Style::aci7)), in which case the colour given
    /// with it is white.
    pub fn plot_color(&self, rgb: [u8; 3], aci7: bool) -> ([u8; 3], bool) {
        let (mut rgb, mut aci7) = match self.color {
            PlotStyleColor::Object => (rgb, aci7),
            PlotStyleColor::Contrast => ([255, 255, 255], true),
            PlotStyleColor::Rgb(rgb) => (rgb, false),
        };
        if self.grayscale && !aci7 {
            let grey =
                (0.299 * f64::from(rgb[0]) + 0.587 * f64::from(rgb[1]) + 0.114 * f64::from(rgb[2]))
                    .round()
                    .clamp(0.0, 255.0) as u8;
            rgb = [grey, grey, grey];
        }
        if self.screening < 100 {
            // Screened ink is a fixed colour: black ink on white paper.
            let ink = if aci7 { [0, 0, 0] } else { rgb };
            let share = f64::from(self.screening) / 100.0;
            rgb = ink.map(|channel| {
                (255.0 - (255.0 - f64::from(channel)) * share)
                    .round()
                    .clamp(0.0, 255.0) as u8
            });
            aci7 = false;
        }
        (rgb, aci7)
    }
}

#[cfg(test)]
pub(crate) mod tests {
    use super::*;

    /// A plot style table file with `text` as its content.
    pub(crate) fn table_file(kind: &str, text: &str) -> Vec<u8> {
        use std::io::Write;
        let mut encoder =
            flate2::write::ZlibEncoder::new(Vec::new(), flate2::Compression::default());
        encoder.write_all(text.as_bytes()).unwrap();
        encoder.write_all(&[0]).unwrap();
        let stream = encoder.finish().unwrap();
        let mut file = format!("PIAFILEVERSION_2.0,{kind},compress\r\npmzlibcodec").into_bytes();
        file.extend_from_slice(&0_u32.to_le_bytes());
        file.extend_from_slice(&(text.len() as u32 + 1).to_le_bytes());
        file.extend_from_slice(&(stream.len() as u32).to_le_bytes());
        file.extend_from_slice(&stream);
        file
    }

    /// The text of a colour-dependent table whose style of colour `index`
    /// has the given `color`, `screen` and `lineweight` lines; the other
    /// styles change nothing.
    pub(crate) fn ctb_text(index: u8, color: i64, screen: u8, lineweight: usize) -> String {
        use std::fmt::Write;
        let mut text = String::from(
            "description=\"test\naci_table_available=TRUE\nscale_factor=1.0\napply_factor=FALSE\n\
             custom_lineweight_display_units=0\naci_table{\n",
        );
        for style in 0..255 {
            writeln!(text, " {style}=\"Color_{}", style + 1).unwrap();
        }
        text.push_str("}\nplot_style{\n");
        for style in 0..255_u16 {
            let special = style + 1 == u16::from(index);
            writeln!(
                text,
                " {style}{{\n  name=\"Color_{}\n  localized_name=\"Color_{}\n  description=\"\n  \
                 color={}\n  mode_color=-1\n  color_policy=13\n  physical_pen_number=0\n  \
                 virtual_pen_number=0\n  screen={}\n  linepattern_size=0.5\n  linetype=31\n  \
                 adaptive_linetype=TRUE\n  lineweight={}\n  fill_style=73\n  end_style=4\n  \
                 join_style=5\n }}",
                style + 1,
                style + 1,
                if special { color } else { -1 },
                if special { screen } else { 100 },
                if special { lineweight } else { 0 },
            )
            .unwrap();
        }
        text.push_str("}\ncustom_lineweight_table{\n 0=0\n 1=0.05\n 2=0.09\n 3=0.7\n}\n");
        text
    }

    /// The text of a named table with a `Normal` style that changes
    /// nothing and the styles given as name, `color`, `color_policy`,
    /// `screen` and `lineweight` lines. Lineweight 1 is 0.05 mm, 2 is 0.09
    /// and 3 is 0.7.
    pub(crate) fn stb_text(styles: &[(&str, i64, u8, u8, usize)]) -> String {
        use std::fmt::Write;
        let mut text = String::from(
            "description=\"test\naci_table_available=FALSE\nscale_factor=1.0\napply_factor=FALSE\n\
             custom_lineweight_display_units=0\nplot_style{\n 0{\n  name=\"Normal\n  \
             localized_name=\"Normal\n  description=\"\n  color=-1\n  mode_color=-1\n  \
             color_policy=13\n  screen=100\n  lineweight=0\n }\n",
        );
        for (at, (name, color, policy, screen, lineweight)) in styles.iter().enumerate() {
            writeln!(
                text,
                " {}{{\n  name=\"{name}\n  localized_name=\"{name}\n  description=\"\n  \
                 color={color}\n  mode_color=-1\n  color_policy={policy}\n  screen={screen}\n  \
                 lineweight={lineweight}\n }}",
                at + 1,
            )
            .unwrap();
        }
        text.push_str("}\ncustom_lineweight_table{\n 0=0.05\n 1=0.09\n 2=0.7\n}\n");
        text
    }

    #[test]
    fn a_colour_dependent_table_reads_colour_screening_and_lineweight() {
        // Colour 1: a true colour, half ink, the fourth lineweight (0.7 mm).
        let word = i64::from(0xC2_10_20_30_u32 as i32);
        let table =
            parse_plot_style_table(&table_file("CTBVER1", &ctb_text(1, word, 50, 4))).unwrap();
        assert!(table.color_dependent);
        assert_eq!(table.styles.len(), 255);
        let red = table.for_aci(1).unwrap();
        assert_eq!(red.name, "Color_1");
        assert_eq!(red.color, PlotStyleColor::Rgb([0x10, 0x20, 0x30]));
        assert_eq!(red.screening, 50);
        assert_eq!(red.lineweight_mm, Some(0.7));
        let yellow = table.for_aci(2).unwrap();
        assert_eq!(*yellow, PlotStyle::object("Color_2"));
        assert_eq!(table.for_aci(255).unwrap().name, "Color_255");
        assert!(table.for_aci(0).is_none());
        assert_eq!(table.named("color_1"), Some(red));
    }

    #[test]
    fn colour_seven_of_the_index_is_the_ink_that_contrasts_with_the_paper() {
        let word = i64::from(0xC3_00_00_07_u32 as i32);
        let table =
            parse_plot_style_table(&table_file("CTBVER1", &ctb_text(3, word, 100, 0))).unwrap();
        let green = table.for_aci(3).unwrap();
        assert_eq!(green.color, PlotStyleColor::Contrast);
        assert_eq!(
            green.plot_color([0, 255, 0], false),
            ([255, 255, 255], true)
        );
    }

    #[test]
    fn a_named_table_is_found_by_style_names() {
        let text =
            "description=\"\naci_table_available=FALSE\nplot_style{\n 0{\n  name=\"Normal\n  \
                    color=-1\n  screen=100\n  lineweight=0\n }\n 1{\n  name=\"Thin grey\n  \
                    color=-1\n  color_policy=15\n  screen=40\n  lineweight=2\n }\n}\n\
                    custom_lineweight_table{\n 0=0\n 1=0.13\n}\n";
        let table = parse_plot_style_table(&table_file("STBVER1", text)).unwrap();
        assert!(!table.color_dependent);
        assert!(table.for_aci(1).is_none());
        let thin = table.named("THIN GREY").unwrap();
        assert!(thin.grayscale);
        assert_eq!(thin.screening, 40);
        assert_eq!(thin.lineweight_mm, Some(0.13));
        assert_eq!(table.named("Normal").unwrap().lineweight_mm, None);
    }

    #[test]
    fn what_is_no_table_is_refused() {
        assert_eq!(
            parse_plot_style_table(b"hello"),
            Err(PlotStyleError::Header)
        );
        assert_eq!(
            parse_plot_style_table(b"PIAFILEVERSION_2.0,PC3VER1,compress\r\npmzlibcodec"),
            Err(PlotStyleError::Header)
        );
        let mut cut = table_file("CTBVER1", &ctb_text(1, -1, 100, 0));
        cut.truncate(80);
        assert_eq!(parse_plot_style_table(&cut), Err(PlotStyleError::Stream));
        assert_eq!(
            parse_plot_style_table(&table_file("CTBVER1", "description=\"\n")),
            Err(PlotStyleError::NoStyles)
        );
    }

    #[test]
    fn the_installed_tables_are_known_by_name() {
        let mono = PlotStyleTable::builtin("C:\\Plot Styles\\Monochrome.CTB").unwrap();
        assert_eq!(mono.styles.len(), 255);
        assert_eq!(
            mono.for_aci(1).unwrap().plot_color([255, 0, 0], false),
            ([255, 255, 255], true)
        );
        let grey = PlotStyleTable::builtin("grayscale.ctb").unwrap();
        assert_eq!(
            grey.for_aci(1).unwrap().plot_color([255, 0, 0], false),
            ([76, 76, 76], false)
        );
        let plain = PlotStyleTable::builtin("acad.ctb").unwrap();
        assert_eq!(
            plain.for_aci(5).unwrap().plot_color([0, 0, 255], false),
            ([0, 0, 255], false)
        );
        let half = PlotStyleTable::builtin("screening 50%.ctb").unwrap();
        assert_eq!(
            half.for_aci(1).unwrap().plot_color([255, 0, 0], false),
            ([255, 128, 128], false)
        );
        // Black ink, half of it.
        assert_eq!(
            half.for_aci(7).unwrap().plot_color([255, 255, 255], true),
            ([128, 128, 128], false)
        );
        assert!(PlotStyleTable::builtin("office.ctb").is_none());
        assert!(PlotStyleTable::builtin("monochrome.stb").is_none());
    }
}
