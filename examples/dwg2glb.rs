//! Convert DWG / DXF drawings to GLB (binary glTF 2.0).
//!
//! ```text
//! cargo run --release --features export --example dwg2glb -- <input> <output-dir> [options]
//!
//!   <input>             a .dwg / .dxf file, or a folder of them
//!   <output-dir>        created if missing
//!   --tolerance <units> chord tolerance for curved faces, in drawing units
//!                       (default: the renderer's derived tolerance)
//!   --units <code>      $INSUNITS code to assume instead of the drawing's
//!                       (4 = mm, 5 = cm, 6 = m, 1 = inch); 0 = mm
//!   --close-gaps <units> cover seams and fill holes narrower than this, in
//!                       drawing units, in solids whose faces were never sewn
//!   --recursive         also convert drawings in subfolders, mirroring them
//!   --timeout <seconds> give up on one drawing after this long (default 300)
//!   --resume            keep drawings an earlier run finished (ok or no
//!                       triangles, same options); redo the rest
//!   --material-xdata <APP>[,<APP>...]
//!                       name materials after a string in these XDATA
//!                       applications, first listed first (for example:
//!                       MAT_NAME,MAT_NAME_ALT); see
//!                       GlbOptions::material_xdata
//! ```
//!
//! For every drawing it writes `<name>.glb` and `<name>.report.json`
//! (bounding box, triangle count, materials and layers, every skipped and
//! fallback entity with its kind and reason, and the fills that were not
//! exported). A folder run also writes `summary.csv`.
//!
//! Drawings are converted one at a time, each in its own child process, so a
//! drawing that fails to read, panics, crashes, runs past the time limit, or
//! yields no triangles is reported and the run goes on. A file named just
//! `.dwg` (one drawing per folder) is named after its folder:
//! `Subs/BUTTERFLY/.dwg` becomes `Subs/BUTTERFLY.glb`. The process exits with
//! 1 only when no drawing converted.

#![expect(clippy::exit, clippy::print_stderr, clippy::print_stdout, reason = "a command-line program")]

use std::path::{Path, PathBuf};
use std::time::{Duration, Instant};

use acadrust::io::export::gltf::{export_document, GlbExport, GlbOptions};
use acadrust::{CadDocument, DwgReader, DxfReader};
use serde_json::{json, Value};

const DEFAULT_TIMEOUT: Duration = Duration::from_secs(300);

struct Args {
    input: PathBuf,
    output: PathBuf,
    options: GlbOptions,
    recursive: bool,
    /// Keep drawings an earlier run already finished.
    resume: bool,
    timeout: Duration,
    /// Internal: convert exactly one drawing to `(out_dir, name)` and exit.
    worker: Option<(PathBuf, String)>,
}

fn usage() -> ! {
    eprintln!(
        "usage: dwg2glb <input file or folder> <output folder> \
         [--tolerance <drawing units>] [--units <INSUNITS code>] [--close-gaps <drawing units>] [--recursive] \
         [--timeout <seconds>] [--resume] [--material-xdata <APP>[,<APP>...]]"
    );
    std::process::exit(2);
}

fn parse_args() -> Args {
    let mut positional = Vec::new();
    let mut options = GlbOptions::default();
    let mut recursive = false;
    let mut resume = false;
    let mut timeout = DEFAULT_TIMEOUT;
    let mut worker = false;
    let mut args = std::env::args().skip(1);
    while let Some(arg) = args.next() {
        match arg.as_str() {
            "--tolerance" => {
                let value = args.next().unwrap_or_else(|| usage());
                let tolerance: f64 = value.parse().unwrap_or_else(|_| {
                    eprintln!("--tolerance needs a number, got {value:?}");
                    usage()
                });
                if !(tolerance.is_finite() && tolerance > 0.0) {
                    eprintln!("--tolerance must be positive, got {tolerance}");
                    usage();
                }
                options.chord_tolerance = Some(tolerance);
            }
            "--close-gaps" => {
                let value = args.next().unwrap_or_else(|| usage());
                let limit: f64 = value.parse().unwrap_or_else(|_| {
                    eprintln!("--close-gaps needs a number, got {value:?}");
                    usage()
                });
                if !(limit.is_finite() && limit > 0.0) {
                    eprintln!("--close-gaps must be positive, got {limit}");
                    usage();
                }
                options.close_gaps = Some(limit);
            }
            "--material-xdata" => {
                let value = args.next().unwrap_or_else(|| usage());
                options.material_xdata = value
                    .split(',')
                    .map(str::trim)
                    .filter(|app| !app.is_empty())
                    .map(str::to_string)
                    .collect();
                if options.material_xdata.is_empty() {
                    eprintln!("--material-xdata needs an XDATA application name");
                    usage();
                }
            }
            "--units" => {
                let value = args.next().unwrap_or_else(|| usage());
                options.unit_override = Some(value.parse().unwrap_or_else(|_| {
                    eprintln!("--units needs an $INSUNITS code, got {value:?}");
                    usage()
                }));
            }
            "--timeout" => {
                let value = args.next().unwrap_or_else(|| usage());
                let seconds: u64 = value.parse().unwrap_or_else(|_| {
                    eprintln!("--timeout needs whole seconds, got {value:?}");
                    usage()
                });
                timeout = Duration::from_secs(seconds.max(1));
            }
            "--recursive" => recursive = true,
            "--resume" => resume = true,
            "--worker" => worker = true,
            "-h" | "--help" => usage(),
            flag if flag.starts_with("--") => {
                eprintln!("unknown option {flag}");
                usage()
            }
            _ => positional.push(PathBuf::from(arg)),
        }
    }
    if worker {
        // --worker <input> <out_dir> <name>
        if positional.len() != 3 {
            usage();
        }
        let name = positional.pop().unwrap().to_string_lossy().to_string();
        let out_dir = positional.pop().unwrap();
        let input = positional.pop().unwrap();
        return Args {
            input,
            output: out_dir.clone(),
            options,
            recursive,
            resume,
            timeout,
            worker: Some((out_dir, name)),
        };
    }
    if positional.len() != 2 {
        usage();
    }
    let output = positional.pop().unwrap();
    let input = positional.pop().unwrap();
    Args {
        input,
        output,
        options,
        recursive,
        resume,
        timeout,
        worker: None,
    }
}

/// `"dwg"` or `"dxf"`, from the file name. A file named just `.dwg` counts:
/// Rust treats it as a hidden file without an extension, but some model
/// libraries store one drawing per folder under exactly that name.
fn drawing_extension(path: &Path) -> Option<&'static str> {
    let name = path.file_name()?.to_str()?.to_ascii_lowercase();
    if name.ends_with(".dwg") {
        Some("dwg")
    } else if name.ends_with(".dxf") {
        Some("dxf")
    } else {
        None
    }
}

fn is_drawing(path: &Path) -> bool {
    drawing_extension(path).is_some()
}

/// Output folder (relative to the output root) and base name for a drawing.
/// `Subs/BUTTERFLY/.dwg` has no name of its own, so it is named after its
/// folder and written one level up: `Subs/BUTTERFLY.glb`.
fn output_place(path: &Path, relative: &Path) -> (PathBuf, String) {
    let file_name = relative
        .file_name()
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_default();
    #[expect(
        clippy::string_slice,
        reason = "the name ends with the ASCII `.dwg` or `.dxf`"
    )]
    let stem = if drawing_extension(relative).is_some() {
        // The name ends with the ASCII ".dwg" / ".dxf", so this is a char boundary.
        file_name[..file_name.len() - 4].to_string()
    } else {
        file_name.clone()
    };
    let parent = relative.parent().unwrap_or(Path::new("")).to_path_buf();
    if !stem.is_empty() {
        return (parent, stem);
    }
    let folder = path
        .parent()
        .and_then(Path::file_name)
        .map(|name| name.to_string_lossy().to_string())
        .unwrap_or_else(|| "drawing".to_string());
    let dir = parent.parent().unwrap_or(Path::new("")).to_path_buf();
    (dir, folder)
}

fn collect(dir: &Path, recursive: bool, found: &mut Vec<PathBuf>) -> std::io::Result<()> {
    let mut entries: Vec<PathBuf> = std::fs::read_dir(dir)?
        .filter_map(|entry| entry.ok().map(|entry| entry.path()))
        .collect();
    entries.sort();
    for path in entries {
        if path.is_dir() {
            if recursive {
                collect(&path, recursive, found)?;
            }
        } else if is_drawing(&path) {
            found.push(path);
        }
    }
    Ok(())
}

fn read_drawing(path: &Path) -> Result<CadDocument, String> {
    let dxf = drawing_extension(path) == Some("dxf");
    let result = if dxf {
        DxfReader::from_file(path).and_then(|reader| reader.read())
    } else {
        DwgReader::from_file(path).and_then(|mut reader| reader.read())
    };
    result.map_err(|error| error.to_string())
}

fn convert(path: &Path, options: &GlbOptions) -> (Option<GlbExport>, Result<(), String>) {
    let read = std::panic::catch_unwind(|| read_drawing(path));
    let doc = match read {
        Ok(Ok(doc)) => doc,
        Ok(Err(error)) => return (None, Err(format!("read failed: {error}"))),
        Err(panic) => {
            return (
                None,
                Err(format!("reader panicked: {}", panic_text(&panic))),
            )
        }
    };
    match std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
        export_document(&doc, options)
    })) {
        Ok(export) => (Some(export), Ok(())),
        Err(panic) => (
            None,
            Err(format!("export panicked: {}", panic_text(&panic))),
        ),
    }
}

fn panic_text(panic: &Box<dyn std::any::Any + Send>) -> String {
    panic
        .downcast_ref::<&str>()
        .map(|text| text.to_string())
        .or_else(|| panic.downcast_ref::<String>().cloned())
        .unwrap_or_else(|| "unknown panic".to_string())
}

fn report_json(source: &Path, export: Option<&GlbExport>, status: &str, error: &str) -> Value {
    let mut value = match export {
        Some(export) => serde_json::from_str(&export.report.to_json()).expect("report JSON"),
        None => json!({}),
    };
    let object = value.as_object_mut().expect("report object");
    object.insert("file".to_string(), json!(source.display().to_string()));
    object.insert("status".to_string(), json!(status));
    if !error.is_empty() {
        object.insert("error".to_string(), json!(error));
    }
    if let Some(export) = export {
        let mut layers: Vec<&str> = export
            .report
            .materials
            .iter()
            .map(|material| material.layer.as_str())
            .collect();
        layers.sort_unstable();
        layers.dedup();
        object.insert("layers".to_string(), json!(layers));
    }
    value
}

fn write_report(out_dir: &Path, name: &str, report: &Value) -> std::io::Result<()> {
    let text = serde_json::to_string_pretty(report).expect("report JSON");
    std::fs::write(out_dir.join(format!("{name}.report.json")), text)
}

/// Converts one drawing in this process and writes its outputs. The parent
/// runs this in a child process, so a hang or a hard crash costs one
/// drawing, not the run.
fn run_worker(input: &Path, out_dir: &Path, name: &str, options: &GlbOptions) -> ! {
    std::panic::set_hook(Box::new(|_| {}));
    let started = Instant::now();
    let (export, result) = convert(input, options);
    let (status, error) = match (&export, result) {
        (_, Err(error)) => ("failed", error),
        (Some(export), Ok(())) if export.report.triangle_count == 0 => {
            ("no_triangles", "no 3D faces to export".to_string())
        }
        (Some(_), Ok(())) => ("ok", String::new()),
        (None, Ok(())) => ("failed", "no export".to_string()),
    };
    let mut report = report_json(input, export.as_ref(), status, &error);
    report["milliseconds"] = json!(started.elapsed().as_millis() as u64);
    let written = std::fs::create_dir_all(out_dir).and_then(|()| {
        if let (Some(export), "ok") = (&export, status) {
            std::fs::write(out_dir.join(format!("{name}.glb")), &export.glb)?;
        }
        write_report(out_dir, name, &report)
    });
    std::process::exit(if written.is_ok() { 0 } else { 3 });
}

/// With `--resume`: the earlier report for this drawing when it finished
/// (`ok` with its GLB present, or `no_triangles`) at the same tolerance and
/// unit override. Failures, crashes, and timeouts are converted again.
fn finished_report(out_dir: &Path, name: &str, options: &GlbOptions) -> Option<Value> {
    let text = std::fs::read_to_string(out_dir.join(format!("{name}.report.json"))).ok()?;
    let report: Value = serde_json::from_str(&text).ok()?;
    let same_tolerance = report["chord_tolerance"].as_f64() == options.chord_tolerance;
    let same_gaps = report["gap_repair"]["limit"].as_f64() == options.close_gaps;
    let apps: Vec<&str> = report["material_xdata"]
        .as_array()
        .map(|apps| apps.iter().filter_map(Value::as_str).collect())
        .unwrap_or_default();
    let same_xdata = apps == options.material_xdata;
    let same_units = match options.unit_override {
        Some(code) => report["insunits"].as_i64() == Some(code as i64),
        None => true,
    };
    let done = match report["status"].as_str()? {
        "ok" => out_dir.join(format!("{name}.glb")).is_file(),
        "no_triangles" => true,
        _ => false,
    };
    (done && same_tolerance && same_units && same_gaps && same_xdata).then_some(report)
}

/// Runs one drawing in a child process, with a time limit.
#[expect(clippy::let_underscore_must_use, reason = "a worker already gone, or a report file not written, still leaves the report returned")]
fn convert_in_child(args: &Args, input: &Path, out_dir: &Path, name: &str) -> Value {
    let report_path = out_dir.join(format!("{name}.report.json"));
    let glb_path = out_dir.join(format!("{name}.glb"));
    std::fs::remove_file(&report_path).unwrap();
    std::fs::remove_file(&glb_path).unwrap();
    if let Err(error) = std::fs::create_dir_all(out_dir) {
        return report_json(
            input,
            None,
            "failed",
            &format!("cannot write output: {error}"),
        );
    }
    let exe = match std::env::current_exe() {
        Ok(exe) => exe,
        Err(error) => return report_json(input, None, "failed", &error.to_string()),
    };
    let mut command = std::process::Command::new(exe);
    command
        .arg("--worker")
        .arg(input)
        .arg(out_dir)
        .arg(name)
        .stdin(std::process::Stdio::null())
        .stdout(std::process::Stdio::null())
        .stderr(std::process::Stdio::null());
    if let Some(tolerance) = args.options.chord_tolerance {
        command.arg("--tolerance").arg(tolerance.to_string());
    }
    if let Some(units) = args.options.unit_override {
        command.arg("--units").arg(units.to_string());
    }
    if let Some(limit) = args.options.close_gaps {
        command.arg("--close-gaps").arg(limit.to_string());
    }
    if !args.options.material_xdata.is_empty() {
        command
            .arg("--material-xdata")
            .arg(args.options.material_xdata.join(","));
    }
    let mut child = match command.spawn() {
        Ok(child) => child,
        Err(error) => {
            return report_json(
                input,
                None,
                "failed",
                &format!("cannot start worker: {error}"),
            )
        }
    };
    let started = Instant::now();
    let exit = loop {
        match child.try_wait() {
            Ok(Some(status)) => break Some(status),
            Ok(None) if started.elapsed() >= args.timeout => {
                let _: std::io::Result<()> = child.kill();
                let _: std::io::Result<std::process::ExitStatus> = child.wait();
                break None;
            }
            Ok(None) => std::thread::sleep(Duration::from_millis(20)),
            Err(error) => {
                let _: std::io::Result<()> = child.kill();
                let _: std::io::Result<std::process::ExitStatus> = child.wait();
                let report = report_json(
                    input,
                    None,
                    "failed",
                    &format!("worker wait failed: {error}"),
                );
                let _: std::io::Result<()> = write_report(out_dir, name, &report);
                return report;
            }
        }
    };
    let report = match exit {
        None => {
            std::fs::remove_file(&glb_path).unwrap();
            report_json(
                input,
                None,
                "timeout",
                &format!("stopped after {} s", args.timeout.as_secs()),
            )
        }
        Some(status) => match std::fs::read_to_string(&report_path)
            .ok()
            .and_then(|text| serde_json::from_str::<Value>(&text).ok())
        {
            Some(report) => return report,
            None => report_json(
                input,
                None,
                "crashed",
                &format!("worker exited with {status} before writing a report"),
            ),
        },
    };
    let _: std::io::Result<()> = write_report(out_dir, name, &report);
    report
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

/// One drawing's outcome, for the console and `summary.csv`.
struct Outcome {
    file: String,
    report: Value,
    millis: u128,
}

impl Outcome {
    fn status(&self) -> &str {
        self.report["status"].as_str().unwrap_or("failed")
    }

    fn error(&self) -> &str {
        self.report["error"].as_str().unwrap_or("")
    }

    fn count(&self, key: &str) -> usize {
        self.report[key].as_array().map_or(0, Vec::len)
    }
}

fn summary_row(outcome: &Outcome) -> String {
    let report = &outcome.report;
    let mut fields = vec![outcome.file.clone(), outcome.status().to_string()];
    if report.get("triangle_count").is_some() {
        let corner =
            |which: &str, axis: usize| report["bbox_mm"][which][axis].as_f64().unwrap_or(0.0);
        let size = |axis: usize| format!("{:.3}", corner("max", axis) - corner("min", axis));
        let layers: Vec<&str> = report["layers"]
            .as_array()
            .map(|layers| layers.iter().filter_map(Value::as_str).collect())
            .unwrap_or_default();
        let gap_count = |key: &str| {
            report["gap_repair"][key]
                .as_u64()
                .map(|value| value.to_string())
                .unwrap_or_default()
        };
        let dropped: u64 = report["dropped"]
            .as_array()
            .map(|entries| entries.iter().filter_map(|e| e["fills"].as_u64()).sum())
            .unwrap_or(0);
        fields.extend([
            report["triangle_count"].as_u64().unwrap_or(0).to_string(),
            outcome.count("materials").to_string(),
            layers.join(";"),
            report["source_unit"].as_str().unwrap_or("").to_string(),
            size(0),
            size(1),
            size(2),
            outcome.count("skipped").to_string(),
            outcome.count("fallbacks").to_string(),
            dropped.to_string(),
            gap_count("open_edges_before"),
            gap_count("open_edges_after"),
        ]);
    } else {
        fields.extend(std::iter::repeat_n(String::new(), 12));
    }
    fields.push(outcome.millis.to_string());
    fields.push(outcome.error().to_string());
    fields
        .iter()
        .map(|field| csv_field(field))
        .collect::<Vec<_>>()
        .join(",")
}

fn main() {
    let args = parse_args();
    if let Some((out_dir, name)) = &args.worker {
        run_worker(&args.input, out_dir, name, &args.options);
    }
    let files = if args.input.is_dir() {
        let mut files = Vec::new();
        if let Err(error) = collect(&args.input, args.recursive, &mut files) {
            eprintln!("cannot list {}: {error}", args.input.display());
            std::process::exit(2);
        }
        files
    } else if args.input.is_file() {
        vec![args.input.clone()]
    } else {
        eprintln!("{} is not a file or folder", args.input.display());
        std::process::exit(2);
    };
    if files.is_empty() {
        eprintln!("no .dwg or .dxf files in {}", args.input.display());
        std::process::exit(1);
    }
    if let Err(error) = std::fs::create_dir_all(&args.output) {
        eprintln!("cannot create {}: {error}", args.output.display());
        std::process::exit(2);
    }
    let root = if args.input.is_dir() {
        args.input.clone()
    } else {
        args.input
            .parent()
            .map(Path::to_path_buf)
            .unwrap_or_default()
    };

    let places: Vec<(PathBuf, String)> = files
        .iter()
        .map(|path| output_place(path, path.strip_prefix(&root).unwrap_or(path)))
        .collect();
    // `oven.dwg` and `oven.dxf` side by side would both become `oven.glb`.
    // Those keep their extension in the output name: `oven.dwg.glb`.
    let mut name_uses = std::collections::HashMap::<String, usize>::new();
    for (dir, name) in &places {
        let key = dir.join(name).to_string_lossy().to_lowercase();
        *name_uses.entry(key).or_default() += 1;
    }

    let mut outcomes = Vec::new();
    let total = files.len();
    for (index, (path, (dir, base_name))) in files.iter().zip(&places).enumerate() {
        let relative = path.strip_prefix(&root).unwrap_or(path);
        let out_dir = args.output.join(dir);
        let shared = name_uses[&dir.join(base_name).to_string_lossy().to_lowercase()] > 1;
        let name = if shared {
            let extension = drawing_extension(path).unwrap_or("dwg");
            format!("{base_name}.{extension}")
        } else {
            base_name.clone()
        };
        let kept = if args.resume {
            finished_report(&out_dir, &name, &args.options)
        } else {
            None
        };
        let started = Instant::now();
        let (report, millis, kept) = match kept {
            Some(report) => {
                let millis = report["milliseconds"].as_u64().unwrap_or(0) as u128;
                (report, millis, true)
            }
            None => {
                let report = convert_in_child(&args, path, &out_dir, &name);
                (report, started.elapsed().as_millis(), false)
            }
        };
        let outcome = Outcome {
            file: relative.display().to_string(),
            report,
            millis,
        };
        let progress = format!("[{}/{total}]{}", index + 1, if kept { " kept" } else { "" });
        if outcome.status() == "ok" {
            println!(
                "{progress} ok           {}  {} triangles, {} materials, {} skipped, {} fallbacks, {} ms",
                outcome.file,
                outcome.report["triangle_count"].as_u64().unwrap_or(0),
                outcome.count("materials"),
                outcome.count("skipped"),
                outcome.count("fallbacks"),
                outcome.millis
            );
        } else {
            println!(
                "{progress} {:<12} {}  {}",
                outcome.status(),
                outcome.file,
                outcome.error()
            );
        }
        outcomes.push(outcome);
    }

    if args.input.is_dir() {
        let mut csv = String::from(
            "file,status,triangles,materials,layers,source_unit,size_x_mm,size_y_mm,size_z_mm,\
             skipped,fallbacks,dropped_fills,open_edges_before_repair,open_edges_after_repair,milliseconds,error\n",
        );
        for outcome in &outcomes {
            csv.push_str(&summary_row(outcome));
            csv.push('\n');
        }
        let summary = args.output.join("summary.csv");
        if let Err(error) = std::fs::write(&summary, csv) {
            eprintln!("cannot write {}: {error}", summary.display());
        }
    }

    let converted = outcomes
        .iter()
        .filter(|outcome| outcome.status() == "ok")
        .count();
    println!(
        "{converted} of {} drawings converted into {}",
        outcomes.len(),
        args.output.display()
    );
    if converted == 0 {
        std::process::exit(1);
    }
}
