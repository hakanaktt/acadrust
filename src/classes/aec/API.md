# AEC API

This is the calling guide for `acadrust::classes::aec` and the vertical
toolset records built on top of it (`arch`, `civil`, `mep`), plus an overview
of the other vertical toolset records (`mechanical`, `plant`, `map`, `raster`).

## Overview & Features

Every vertical toolset sits behind an opt-in Cargo feature. With a feature off,
its records stay unknown entities/objects and are preserved as stored on
same-version saves. The `toolsets` umbrella feature enables all of them.

| Feature | Implies | Module | Enum Variant (`ExtendedEntityData` / `ObjectType`) | `Toolset` | Scope |
|---|---|---|---|---|---|
| `aec` | — | `classes::aec` | `Aec` | `Toolset::Aec` | Shared AEC platform (`AecBase*`, `AecSchedule*`, `AcAec*`): envelope decoding, field-level records, property sets, multi-view blocks, anchors |
| `arch` | `aec` | `classes::aec::arch` | `Arch` | `Toolset::Arch` | Architecture & Structure (`AecArchBase*`, `AecStructureBase*`, `AecDACHDb*`, `AecsDb*`): walls, doors, windows, stairs, roofs, slabs, structural members |
| `civil` | `aec` | `classes::aec::civil` | `Civil` | `Toolset::Civil` | Civil 3D (`AECC_*`, `Aecc*`, `AecCv*`): surfaces, alignments, profiles, corridors, networks, parcels, points, grading, stormwater, labels, styles, `.pkt`, part catalogs |
| `mep` | `aec` | `classes::aec::mep` | `Mep` | `Toolset::Mep` | Building systems / MEP (`AECB_*`, `ABST_*`, `AecbDb*`, `AbsToolsDb*`): ducts, pipes, cable trays, conduits, devices, panels, display props/reps; field-level records, read views, moves, new objects (with `arch`) |
| `mechanical` | — | `classes::mechanical` | `Mechanical` | `Toolset::Mechanical` | Mechanical (`Acm*`, `AcAm*`, `Amdt*`, `Amg*`, `AcDm*`): field-level records, read views, moves, new objects (with `arch`) |
| `plant` | — | `classes::plant` | `Plant` | `Toolset::Plant` | Plant / piping (`ACPP*`, `AcPp*`): field-level records, read views, moves, new objects (with `arch`) |
| `map` | — | `classes::map3d` | `Map` | `Toolset::Map` | Map (`AcMap*`, `CIrd*`, `CAde*`): field-level records, read views, class catalog |
| `raster` | — | `classes::raster` | `Raster` | `Toolset::Raster` | Raster (`AECIDB*`, `AeciDb*`): embedded raster image entities, definitions, and pixel objects |

Use `classes::toolset_of(dxf_name, cpp_class_name, application_name)` to classify
a registered DXF class entry. Use `toolset_record()` / `toolset_record_mut()` on
`ExtendedEntityData` or `ObjectType` to access the shared `ToolsetEntity` or
`ToolsetObject` payload of any enabled toolset variant uniformly.

Recognizing a class does not imply support for constructing or editing every
native class field.

## File formats

The DWG reader retains opaque native class bodies, strings, and references. A
same-version DWG save preserves them while writing the entity's current common
properties, including handle, layer, color, and visibility. Cloning an entity
assigns its new identity while preserving the targets of relative references.
Writing an opaque class body into a different DWG version is unsupported unless
converted with `convert_native_records`.

A DXF export writes any toolset record with stored DXF codes as that class.
One read from DWG goes out as a standard proxy (`ACAD_PROXY_ENTITY` or
`ACAD_PROXY_OBJECT`) carrying its cached graphics and its class-body data,
strings, and references. Reading that DXF and saving it to DWG in the version
the proxy was filed by writes each such proxy back as its own class, with the
same class body. A record with neither graphics nor a readable body, or whose
body refers to a record the DXF leaves out, is omitted and reported by
`DxfWriter::omitted_aec_records`.
`ToolsetObject::new` provides class identity only; a native body is required to
write that object to DWG.

---

## Shared AEC Base Records (`classes::aec`)

Available with `feature = "aec"` (also enabled by `arch`, `civil`, and `mep`).

### Decoding any class

`ToolsetEntity::decode` and `ToolsetObject::decode` read any AEC-platform
record (AEC base, Arch, MEP, or Civil). They do not need a per-class schema.
Both return a [`DecodedAec`](crate::classes::aec::DecodedAec):

| Field | Entities | Dictionary objects |
|---|---|---|
| `dxf_name`, `cpp_class_name` | Class identity. | Same. |
| `schema` | The `i16` in the shared tag `marker, 1, 1, schema`. The marker is 50, 60, 70 or 80, set by the AEC release that wrote the record (AC1024 drawings hold both 60 and 80); the later markers repeat it, except 51 after a 50. | Same tag. |
| `strings` | Every string in the class text stream, in write order. | Same. |
| `handles` | Class-body handles after the common DWG header. | Same. |
| `placement` | Origin and three axes when the entity tag continues into a frame. | Always absent. |
| `profiles` | Proxy-graphic polylines. | Empty. |

`schema` is `None` when the record does not open with that tag. The strings,
handles, and profiles are still returned. `placement` is set for entities that
continue with the frame, in AC1021, AC1024, AC1027 and AC1032. When the tag's
flag byte is 0, a local box (`AecLocalBox`: corner and three edge vectors, the
object's extent in its own coordinates) comes before the frame and is returned
as `placement.local_box`. A rigid placement has orthonormal axes. Other frames
are still reported, with `rigid` set to `false`.

The bytes after the tag are class-specific. Use the typed readers below for
those fields. `decode` does not guess them.

```rust
let decoded = data.decode();
if let Some(placement) = decoded.placement {
    let _origin = placement.origin;
}
let _schema = decoded.schema;
let _labels = decoded.strings;
```

### Reading and writing every field (`classes::record`)

The same functions serve every toolset family; `classes::aec::record` names
them too.

`ToolsetEntity::native_record` and `ToolsetObject::native_record` read a whole
class body into an [`AecRecord`](crate::classes::aec::AecRecord): the values
of every class level in stored order, with the objects it owns. Known fields
have names (`width`, `style`, `views`); the others are there without one. A
record is returned only when its layout accounts for every bit, text and
reference. Otherwise the call is an error and the record stays as stored.

`set_native_record` writes an edited record back, for a record stored in the
document's DWG version. Adding or removing members of an array needs its count
field changed too; a record that does not read back the same is refused.
Cached graphics are kept as they are. `set_native_records` writes several at
once, all or none: a door that slides along its wall and the anchor that holds
it there, or everything a move changes.

```rust
use acadrust::classes::aec::{set_native_record, AecValue};

let mut record = data.native_record()?;
if let Some(door) = record.body_mut() {
    door.set("open_percent", AecValue::Real(90.0));
}
set_native_record(&mut document, handle, &record)?;
```

- `convert_native_records` stores the records that came from another DWG version
  in the version of the document, which the writer asks for: set
  `document.version`, convert, write. It returns how many it had to leave.
  (Civil records are left as stored because their layouts depend on the drawing
  version.)
- The layouts of some Mechanical records depend on a number of the drawing.
  `CadDocument::native_record(handle)` reads it for one record; for many, keep
  `SchemaNumbers::of(&document)` and call `native_record_with`. Plain
  `native_record` takes the usual value.
- `add_native_objects` adds objects of AEC classes from `NewObject` entries
  (AC1024+) and wraps each into the matching `ObjectType` variant.
- The layouts are in the `records.txt` of each family, described in the
  [`record`](crate::classes::record) module.

### Property sets (`classes::aec::property_set`)

Reads and writes `AEC_PROPERTY_SET_DEF` definitions (under
`AEC_PROPERTY_SET_DEFS`) and `AecDbPropertySet` instances (under an object's
`AEC_PROPERTY_SETS` extension dictionary), for AC1024+:

- **Read**: `property_set_definitions`, `property_set_definition`, `property_sets`
- **Define / edit definitions**: `add_property_set_definition`, `add_properties`, `remove_property`, `apply_definition_to`
- **Attach / edit instances**: `attach_property_sets`, `detach_property_set`, `set_property_values`, `set_property_set_objects`

### Property tags (`classes::aec::property_tag`)

A tag is an `AEC_MVBLOCK_REF` anchored to an object, whose attributes named
`SET:PROPERTY` show values of that object's property sets. For AC1024+:

- **Read**: `property_tags`
- **Edit**: `set_property_tag_texts`
- **Create**: `add_property_tags` (makes the multi-view block definition and the display representation when missing)

### Multi-view blocks (`classes::aec::mvblock`)

Reads and rebuilds multi-view block definitions (`AEC_MVBLOCK_DEF`,
`AecDbMvBlockDef`, schema `MV_BLOCK_DEF_SCHEMA`) and references
(`AEC_MVBLOCK_REF`, `AecDbMvBlockRef`, schema `MV_BLOCK_REF_SCHEMA`):

- `MvBlockDef::decode` / `MvBlockRef::decode`
- `add_mv_block_def` / `add_mv_block_ref` (carry recorded `ClassBody` runs verbatim; refuse forms the typed fields cannot hold)

### Hosted / anchored entities

`entities_anchored_to(document, host)` finds AEC-platform entities (`Aec`,
`Arch`, `Mep`, `Civil`) linked to `host` by native anchor objects or
associative dependencies, lowest handle first. `remove_entity(wall)` also
removes its anchored openings and their owned anchor and associative objects.
Removing a door leaves its wall.

---

## Architecture (`classes::aec::arch`)

Available with `feature = "arch"` (implies `aec`). `ArchKind` identifies the
known Architecture entity classes (`ENTITY_CLASSES`, `kind_of`, `cpp_class_name`).

### Creation

`wall(start, end, width, height, layer)`, `door(width, height, layer)`, and
`window(width, height, layer)` return a `Result<CadDocument, DxfError>`.
`layer` is `Option<&str>`. Dimensions must be finite and positive. A wall
baseline must be finite, nonzero, and planar.
These constructors target the AC1032 Arch layout.
They build the native entities, default styles, and supporting dictionaries from
parameters without reading or embedding a sample drawing. Doors and windows
are standalone, unanchored entities at the origin. Wall baselines lie in the
world XY plane.

Each entity is placed on the ACAD Arch layer used by the sample
drawings: walls on `A-Wall` (color 113, lineweight 0.50 mm), doors on `A-Door`
(color 31, lineweight 0.25 mm), and windows on `A-Glaz` (color 151, lineweight
0.25 mm). The layer is created when the drawing does not already have it.
Pass `None` to select that standard layer. Pass `Some(name)` to select another
layer. A known Arch layer name is created with its sample color and
lineweight. Any other name is created as a normal layer. An empty name is
rejected.

`cargo run --example architecture_create` writes horizontal, vertical, and
diagonal walls plus a door and a window under `target/architecture-created`.
It requires no input drawings.

`add_arch_objects` adds objects to a drawing that is already open: walls,
doors, windows, window assemblies and plain openings (held in a wall by their
anchor when a `WallSeat` is given), curtain walls and their units, stairs,
railings, slabs, roof slabs, roofs, spaces, zones, column and ceiling grids,
members and mass elements. Each takes the style given, or the drawing's
`Standard`; styles, materials and layers the drawing lacks are added. Several
go in at once, all or none. `add_member_style` adds a member style with a
section of its own.

`ArchObject::SectionLine` is the line of a section or an elevation and
`ArchObject::Section` its picture, whose lines the caller works out.
`set_sectioned_objects` names the objects a line shows, `set_section_segments`
gives a picture other lines.

```rust
use acadrust::classes::aec::arch::{add_arch_objects, ArchObject, ArchPlace, NewArchObject};
use acadrust::types::Vector3;

let place = ArchPlace {
    origin: Vector3::ZERO,
    x_axis: Vector3::UNIT_X,
    y_axis: Vector3::UNIT_Y,
    z_axis: Vector3::UNIT_Z,
};
let wall = ArchObject::Wall { length: 6.0, width: 0.2, height: 3.0 };
let new = NewArchObject { object: wall, place, style: None, identifier: "{guid}".into() };
// One drawing unit is a metre.
let handles = add_arch_objects(&mut document, 1.0, None, &[new])?;
```

Walls, doors, windows, openings, stairs and all styles follow records read from
drawings. The layouts of the other objects come from the published description of
their classes; no drawing with such records was at hand to compare with.

### Geometry and Editing

`profiles` and `preview` describe cached proxy graphics. They are useful for
display but are not a complete native geometry model. `decode_profiles` and
`polyline_from_type6` decode these graphics without modifying an entity.

Native parameter readers return `None` for unsupported or inconsistent record
layouts. The corresponding setters return [`ArchEditError`](crate::classes::aec::arch::ArchEditError)
and leave the entity and its graphics unchanged. Supported edits update the
native parameters and cached graphics together. NaN, infinity, nonpositive
sizes, and unsupported transforms are rejected.

| Reader | Setter | Native parameters |
|---|---|---|
| `straight_wall_geometry` | `set_wall` | Baseline, full thickness, base height |
| `door_size` | `set_door` | Leaf width and height |
| `window_size` | `set_window` | Opening width and height |
| `opening_size` | `set_opening` | Opening width and height |
| `stair_size` | Unsupported | Read run, width, floor-to-floor height |
| `member_size` | `set_member` | Read length, breadth, depth; edit length along the native axis |

The native layouts currently supported by the readers and setters are AC1032
layouts. A straight wall can be horizontal, vertical, or at any other angle in
the XY plane. A compact 0 or 1 in its direction grows to a full number when the
new direction needs one. Other compact fields are still rejected when a change
would require resizing an opaque bit stream.
Stair edits and structural-member cross-section changes return
[`ArchEditError`](crate::classes::aec::arch::ArchEditError) because their dependent
native parameters and styles have not been fully decoded.

```rust
use acadrust::classes::aec::arch::{door_size, set_door};

// `data` is the Arch payload of an ExtendedEntity.
// `graphics` is `&mut entity.common.graphic_data`.
if let Some(size) = door_size(data) {
    set_door(data, graphics, 900.0, size.height).expect("door");
}
```

`translate`, `transform_points`, and `reshape` currently accept planar
translations of supported straight walls. Other transforms require a typed
native setter. `set_profile_bounds` supports axis-aligned straight walls;
`reshape_rectangle` updates a wall baseline and width. Bounds setters for other
opaque native classes return [`ArchEditError::UnsupportedLayout`](crate::classes::aec::arch::ArchEditError::UnsupportedLayout).

`continuous_walls` groups connected straight wall segments.
`continuous_wall_outline` builds their mitered display ribbon.
`set_continuous_wall` requires the same segment count and applies the entire
chain transactionally.

`decode_fields` refreshes the named fields after setting a raw native body. The
named fields come from supported native layouts; they are not arbitrary byte
matches or a complete schema for an unknown class.

### Display geometry

AEC proxy graphics usually store only a bounding box, so the renderer uses
measured display geometry when the class layout is understood:

| Reader | Class | Result |
|---|---|---|
| `opening_geometry` | door, window, opening | Jamb origin, wall directions, width, height, depth |
| `stair_geometry` | stair | Origin, run direction, run, width, height |
| `railing_geometry` | railing | Origin, run, railing height, post spacing |
| `curtain_wall_geometry` | curtain wall | Origin, length, height, thickness |
| `grid_geometry` | column and ceiling grid | Origin, extents, spacing |
| `member_geometry` | structural member | Origin, axis, cross-section axes and sizes |

Each reader returns `None` when the native record is not one of the measured
AC1032 layouts. The renderer then falls back to the cached proxy profiles.
Multi-view and mask block references are resolved through their
`AEC_MVBLOCK_DEF` / `AEC_MASKBLOCK*` objects to the referenced block records;
the plan representation is drawn in place of the reference bounding box.
`render` is an optional feature, so these readers are also useful to callers
that provide their own display pipeline.

---

## Civil 3D (`classes::aec::civil`)

Available with `feature = "civil"` (implies `aec`). Civil 3D `AECC_*` records
are stored as `ExtendedEntityData::Civil(ToolsetEntity)` /
`ObjectType::Civil(ToolsetObject)`.

### Catalog and classification

- `is_civil_name(dxf_name)` — whether a DXF class name belongs to Civil 3D
- `kind_of(dxf_name)` → `Option<CivilKind>` (`Alignment`, `Profile`, `ProfileView`, `TinSurface`, `GridSurface`, `Corridor`, `Assembly`, `Subassembly`, `Parcel`, `SampleLineGroup`, `Label`, `Other`)
- `object_kind_of(dxf_name)` → `Option<CivilObjectKind>`
- `cpp_class_name(dxf_name)` — registered C++ class name for a known Civil 3D class
- `create::ensure_civil` — ensures a drawing has the civil `Root` tree

### Record domains (readers & `create` writers)

| Domain | Key Types / Readers | Key Writers (`classes::aec::civil::create`) |
|---|---|---|
| Sites, parcels, lot lines, feature lines, topology | `Topology`, `ParcelEntry`, `ParcelSegmentGeometry`, `LotLinePiece`, `SiteGeometry`, `SiteGrading` | `add_site`, `site_geometry`, `add_parcel*`, `add_lot_line*`, `add_feature_line*`, `union_parcels`, `dissolve_parcel_union` |
| COGO points, point groups, queries, user properties | `CogoPoint`, `cogo_points`, `PointQuery`, `point_group_query`, `point_properties`, `UserProperty` | `add_cogo_point`, `create_cogo_point`, `set_cogo_point*`, `remove_cogo_point`, `add_point_group*`, `set_point_group*`, `add_point_property*` |
| TIN and grid surfaces | `TinSurface`, `GridSurface`, `TinDefinition`, `TinTriangle`, `TinVertex`, `dem_grid`, `surface_style` | `add_tin_surface*`, `add_dem_grid_surface`, `add_empty_grid_surface`, `add_grid_volume_surface`, `set_surface_engine` (`SurfaceEngine`), `rebuild_tin_surface`, `set_surface_elevation_ranges`, `set_surface_contour_intervals`, `set_surface_style*` |
| Alignments, profiles, and profile views | `AlignmentElement`, `AlignmentType`, `OffsetParameters`, `ProfileHeader`, `ProfileViewFrame`, `Pvi` | `add_alignment*`, `add_offset_alignment*`, `add_design_speeds`, `add_station_equations`, `add_superelevation`, `add_profile*`, `add_surface_profile*`, `add_profile_view*` |
| Corridors, assemblies, subassemblies, intersections | `CorridorDefinition`, `AssemblyLayout`, `SubassemblyShape`, `IntersectionLayout` | `add_assembly*`, `add_pkt_subassembly*`, `add_corridor*`, `set_corridor_definition`, `add_intersection*`, `add_curb_return*` |
| Sample lines, sections, mass haul, view frames | `SampleLines`, `SectionGeometry`, `SectionViewFrame`, `MassHaulViewFrame`, `ViewFrame`, `MatchLine` | `add_sample_line*`, `add_sections`, `add_section_view*`, `add_mass_haul_line`, `set_mass_haul_balance_points`, `add_view_frame_label_group`, `add_match_line_label_group` |
| Pipe & pressure networks, catchments, grading, stormwater | `NetworkFields`, `PressurePipe`, `Catchment`, `GradingEntity`, `GradingGroup`, `stormwater_model_context` | `add_pipe_network`, `add_pipe*`, `add_structure*`, `connect_pipe`, `add_pressure_network`, `add_pressure_pipe*`, `add_catchment`, `site_gradings`, `attach_pond_native_records` |
| Survey figures, labels, and styles | `SurveyFigure`, `LabelGroupRecord`, `LabelStyle`, `SegmentTable`, `SurfaceLabel`, `NetworkPartLabel` | `add_survey_figure*`, alignment / profile / section / surface / network / segment / catchment label writers, `civil_style_named`, `copy_style_from`, `duplicate_style`, `add_new_label_style`, `add_new_parcel_style`, `add_new_grading_style` |

### Subassembly packages & part catalogs

- **Subassembly packages (`classes::aec::civil::pkt`)**: `read_pkt`, `write_pkt`, `same_parts`, `layout` (`PktPackage`, `PktLayout`, `PktParameter`, `PktDirection`, `PktAttribute`).
- **Pipe part catalogs (`classes::aec::civil::partcatalog`)**: `CatalogSet`, `Catalog`, `Chapter`, `FamilyRef`, `PartFamily`, `Column`, `Row`, `RowAddress`, `Value`.

For the bit-level grammar of each Civil 3D record writer and reference
application audit notes, see [docs/civil-write.md](../../../docs/civil-write.md).

---

## MEP and Other Toolset Records

### MEP (`feature = "mep"`)

Building systems classes (`AECB_*`, `ABST_*`, `AecbDb*`, `AbsToolsDb*`) are
stored as `ExtendedEntityData::Mep(ToolsetEntity)` /
`ObjectType::Mep(ToolsetObject)`. Because `mep` implies `aec`, MEP records
support:

- Envelope decoding (`decode()`)
- Field-level reading/writing via `classes::record` for the classes listed in
  `records.txt` and `mep/records.txt`: ducts, pipes, conduits, cable trays,
  their fittings and flexible runs, wires, devices, panels, multi-view parts,
  schematic pipes, labels, circuits, catalogue geometry, and the styles and
  definitions behind them
- Read views made from a record with `of` (`classes::aec::mep::Run`,
  `FlexRun`, `Fitting`, `FittingShape`, `Wire`, `SchematicPipe`, `Part`,
  `PartStyle`, `CurveLabel`), and `connectors` and `properties`
- `classes::aec::mep::transform_record` to move and turn the record of an entity
- With `arch` enabled too, `add_mep_objects(document, metre, owner, new)` adds
  complete new ones (`MepObject`): runs of duct, pipe, conduit and cable tray
  that join each other, flexible runs, plumbing lines, wires, devices, panels
  and equipment that show a block, and labels. Their styles, systems and layers
  are used when the drawing has them and added when not
- Property sets (`classes::aec::property_set`) and their tags (`classes::aec::property_tag`)
- Anchor lookup and erase cascade (`entities_anchored_to`)
- Same-version DWG preservation and DXF proxy round-trip

### Non-AEC vertical toolsets

These features do not depend on `aec`, but share the same `Toolset` /
`ToolsetEntity` / `ToolsetObject` container model and DWG/DXF round-trip path:

- **`mechanical`** (`Toolset::Mechanical`): Mechanical Desktop / AutoCAD
  Mechanical records (`Acm*`, `AcAm*`, `Amdt*`, `Amg*`, `AcDm*`), read and
  written by field through `classes::record`. `classes::mechanical` has read
  views, made from a record with `of`, and `transform_record`.
  With `arch` enabled too, `add_mechanical_objects(document, metre, owner,
  new)` adds complete new ones: part references, balloons, a parts list,
  datums, notes, tolerance frames, fillet welds, section lines and details
  (`MechanicalObject`), each with an `ArchPlace` and a drawing scale. The
  project, the `ISO` standards, the bill of materials, its rows and the data
  of the parts are used when the drawing has them and added when not. An
  error leaves the drawing as it was.
- **`plant`** (`Toolset::Plant`): Plant 3D / piping records (`ACPP*`, `AcPp*`),
  read and written by field through `classes::record`. `classes::plant` has
  read views and `transform_record`. Compare its records with
  `AecRecord::same_bits`: steel profiles store memory that was never set.
  With `arch` enabled too, `add_plant_objects(document, metre, owner, new)`
  adds complete new ones (`PlantObject`): pipes, parts, supports and equipment
  that show a block, steel members, plates, gratings, railings, footings, and
  the lines and symbols of a P&ID with their styles. They are joined to
  nothing and belong to no project database.
- **`map`** (`Toolset::Map`, `classes::map3d`): Map records, read and written
  by field through `classes::record`. `classes::map3d` has `display_maps`, the
  layers and groups of a drawing with source, visibility, colours and themes;
  read views made from a record with `of`; and the class catalog
  (`OBJECT_CLASSES`, `cpp_class_name`). The sheet layout settings of a map
  book (`AcMapMbMapSheetLayoutSettings`) stay as stored.
- **`raster`** (`Toolset::Raster`, `classes::raster`): Embedded raster image
  entities (`EMBEDDED_IMAGE`), definitions (`EMBEDDED_IMAGE_DEFINITION`), and
  CCITT Group 4 pixel data objects (`EMBEDDED_IMAGE_DATA`).

---

## Validation

The default AEC, Arch, and Civil regression tests do not require sample
drawings or an AutoCAD installation. Local drawing and manually saved fixture
checks are explicitly ignored; selecting them requires their documented
fixtures and missing files fail the test.

- `cargo run --features arch --example architecture` creates example Arch
  drawings. The explicit `samples` mode reads local drawings under
  `AEC SAMPLE DRAWINGS`.
- `cargo run --features arch --example architecture_create` creates standalone
  wall, door, and window drawings under `target/architecture-created`.
- `cargo run --features civil --example watershed_style_acceptance` exercises
  Civil 3D surface and watershed label style creation.
