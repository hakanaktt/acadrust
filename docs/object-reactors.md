# Object reactors and XRecords

`CadDocument` keeps two handle references that hang off a record but are not
its ownership: **reactors** (objects told to act on it) and its **extension
dictionary** (an owned dictionary holding XRecords and other extension data).

## Reactors

Every record type carries reactors as a `Vec<Handle>` field in its typed struct
(`EntityCommon.reactors`, `Dictionary.reactors`, `Layout.reactors`,
`XRecord.reactors`, `PlotSettings.reactors`, `AssociativeObject.reactors`,
`ObjectContextData.reactors`). Entities and typed objects read and write those
fields directly.

Non-entity objects read while a document is open are also held in a document
side map so a record with no typed field keeps its reactors through a save. A
SPATIAL_FILTER (the XCLIP boundary of a block reference) is such a record: both
readers put the reactors of its `{ACAD_REACTORS` group there and both writers
write them from there, and its extension dictionary, which holds the record of
an inverted clip (`CadDocument::inverted_clip`), is found with
`extension_dictionary_handle`. Two methods read and update the map:

```rust
use acadrust::CadDocument;

let mut document = CadDocument::new();
let object = /* the handle of a non-entity object, for example a block record */;
let reactor = /* the handle of the object to be told, for example a Dictionary */;

document.add_object_reactor(object, reactor);
assert_eq!(document.object_reactors(object), &[reactor]);

// `add_object_reactor` adds a pair once: adding it again keeps one.
document.add_object_reactor(object, reactor);
assert_eq!(document.object_reactors(object).len(), 1);
```

`object_reactors(object)` returns the reactors of a non-entity object (a block
record, a dictionary, and so on) as a `&[Handle]`. It never fails: an object
with no reactors, or an unknown handle, gives an empty slice.

`add_object_reactor(object, reactor)` appends `reactor` to `object`'s list,
once. Calling it again with the same pair does nothing.

Reactors are **references**, not ownership. The target is owned by whoever owns
it; a reactor pair adds a second edge that the writers emit as read. A reactor
that names a record left out of the written file (see
[Checked handle reservation](handle-reservation.md)) survives on the reactor
map as a protected reference but not as a record.

## Extension dictionaries

`extension_dictionary_handle(owner)` returns the handle of `owner`'s extension
dictionary, or `None` when it has none. The walk keeps the record with the
lowest handle when several objects claim the same owner. A null-owner `owner`
gives `None`. An extension dictionary is only found for object types that can
carry one; a `Dictionary`'s owned child dictionaries are its entries, not its
extension dictionary, so this method does not return one for a `Dictionary`.

`xrecord(owner, key)` and `xrecord_mut(owner, key)` resolve a named XRecord in
that dictionary, and return `None` when there is no extension dictionary, no
entry for `key`, or an entry that is not an `XRecord`. The `XRecord` itself
carries `name`, `entries`, its own `reactors`, and its own
`xdictionary_handle`, so an XRecord can be extended in turn.

```rust
use acadrust::CadDocument;

let document = CadDocument::new();
let layer_handle = /* a handle to a layer */;
if let Some(record) = document.xrecord(layer_handle, "MY_APP_DATA") {
    // `record` is a borrowed `XRecord`.
    println!("{} values", record.entries.len());
}
```

Read `xrecord` for a shared borrow and `xrecord_mut` for an exclusive one.
`ensure_extension_dictionary(owner)` returns the owner's extension dictionary,
creating an owned one and attaching it when there is none, and
`ensure_xrecord(owner, key)` does the same for a named XRecord in it; both
return the handle.

The drawing's georeference is a GEODATA object that model space's extension
dictionary names under `ACAD_GEOGRAPHICDATA`; it is owned by that dictionary,
lists it as its only reactor and points back at model space as its host block.
`model_space_geodata()` reads it (skipping an entry whose object is gone) and
`set_model_space_geodata(geodata)` sets it with that linkage, creating the
extension dictionary when needed and keeping one entry under the key.
`GeoData::georeference` and `GeoCoordinateSystem` build a new one from an EPSG
code, name, unit and axes.

See [Reservation field manifest](handle-reservation-fields.md) for the field
slots of each struct that carries a reactor or extension-dictionary handle.
