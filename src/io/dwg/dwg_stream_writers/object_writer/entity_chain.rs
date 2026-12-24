//! The links of an entity record written from its stored bytes, before R2004.
//!
//! Until R2004 the entities of a block are a chain: each record names the
//! entity before it and the one after it, and readers walk the block that
//! way. A record kept as its bytes (an entity of a class this crate does not
//! decode) stores the neighbours it had in the source file, so an entity
//! added or removed beside it was not on the chain.

use crate::io::dwg::dwg_stream_readers::bit_reader::DwgBitReader;
use crate::io::dwg::dwg_version::DwgVersion;
use crate::types::DxfVersion;

/// `raw` with its links set to `prev` and `next` (0 for none). `None` when
/// it has those already, or when its header does not read.
pub(super) fn relinked(
    raw: &[u8],
    version: DwgVersion,
    dxf_version: DxfVersion,
    prev: u64,
    next: u64,
) -> Option<Vec<u8>> {
    let mut data = DwgBitReader::new(raw.to_vec(), version, dxf_version);
    let mut handles = data.clone();
    data.read_object_type();
    let mut size = 0;
    if version.r2000_plus() {
        size = data.read_raw_long();
    }
    let own = data.read_handle();
    loop {
        let bytes = data.read_bit_short();
        if bytes <= 0 {
            break;
        }
        data.read_handle();
        data.advance(usize::try_from(bytes).ok()?);
    }
    if data.read_bit() {
        let graphics = data.read_raw_long();
        if graphics > 0 {
            data.advance(usize::try_from(graphics).ok()?);
        }
    }
    if version.r13_14_only() {
        size = data.read_raw_long();
    }
    let end = raw.len() as i64 * 8;
    if size <= 0 || size > end {
        return None;
    }
    handles.set_position_in_bits(size);
    // The owner, the reactors and the extension dictionary stand before the
    // links, and up to R14 the layer and the linetype.
    let mut before = usize::from(data.read_2bits() == 0) + 1;
    before += usize::try_from(data.read_bit_long()).ok()?;
    if version.r13_14_only() {
        before += 1 + usize::from(!data.read_bit());
    }
    let flag = data.position_in_bits();
    let implied = data.read_bit();
    if before as i64 * 8 > end - size || flag >= size {
        return None;
    }
    for _ in 0..before {
        handles.read_handle_relative(own);
    }
    let start = handles.position_in_bits();
    let stored = if implied {
        (own.wrapping_sub(1), own.wrapping_add(1))
    } else {
        (handles.read_handle_relative(own), handles.read_handle_relative(own))
    };
    let rest = handles.position_in_bits();
    data.check_error().ok()?;
    handles.check_error().ok()?;
    if stored == (prev, next) {
        return None;
    }

    let implied = prev == own.wrapping_sub(1) && next == own.wrapping_add(1) && prev != 0;
    let bit = |at: i64| raw[at as usize / 8] >> (7 - at % 8) & 1 == 1;
    let mut bits: Vec<bool> = (0..flag).map(bit).collect();
    bits.push(implied);
    bits.extend((flag + 1..start).map(bit));
    if !implied {
        for link in [prev, next] {
            // A soft pointer: the code, the byte count and the bytes.
            let value = link.to_be_bytes();
            let bytes = &value[link.leading_zeros() as usize / 8..];
            let form = 0x40 | bytes.len() as u8;
            for byte in std::iter::once(&form).chain(bytes) {
                bits.extend((0..8).rev().map(|shift| byte >> shift & 1 == 1));
            }
        }
    }
    bits.extend((rest..end).map(bit));
    Some(
        bits.chunks(8)
            .map(|byte| byte.iter().enumerate().fold(0, |sum, (at, bit)| sum | u8::from(*bit) << (7 - at)))
            .collect(),
    )
}
