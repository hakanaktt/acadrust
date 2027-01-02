//! Render a DWG / DXF drawing to a PNG without a window.
//!
//! ```text
//! cargo run --release --features gpu --example dwg2png -- <input> <output.png> [options]
//!
//!   --layout <name>      draw this layout tab instead of model space
//!   --list-layouts       print the layout names, one per line, and exit
//!   --size <w> <h>       image size in pixels (default 1600 1200)
//!   --window <x0> <y0> <x1> <y1>
//!                        show this rectangle of the drawing instead of
//!                        the paper or the extents
//!   --extents            on a layout, frame everything that is drawn
//!                        instead of the paper
//!   --background <c>     `dark` (default in model space), `white` or
//!                        `r,g,b` with 0-255 channels; on a layout this
//!                        replaces the sheet on its desk by a plain
//!                        background
//!   --font-dir <dir>     folder with SHX / TrueType fonts; may repeat
//!                        (`ACADRUST_FONT_DIRS` adds more, path-separated)
//!   --fallback-font <f>  font that stands in for one that is not found, as
//!                        AutoCAD's FONTALT does (default simplex.shx)
//!   --system-fonts       also look in the font folders of this machine
//!                        (the default); --no-system-fonts does not
//!   --xref-dir <dir>     folder searched for external references, images
//!                        and underlays; the drawing's folder is always one
//!   --no-saved-paths     look only in those folders (and the font folders):
//!                        do not open a path the drawing saved as it is
//!                        written, for a drawing that is not trusted
//!   --pattern-file <f>   hatch pattern file (`acad.pat`, `acadiso.pat`, a
//!                        custom one) for hatches stored without their
//!                        lines; may repeat; `*.pat` files beside the
//!                        drawing are read too
//!   --plot-style <file>  plot style table (`.ctb`, `.stb`) for a layout that
//!                        names it; may repeat; a table beside the drawing or in
//!                        an `--xref-dir` folder is found without it
//!   --plot-preview       draw a layout as it plots: through its plot style
//!                        table and with the lineweights it plots, whatever
//!                        "Display plot styles" and LWDISPLAY say
//!   --report             print what was drawn and what was skipped
//! ```
//!
//! The text of a PDF underlay is drawn when the example is built with the
//! `pdf-underlay` feature as well (`--features gpu,pdf-underlay`): there is
//! no option for it. Without the feature the paths and pictures of the page
//! are drawn and `--report` lists the underlay as a fallback.
//!
//! Fonts are looked up in the drawing's folder and a `Fonts` folder beside the
//! drawing (as an eTransmit package has one), then in the `--font-dir`
//! folders, then in the machine's. A font mapping file (`*.fmp`) beside the
//! drawing is applied. `--report` lists the fonts that were not found and
//! what was drawn instead.
//!
//! Model space is framed on the extents of what was drawn, on a dark
//! background. A layout is drawn as AutoCAD shows it: the white paper with the
//! dashed outline of its printable area on a grey desk, framed on the paper,
//! whatever lies beside the sheet (`--extents` frames that too). A layout
//! that was never opened gets the default sheet and viewport AutoCAD would
//! give it; one without a paper size that holds entities is framed on its
//! extents. A layout whose page setup displays plot styles is drawn through
//! its table (`monochrome.ctb` and the other tables AutoCAD installs are
//! known without their files). Uses the wgpu adapter of
//! the machine, a software one (Mesa lavapipe) included. Exits with 1 when
//! the drawing cannot be read or no adapter is available.

#![expect(
    clippy::exit,
    clippy::print_stderr,
    clippy::print_stdout,
    reason = "a command-line program"
)]

use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use acadrust::objects::ObjectType;
use acadrust::render::{
    compile, parse_font_map, parse_hatch_patterns, render_rgba_with, CompileOptions, DisplaySpace, FontLibrary,
    PaperStyle, RendererConfig, Scene, View,
};
use acadrust::{CadDocument, DwgReader, DxfReader};

struct Args {
    input: PathBuf,
    output: Option<PathBuf>,
    layout: Option<String>,
    list_layouts: bool,
    size: (u32, u32),
    window: Option<[f64; 4]>,
    extents: bool,
    background: Option<[f32; 4]>,
    font_dirs: Vec<PathBuf>,
    fallback_font: String,
    system_fonts: bool,
    xref_dirs: Vec<PathBuf>,
    saved_paths: bool,
    pattern_files: Vec<PathBuf>,
    plot_styles: Vec<PathBuf>,
    plot_preview: bool,
    report: bool,
}

/// The grey around the paper of a layout.
const DESK: [f32; 4] = [0.62, 0.64, 0.66, 1.0];

fn usage() -> ! {
    eprintln!(
        "usage: dwg2png <input.dwg|dxf> <output.png> [--layout <name>] [--list-layouts] [--size <w> <h>] [--window <x0> <y0> <x1> <y1>] [--extents] \
         [--background dark|white|r,g,b] [--font-dir <dir>]... [--fallback-font <name>] [--system-fonts | --no-system-fonts] \
         [--xref-dir <dir>]... [--no-saved-paths] [--pattern-file <file>]... [--plot-style <file>]... [--plot-preview] [--report]"
    );
    std::process::exit(2);
}

fn parse_background(value: &str) -> Option<[f32; 4]> {
    match value {
        "dark" => Some(RendererConfig::default().background),
        "white" => Some([1.0, 1.0, 1.0, 1.0]),
        _ => {
            let channels: Vec<f32> = value
                .split(',')
                .map(|part| part.trim().parse::<u8>().map(|c| f32::from(c) / 255.0))
                .collect::<Result<_, _>>()
                .ok()?;
            (channels.len() == 3).then(|| [channels[0], channels[1], channels[2], 1.0])
        }
    }
}

fn parse_args() -> Args {
    let mut positional = Vec::new();
    let mut parsed = Args {
        input: PathBuf::new(),
        output: None,
        layout: None,
        list_layouts: false,
        size: (1600, 1200),
        window: None,
        extents: false,
        background: None,
        font_dirs: Vec::new(),
        fallback_font: "simplex.shx".to_string(),
        system_fonts: true,
        xref_dirs: Vec::new(),
        saved_paths: true,
        pattern_files: Vec::new(),
        plot_styles: Vec::new(),
        plot_preview: false,
        report: false,
    };
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--layout" => parsed.layout = Some(args.next().unwrap_or_else(|| usage())),
            "--list-layouts" => parsed.list_layouts = true,
            "--size" => {
                let mut side = || -> u32 {
                    args.next()
                        .and_then(|value| value.parse().ok())
                        .filter(|side| *side > 0)
                        .unwrap_or_else(|| usage())
                };
                parsed.size = (side(), side());
            }
            "--background" => {
                let value = args.next().unwrap_or_else(|| usage());
                parsed.background = Some(parse_background(&value).unwrap_or_else(|| {
                    eprintln!("--background needs dark, white or r,g,b, got {value:?}");
                    usage()
                }));
            }
            "--window" => {
                let mut number = || -> f64 {
                    args.next()
                        .and_then(|value| value.parse().ok())
                        .unwrap_or_else(|| usage())
                };
                parsed.window = Some([number(), number(), number(), number()]);
            }
            "--font-dir" => parsed
                .font_dirs
                .push(PathBuf::from(args.next().unwrap_or_else(|| usage()))),
            "--fallback-font" => parsed.fallback_font = args.next().unwrap_or_else(|| usage()),
            "--system-fonts" => parsed.system_fonts = true,
            "--no-system-fonts" => parsed.system_fonts = false,
            "--pattern-file" => parsed
                .pattern_files
                .push(PathBuf::from(args.next().unwrap_or_else(|| usage()))),
            "--xref-dir" => parsed
                .xref_dirs
                .push(PathBuf::from(args.next().unwrap_or_else(|| usage()))),
            "--no-saved-paths" => parsed.saved_paths = false,
            "--plot-style" => parsed
                .plot_styles
                .push(PathBuf::from(args.next().unwrap_or_else(|| usage()))),
            "--plot-preview" => parsed.plot_preview = true,
            "--extents" => parsed.extents = true,
            "--report" => parsed.report = true,
            flag if flag.starts_with("--") => {
                eprintln!("unknown option {flag}");
                usage();
            }
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    let mut positional = positional.into_iter();
    parsed.input = positional.next().unwrap_or_else(|| usage());
    parsed.output = positional.next();
    if positional.next().is_some() || (parsed.output.is_none() && !parsed.list_layouts) {
        usage();
    }
    parsed
}

fn load(path: &Path) -> Result<CadDocument, Box<dyn std::error::Error>> {
    let is_dxf = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dxf"));
    if is_dxf {
        Ok(DxfReader::from_file(path)?.read()?)
    } else {
        Ok(DwgReader::from_file(path)?.read()?)
    }
}

/// Layout tabs other than `Model`, in tab order.
fn layout_names(doc: &CadDocument) -> Vec<String> {
    let mut layouts: Vec<(i16, String)> = doc
        .objects
        .values()
        .filter_map(|object| match object {
            ObjectType::Layout(layout) if !layout.name.eq_ignore_ascii_case("model") => {
                Some((layout.tab_order, layout.name.clone()))
            }
            _ => None,
        })
        .collect();
    layouts.sort();
    layouts.into_iter().map(|(_, name)| name).collect()
}

fn print_report(scene: &Scene) {
    println!(
        "strokes {} fills {} glyph runs {} pictures {}",
        scene.strokes.len(),
        scene.fills.len(),
        scene.glyphs.len(),
        scene.pictures.len()
    );
    let mut skipped: BTreeMap<(&str, &str), usize> = BTreeMap::new();
    for entry in &scene.skipped {
        *skipped
            .entry((entry.kind.as_str(), entry.reason.as_str()))
            .or_default() += 1;
    }
    for ((kind, reason), count) in skipped {
        println!("skipped {count} {kind}: {reason}");
    }
    let mut fallbacks: BTreeMap<&str, usize> = BTreeMap::new();
    for entry in &scene.fallbacks {
        *fallbacks.entry(entry.kind.as_str()).or_default() += 1;
    }
    for (kind, count) in fallbacks {
        println!("fallback {count} {kind}");
    }
    for font in &scene.missing_fonts {
        println!("missing font {font}");
    }
    for (font, used) in &scene.font_substitutions {
        println!("font {font} drawn with {used}");
    }
}

/// The folders beside the drawing that may hold its fonts: its own, and a
/// `Fonts` folder in it, whatever the case of that name.
fn drawing_font_dirs(folder: &Path) -> Vec<PathBuf> {
    let mut dirs = vec![folder.to_path_buf()];
    if let Ok(entries) = std::fs::read_dir(folder) {
        let mut named: Vec<PathBuf> = entries
            .flatten()
            .map(|entry| entry.path())
            .filter(|path| {
                path.is_dir()
                    && path
                        .file_name()
                        .is_some_and(|name| name.eq_ignore_ascii_case("fonts"))
            })
            .collect();
        named.sort();
        dirs.extend(named);
    }
    dirs
}

/// The text of the files with `extension` in `folder`, in name order.
fn texts_beside(folder: &Path, extension: &str) -> Vec<String> {
    let Ok(entries) = std::fs::read_dir(folder) else {
        return Vec::new();
    };
    let mut files: Vec<PathBuf> = entries
        .flatten()
        .map(|entry| entry.path())
        .filter(|path| {
            path.extension()
                .is_some_and(|found| found.eq_ignore_ascii_case(extension))
        })
        .collect();
    files.sort();
    files
        .iter()
        .filter_map(|file| std::fs::read(file).ok())
        .map(|bytes| String::from_utf8_lossy(&bytes).into_owned())
        .collect()
}

/// The pairs of the font mapping files (`*.fmp`) in `folder`.
fn font_map_beside(folder: &Path) -> Vec<(String, String)> {
    texts_beside(folder, "fmp")
        .iter()
        .flat_map(|text| parse_font_map(text))
        .collect()
}

fn main() {
    let args = parse_args();
    let doc = load(&args.input).unwrap_or_else(|error| {
        eprintln!("{}: {error}", args.input.display());
        std::process::exit(1);
    });
    if args.list_layouts {
        for name in layout_names(&doc) {
            println!("{name}");
        }
        return;
    }
    let Some(output) = args.output else { usage() };

    let mut options = CompileOptions::default();
    // An empty parent is the current folder.
    let folder = args
        .input
        .parent()
        .filter(|parent| !parent.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    let mut font_dirs = drawing_font_dirs(folder);
    font_dirs.extend(args.font_dirs);
    if let Some(value) = std::env::var_os("ACADRUST_FONT_DIRS") {
        font_dirs.extend(std::env::split_paths(&value));
    }
    // One library for the report's compile and the picture's.
    let mut fonts = font_dirs.into_iter().fold(FontLibrary::new(), FontLibrary::add_dir);
    if args.system_fonts {
        fonts = fonts.with_system_fonts();
    }
    options.fonts = Some(fonts);
    options.font_map = font_map_beside(folder);
    // Pattern files beside the drawing, then the ones named on the command line.
    let mut pattern_texts = texts_beside(folder, "pat");
    for file in &args.pattern_files {
        match std::fs::read(file) {
            Ok(bytes) => pattern_texts.push(String::from_utf8_lossy(&bytes).into_owned()),
            Err(error) => {
                eprintln!("{}: {error}", file.display());
                std::process::exit(1);
            }
        }
    }
    // A file named later wins: the first definition of a name is the one used.
    pattern_texts.reverse();
    options.hatch_patterns = pattern_texts
        .iter()
        .flat_map(|text| parse_hatch_patterns(text))
        .collect();
    for file in &args.plot_styles {
        match std::fs::read(file) {
            Ok(bytes) => {
                let name = file
                    .file_name()
                    .map(|name| name.to_string_lossy().into_owned())
                    .unwrap_or_default();
                options.plot_style_tables.push((name, bytes.into()));
            }
            Err(error) => {
                eprintln!("{}: {error}", file.display());
                std::process::exit(1);
            }
        }
    }
    options.plot_preview = args.plot_preview;
    options.fallback_font = Some(args.fallback_font);
    options.resource_dirs.push(folder.to_path_buf());
    options.resource_dirs.extend(args.xref_dirs);
    // A tool run by the owner of the drawing: its paths are opened as
    // AutoCAD opens them.
    options.follow_saved_paths = args.saved_paths;
    let on_sheet = args.layout.is_some();
    if let Some(name) = args.layout {
        options.space = DisplaySpace::Layout(name);
    }
    // The sheet on its desk, unless the caller asked for a plain background.
    if on_sheet && args.background.is_none() {
        options.paper = Some(PaperStyle {
            rgb: [255, 255, 255],
            margin_rgb: Some([150, 150, 150]),
        });
    }

    let (width, height) = args.size;
    let scene = compile(&doc, &options);
    if args.report {
        print_report(&scene);
    }
    let view = match args.window {
        Some([x0, y0, x1, y1]) => {
            let aspect = f64::from(width) / f64::from(height);
            View {
                target: acadrust::types::Vector3::new((x0 + x1) / 2.0, (y0 + y1) / 2.0, 0.0),
                height: (y1 - y0).abs().max((x1 - x0).abs() / aspect).max(1e-9),
                ..View::default()
            }
        }
        None if args.extents => View::zoom_extents(&scene, width, height),
        None => View::zoom_paper(&scene, width, height),
    };
    // Without a paper to draw (a layout that has no paper size) the sheet
    // stays white, as before.
    let background = args.background.unwrap_or(if on_sheet && scene.paper.is_some() {
        DESK
    } else if on_sheet {
        [1.0, 1.0, 1.0, 1.0]
    } else {
        RendererConfig::default().background
    });
    let config = RendererConfig {
        background,
        ..RendererConfig::default()
    };
    let image = pollster::block_on(render_rgba_with(
        &doc, &view, width, height, &options, &config,
    ))
    .unwrap_or_else(|error| {
        eprintln!("{}: {error}", args.input.display());
        std::process::exit(1);
    });
    let saved = image::RgbaImage::from_raw(image.width, image.height, image.pixels)
        .ok_or_else(|| "image size does not match its pixels".to_string())
        .and_then(|picture| picture.save(&output).map_err(|error| error.to_string()));
    if let Err(error) = saved {
        eprintln!("{}: {error}", output.display());
        std::process::exit(1);
    }
}
