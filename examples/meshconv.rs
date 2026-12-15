//! Convert between 3D formats through the neutral interchange scene.
//!
//! ```text
//! cargo run --release --features import,export --example meshconv -- <input> <output> [options]
//!
//!   <input>   .dwg .dxf .stl .obj .fbx .dae .gltf .glb
//!   <output>  .glb .gltf .obj .stl .dae .fbx (chosen by extension)
//!   --units mm|cm|m|in|ft|<INSUNITS code>
//!             source unit when the file does not give one (default: from
//!             the file; unitless drawings and unit-less mesh formats are mm)
//!   --up y|z  source up axis when the file does not give one (OBJ and STL
//!             default to Z)
//!   --tolerance <drawing units>
//!             DWG / DXF: chord tolerance for curved faces
//!   --material-xdata <APP>[,<APP>...]
//!             DWG / DXF: name materials after these XDATA applications
//!   --report <file.json>
//!             write a JSON report (schema 1)
//!   --progress
//!             print `progress <0..1>` lines to stdout
//!   --timeout <seconds>
//!             give up after this long (default 600)
//! ```
//!
//! glTF / GLB are written in metres with Y up; the other formats in
//! millimetres with Z up (with their unit field set where they have one).
//! Exit codes: 0 converted, 1 conversion failed or nothing to convert
//! (the report is still written), 2 usage error.

#![expect(clippy::exit, clippy::print_stderr, reason = "a command-line program")]

use std::io::Write;
use std::path::{Path, PathBuf};
use std::sync::mpsc;
use std::time::{Duration, Instant};

use acadrust::io::export::gltf::insunits_metres;
use acadrust::io::interchange::{read_file, write_file, Format, ReadOptions, Scene, UpAxis};
use serde_json::{json, Value};

struct Args {
    input: PathBuf,
    output: PathBuf,
    options: ReadOptions,
    report: Option<PathBuf>,
    progress: bool,
    timeout: Duration,
}

fn usage(message: &str) -> ! {
    if !message.is_empty() {
        eprintln!("meshconv: {message}");
    }
    eprintln!(
        "usage: meshconv <input> <output> [--units mm|cm|m|in|ft|<INSUNITS code>] [--up y|z] \
         [--tolerance <drawing units>] [--report <file.json>] [--progress] \
         [--material-xdata <APP>[,<APP>...]] [--timeout <seconds>]"
    );
    std::process::exit(2);
}

fn parse_units(value: &str) -> Option<f64> {
    match value.to_ascii_lowercase().as_str() {
        "mm" => Some(0.001),
        "cm" => Some(0.01),
        "m" => Some(1.0),
        "in" | "inch" => Some(0.0254),
        "ft" | "foot" => Some(0.3048),
        other => {
            let code: i16 = other.parse().ok()?;
            if code == 0 {
                Some(0.001)
            } else {
                insunits_metres(code).map(|(m, _)| m)
            }
        }
    }
}

fn parse_args() -> Args {
    let mut positional = Vec::new();
    let mut options = ReadOptions::default();
    let mut report = None;
    let mut progress = false;
    let mut timeout = Duration::from_secs(600);
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        let mut value = |name: &str| {
            args.next()
                .unwrap_or_else(|| usage(&format!("{name} needs a value")))
        };
        match arg.as_str() {
            "--units" => {
                let v = value("--units");
                options.fallback_unit =
                    Some(parse_units(&v).unwrap_or_else(|| usage(&format!("unknown unit {v:?}"))));
            }
            "--up" => {
                let v = value("--up");
                options.fallback_up = Some(match v.to_ascii_lowercase().as_str() {
                    "y" => UpAxis::Y,
                    "z" => UpAxis::Z,
                    _ => usage(&format!("--up must be y or z, got {v:?}")),
                });
            }
            "--tolerance" => {
                let v = value("--tolerance");
                let t: f64 = v
                    .parse()
                    .unwrap_or_else(|_| usage(&format!("--tolerance needs a number, got {v:?}")));
                if !(t.is_finite() && t > 0.0) {
                    usage("--tolerance must be positive");
                }
                options.chord_tolerance = Some(t);
            }
            "--material-xdata" => {
                let v = value("--material-xdata");
                options.material_xdata = v
                    .split(',')
                    .map(str::trim)
                    .filter(|s| !s.is_empty())
                    .map(str::to_string)
                    .collect();
            }
            "--report" => report = Some(PathBuf::from(value("--report"))),
            "--timeout" => {
                let v = value("--timeout");
                let s: u64 = v.parse().unwrap_or_else(|_| {
                    usage(&format!("--timeout needs whole seconds, got {v:?}"))
                });
                timeout = Duration::from_secs(s.max(1));
            }
            "--progress" => progress = true,
            "-h" | "--help" => usage(""),
            flag if flag.starts_with("--") => usage(&format!("unknown option {flag}")),
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    if positional.len() != 2 {
        usage("needs an input and an output file");
    }
    let output = positional.pop().unwrap();
    let input = positional.pop().unwrap();
    match Format::from_path(&input) {
        Some(_) => {}
        None => usage(&format!("unsupported input format: {}", input.display())),
    }
    match Format::from_path(&output) {
        Some(f) if f.writable() => {}
        _ => usage(&format!("unsupported output format: {}", output.display())),
    }
    Args {
        input,
        output,
        options,
        report,
        progress,
        timeout,
    }
}

#[expect(clippy::let_underscore_must_use, reason = "progress lines are best effort")]
fn progress(enabled: bool, value: f64) {
    if enabled {
        let mut out = std::io::stdout().lock();
        let _: std::io::Result<()> = writeln!(out, "progress {value:.2}");
        let _: std::io::Result<()> = out.flush();
    }
}

fn format_name(path: &Path) -> &'static str {
    Format::from_path(path).map_or("unknown", Format::as_str)
}

fn base_report(args: &Args) -> serde_json::Map<String, Value> {
    let mut report = serde_json::Map::new();
    report.insert("schema".into(), json!(1));
    report.insert("input".into(), json!(args.input.display().to_string()));
    report.insert("inputFormat".into(), json!(format_name(&args.input)));
    report.insert("output".into(), json!(args.output.display().to_string()));
    report.insert("outputFormat".into(), json!(format_name(&args.output)));
    report.insert("status".into(), json!("failed"));
    report.insert("unit".into(), Value::Null);
    report.insert("unitSource".into(), Value::Null);
    report.insert("up".into(), Value::Null);
    report.insert("upSource".into(), Value::Null);
    report.insert("bounds".into(), Value::Null);
    report.insert("nodes".into(), json!(0));
    report.insert("meshes".into(), json!(0));
    report.insert("triangles".into(), json!(0));
    report.insert("materials".into(), json!([]));
    report.insert("warnings".into(), json!([]));
    report.insert("skipped".into(), json!([]));
    report.insert("error".into(), Value::Null);
    report.insert("milliseconds".into(), json!(0));
    report
}

fn describe(report: &mut serde_json::Map<String, Value>, scene: &Scene) {
    report.insert("unit".into(), json!(scene.source_unit));
    report.insert("unitSource".into(), json!(scene.unit_source.as_str()));
    report.insert("up".into(), json!(scene.up.as_str()));
    report.insert("upSource".into(), json!(scene.up_source.as_str()));
    report.insert(
        "bounds".into(),
        scene
            .bounds_mm_zup()
            .map_or(Value::Null, |(min, max)| json!({ "min": min, "max": max })),
    );
    report.insert("nodes".into(), json!(scene.nodes.len()));
    report.insert("meshes".into(), json!(scene.meshes.len()));
    report.insert("triangles".into(), json!(scene.triangle_count()));
    report.insert(
        "materials".into(),
        json!(scene
            .materials
            .iter()
            .map(|m| json!({ "name": m.name, "color": m.base_color }))
            .collect::<Vec<_>>()),
    );
    report.insert(
        "warnings".into(),
        json!(scene
            .warnings
            .iter()
            .map(|w| json!({ "code": w.code, "message": w.message }))
            .collect::<Vec<_>>()),
    );
    report.insert(
        "skipped".into(),
        json!(scene
            .skipped
            .iter()
            .map(|s| json!({ "kind": s.kind, "count": s.count, "reason": s.reason }))
            .collect::<Vec<_>>()),
    );
}

enum Outcome {
    Converted(Scene),
    Empty(Scene),
    Failed(Option<Scene>, String),
}

fn convert(args: &Args) -> Outcome {
    progress(args.progress, 0.05);
    let mut scene = match read_file(&args.input, &args.options) {
        Ok(scene) => scene,
        Err(error) => return Outcome::Failed(None, format!("read failed: {error}")),
    };
    progress(args.progress, 0.6);
    let mesh_input = !matches!(
        Format::from_path(&args.input),
        Some(Format::Dwg) | Some(Format::Dxf)
    );
    if mesh_input && args.options.chord_tolerance.is_some() {
        scene.warn(
            "tolerance-ignored",
            "--tolerance applies to DWG / DXF input only",
        );
    }
    if mesh_input && !args.options.material_xdata.is_empty() {
        scene.warn(
            "material-xdata-ignored",
            "--material-xdata applies to DWG / DXF input only",
        );
    }
    if scene.triangle_count() == 0 {
        return Outcome::Empty(scene);
    }
    if matches!(
        Format::from_path(&args.output),
        Some(Format::Glb) | Some(Format::Gltf)
    ) {
        let mut out = scene.clone();
        out.ensure_normals();
        if let Err(error) = write_file(&out, &args.output) {
            return Outcome::Failed(Some(scene), format!("write failed: {error}"));
        }
    } else if let Err(error) = write_file(&scene, &args.output) {
        return Outcome::Failed(Some(scene), format!("write failed: {error}"));
    }
    progress(args.progress, 0.95);
    Outcome::Converted(scene)
}

fn main() {
    let args = parse_args();
    let started = Instant::now();
    let (send, receive) = mpsc::channel();
    let worker_args = Args {
        input: args.input.clone(),
        output: args.output.clone(),
        options: args.options.clone(),
        report: None,
        progress: args.progress,
        timeout: args.timeout,
    };
    std::thread::Builder::new()
        .stack_size(64 * 1024 * 1024)
        .spawn(move || {
            let outcome =
                std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| convert(&worker_args)))
                    .unwrap_or_else(|panic| {
                        let message = panic
                            .downcast_ref::<String>()
                            .cloned()
                            .or_else(|| panic.downcast_ref::<&str>().map(|s| s.to_string()))
                            .unwrap_or_else(|| "unknown panic".to_string());
                        Outcome::Failed(None, format!("converter panicked: {message}"))
                    });
            #[expect(clippy::let_underscore_must_use, reason = "the receiver stops listening at its timeout")]
            let _: Result<(), mpsc::SendError<Outcome>> = send.send(outcome);
        })
        .expect("spawn converter thread");

    let outcome = receive.recv_timeout(args.timeout).unwrap_or_else(|_| {
        Outcome::Failed(
            None,
            format!("timed out after {} s", args.timeout.as_secs()),
        )
    });

    let mut report = base_report(&args);
    let code = match &outcome {
        Outcome::Converted(scene) => {
            describe(&mut report, scene);
            report.insert("status".into(), json!("ok"));
            0
        }
        Outcome::Empty(scene) => {
            describe(&mut report, scene);
            report.insert("status".into(), json!("empty"));
            report.insert(
                "error".into(),
                json!("the input has no triangles (for example a 2D-only drawing)"),
            );
            1
        }
        Outcome::Failed(scene, error) => {
            if let Some(scene) = scene {
                describe(&mut report, scene);
            }
            report.insert("status".into(), json!("failed"));
            report.insert("error".into(), json!(error));
            eprintln!("meshconv: {error}");
            1
        }
    };
    report.insert(
        "milliseconds".into(),
        json!(started.elapsed().as_millis() as u64),
    );
    if let Some(path) = &args.report {
        let text = serde_json::to_string_pretty(&Value::Object(report)).unwrap_or_default();
        if let Err(error) = std::fs::write(path, text) {
            eprintln!("meshconv: cannot write report {}: {error}", path.display());
        }
    }
    progress(args.progress, 1.0);
    // Exit without waiting for a converter thread that timed out.
    std::process::exit(code);
}
