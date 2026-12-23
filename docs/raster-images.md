# Raster images

A raster image is three object records plus an entity: an `ImageDefinition`
(the file and its pixel geometry), an `ImageDefinitionReactor` per image that
uses it, and a single `RasterVariables` for the drawing, referenced by an
`EntityType::RasterImage`. The entity names its definition by
`definition_handle` and its reactor by `definition_reactor_handle`.

In a real drawing these records are reached through named dictionaries under
the drawing's root: `ACAD_IMAGE_DICT` holds one entry per definition (keyed by
the name the drawing gives it) and `ACAD_IMAGE_VARS` names the single
`RASTERVARIABLES` object. The reactor fields below are what a reader uses to
find them again; the crate does not rely on the dictionary keys being present.

## ImageDefinition

`ImageDefinition` (`ObjectType::ImageDefinition`) is a non-graphical object.

| field | DXF code | meaning |
|---|---|---|
| `handle` | 5 | object handle |
| `owner` | 330 | owner handle (its entry in `ACAD_IMAGE_DICT`) |
| `file_name` | 1 | path to the image file |
| `is_loaded` | 280 | whether the file is loaded |
| `size_in_pixels` | 10, 20 | image size in pixels (width, height) |
| `pixel_size` | 11, 21 | pixel size in drawing units |
| `resolution_unit` | 281 | `ResolutionUnit::None`, `Centimeters` (2) or `Inches` (5) |
| `class_version` | 90 | class version |
| `reactors` | 330 in `{ACAD_REACTORS` | owner dictionary, then one reactor per image |

`ResolutionUnit::from_code` and `to_code` map between the enum and the DXF
value; `has_units()` reports whether a unit was set. Build a definition with
`ImageDefinition::new(file_name)`, `with_dimensions`, or the
`set_size_pixels`, `set_pixel_size`, `set_resolution_dpi` and
`set_resolution_ppcm` setters.

## ImageDefinitionReactor

`ImageDefinitionReactor` (`ObjectType::ImageDefinitionReactor`) ties a
definition to one image entity.

| field | meaning |
|---|---|
| `handle` | object handle |
| `owner` | the image entity that owns it |
| `image_handle` | the image entity it refers to |

Create one with `ImageDefinitionReactor::new(image_handle)`. The reactor's
owner is the image entity; `image_handle` repeats it so the pair survives a
round trip.

## RasterVariables

`RasterVariables` (`ObjectType::RasterVariables`) holds the drawing-wide raster
settings. There is at most one.

| field | DXF code | meaning |
|---|---|---|
| `handle` | 5 | object handle |
| `owner` | 330 | owner handle (the named-objects dictionary) |
| `class_version` | 90 | class version |
| `display_image_frame` | 70 | 0 hidden, 1 plotted, 2 display only |
| `image_quality` | 71 | 0 draft, 1 high |
| `units` | 72 | 0 none, 1 mm, 2 cm, 3 m, 4 km, 5 in, 6 ft, 7 yd, 8 mi |

## Reactors and owner dictionaries

An `ImageDefinition`'s reactor list is its owner dictionary followed by the
`IMAGEDEF_REACTOR` of each image that uses it. A definition with no image
reactors reads as unreferenced even though its image still draws. The crate
fills a list a drawing did not carry: when `ImageDefinition::reactors` is
empty, `CadDocument::image_definition_reactors` derives it from the definition's
owner and its images, and the writers emit that list. `RasterVariables` lists
its owner dictionary as its only reactor, provided by
`CadDocument::raster_variables_reactors`.

## Reading and writing

Both formats write `IMAGEDEF`, `IMAGEDEF_REACTOR` and `RASTERVARIABLES` with
the fields above. In DXF the definition's reactors are written under
`{ACAD_REACTORS` before the owner handle (330); in DWG they are written with the
common non-entity data. `RASTERVARIABLES` is always written as a registered
class (DXF class number), and its reactor list is written from the helper above.

Round-trip a definition and its image:

```rust
use acadrust::entities::{EntityType, RasterImage};
use acadrust::objects::{ImageDefinition, ObjectType};
use acadrust::{CadDocument, DxfWriter, Vector3};

let mut doc = CadDocument::new();

let mut def = ImageDefinition::with_dimensions("photo.png", 1024, 768);
let def_handle = doc.allocate_handle();
def.handle = def_handle;
doc.objects.insert(def_handle, ObjectType::ImageDefinition(def));

let mut image = RasterImage::new("photo.png", Vector3::ZERO, 1024.0, 768.0);
image.definition_handle = Some(def_handle);
doc.add_entity(EntityType::RasterImage(image))?;

DxfWriter::new(&doc).write_to_file("out.dxf")?;
# Ok::<(), acadrust::DxfError>(())
```
