//! The `AcDb:VBAProject` section (R2004+): the drawing's VBA project, whose
//! `VBA_PROJECT` object holds only the project's size.
//!
//! Layout (ODA specification, "Data section AcDb:VBAProject"): 8 zero bytes,
//! RL size, RL of unknown meaning, `size` bytes of compound file, RL 0.

use crate::compound_file::StructuredStoragePayload;
use crate::document::CadDocument;
use crate::objects::{ClassObjectData, ObjectType, VbaProject};
use crate::types::Handle;

/// Bytes before the project.
const HEADER: usize = 16;

/// The `VBA_PROJECT` object with the lowest handle: a drawing has one.
fn object_handle(document: &CadDocument) -> Option<Handle> {
    document
        .objects
        .iter()
        .filter(|(_, object)| {
            matches!(object, ObjectType::ClassObject(object)
                if matches!(object.data, ClassObjectData::VbaProject(_)))
        })
        .map(|(handle, _)| *handle)
        .min_by_key(Handle::value)
}

fn project_mut(document: &mut CadDocument) -> Option<&mut VbaProject> {
    let handle = object_handle(document)?;
    match document.objects.get_mut(&handle) {
        Some(ObjectType::ClassObject(object)) => match &mut object.data {
            ClassObjectData::VbaProject(project) => Some(project),
            _ => None,
        },
        _ => None,
    }
}

/// The section's bytes, `None` for a drawing without a project.
pub(crate) fn write(document: &CadDocument) -> Option<Vec<u8>> {
    let ObjectType::ClassObject(object) = document.objects.get(&object_handle(document)?)? else {
        return None;
    };
    let ClassObjectData::VbaProject(project) = &object.data else {
        return None;
    };
    let data = project.storage.encode();
    if data.is_empty() {
        return None;
    }
    let mut section = vec![0u8; 8];
    section.extend_from_slice(&(data.len() as u32).to_le_bytes());
    section.extend_from_slice(&0x19u32.to_le_bytes());
    section.extend_from_slice(&data);
    section.extend_from_slice(&[0; 4]);
    Some(section)
}

/// True if the object waits for the section's bytes (a record that carried
/// them inline already has them).
pub(crate) fn wanted(document: &mut CadDocument) -> bool {
    project_mut(document).is_some_and(|project| project.storage.encoded_len() == 0)
}

/// Hand the project in `section` to the drawing's `VBA_PROJECT` object.
pub(crate) fn read(document: &mut CadDocument, section: &[u8]) -> Result<(), String> {
    let size = section
        .get(8..12)
        .map(|bytes| u32::from_le_bytes(bytes.try_into().expect("four bytes")) as usize);
    let data = size
        .and_then(|size| section.get(HEADER..)?.get(..size))
        .ok_or_else(|| {
            format!(
                "AcDb:VBAProject: {} bytes do not hold the project of {} bytes they declare",
                section.len(),
                size.unwrap_or(0)
            )
        })?;
    if let Some(project) = project_mut(document) {
        project.storage = StructuredStoragePayload::decode(data);
    }
    Ok(())
}
