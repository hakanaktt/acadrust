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
//!   --recursive         also convert drawings in subfolders, mirroring them
//! ```
//!
//! For every drawing it writes `<name>.glb` and `<name>.report.json`
//! (bounding box, triangle count, materials and layers, every skipped and
//! fallback entity with its kind and reason, and the fills that were not
//! exported). A folder run also writes `summary.csv`. A drawing that fails
//! to read, panics, or yields no triangles is reported and the run goes on.
//! The process exits with 1 only when no drawing converted.

use std::path::{Path, PathBuf};
use std::time::Instant;

use acadrust::io::export::gltf::{export_document, GlbExport, GlbOptions};
use acadrust::{CadDocument, DwgReader, DxfReader};
use serde_json::{json, Value};

struct Args {
    input: PathBuf,
    output: PathBuf,
    options: GlbOptions,
    recursive: bool,
}

fn usage() -> ! {
    eprintln!(
        "usage: dwg2glb <input file or folder> <output folder> \
         [--tolerance <drawing units>] [--units <INSUNITS code>] [--recursive]"
    );
    std::process::exit(2);
}

fn parse_args() -> Args {
    let mut positional = Vec::new();
    let mut options = GlbOptions::default();
    let mut recursive = false;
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
            "--units" => {
                let value = args.next().unwrap_or_else(|| usage());
                options.unit_override = Some(value.parse().unwrap_or_else(|_| {
                    eprintln!("--units needs an $INSUNITS code, got {value:?}");
                    usage()
                }));
            }
            "--recursive" => recursive = true,
            "-h" | "--help" => usage(),
            flag if flag.starts_with("--") => {
                eprintln!("unknown option {flag}");
                usage()
            }
            _ => positional.push(PathBuf::from(arg)),
        }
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
    }
}

fn is_drawing(path: &Path) -> bool {
    path.extension()
        .and_then(|extension| extension.to_str())
        .map(|extension| matches!(extension.to_ascii_lowercase().as_str(), "dwg" | "dxf"))
        .unwrap_or(false)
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
    let dxf = path
        .extension()
        .and_then(|extension| extension.to_str())
        .is_some_and(|extension| extension.eq_ignore_ascii_case("dxf"));
    let result = if dxf {
        DxfReader::from_file(path).and_then(|reader| reader.read())
    } else {
        DwgReader::from_file(path).and_then(|mut reader| reader.read())
    };
    result.map_err(|error| error.to_string())
}

/// One drawing's outcome, for the console and `summary.csv`.
struct Outcome {
    file: String,
    status: &'static str,
    export: Option<GlbExport>,
    error: String,
    millis: u128,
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

fn report_json(source: &Path, outcome: &Outcome) -> Value {
    let mut value = match &outcome.export {
        Some(export) => serde_json::from_str(&export.report.to_json()).expect("report JSON"),
        None => json!({}),
    };
    let object = value.as_object_mut().expect("report object");
    object.insert("file".to_string(), json!(source.display().to_string()));
    object.insert("status".to_string(), json!(outcome.status));
    if !outcome.error.is_empty() {
        object.insert("error".to_string(), json!(outcome.error));
    }
    if let Some(export) = &outcome.export {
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
    object.insert("milliseconds".to_string(), json!(outcome.millis as u64));
    value
}

fn csv_field(text: &str) -> String {
    if text.contains([',', '"', '\n', '\r']) {
        format!("\"{}\"", text.replace('"', "\"\""))
    } else {
        text.to_string()
    }
}

fn summary_row(outcome: &Outcome) -> String {
    let mut fields = vec![outcome.file.clone(), outcome.status.to_string()];
    match &outcome.export {
        Some(export) => {
            let report = &export.report;
            let (min, max) = report.bbox_mm.unwrap_or(([0.0; 3], [0.0; 3]));
            let mut layers: Vec<&str> = report
                .materials
                .iter()
                .map(|material| material.layer.as_str())
                .collect();
            layers.sort_unstable();
            layers.dedup();
            let dropped: usize = report.dropped.iter().map(|entry| entry.fills).sum();
            fields.extend([
                report.triangle_count.to_string(),
                report.materials.len().to_string(),
                layers.join(";"),
                report.source_unit.clone(),
                format!("{:.3}", max[0] - min[0]),
                format!("{:.3}", max[1] - min[1]),
                format!("{:.3}", max[2] - min[2]),
                report.skipped.len().to_string(),
                report.fallbacks.len().to_string(),
                dropped.to_string(),
            ]);
        }
        None => fields.extend(std::iter::repeat_n(String::new(), 10)),
    }
    fields.push(outcome.millis.to_string());
    fields.push(outcome.error.clone());
    fields
        .iter()
        .map(|field| csv_field(field))
        .collect::<Vec<_>>()
        .join(",")
}

fn main() {
    let args = parse_args();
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

    // `oven.dwg` and `oven.dxf` side by side would both become `oven.glb`.
    // Those keep their extension in the output name: `oven.dwg.glb`.
    let mut stem_uses = std::collections::HashMap::<String, usize>::new();
    for path in &files {
        let key = path.with_extension("").to_string_lossy().to_lowercase();
        *stem_uses.entry(key).or_default() += 1;
    }

    let mut outcomes = Vec::new();
    for path in &files {
        let relative = path.strip_prefix(&root).unwrap_or(path);
        let out_dir = args.output.join(relative.parent().unwrap_or(Path::new("")));
        let shared_stem = stem_uses[&path.with_extension("").to_string_lossy().to_lowercase()] > 1;
        let name_source = if shared_stem {
            relative.file_name().map(Path::new)
        } else {
            relative.file_stem().map(Path::new)
        };
        let name = name_source
            .map(|name| name.to_string_lossy().to_string())
            .unwrap_or_else(|| "drawing".to_string());
        let started = Instant::now();
        let (export, result) = convert(path, &args.options);
        let millis = started.elapsed().as_millis();
        let (status, error) = match (&export, result) {
            (_, Err(error)) => ("failed", error),
            (Some(export), Ok(())) if export.report.triangle_count == 0 => {
                ("no_triangles", "no 3D faces to export".to_string())
            }
            (Some(_), Ok(())) => ("ok", String::new()),
            (None, Ok(())) => ("failed", "no export".to_string()),
        };
        let mut outcome = Outcome {
            file: relative.display().to_string(),
            status,
            export,
            error,
            millis,
        };

        let written = std::fs::create_dir_all(&out_dir).and_then(|()| {
            if let (Some(export), "ok") = (&outcome.export, outcome.status) {
                std::fs::write(out_dir.join(format!("{name}.glb")), &export.glb)?;
            }
            let report =
                serde_json::to_string_pretty(&report_json(path, &outcome)).expect("report JSON");
            std::fs::write(out_dir.join(format!("{name}.report.json")), report)
        });
        if let Err(error) = written {
            outcome.status = "failed";
            outcome.error = format!("cannot write output: {error}");
        }

        match &outcome.export {
            Some(export) if outcome.status == "ok" => println!(
                "ok           {}  {} triangles, {} materials, {} skipped, {} fallbacks, {} ms",
                outcome.file,
                export.report.triangle_count,
                export.report.materials.len(),
                export.report.skipped.len(),
                export.report.fallbacks.len(),
                outcome.millis
            ),
            _ => println!("{:<12} {}  {}", outcome.status, outcome.file, outcome.error),
        }
        outcomes.push(outcome);
    }

    if args.input.is_dir() {
        let mut csv = String::from(
            "file,status,triangles,materials,layers,source_unit,size_x_mm,size_y_mm,size_z_mm,\
             skipped,fallbacks,dropped_fills,milliseconds,error\n",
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
        .filter(|outcome| outcome.status == "ok")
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
