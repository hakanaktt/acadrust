# Making a DWG that holds a GEOMAPIMAGE

`tests/geomap_image_class.rs` checks the GEOMAPIMAGE class declaration against the values of one real CLASS
record. This page says how to produce a DWG with the entity in AutoCAD and how to check the class in the saved
file, so the declaration can be compared against your own drawing. No sample drawing is stored in this repository.

Every step is marked **verified** (I know it to be right, or the repository's tests rely on it) or
**unverified** (written from memory of the product, not checked against a running AutoCAD while writing this).
Where AutoCAD's exact menu or dialog wording matters I do not quote it, because I could not check it. Look the
command up in the AutoCAD help for your release.

## What produces the entity

The online map shown behind a drawing is the GEOMAPIMAGE object. It needs a geographic location in the drawing
first, and a network connection and an Autodesk account when the map is turned on.

1. Start a new drawing, or open one in a coordinate system you do not mind changing. (unverified: that a drawing
   without a coordinate system is accepted; setting a location may also set one.)
2. Set a geographic location with the `GEOGRAPHICLOCATION` command. It can take a location from a map search,
   from a point you pick, or from a KML/KMZ file. (unverified: the command name and these three sources, from
   memory of the product. The dialog and option names are not quoted on purpose.)
3. Turn the online map on with the `GEOMAP` command and pick one of its map types (aerial, road or a hybrid of
   the two). (unverified: the command name and its option set.) The map appears behind the drawing.
4. Save the drawing as a DWG: the `SAVEAS` command, then pick a DWG file type. (unverified: the command name
   and that the map survives the save; check it with the steps below rather than assuming.)

## Which release formats

- The crate's tests write and read the declaration in the AC1024, AC1027 and AC1032 formats (verified: those
  are the versions `tests/geomap_image_class.rs` loops over). They say nothing about AC1021 or older.
- Which AutoCAD release first writes a GEOMAPIMAGE, and which DWG file types it offers on save, I did not
  verify. Save in the newest format your release offers, then in an older one if you want to compare, and use
  the check below on each file.

## Checking the class in the saved file

Both checks only read the file you saved.

**With this crate (verified API, see the test file).** Read the DWG and look at its class table:

```rust
use acadrust::DwgReader;
use std::io::Cursor;

let bytes = std::fs::read("map.dwg")?;
let document = DwgReader::from_stream(Cursor::new(bytes)).read()?;
let class = document.classes.get_by_name("GEOMAPIMAGE");
println!("{class:#?}");
```

`None` means the file declares no GEOMAPIMAGE class, which is what a drawing without the map looks like.

**Through DXF (unverified for AutoCAD's own export).** Export the drawing as DXF with AutoCAD (`DXFOUT` or
`SAVEAS` with a DXF file type, unverified names) and open the file in a text editor. Find the `CLASSES`
section and the record whose group 1 value is `GEOMAPIMAGE`. The exported file's own wording is the thing
being compared, so copy the record as it appears.

## How it maps to what the tests expect

The test file takes its expected values from the one real DXF CLASS record I could find, in the
`houses_of_parliament_georeferenced.dxf` sample distributed with the ezdxf library. It is not copied here.
Its record reads:

| DXF group | Meaning | Value in that record | Field in this crate |
| --- | --- | --- | --- |
| 1 | DXF record name | `GEOMAPIMAGE` | key of `classes.get_by_name` |
| 2 | C++ class name | `AcDbGeoMap` | `cpp_class_name` |
| 3 | application name | `AcGeolocationObj` | `application_name` |
| 90 | proxy flags | `1` | `proxy_flags` |
| 280 | was a zombie | `0` | `was_zombie` |
| 281 | is an entity | `1` | `is_an_entity` |

(verified: the group meanings are the standard DXF CLASS group codes, and the assertions in the test file use
exactly these values.) If your own drawing's record differs from this table in any column, that is a finding:
please add it to the issue this page came from.

One difference is deliberate. This crate models the map as a class object and writes it as an object record, so a
DWG it writes with such an object declares the class as an object (entity flag off, item class id 499). A DWG
from AutoCAD that holds the map as an entity declares it as an entity, with item class id 498 in the DWG class
table (verified for what this crate reads back from a new drawing; unverified for a file saved by AutoCAD).
