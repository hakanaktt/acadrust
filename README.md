<h1>
  <picture>
    <source media="(prefers-color-scheme: dark)" srcset="https://raw.githubusercontent.com/hakanaktt/acadrust/main/assets/logo/acadrust-dark.svg">
    <img src="https://raw.githubusercontent.com/hakanaktt/acadrust/main/assets/logo/acadrust.svg" alt="acadrust" width="420">
  </picture>
</h1>

[![CI](https://github.com/hakanaktt/acadrust/actions/workflows/ci.yml/badge.svg)](https://github.com/hakanaktt/acadrust/actions/workflows/ci.yml)
[![Crates.io](https://img.shields.io/crates/v/acadrust.svg)](https://crates.io/crates/acadrust)
[![Documentation](https://docs.rs/acadrust/badge.svg)](https://docs.rs/acadrust)
[![License: MPL 2.0](https://img.shields.io/badge/License-MPL%202.0-brightgreen.svg)](https://opensource.org/licenses/MPL-2.0)

See [third-party notices](THIRD_PARTY_NOTICES.md) for DWG code provenance and attribution.

**A pure Rust crate for reading, writing, and inspecting CAD files.**

acadrust handles ASCII and binary DXF plus native binary DWG without requiring
an installed CAD application. File support spans DXF and DWG R12 through R2018+.

## Quick Start

```toml
[dependencies]
acadrust = "0.7.0"
```

```rust
use acadrust::{DxfReader, DxfWriter};

fn main() -> acadrust::Result<()> {
    let doc = DxfReader::from_file("input.dxf")?.read()?;
    println!("{} entities", doc.entities().count());

    DxfWriter::new(&doc).write_to_file("output.dxf")?;
    Ok(())
}
```

`DxfReader` detects ASCII and binary input automatically. To produce binary
DXF, use `DxfWriter::new_binary(&doc)`.

### Cargo features

| Feature | Default | Adds |
|---------|---------|------|
| `parallel` | Yes | Rayon parallelism for native DWG reading and writing |
| `serde` | No | `Serialize` and `Deserialize` implementations for document types |
| `import` | No | STL, COLLADA, OBJ, glTF/GLB, and FBX importers; the `io::interchange` mesh scene and its GLB, glTF, OBJ, STL, COLLADA, and ASCII FBX writers |
| `render-compile` | No | The display compiler alone, with SHX fonts and no TrueType or image decoding |
| `render` | No | Display compiler (`render::compile`) for AutoCAD-style views, including every built-in visual style: strokes, fills and glyph runs, no GPU; enables `render-compile` |
| `gpu` | No | The wgpu draw path (`render::Renderer`, `render_rgba`) on top of the compiler; enables `render` |
| `export` | No | GLB (binary glTF 2.0) export of 3D solids and meshes; enables `render-compile` |
| `pdf-underlay` | No | The text of PDF underlays, drawn as glyph outlines, with clip paths, masked images, `/Rotate` and the crop box, through the [`hayro-interpret`](https://crates.io/crates/hayro-interpret) interpreter (Apache-2.0 OR MIT, about 30 more crates and half a megabyte of embedded substitute fonts and CMaps, which carry licence notices of their own inside the `hayro-font` and `hayro-cmap` crates); enables `render`. Needs Rust 1.92 and panics that unwind: it changes nothing under `panic = "abort"` or on `wasm32` |
| `aec` | No | Shared AEC platform records, property sets, and multi-view blocks (`classes::aec`) |
| `arch` | No | Architecture records, constructors, and edits (`classes::aec::arch`); enables `aec` |
| `mep` | No | MEP (building systems) records; enables `aec` |
| `civil` | No | Civil records, their readers and writers (`classes::aec::civil`); enables `aec` |
| `mechanical` | No | Mechanical records |
| `plant` | No | Plant (piping) records |
| `map` | No | Map records (`classes::map3d`) |
| `raster` | No | Raster image records (`classes::raster`) |
| `toolsets` | No | Every toolset feature above, from `aec` to `raster` |

With a toolset's feature off, its records are read as unknown entities and
objects and written back as stored.

Upgrading from 0.6? Read the
[breaking changes in 0.7.0](CHANGELOG.md#070) first.

Enable optional features as needed:

```toml
[dependencies]
acadrust = { version = "0.7.0", features = ["serde", "import"] }
```

To run DWG work sequentially on the calling thread and omit acadrust's Rayon
dependency, disable default features:

```toml
[dependencies]
acadrust = { version = "0.7.0", default-features = false }
```

Cargo features are additive: another dependency enabling `acadrust/parallel`
can enable it for your application too. Existing applications using
`default-features = false` must add `features = ["parallel"]` to retain native
parallelism. WebAssembly remains sequential regardless of this feature.

### Limit DWG concurrency

Native DWG reads and writes use the current Rayon pool, or Rayon's shared
global pool when called outside a pool. To bound concurrency, create an
application-owned pool once and reuse it for all DWG jobs:

```toml
[dependencies]
acadrust = "0.7.0"
rayon = "1"
```

```rust
use acadrust::DwgReader;
use rayon::prelude::*;

fn main() -> Result<(), Box<dyn std::error::Error>> {
    let pool = rayon::ThreadPoolBuilder::new().num_threads(4).build()?;
    let paths = ["first.dwg", "second.dwg"];

    let counts: Vec<usize> = pool.install(|| {
        paths.par_iter().map(|path| {
            let mut reader = DwgReader::from_file(path)?;
            let doc = reader.read()?;
            Ok(doc.entities().count())
        }).collect::<acadrust::Result<_>>()
    })?;

    println!("Entity counts: {counts:?}");
    Ok(())
}
```

The batch and acadrust's internal parallel work share these four workers;
reuse the same `pool` for later batches and wrap writes in `pool.install` too.
Separate pools or DWG calls outside this pool are not covered by its limit.
A one-thread pool still executes work on a Rayon worker; disabling `parallel`
keeps acadrust's work on its calling thread.

## Features

- **DXF I/O** — ASCII and binary formats, R12 through R2018+
- **DWG I/O** — Native binary formats, R12 through R2018+
- **Broad entity coverage** — 48 top-level `EntityType` variants covering 2D
  geometry, annotations, dimensions, meshes, underlays, viewports, 3D solids,
  regions, bodies, and native surfaces
- **ACIS modeling data** — SAT/SAB parsing and writing, B-rep topology, solid
  history, and primitive builders
- **Tables and objects** — Layers, linetypes, styles, dictionaries, layouts,
  materials, fields, dynamic blocks, and associative data
- **Resilient reads** — Optional failsafe recovery with bounded, structured
  diagnostics and read statistics
- **Encoding support** — Automatic handling of roughly 40 code pages for
  pre-2007 drawings
- **Optional serialization** — Serde support for document data
- **Optional 3D imports** — STL, COLLADA, OBJ, glTF/GLB, and FBX converted to
  acadrust documents, including node and parent transforms
- **Optional rendering** — A display compiler and wgpu renderer for
  AutoCAD-style views (wireframe, hidden, shaded, realistic, and the other
  built-in visual styles), natively and in WebAssembly
- **Optional GLB export** — 3D solids and meshes written as binary glTF 2.0,
  with per-layer materials, XDATA material names, and a report of every
  skipped entity
- **Optional toolset classes** — Architecture, MEP, Civil, Mechanical, Plant,
  Map, and Raster records, each behind its own feature
- **Optional AEC support** — Construct straight walls, doors, and windows, edit
  supported native parameters, and read and write property sets. See the
  [AEC API](src/classes/aec/API.md)
- **Optional Civil support** — Read, create, edit, and remove points,
  alignments, profiles, corridors, surfaces, parcels, pipe networks, and
  their labels. See [writing civil records](docs/civil-write.md)

## File Version Support

| File code | Release era | DXF | DWG |
|-----------|-----------------|-----|-----|
| AC1009 | R11/R12 | R/W | R/W |
| AC1012 | R13 | R/W | R/W |
| AC1014 | R14 | R/W | R/W |
| AC1015 | 2000 | R/W | R/W |
| AC1018 | 2004 | R/W | R/W |
| AC1021 | 2007 | R/W | R/W |
| AC1024 | 2010 | R/W | R/W |
| AC1027 | 2013 | R/W | R/W |
| AC1032 | 2018+ | R/W | R/W |

`R/W` means read and write support. Entity availability varies by file version.
AC1009 is the shared native DWG format used by AutoCAD Release 11 and Release
12. See the [R11/R12 support status](src/docs/ac1009_support.md) for native
fixture coverage and known format limits. DXF export of R11/R12 documents is
promoted to R13 or later.

## Examples

<details>
<summary>DWG Read/Write</summary>

```rust
use acadrust::{CadDocument, Color, DwgReader, DwgWriter, EntityType, Line};

fn main() -> acadrust::Result<()> {
    let mut reader = DwgReader::from_file("drawing.dwg")?;
    let doc = reader.read()?;

    for entity in doc.entities() {
        println!("{:?}", entity);
    }

    let mut doc = CadDocument::new();
    let mut line = Line::from_coords(0.0, 0.0, 0.0, 100.0, 50.0, 0.0);
    line.common.color = Color::RED;
    doc.add_entity(EntityType::Line(line))?;
    DwgWriter::write_to_file("output.dwg", &doc)?;
    Ok(())
}
```
</details>

<details>
<summary>Paper Space Layouts & Viewports</summary>

```rust
use acadrust::{CadDocument, DxfVersion, DxfWriter};
use acadrust::entities::{EntityType, Viewport};
use acadrust::types::Vector3;

fn main() -> acadrust::Result<()> {
    let mut doc = CadDocument::with_version(DxfVersion::AC1027);

    // Add geometry to model space
    let line = acadrust::entities::Line::from_coords(0.0, 0.0, 0.0, 100.0, 100.0, 0.0);
    doc.add_entity(EntityType::Line(line))?;

    // Overall viewport (ID=1) for default Layout1
    let mut overall_vp = Viewport::new();
    overall_vp.id = 1;
    overall_vp.center = Vector3::new(148.5, 105.0, 0.0);
    doc.add_paper_space_entity(EntityType::Viewport(overall_vp))?;

    // Detail viewport using builder pattern
    let mut vp1 = Viewport::new()
        .with_center(Vector3::new(148.5, 105.0, 0.0))
        .with_view_target(Vector3::new(50.0, 50.0, 0.0))
        .with_scale(1.0)
        .with_locked();
    vp1.id = 2;
    doc.add_paper_space_entity(EntityType::Viewport(vp1))?;

    // Create a second layout with its own viewport
    doc.add_layout("Layout2")?;
    let mut vp2 = Viewport::with_size(Vector3::new(200.0, 150.0, 0.0), 400.0, 300.0);
    vp2.id = 2;
    doc.add_entity_to_layout(EntityType::Viewport(vp2), "Layout2")?;

    DxfWriter::new(&doc).write_to_file("layouts.dxf")?;
    Ok(())
}
```
</details>

<details>
<summary>Failsafe Reading and Diagnostics</summary>

```rust
use acadrust::{DxfReader, DxfReaderConfiguration};

fn main() -> acadrust::Result<()> {
    let config = DxfReaderConfiguration {
        failsafe: true,
        ..Default::default()
    };
    let outcome = DxfReader::from_file("drawing.dxf")?
        .with_configuration(config)
        .read_with_stats()?;

    println!("{} entities", outcome.document.entities().count());
    for diagnostic in &outcome.stats.diagnostics {
        eprintln!("{}: {}", diagnostic.code, diagnostic.message);
    }
    Ok(())
}
```
</details>

<details>
<summary>Import a 3D Model</summary>

Requires `features = ["import"]`.

```rust
use acadrust::{import_file, DwgWriter, ImportConfig};

fn main() -> acadrust::Result<()> {
    let doc = import_file("model.glb", &ImportConfig::default())?;
    DwgWriter::write_to_file("model.dwg", &doc)?;
    Ok(())
}
```
</details>

<details>
<summary>Serde / JSON</summary>

```rust
use acadrust::{CadDocument, DxfReader};

fn main() -> acadrust::Result<()> {
    let doc = DxfReader::from_file("drawing.dxf")?.read()?;
    let json = serde_json::to_string_pretty(&doc).unwrap();
    let doc2: CadDocument = serde_json::from_str(&json).unwrap();
    println!("Entities: {}", doc2.entities().count());
    Ok(())
}
```
</details>

<details>
<summary>GLB export and rendering</summary>

```text
cargo run --release --features export --example dwg2glb -- drawing.dwg out/
cargo run --features gpu --example render_view -- drawing.dwg
cargo run --release --features gpu --example dwg2png -- drawing.dwg sheet.png --layout "Layout1" --size 3000 2000 --report
```

`dwg2glb` writes `<name>.glb` and `<name>.report.json` for a drawing or a
folder of drawings. `render_view` opens a pan-and-zoom window; click an
entity to select it. `dwg2png` renders model space or a layout tab
(`--list-layouts` prints their names) to a PNG without a window, on the wgpu
adapter of the machine, a software one included; `--report` prints what was
drawn, skipped and substituted. It looks for fonts, pattern files, images,
underlays and external references beside the drawing; its header comment
lists the options.

A layout is compiled with its sheet: `Scene::paper` (`render::Paper`) holds
the paper rectangle and the printable area in the layout's coordinates when
the plot settings give a paper size, and `View::zoom_paper` frames the
paper whatever lies beside it (it frames the extents when there is no
paper). `CompileOptions::paper` (`render::PaperStyle`: the paper colour and
an optional colour for the dashed outline of the printable area) makes the
paper part of the scene, under everything else, and settles black-or-white
(ACI 7) colours and wipeouts against the paper colour.

Images, underlays and the drawings of external references are looked up in
`CompileOptions::resource_dirs` (xrefs also in `xref_files`, as bytes): by
the saved path from each folder, then by the longest tail of that path the
folder holds, down to the file name, whatever the case of the names and with
`\` and `/` alike; an xref found on disk looks for its own xrefs from its
folder first. A saved path is text of the drawing, so by default it is never
followed out of the listed folders: an absolute or UNC path is not opened as
written, a `..` cannot climb above them, and a file reached through a
symbolic link that leaves them counts as not found.
`CompileOptions::follow_saved_paths` opens paths as they are written, as
AutoCAD does, for drawings you trust (`dwg2png` sets it; `--no-saved-paths`
does not). A file over `CompileOptions::max_resource_bytes` (256 MiB by
default) is skipped with a reason.

A hatch normally carries the lines of its pattern and is drawn from them.
One stored with only the name of its pattern is drawn from
`CompileOptions::hatch_patterns`, which takes the definitions
`render::parse_hatch_patterns` reads from the text of a pattern file
(`acad.pat`, `acadiso.pat` or your own), else from the twelve built-in
definitions (`ANSI31` to `ANSI38`, `LINE`, `NET`, `NET3`, `DOTS`).

What is approximated or left out is reported, not guessed: `Scene::skipped`
lists what was not drawn with a reason, `Scene::fallbacks` what was drawn as
a stand-in. Without the `pdf-underlay` feature the text of a PDF underlay is
not drawn (its paths, fills and JPEG or plain-sample images are); with it a
page is drawn by the `hayro-interpret` interpreter: text in embedded and
standard fonts as filled outlines, clip paths of any shape, images of every
PDF filter with their masks, the page turned by `/Rotate` and cut to its crop
box, and one colour for a shading or a tiling pattern (which lists the
underlay under `Scene::fallbacks`). A page that asks for more work than the
limits of either reader allow, or that the interpreter does not open, is
drawn by the built-in reader and `Scene::skipped` says so. The elements of a
DGN underlay are not decoded. A hatch with a pattern name that is neither
supplied nor built in shows its boundary. TrueType text is set by the advances of its characters:
there is no pair kerning, and Arabic is not shaped (Hebrew is turned into
visual order).

Fonts of the text styles are looked up in `CompileOptions::font_files`
(shared `Arc<[u8]>` bytes), `font_dirs` and a `render::FontLibrary`
(`CompileOptions::fonts`), which keeps what it read and parsed for the next
compile; `render::system_font_dirs()` lists the font folders of the machine.
A file is found whatever the case of its name, with or without its extension
and by file name alone when the style saved a path; a TrueType style by its
family and its bold and italic flags. SHX fonts draw a character by its byte
in the drawing's code page or by its code point, as the font is numbered, and
a style's big font draws the characters of its double-byte page. SHX text is
drawn a string at a time with one pen, as AutoCAD draws it, and a vertical
style whose font has vertical forms runs down the page. An MTEXT run takes
the family, bold and italic its `\f` code names. TrueType text is set by the
advances of its characters, without kerning or shaping; Hebrew is shown in
visual order, Arabic is not shaped.

A font that is not there is listed in `Scene::missing_fonts` and replaced: by
the pairs of an `acad.fmp` (`CompileOptions::font_map`,
`render::parse_font_map`), a TrueType family by one with the same advances
(Arial by Liberation Sans, ...) or of the same kind, any text font by
`CompileOptions::fallback_font` (AutoCAD's `FONTALT`), and at last by the
built-in stroke font; `Scene::font_substitutions` says what stood in. Shape
files are never replaced. `Scene::fonts` holds the bytes of every TrueType
face the glyph runs use, shared and not copied: the wgpu renderer parses
them from there and opens no font file itself. A character a face lacks is
drawn from the nearest face that has it: the same family, then one with the
same advances, then one of the same kind.

A scene is what AutoCAD shows, not only what the entities store: faces take
the colour of their material in the visual styles that display materials
(`ResolvedVisualStyle::materials`); model space dashes at the annotation
scale under `MSLTSCALE` and a layout's viewports under its own `PSLTSCALE`;
the lineweight Default is `CompileOptions::default_lineweight_mm`
(`LWDEFAULT`); a layout that was never opened gets AutoCAD's default sheet
and viewport (`unopened_layout_sheet`, `unopened_layout_viewport`); a layout
that displays plot styles is drawn through its `.ctb` table, or, in a
drawing with named plot styles, through its `.stb` table
(`plot_style_tables`, `render::parse_plot_style_table`; `plot_preview` shows
a layout as it plots); and a drawing with a geographic location shows its
marker (`geo_marker`).

```text
cargo run --release --features gpu --example dwg2png -- drawing.dwg sheet.png --layout Layout1 --plot-preview
```
</details>

## Documentation

- [API documentation](https://docs.rs/acadrust)
- [AEC API](src/classes/aec/API.md)
- [Blocks and dynamic blocks](docs/dynamic-blocks.md)
- [Writing civil records](docs/civil-write.md)
- [Object reactors and XRecords](docs/object-reactors.md)
- [DWG file dependencies](docs/file-dependencies.md)
- [Raster images](docs/raster-images.md)
- [Underlays](docs/underlays.md)
- [Read statistics and failsafe diagnostics](docs/reading-diagnostics.md)
- [Paper-space viewport example](examples/viewport_layouts.rs)

## Development

```console
cargo test
cargo test --all-features
cargo check --all-targets --all-features
```

GitHub Actions runs these checks with stable Rust on Linux, Windows, and macOS
for pull requests and pushes to `main`. It also checks default and all-feature
library builds for `wasm32-unknown-unknown`.

Tests that need drawings which are not in the repository are `#[ignore]`d,
with the missing file as the reason, so `cargo test` reports them as ignored.
If you have a file, run its tests with `--ignored`, for example
`cargo test --test table_dwg_read -- --ignored`; a test whose file is missing
then fails and names it.

---

## Used By
- [Open CAD Studio](https://github.com/HakanSeven12/OpenCADStudio) An open-source (GPLv3) CAD application that uses acadrust as its core native DWG/DXF engine for read/write operations and 3D modeling.
- [CADCraft](https://github.com/storytold/cadcraft) An open-source, AutoCAD-style drafting application written in Rust that uses acadrust for DWG read/write operations.
- [LinceCAD](https://www.lincecad.com/) A commercial 2D and 3D CAD application for Windows and Linux that uses acadrust for native DWG/DXF reading and writing. Its changes to acadrust are published under the MPL-2.0 in [jac0161/acadrust](https://github.com/jac0161/acadrust/tree/cadfv).
- [Maiyulao CAD](https://github.com/daugf2527/maiyulao-cad) An open-source (AGPLv3) headless CAD CLI and MCP server for AI agents (quantity takeoff, dimension audit, and DWG/DXF reading and editing) that uses acadrust as its core DWG/DXF engine and contributes round-trip fidelity fixes upstream.
- [CADQuill](https://cadquill.com) ([GitHub](https://github.com/Erryb95/CADQuill)) A browser-based CAD app for DWG, DXF, and 3D parts with an AI assistant that compiles unmodified acadrust to WebAssembly for its DWG converter (attributed under MPL-2.0 in [licenses.txt](https://cadquill.com/licenses.txt)).
- [BlackFox-CAD](https://github.com/davidsmavrov-debug/BlackFox-CAD) Open-source (GPLv3) CAD extensions (including the 3D DXF/DWG exporter for IngeTrazo) backed by [blackfox-dwg-converter](https://github.com/davidsmavrov-debug/blackfox-dwg-converter), a Rust DXF-to-DWG helper (MPL-2.0) built on acadrust.
- [terrio](https://github.com/opengeos/terrio) A pure-Rust (MIT) geospatial raster, vector, and point-cloud toolkit (CLI, Python, and WebAssembly) by opengeos that depends on acadrust for native CAD codecs (see [Cargo.toml](https://github.com/opengeos/terrio/blob/main/Cargo.toml)).

## Support & Sponsorship

If you find this project useful and want to support ongoing maintenance and new features, consider buying me a coffee or becoming a patron!

[![Buy Me A Coffee](https://img.shields.io/badge/Buy%20Me%20A%20Coffee-Donate-yellow.svg?style=for-the-badge&logo=buy-me-a-coffee)](https://www.buymeacoffee.com/hakanak)
[![Patreon](https://img.shields.io/badge/Patreon-Support-orange.svg?style=for-the-badge&logo=patreon)](https://www.patreon.com/hakanaktt)

Every contribution helps keep this project active and well-maintained. Thank you!

## License

MPL-2.0 — see [LICENSE](LICENSE).

## Checked handle reservation

See [checked handle reservation](docs/handle-reservation.md) for safe batch allocation, supported target coverage and explicit refusal/legacy limits.
