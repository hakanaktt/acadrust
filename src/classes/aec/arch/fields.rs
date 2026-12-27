//! Named numbers taken out of an Arch entity's class bytes and preview.

pub use crate::classes::toolset::{NumberRole, PreviewRecord, StoredNumber};
pub(crate) use crate::classes::toolset::decode_preview;
use super::metrics::{door_size, member_size, opening_size, stair_size, window_size};
use super::ToolsetEntity;

pub(crate) fn decode_numbers(data: &ToolsetEntity) -> Vec<StoredNumber> {
    let Some(raw) = data.raw_dwg_data.as_deref() else {
        return Vec::new();
    };
    let mut named = Vec::new();
    match data.arch_kind() {
        super::ArchKind::Door => {
            if let Some(size) = door_size(data) {
                named.push((size.width_bit, NumberRole::Width));
                named.push((size.height_bit, NumberRole::Height));
            }
        }
        super::ArchKind::Opening => {
            if let Some(size) = opening_size(data) {
                named.push((size.width_bit, NumberRole::Width));
                named.push((size.height_bit, NumberRole::Height));
            }
        }
        super::ArchKind::Window => {
            if let Some(size) = window_size(data) {
                named.push((size.width_bit, NumberRole::Width));
                named.push((size.height_bit, NumberRole::Height));
            }
        }
        super::ArchKind::Stair => {
            if let Some(size) = stair_size(data) {
                named.push((size.run_bit, NumberRole::Length));
                named.push((size.width_bit, NumberRole::Width));
                named.push((size.height_bit, NumberRole::Height));
            }
        }
        super::ArchKind::StructuralMember => {
            if let Some(size) = member_size(data) {
                named.push((size.length_bit, NumberRole::Length));
                named.push((size.breadth_bit, NumberRole::Section));
                named.push((size.depth_bit, NumberRole::Section));
            }
        }
        _ => {}
    }
    if data.arch_kind() == super::ArchKind::Wall && data.straight_wall_geometry().is_some() {
        if let Some(fields) = super::geometry::find_straight_wall_fields(data) {
            named.push((fields.start_x, NumberRole::ProfileX));
            named.push((fields.start_y, NumberRole::ProfileY));
            named.push((fields.width, NumberRole::Width));
            named.push((fields.length, NumberRole::Length));
            named.push((fields.height, NumberRole::Height));
        }
    }
    named
        .into_iter()
        .filter_map(|(bit, role)| {
            let value = super::geometry::read_encoded_double(raw, bit)?.0;
            Some(StoredNumber { bit, value, role })
        })
        .collect()
}
