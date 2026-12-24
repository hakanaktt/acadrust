# Arch API

This is the calling guide for `acadrust::classes::arch` in 0.6.7.

AEC classes are exposed through `acadrust::classes::arch`. A drawing is a
`CadDocument`; its Arch entities contain
`ExtendedEntityData::Arch(ToolsetEntity)`, and its Arch objects
contain `ObjectType::Arch(ToolsetObject)`. `ArchKind` identifies the known
entity classes. Recognizing a class does not imply support for constructing or
editing every native class field.

## File formats

The DWG reader retains opaque native class bodies, strings, and references. A
same-version DWG save preserves them while writing the entity's current common
properties, including handle, layer, color, and visibility. Cloning an entity
assigns its new identity while preserving the targets of relative references.
Writing an opaque class body into a different DWG version is unsupported.

A DXF export writes an Arch record with stored DXF codes as that class.
One read from DWG goes out as a standard proxy (`ACAD_PROXY_ENTITY` or
`ACAD_PROXY_OBJECT`) carrying its cached graphics and its class-body data,
strings, and references. Reading that DXF and saving it to DWG in the version
the proxy was filed by writes each such proxy back as its own class, with the
same class body. A record with neither graphics nor a readable body, or whose
body refers to a record the DXF leaves out, is omitted and reported by
`DxfWriter::omitted_architecture_records`.
`ToolsetObject::new` provides class identity only; a native body is required to
write that object to DWG.

## Creation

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

## Decoding any class

`ToolsetEntity::decode` and `ToolsetObject::decode` read any Arch
class. They do not need a wall, door, or window schema. Both return a
[`DecodedAec`](crate::classes::arch::DecodedAec):

| Field | Entities | Dictionary objects |
|---|---|---|
| `dxf_name`, `cpp_class_name`, `kind` | Class identity. Unknown names use `ArchKind::Other`. | Same. |
| `schema` | The `i16` in the shared tag `marker, 1, 1, schema`. The marker is 50, 60, 70 or 80, set by the Arch release that wrote the record (AC1024 drawings hold both 60 and 80); the later markers repeat it, except 51 after a 50. | Same tag. |
| `strings` | Every string in the class text stream, in write order. | Same. |
| `handles` | Class-body handles after the common DWG header. | Same. |
| `placement` | Origin and three axes when the entity tag continues into a frame. | Always absent. |
| `profiles` | Proxy-graphic polylines. | Empty. |

`schema` is `None` when the record does not open with that tag. The strings,
handles, and profiles are still returned. `placement` is set for entities that
continue with the frame, in AC1021, AC1024, AC1027 and AC1032. When the tag's
flag byte is 0, a local box (corner and three edge vectors, the object's
extent in its own coordinates) comes before the frame and is returned as
`placement.local_box`. A rigid placement has
orthonormal axes. Other frames are still reported, with `rigid` set to `false`.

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

## Reading and writing every field

`ToolsetEntity::native_record` and `ToolsetObject::native_record` read a whole
class body into an [`AecRecord`](crate::classes::arch::AecRecord): the values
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
use acadrust::classes::arch::{set_native_record, AecValue};

let mut record = data.native_record()?;
if let Some(door) = record.body_mut() {
    door.set("open_percent", AecValue::Real(90.0));
}
set_native_record(&mut document, handle, &record)?;
```

`convert_native_records` stores the records that came from another DWG version
in the version of the document, which the writer asks for: set
`document.version`, convert, write. It returns how many it had to leave.

The layouts of the classes are in `records.txt`, described in the
[`record`](crate::classes::arch::record) module.

## Geometry and Editing

`profiles` and `preview` describe cached proxy graphics. They are useful for
display but are not a complete native geometry model. `decode_profiles` and
`polyline_from_type6` decode these graphics without modifying an entity.

Native parameter readers return `None` for unsupported or inconsistent record
layouts. The corresponding setters return [`ArchEditError`](crate::classes::arch::ArchEditError)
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
[`ArchEditError`](crate::classes::arch::ArchEditError) because their dependent
native parameters and styles have not been fully decoded.

```rust
use acadrust::classes::arch::{door_size, set_door};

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
opaque native classes return [`ArchEditError::UnsupportedLayout`](crate::classes::arch::ArchEditError::UnsupportedLayout).

`continuous_walls` groups connected straight wall segments.
`continuous_wall_outline` builds their mitered display ribbon.
`set_continuous_wall` requires the same segment count and applies the entire
chain transactionally.

`decode_fields` refreshes the named fields after setting a raw native body. The
named fields come from supported native layouts; they are not arbitrary byte
matches or a complete schema for an unknown class.

## Display geometry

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

## Hosted Entities

`entities_anchored_to` finds entities linked to a wall by native opening
anchors. `remove_entity(wall)` also removes its anchored openings and their
owned anchor and associative objects. Removing a door leaves its wall.

## Validation

The default Arch regression tests do not require sample drawings or an
ACAD installation. Local drawing and manually saved ACAD fixture checks
are explicitly ignored; selecting them requires their documented fixtures and
missing files fail the test.

`cargo run --example architecture` creates example drawings. The explicit
`samples` mode reads local drawings under `AEC SAMPLE DRAWINGS`. Those optional
fixtures are not part of the library's runtime contract.
