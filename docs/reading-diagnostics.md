# Read statistics and failsafe diagnostics

Both readers expose `read_with_stats`. It returns a `ReadOutcome` whose
`document` is the same document `read` yields and whose `stats` is a `ReadStats`
describing what the reader saw and what it kept. Use it when a drawing must be
accepted even though part of it did not decode, or when the record counts need
to be reported.

```rust
use acadrust::{DxfReader, DxfReaderConfiguration};

let config = DxfReaderConfiguration { failsafe: true, ..Default::default() };
let outcome = DxfReader::from_file("drawing.dxf")?
    .with_configuration(config)
    .read_with_stats()?;

let stats = &outcome.stats;
println!(
    "{} of {} source records decoded, {} skipped; {} entities, {} objects",
    stats.decoded_source_records,
    stats.source_records,
    stats.skipped_source_records,
    stats.output_entities,
    stats.output_objects,
);
for diagnostic in &stats.diagnostics {
    eprintln!("{}: {}", diagnostic.code, diagnostic.message);
}
```

For DWG, set the same mode through `DwgReadOptions` before the read:

```rust
use acadrust::{DwgReadOptions, DwgReader};

let mut reader = DwgReader::from_file_with_options("drawing.dwg", DwgReadOptions::failsafe())?;
let outcome = reader.read_with_stats()?;
```

## Reading from bytes

`DwgReader` is generic over any `Read + Seek` source, so a DWG held in memory
is read the same way a file is. `from_stream` opens the default (strict)
options and `from_stream_with_options` takes a `DwgReadOptions`:

```rust
use std::io::Cursor;

use acadrust::{DwgReadOptions, DwgReader};

let bytes: Vec<u8> = /* the file's bytes */;
let mut reader =
    DwgReader::from_stream_with_options(Cursor::new(bytes), DwgReadOptions::default());
let outcome = reader.read_with_stats()?;
```

Strict reading is the default: `DwgReadOptions::default()` has `failsafe`
unset and returns an error for a malformed file. `DwgReadOptions::failsafe()`
builds options with recovery turned on. The other options limit what a read
keeps or allocates — `with_mesh_limits` and `with_unlimited_mesh` for MESH
faces, `with_max_decompressed_bytes` and `with_max_section_bytes` for the
decompressed section budget, `with_password` for an encrypted drawing,
`with_deferred_solid_reference_point` to skip deriving AcDs solid anchors at
load time, and `without_roundtrip_data` to drop the bytes a byte-exact re-save
would otherwise keep. They are plain public fields too, so a struct literal
works:

```rust
use acadrust::DwgReadOptions;

let options = DwgReadOptions {
    failsafe: false,
    password: Some("secret".to_string()),
    ..Default::default()
};
# let _ = options;
```

## Warnings and statistics

A read opened with `read_with_stats` reports what it saw through the outcome.
`outcome.document` is the document `read` would have returned and
`outcome.stats` is the [`ReadStats`](#what-the-counters-mean) summary; anything
the read could not decode is in `stats.diagnostics` and in the document's own
`notifications`. There is no separate warning list: a warning is a diagnostic
whose severity the caller decides on.

```rust
use std::io::Cursor;

use acadrust::DwgReader;

let bytes: Vec<u8> = /* the file's bytes */;
let mut reader = DwgReader::from_stream(Cursor::new(bytes));
let outcome = reader.read_with_stats()?;

let stats = &outcome.stats;
println!(
    "{} decoded, {} skipped, {} entities, {} objects",
    stats.decoded_source_records,
    stats.skipped_source_records,
    stats.output_entities,
    stats.output_objects,
);
for diagnostic in &stats.diagnostics {
    eprintln!("{}: {}", diagnostic.code, diagnostic.message);
}
```

## Model-space entities

`model_space_entities` iterates the primary drawable set — the entities of the
`*Model_Space` block, which is what a CAD application renders by default.
`entities()` iterates every entity in the document, and `entities_in_block`
takes a block name. Each entity exposes its handle and layer through the
`Entity` trait (`handle()`, `layer()`), and `bounding_box()` gives its extent;
per-class fields such as `Line::start`/`end` or `Circle::center` are on the
typed struct. This enumerates model-space entities with their handle, layer and
bounding box:

```rust
use std::io::Cursor;

use acadrust::{DwgReader, Entity, EntityType};

let bytes: Vec<u8> = /* the file's bytes */;
let document = DwgReader::from_stream(Cursor::new(bytes)).read()?;

for entity in document.model_space_entities() {
    let common = entity.common();
    let bounds = entity.bounding_box();
    println!(
        "{:X} on layer {:?}: {:?} .. {:?}",
        common.handle.value(),
        common.layer,
        bounds.min,
        bounds.max,
    );
    if let EntityType::Line(line) = entity {
        println!("  line {} -> {}", line.start, line.end);
    }
}
```

`bounding_box()` is the portable way to get points from any entity; reach for a
variant match (`if let EntityType::Line(..)`, `Circle(..)`, and so on) when the
class-specific points are needed.

## What the counters mean

`ReadStats` counts records, not entities, so the input and output sides are not
directly comparable.

- `source_records` — records the source declares. For DWG this is the entry
  count of the handle map; DXF counts the records it walked. The DXF value is
  the number decoded plus the number skipped.
- `decoded_source_records` — source records that became an entity, object or
  table record of their own.
- `skipped_source_records` — source records that could not be read or decoded
  and were dropped.
- `consumed_source_records`, `ignored_source_records` — DWG only. `consumed`
  records were folded into another record or into document state (table control
  objects, polyline vertices and SEQENDs, block attributes, records that only
  set document values). `ignored` records are object types unused by design.
- `output_entities`, `output_objects`, `output_table_records` — records the
  resulting document holds. `output_records()` returns their sum.
- `source_format`, `source_version`, `maintenance_version` — what was read.
- `recovery_mode`, `stream_completed`, `record_stream_read` — how far the read
  got. `has_usable_drawing_data()` is `true` only when the record stream was
  read, the source declared records and at least one decoded.
- `recovered_errors` — the document's notification error count; `recovered()`
  reports whether it is non-zero.
- `source_sections` — sections seen.
- `diagnostics` — see below.

## Diagnostics

A `ReadDiagnostic` carries a `code`, a `stage` (`FileHeader`, `Classes`,
`Header`, `Handles`, `Objects`, `RecordStream` or `Section`), a `message`, and,
when known, the `section`, `source_offset`/`source_offset_basis`, `source_line`
and `record_handle`, plus the record's `record_type`. The list is bounded:
`MAX_READ_DIAGNOSTICS` (1000) entries are kept, the last replaced by an
entry whose code is `diagnostic-limit-reached`, and a message longer than 2000
characters is truncated.

## Failsafe mode

Strict reading (the default) returns an error for a malformed file. Failsafe
mode recovers as much as it can:

- `DxfReaderConfiguration::failsafe` and `DwgReadOptions::failsafe` enable it;
  `DwgReadOptions::failsafe()` builds DWG options with it set.
- File-header errors are caught and a partial document is returned rather than
  propagated.
- Missing or unreadable DWG pages and sections are skipped instead of aborting.
- Errors are reported through `ReadStats::diagnostics` and the document's
  notification collection, not thrown.
- `recover()` always enables failsafe parsing for a damaged-file repair.

Failsafe does not make an unsupported record supported: a record whose framing
or metadata is readable but whose payload is not modelled is preserved as a raw
object with a diagnostic even in strict mode. Failsafe only decides whether a
failure aborts the read or is recorded and stepped over.
