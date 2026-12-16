# Blocks and dynamic blocks

A block definition is a `BlockRecord` whose `entity_handles` list the geometry
the definition owns; an `Insert` entity names a definition by
`block_name` and places one reference of it. A *dynamic* block keeps its
parameters, grips and actions in an evaluation graph that hangs off the block
record's extension dictionary, so the definition alone is a plain block.

## Creating a block definition and inserting it

Build a `BlockRecord`, register it, give each member entity the record's handle
as its `owner_handle`, and add them to the document. The owner-handle routing of
[`add_entity`](https://docs.rs/acadrust/latest/acadrust/struct.CadDocument.html#method.add_entity)
files those entities under the record. Create the reference with
`Insert::new(block_name, insert_point)` and add it like any other entity.

```rust
use acadrust::entities::{EntityType, Insert, Line};
use acadrust::{BlockRecord, CadDocument, DwgWriter, TableEntry, Vector3};

let mut doc = CadDocument::new();

// 1. The definition. A fresh record needs its handle and the BLOCK/ENDBLK
//    marker handles.
let mut record = BlockRecord::new("TestBlock");
let record_handle = doc.allocate_handle();
record.set_handle(record_handle);
record.block_entity_handle = doc.allocate_handle();
record.block_end_handle = doc.allocate_handle();
doc.block_records.add(record)?;

// 2. Geometry owned by the definition: set the owner before adding it.
let mut line = Line::from_coords(0.0, 0.0, 0.0, 10.0, 0.0, 0.0);
line.common.owner_handle = record_handle;
doc.add_entity(EntityType::Line(line))?;

// 3. A reference to it.
let insert = Insert::new("TestBlock", Vector3::new(50.0, 50.0, 0.0));
doc.add_entity(EntityType::Insert(insert))?;

DwgWriter::write_to_file("block.dwg", &doc)?;
```

`entities_in_block(name)` reads a definition's members back.

## INSERT attributes

An INSERT whose definition carries attribute definitions holds the concrete
values in `Insert::attributes`, a `Vec<AttributeEntity>`. `has_attributes`
reports whether any are present, and each `AttributeEntity` exposes its tag and
`get_value`/`set_value`. Attributes are sub-entities of the INSERT, not block
record children, so `add_entity` never files them under the definition.

## Reading dynamic-block properties

`dynamic_block_properties(definition, insert)` projects the definition's scalar
parameters into `DynamicBlockProperty` values. Pass `None` for `insert` to read
the definition defaults, or `Some(insert)` to overlay the saved evaluation cache
recorded on that reference.

```rust
use acadrust::CadDocument;

let document = CadDocument::new();
let definition = /* the dynamic block record's handle */;
let insert = /* the handle of an INSERT, or None */;

for property in document.dynamic_block_properties(definition, insert)? {
    println!(
        "{} = {:?} (units {}, read-only {}, visible {})",
        property.name, property.value, property.units, property.read_only, property.visible
    );
}
```

Each `DynamicBlockProperty` carries the `parameter_handle`, `name`,
`description`, `type_code`, `units` (0 unitless, 1 angle in radians, 2 distance,
3 area) and the `show`, `read_only` and `visible` flags. `value` is a
`BlockEvalValue`, and `allowed_values` lists the choices a value set or lookup
table permits.

The method returns an empty `Vec` when the handle is not a dynamic definition,
and an error when the evaluation graph is malformed or holds a property table
without a scalar projection. A lookup parameter is marked read-only when its
column is not writable. Real property values and their allowed values are
scaled by the reference's uniform scale; a nonuniformly scaled reference has no
dynamic property collection, so the result is empty.

`is_dynamic_block(definition)` reports whether a record carries the evaluation
graph. `dynamic_definition_for_insert(insert)` resolves the original definition
of a reference — an evaluated (anonymous) reference points back through an
`AcDbBlockRepresentationData` object, while a direct reference falls back to its
block record. `block_visibility_param_for_def(definition)` and
`dynamic_visibility_for_insert(insert)` resolve a `BlockVisibilityParameter`,
whose `states` are `BlockVisibilityState` values listing the entities and
parameters visible in each state.

## Moving a block's graph

A block definition copied to another drawing as entities alone loses its
dynamic data. `export_block_graph(record)` lifts the record's extension
dictionary and the objects it owns, with the record's XDATA, into a `BlockGraph`.
`import_block_graph(graph, record, map)` recreates it on the target record with
fresh handles; `map` sends the source handles the graph names outside itself to
their copies in the target. The graph is opaque: it is produced by one call and
consumed by the other. Export returns `None` when there is nothing to carry, or
when the graph holds an object kind whose references are not modelled (the block
then copies plain).

## Authoring dynamic blocks

acadrust reads, writes and round-trips dynamic-block objects, and projects their
properties, but it does not offer a high-level API to author a working dynamic
definition from scratch. `DynamicBlockObject::new(dxf_name, cpp_class_name)`
builds an empty record with public `handle`, `owner`, `data` and dictionary
fields, and `BlockVisibilityParameter` and its `BlockVisibilityState` values are
public structs with public fields. A raw object placed in a document's `objects`
map is serialized by the DWG and DXF writers like any other object. What is
missing is a constructor that builds a coherent evaluation graph: the grips,
parameters, actions and their dependency handles must agree for AutoCAD to
evaluate the block, and nothing here derives them.

`create_evaluated_block(definition)` creates the empty anonymous `*U<n>` record
AutoCAD makes when a reference is evaluated, but its geometry is up to the
caller. A definition that must carry parameters, visibility states or lookup
tables is best produced in a CAD application and then read or round-tripped
here.
