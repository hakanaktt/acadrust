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
side map so a record with no typed field keeps its reactors through a save. Two
methods read and update it:

```rust
use acadrust::{CadDocument, EntityType, Point};

let mut document = CadDocument::new();
let point = document.add_entity(EntityType::Point(Point::from_coords(0.0, 0.0, 0.0)))?;
let reactor = /* the handle of a non-entity object, for example a Dictionary */;

document.add_object_reactor(point, reactor);
assert_eq!(document.object_reactors(point), &[reactor]);

// `add_object_reactor` is idempotent: adding the same reactor twice keeps one.
document.add_object_reactor(point, reactor);
assert_eq!(document.object_reactors(point).len(), 1);
# Ok::<(), acadrust::Result<()>>(())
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
if let Some(record) = document.xrecord(layer_handle, "ACAD_XDICTIONARY_DATA") {
    // `record` is a borrowed `XRecord`.
    println!("{} values", record.entries.len());
}
```

Read `xrecord` for a shared borrow and `xrecord_mut` for an exclusive one. There
is no setter that creates an extension dictionary; create the `Dictionary`
object, set the owner's `xdictionary_handle`, and store the dictionary in the
document.

See [Reservation field manifest](handle-reservation-fields.md) for the field
slots of each struct that carries a reactor or extension-dictionary handle.
