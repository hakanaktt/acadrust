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
//! embedded from and that file's format, and its data ends with the
//! picture as CCITT Group 4 coded rows
//! ([`CadDocument::embedded_image_picture`]).

use super::toolset::{open_entity, open_object};
use super::{ToolsetEntity, ToolsetObject};
use crate::entities::{EntityCommon, ImageStoredClass, RasterImage};
use crate::io::dwg::dwg_stream_readers::object_reader::entities::read_raster_image;
use crate::io::dwg::dwg_stream_readers::object_reader::objects::read_image_definition;
use crate::io::dwg::DwgVersion;
use crate::objects::{ImageDefinition, ResolutionUnit};
use crate::objects::ObjectType;
use crate::types::DxfVersion;
use crate::CadDocument;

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

/// Named-objects dictionary entry listing the embedded images' pixel
/// objects by the name their definitions give the embedded copy.
pub const EMBEDDED_IMAGE_DATA_DICTIONARY: &str = "AECI_EMBED_IMAGE_DATA_DICT";

/// A bilevel picture an embedded image stores: `height` rows of `width`
/// pixels coded as CCITT Group 4 (T.6), most significant bit first, a 0
/// pixel white.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct EmbeddedBilevelPicture {
    pub width: u32,
    pub height: u32,
    pub group4: Vec<u8>,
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
        online_map: None,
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

    /// The picture of a pixel object whose definition gives the image
    /// `size` pixels.
    ///
    /// The record's head before the picture's fields is not decoded. The
    /// fields are read where the known records hold them (after that head:
    /// RL -1, RL 1, RD 1, five more RD, 33 bits, then RL width, RL height,
    /// three more RL and the coded rows to the end of the data) and taken
    /// only when the fixed values hold and the width and height are the
    /// definition's. A record laid out otherwise gives `None`.
    pub fn embedded_image_picture(&self, size: (u32, u32)) -> Option<EmbeddedBilevelPicture> {
        const HEAD_BITS: i64 = 312;
        const GAP_BITS: i64 = 33;
        if self.dxf_name != EMBEDDED_IMAGE_DATA {
            return None;
        }
        let mut reader = open_object(self).ok()?;
        let start = reader.position_in_bits();
        if reader.main_remaining_bits() < HEAD_BITS + 64 * 7 + GAP_BITS + 32 * 5 {
            return None;
        }
        reader.set_position_in_bits(start + HEAD_BITS);
        if reader.read_raw_long() != -1 || reader.read_raw_long() != 1 {
            return None;
        }
        if reader.read_raw_double() != 1.0 {
            return None;
        }
        for _ in 0..5 {
            reader.read_raw_double();
        }
        reader.set_position_in_bits(reader.position_in_bits() + GAP_BITS);
        let width = u32::try_from(reader.read_raw_long()).ok()?;
        let height = u32::try_from(reader.read_raw_long()).ok()?;
        if (width, height) != size || width == 0 || height == 0 {
            return None;
        }
        for _ in 0..3 {
            reader.read_raw_long();
        }
        let left = reader.main_remaining_bits();
        if left <= 0 || left % 8 != 0 {
            return None;
        }
        let group4 = reader.read_bytes((left / 8) as usize);
        reader.check_error().ok()?;
        Some(EmbeddedBilevelPicture { width, height, group4 })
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

impl CadDocument {
    /// The picture an embedded raster image draws: its definition gives
    /// the embedded copy's name and size, and the named-objects dictionary's
    /// embedded-image list gives the pixel object under that name. `None`
    /// for any other image and when a link is missing or the pixel object
    /// does not read (see [`ToolsetObject::embedded_image_picture`]).
    pub fn embedded_image_picture(&self, image: &RasterImage) -> Option<EmbeddedBilevelPicture> {
        image.stored_class.as_ref()?;
        let ObjectType::Raster(definition) = self.objects.get(&image.definition_handle?)? else {
            return None;
        };
        let definition = definition.embedded_image_definition()?;
        let list = self
            .named_objects_dictionary()?
            .entries
            .iter()
            .find(|(name, _)| name == EMBEDDED_IMAGE_DATA_DICTIONARY)?
            .1;
        let ObjectType::Dictionary(list) = self.objects.get(&list)? else {
            return None;
        };
        let data = list.entries.iter().find(|(name, _)| *name == definition.name)?.1;
        let ObjectType::Raster(data) = self.objects.get(&data)? else {
            return None;
        };
        data.embedded_image_picture(definition.definition.size_in_pixels)
    }
}
