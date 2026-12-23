//! Single records as a DWG file of the drawing would hold them.

use std::collections::HashMap;

use super::DwgWriter;
use crate::document::CadDocument;
use crate::entities::{EntityType, ExtendedEntityData, RawRecord};
use crate::error::Result;
use crate::io::dwg::dwg_stream_writers::DwgObjectWriter;
use crate::objects::ObjectType;
use crate::types::{DxfVersion, Handle};

impl DwgWriter {
    /// The records a DWG file of `document`, at its version, holds for the
    /// entities and objects in `handles`.
    ///
    /// Only the DWG bytes hold the content of a class this crate has no
    /// fields for, and those bytes also name the record's layer, owner and
    /// reactors as they are now. Put back as an unknown entity or object
    /// under the same class numbers and handles, they read as the original.
    ///
    /// A record that cannot be written at this version, or whose content is
    /// stored outside it, is not in the result.
    ///
    /// # Errors
    /// Returns an error if the document's version cannot be written as DWG.
    pub fn encode_records(
        document: &CadDocument,
        handles: impl IntoIterator<Item = Handle>,
    ) -> Result<HashMap<Handle, RawRecord>> {
        let mut writer = DwgObjectWriter::new(document)?;
        let mut records = HashMap::new();
        for handle in handles {
            let encoded = if let Some(entity) = document.get_entity(handle) {
                holds_entity(entity, document.version)
                    .then(|| writer.encode_record(handle, |writer| writer.write_entity(entity)))
            } else if let Some(object) = document.objects.get(&handle) {
                holds_object(object, document.version)
                    .then(|| writer.encode_record(handle, |writer| writer.write_object(object)))
            } else {
                None
            };
            if let Some((data, handle_bits)) = encoded.flatten() {
                let version = document.version;
                records.insert(handle, RawRecord { data, handle_bits, version });
            }
        }
        Ok(records)
    }
}

fn is_of(source: Option<DxfVersion>, version: DxfVersion) -> bool {
    source.is_none_or(|source| source == version)
}

fn holds_entity(entity: &EntityType, version: DxfVersion) -> bool {
    match entity {
        EntityType::Extended(entity) => match &entity.data {
            data if data.toolset_record().is_some() => data.toolset_record().is_some_and(|(_, data)| {
                is_of(data.dwg_source_version, version)
                    && DwgObjectWriter::validate_architecture_record(data, version).is_ok()
            }),
            ExtendedEntityData::Format(data) => {
                data.raw_dwg_data.is_some() && is_of(data.raw_dwg_version, version)
            }
            _ => true,
        },
        EntityType::Solid3D(_)
        | EntityType::Region(_)
        | EntityType::Body(_)
        | EntityType::Surface(_) => false,
        _ => true,
    }
}

fn holds_object(object: &ObjectType, version: DxfVersion) -> bool {
    match object.toolset_record() {
        Some((_, object)) => {
            is_of(object.raw_dwg_version, version)
                && DwgObjectWriter::validate_architecture_object(object, version).is_ok()
        }
        None => true,
    }
}
