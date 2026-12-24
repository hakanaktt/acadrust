//! Records of the raster toolset.
//!
//! An embedded raster image (`AECIDBEMBEDDEDRASTERIMAGE`) stores the class
//! body of an IMAGE entity and then data of its own. A DWG read with the
//! `raster` feature gives it as a [`RasterImage`] whose
//! [`stored_class`](RasterImage::stored_class) names the class, and a DWG
//! save writes it back under that class. Its definition
//! (`AECIDBEMBEDDEDRASTERIMAGEDEF`) stores an IMAGEDEF body and then the
//! embedded image's name. The pixels live in an `AECIDBEMBEDDEDIMAGEDATA`
//! object, kept as stored; its text stream names the file the image was
//! embedded from and that file's format.

use super::toolset::{open_entity, open_object};
use super::{ToolsetEntity, ToolsetObject};
use crate::entities::{EntityCommon, ImageStoredClass, RasterImage};
use crate::io::dwg::dwg_stream_readers::object_reader::entities::read_raster_image;
use crate::io::dwg::dwg_stream_readers::object_reader::objects::read_image_definition;
use crate::io::dwg::DwgVersion;
use crate::objects::{ImageDefinition, ResolutionUnit};
use crate::types::DxfVersion;

/// DXF class name of an embedded raster image entity.
pub const EMBEDDED_IMAGE: &str = "AECIDBEMBEDDEDRASTERIMAGE";
/// DXF class name of an embedded raster image's definition.
pub const EMBEDDED_IMAGE_DEFINITION: &str = "AECIDBEMBEDDEDRASTERIMAGEDEF";
/// DXF class name of the object holding an embedded image's pixels.
pub const EMBEDDED_IMAGE_DATA: &str = "AECIDBEMBEDDEDIMAGEDATA";

/// An embedded raster image's definition: the IMAGEDEF fields and the name
/// the toolset gave the embedded copy.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EmbeddedImageDefinition {
    pub definition: ImageDefinition,
    pub name: String,
}

/// Where an embedded image came from: the file it was embedded from and
/// that file's format name.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct EmbeddedImageSource {
    pub path: String,
    pub format: String,
}

/// The image an embedded raster image record draws, under `common`. `None`
/// for another class, or a record that does not read or keeps strings or
/// references past its IMAGE body.
pub(crate) fn embedded_image(data: &ToolsetEntity, common: &EntityCommon) -> Option<RasterImage> {
    if data.dxf_name != EMBEDDED_IMAGE {
        return None;
    }
    let version = data.dwg_source_version.unwrap_or(DxfVersion::AC1032);
    let version = DwgVersion::from_dxf_version(version).ok()?;
    let mut reader = open_entity(data).ok()?;
    let mut handles = reader.clone();
    let body = read_raster_image(&mut reader, version);
    reader.check_error().ok()?;
    if reader.text_remaining_bits() > 0 || reader.handle_remaining_bits() >= 8 {
        return None;
    }
    let reference_forms = [
        handles.read_typed_handle_formed().2,
        handles.read_typed_handle_formed().2,
    ];
    let tail = (0..reader.main_remaining_bits()).map(|_| reader.read_bit()).collect();
    reader.check_error().ok()?;
    let mut image = body.into_image(common.clone());
    image.stored_class = Some(Box::new(ImageStoredClass {
        dxf_name: data.dxf_name.clone(),
        cpp_class_name: data.cpp_class_name.clone(),
        type_code: data.dwg_type_code,
        reference_forms,
        tail,
    }));
    Some(image)
}

impl ToolsetObject {
    /// The definition an embedded raster image points at. `None` for another
    /// class or a record whose body does not read.
    pub fn embedded_image_definition(&self) -> Option<EmbeddedImageDefinition> {
        if self.dxf_name != EMBEDDED_IMAGE_DEFINITION {
            return None;
        }
        let mut reader = open_object(self).ok()?;
        let body = read_image_definition(&mut reader);
        let name = reader.read_variable_text();
        reader.check_error().ok()?;
        let mut definition = ImageDefinition::new(body.file_name);
        definition.handle = self.handle;
        definition.owner = self.owner;
        definition.class_version = body.class_version;
        definition.is_loaded = body.is_loaded;
        definition.size_in_pixels = (body.size_in_pixels.x as u32, body.size_in_pixels.y as u32);
        definition.pixel_size = (body.pixel_size.x, body.pixel_size.y);
        definition.resolution_unit = ResolutionUnit::from_code(body.resolution_unit as i32);
        definition.reactors.clone_from(&self.reactors);
        Some(EmbeddedImageDefinition { definition, name })
    }

    /// The file an embedded image's pixels came from and its format. The two
    /// names are the whole text stream of the pixel object, which records
    /// from 2007 on keep apart from its data; `None` for older records and
    /// other classes.
    pub fn embedded_image_source(&self) -> Option<EmbeddedImageSource> {
        if self.dxf_name != EMBEDDED_IMAGE_DATA {
            return None;
        }
        let mut reader = open_object(self).ok()?;
        if reader.text_remaining_bits() == 0 {
            return None;
        }
        let path = reader.try_read_variable_text()?;
        let format = reader.try_read_variable_text()?;
        reader.check_error().ok()?;
        Some(EmbeddedImageSource { path, format })
    }
}
