//! AEC platform classes shared by Architecture, MEP, and Civil.
//!
//! [`ToolsetEntity`] and [`ToolsetObject`] keep each record as stored, with
//! the polylines and preview of its proxy graphics. This module provides the
//! shared AEC envelope decoder ([`DecodedAec`]), complete field reader/writer
//! ([`record`]), property sets ([`property_set`]) and the tags that show their
//! values ([`property_tag`]), multi-view blocks ([`mvblock`]), and anchor
//! lookup ([`entities_anchored_to`]).
//!
//! Vertical toolset extensions live in submodules behind their own features:
//! `arch` (`feature = "arch"`), `civil` (`feature = "civil"`) and `mep`
//! (`feature = "mep"`).
//!
//! The calling guide is
//! [src/classes/aec/API.md](https://github.com/hakanaktt/acadrust/blob/main/src/classes/aec/API.md).

#[cfg(feature = "arch")]
pub mod arch;
#[cfg(feature = "civil")]
pub mod civil;
pub(crate) mod decode;
mod host;
#[cfg(feature = "mep")]
pub mod mep;
pub mod mvblock;
pub mod property_set;
pub mod property_tag;
pub mod record;

pub use decode::{AecLocalBox, AecPlacement, DecodedAec};
pub use host::entities_anchored_to;
pub(crate) use host::is_aec_entity;
pub use mvblock::{
    add_mv_block_def, add_mv_block_ref, ClassBody, MvBlockDef, MvBlockRef, MvBlockView,
    MV_BLOCK_DEF_SCHEMA, MV_BLOCK_REF_SCHEMA,
};
pub use record::{
    add_native_entities, add_native_objects, convert_native_records, set_native_record, set_native_records, AecRecord,
    AecValue, NewObject,
};
pub use crate::classes::toolset::{
    decode_profiles, polyline_from_type6, NumberRole, PreviewRecord, StoredNumber, ToolsetEntity,
    ToolsetObject,
};

#[cfg(any(feature = "arch", feature = "civil"))]
pub(crate) fn write_bytes_at_bit(data: &mut [u8], bit_index: i64, bytes: &[u8]) -> bool {
    let Ok(bit_index) = usize::try_from(bit_index) else {
        return false;
    };
    if bit_index
        .checked_add(bytes.len().saturating_mul(8))
        .is_none_or(|end| end > data.len() * 8)
    {
        return false;
    }
    for (byte_index, byte) in bytes.iter().enumerate() {
        for bit in 0..8 {
            let at = bit_index + byte_index * 8 + bit;
            let mask = 1u8 << (7 - at % 8);
            if byte & (1 << (7 - bit)) != 0 {
                data[at / 8] |= mask
            } else {
                data[at / 8] &= !mask
            }
        }
    }
    true
}
