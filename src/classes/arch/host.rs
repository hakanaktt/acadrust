//! Objects anchored to another Arch entity.
//!
//! A door, window, opening, or window corner stores an
//! `AEC_ANCHOR_OPENINGBASE_TO_WALL` (or another anchor) whose associative
//! dependency points at the host wall. Arch deletes those anchored
//! entities when the wall is removed.

use crate::classes::Toolset;
use crate::entities::EntityType;
use crate::objects::{AssociativeData, ObjectType};
use crate::types::Handle;
use crate::CadDocument;

/// Arch entities whose anchor depends on `host`, lowest handle first.
pub fn entities_anchored_to(document: &CadDocument, host: Handle) -> Vec<Handle> {
    let mut anchored = Vec::new();
    #[expect(clippy::iter_over_hash_type, reason = "the result is sorted")]
    for object in document.objects.values() {
        let ObjectType::Associative(value) = object else {
            continue;
        };
        let Some(dependent_on) = dependency_target(&value.data) else {
            continue;
        };
        if dependent_on != host {
            continue;
        }
        let Some(entity) = owning_entity(document, value.owner) else {
            continue;
        };
        if entity == host || anchored.contains(&entity) || !is_architecture_entity(document, entity)
        {
            continue;
        }
        anchored.push(entity);
    }
    #[expect(clippy::iter_over_hash_type, reason = "the result is sorted")]
    for object in document.objects.values() {
        let Some((toolset, value)) = object.toolset_record() else {
            continue;
        };
        if !is_aec(toolset) || !value.dxf_name.contains("ANCHOR") || value.dxf_name.contains("DISP_REP") {
            continue;
        }
        if !anchor_points_at(value, host) {
            continue;
        }
        let Some(entity) = owning_entity(document, value.handle) else {
            continue;
        };
        if entity == host || anchored.contains(&entity) || !is_architecture_entity(document, entity)
        {
            continue;
        }
        anchored.push(entity);
    }
    anchored.sort_unstable();
    anchored
}

fn anchor_points_at(object: &crate::classes::ToolsetObject, host: Handle) -> bool {
    use crate::io::dwg::dwg_stream_readers::bit_reader::DwgBitReader;
    use crate::io::dwg::dwg_version::DwgVersion;
    use crate::io::dwg::DwgReferenceType;
    use crate::types::DxfVersion;
    let Some(raw) = object.raw_dwg_data.as_deref() else {
        return false;
    };
    if object.raw_dwg_handle_bits <= 8 {
        return false;
    }
    let total_bits = raw.len() as i64 * 8;
    let start = total_bits - object.raw_dwg_handle_bits;
    if start < 0 || start >= total_bits {
        return false;
    }
    let mut reader = DwgBitReader::from_shared(
        std::sync::Arc::<[u8]>::from(raw),
        DwgVersion::AC24,
        object.raw_dwg_version.unwrap_or(DxfVersion::AC1032),
    );
    reader.set_position_in_bits(start);
    let mut reference_type = DwgReferenceType::Undefined;
    for _ in 0..8 {
        if reader.position_in_bits() + 8 > total_bits {
            break;
        }
        let reference = reader.read_handle_reference(object.handle.value(), &mut reference_type);
        if reference == host.value() {
            return true;
        }
        if reference == 0 {
            break;
        }
    }
    false
}

fn dependency_target(data: &AssociativeData) -> Option<Handle> {
    match data {
        AssociativeData::Dependency(value) => Some(value.dependent_on),
        AssociativeData::GeomDependency(value) => Some(value.dependency.dependent_on),
        _ => None,
    }
}

fn owning_entity(document: &CadDocument, mut handle: Handle) -> Option<Handle> {
    for _ in 0..24 {
        if document.get_entity(handle).is_some() {
            return Some(handle);
        }
        let owner = document.object_owner(handle)?;
        if owner.is_null() || owner == handle {
            return None;
        }
        handle = owner;
    }
    None
}

/// The toolsets built on the AEC object platform, whose entities anchor to
/// one another.
fn is_aec(toolset: Toolset) -> bool {
    matches!(toolset, Toolset::Arch | Toolset::Mep | Toolset::Civil)
}

pub(crate) fn is_architecture_entity(document: &CadDocument, handle: Handle) -> bool {
    matches!(
        document.get_entity(handle),
        Some(EntityType::Extended(entity))
            if entity.data.toolset_record().is_some_and(|(toolset, _)| is_aec(toolset))
    )
}
