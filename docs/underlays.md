# Underlays

A PDF, DWF or DGN reference placed in a drawing is two records: an **underlay
entity** (`Underlay`) that places and clips it, and an **underlay definition**
(`UnderlayDefinition`) that stores the external file path and page or sheet
name. The entity names the definition by `definition_handle`; several entities
can share one definition.

## UnderlayType

`UnderlayType` is the family discriminator. It has three variants, `Pdf`
(default), `Dwf` and `Dgn`, and it decides the entity and definition type names:

| `UnderlayType` | entity type name | definition type name | definition subclass |
|---|---|---|---|
| `Pdf` | `PDFUNDERLAY` | `PDFDEFINITION` | `AcDbPdfDefinition` |
| `Dwf` | `DWFUNDERLAY` | `DWFDEFINITION` | `AcDbDwfDefinition` |
| `Dgn` | `DGNUNDERLAY` | `DGNDEFINITION` | `AcDbDgnDefinition` |

The entity's subclass marker is always `AcDbUnderlayReference`. Use
`entity_name()`, `definition_name()` and `definition_subclass_marker()` on the
type, or the matching methods on a value, to read these names.

## UnderlayDefinition

`UnderlayDefinition` is a non-graphical object (`ObjectType::UnderlayDefinition`);
it is not owned by a dictionary in the document model.

| field | DXF code | meaning |
|---|---|---|
| `handle` | 5 | object handle |
| `owner_handle` | 330 | owner handle |
| `underlay_type` | — | which family this definition belongs to |
| `file_path` | 1 | path to the external file |
| `page_name` | 2 | PDF page or DWF sheet; DGN model name |
| `name` | 3 | lookup name (DGN) |
| `reactors` | 330 in `{ACAD_REACTORS` | the underlay entities that use it |
| `unloaded` | 1001 `ACAD` / 1000 `NOLOAD` | the definition carries a `NOLOAD` marker |

`file_exists()` and `file_extension()` are convenience reads of `file_path`.

## Underlay

`Underlay` is the entity. `common` carries the usual entity fields (handle,
layer, colour, and so on).

| field | DXF code | meaning |
|---|---|---|
| `common` | — | `EntityCommon` |
| `underlay_type` | — | family, copied from the type on construction |
| `definition_handle` | 340 | the `UnderlayDefinition` it uses |
| `insertion_point` | 10, 20, 30 | insertion point in WCS |
| `x_scale`, `y_scale`, `z_scale` | 41, 42, 43 | scale factors |
| `rotation` | 50 | rotation in radians |
| `normal` | 210, 220, 230 | extrusion direction |
| `flags` | 280 | `UnderlayDisplayFlags` |
| `contrast` | 281 | 0–100 |
| `fade` | 282 | 0–80 |
| `clip_boundary_vertices` | 11, 21 (repeated) | clip boundary, local coordinates |
| `clip_inverted` | — | whether the clip is inverted |

`UnderlayDisplayFlags` is a bitflags value: `CLIPPING` (1), `ON` (2),
`MONOCHROME` (4), `ADJUST_FOR_BACKGROUND` (8), `CLIP_INSIDE` (16). `DEFAULT` is
`ON` alone.

Constructors mirror the family: `Underlay::pdf()`, `Underlay::dwf()`,
`Underlay::dgn()`, plus `at_point`, `with_scale`, and the `pdf_at`, `dwf_at`,
`dgn_at` shorthands. `set_scale`, `set_scale_xyz`, `uniform_scale`,
`set_rotation_degrees` and `rotation_degrees` cover the common edits.

## Type aliases

`PdfUnderlay`, `DwfUnderlay` and `DgnUnderlay` are type aliases for `Underlay`,
and `PdfUnderlayDefinition`, `DwfUnderlayDefinition` and
`DgnUnderlayDefinition` alias `UnderlayDefinition`. There is no separate
`PdfUnderlay` or `PdfDefinition` struct: a PDF underlay is an `Underlay` whose
`underlay_type` is `UnderlayType::Pdf`, and its definition is an
`UnderlayDefinition` of the same type. The name a reader may look for as
"PDFDEFINITION" is the DXF object type name `UnderlayType::Pdf.definition_name()`
returns.

## Reading and writing

Both formats carry the same two records. A drawing read into a `CadDocument`
holds the definitions as `ObjectType::UnderlayDefinition` entries and the
entities as `EntityType::Underlay` entries.

Reading an underlay definition back from DXF:

```rust
use acadrust::{DxfReader, ObjectType};

let document = DxfReader::from_file("drawing.dxf")?.read()?;
for object in document.objects.values() {
    if let ObjectType::UnderlayDefinition(def) = object {
        println!(
            "{:?}: {} (page {})",
            def.underlay_type, def.file_path, def.page_name
        );
    }
}
```

Writing produces the definition's file path and page/sheet name (DXF codes 1
and 2), its reactors under `{ACAD_REACTORS`, and, when `unloaded` is set, the
`ACAD` / `NOLOAD` extended data. The DGN lookup `name` field is not written to
DXF. In DWG, the definition is written after the common non-entity header as
two variable-length strings (`file_path`, then `page_name`), and the `NOLOAD`
marker is written as `ACAD` extended data. The entity is written like any other
entity, with `definition_handle` as a hard pointer.

Round-trip a definition by building it, adding it to the document's objects,
and saving:

```rust
use acadrust::objects::ObjectType;
use acadrust::{CadDocument, DwgWriter, DxfWriter};
use acadrust::entities::underlay::{Underlay, UnderlayDefinition};

let mut doc = CadDocument::new();

let mut def = UnderlayDefinition::pdf("plan.pdf", "Sheet 1");
let def_handle = doc.allocate_handle();
def.handle = def_handle;
doc.objects.insert(def_handle, ObjectType::UnderlayDefinition(def));

let mut underlay = Underlay::pdf_at(acadrust::Vector3::ZERO);
underlay.definition_handle = def_handle;
doc.add_entity(acadrust::entities::EntityType::Underlay(underlay))?;

DxfWriter::new(&doc).write_to_file("out.dxf")?;
DwgWriter::write_to_file("out.dwg", &doc)?;
# Ok::<(), acadrust::DxfError>(())
```
