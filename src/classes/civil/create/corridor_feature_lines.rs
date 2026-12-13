//! The corridor feature line (`AECC_AUTO_CORRIDOR_FEATURE_LINE`): the
//! feature line a corridor's baseline generates, one per link code — the
//! record the application's corridor feature line labeling labels. The
//! line's geometry is the edge it names in its site container (an
//! `AECC_FEATURE_STYLE` holding the corridor's edge topology; read with
//! [`auto_corridor_feature_line_vertices`]) — the containers this record
//! refers to are written by the container work that follows this module.
//!
//! Record (capture 2026-12-13, `L2_corridor_labels_done.dwg` 0x238E and
//! 0x2392, both 864 bits and identical but for the name, code, container
//! and style):
//!
//! ```text
//! BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04, 6 bits 010101 (keyed),
//! 8 bits key count (2 — not a BL), the keys (0x04050045, 0x0F040096,
//! both without a value), BL 0, 121 zero bits, BL 0 (marker), BL edge id,
//! the carried tail (571 bits, identical in both records)
//! references: soft pointer 0, soft pointer 0, the container twice (hard),
//!   soft pointer 0, the feature line style (hard), the corridor (hard),
//!   hard pointer 0
//! texts: "AeccImpAutoCorridorFeatureLine", "", "", name, "", code
//! ```
//!
//! The keyed form and the edge id are the class's
//! [`site_feature_line_edge`](crate::classes::civil::ArchEntityData::site_feature_line_edge)
//! skeleton, shared with `AECC_AUTO_FEATURE_LINE` — there the keyed form
//! closes with a BL 0x17 and a 103-bit tail, here with the marker, the
//! edge and the carried tail.
//!
// ponytail: the 121-bit zero run and the carried tail are the same in
// every sample (the capture's two records); name the tail's fields once a
// drawing varies them.

use super::support::{bits, bl_byte, hard_pointer, invalid, put_entity, soft_pointer, Body};
use crate::classes::civil::alignment::KEYED;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::error::DxfError;
use crate::types::Handle;

/// The class ids the capture's records carry as their two keys.
const KEY_IDS: [i32; 2] = [0x0404_A405, 0x0F04_A406];

/// The parts of a corridor feature line's record that are carried, not
/// derived: the bits after the edge id — the same 571 bits in the
/// capture's two records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorridorFeatureLineCarry {
    tail: String,
}

impl CorridorFeatureLineCarry {
    /// The carried tail of the corridor feature line at `handle`.
    /// `None` when the record is not a corridor feature line.
    pub fn from_record(doc: &crate::CadDocument, handle: Handle) -> Option<Self> {
        Some(Self { tail: edge_and_tail(doc, handle)?.1 })
    }
}

/// The edge id and the carried tail of the corridor feature line at
/// `handle`, read past the record's mapped head. `None` when the record
/// is not a corridor feature line or its head does not decode.
fn edge_and_tail(doc: &crate::CadDocument, handle: Handle) -> Option<(i32, String)> {
    use crate::classes::civil::bits::Bits;
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else { return None };
    let ExtendedEntityData::Arch(a) = &x.data else { return None };
    if a.dxf_name != "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
        return None;
    }
    let (data, start, end) = a.main_stream()?;
    let mut b = Bits::new(data, start, end);
    for _ in 0..6 {
        b.bit_long()?;
    }
    (b.bits_value(6)? == KEYED).then_some(())?;
    for _ in 0..b.bits_value(8)? {
        crate::classes::civil::alignment::key(&mut b)?;
    }
    b.bit_long()?;
    b.skip(121)?;
    b.bit_long()?;
    let edge = b.bit_long()?;
    let mut tail = String::new();
    while b.remaining() > 0 {
        tail.push(if b.bits_value(1)? == 1 { '1' } else { '0' });
    }
    (b.pos == end).then_some((edge, tail))
}

/// Adds a corridor feature line of `corridor` named `name` with the link
/// code `code`: the record refers to its site `container` (the
/// `AECC_FEATURE_STYLE` holding the corridor's edge topology), its
/// feature line `style` (null for [`Handle::NULL`]) and the corridor
/// itself, and names `edge` in the container's topology as its geometry —
/// the edge `auto_corridor_feature_line_vertices` reads. `carry` is the
/// record's carried tail (see
/// [`CorridorFeatureLineCarry::from_record`]). The line goes on `layer`
/// (the drawing's default when `None`).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub fn add_corridor_feature_line(
    doc: &mut crate::CadDocument,
    corridor: Handle,
    name: &str,
    code: &str,
    container: Handle,
    style: Handle,
    edge: i32,
    carry: &CorridorFeatureLineCarry,
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("a corridor feature line needs a name"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        hard_pointer(container.value()),
        hard_pointer(container.value()),
        soft_pointer(0),
        hard_pointer(style.value()),
        hard_pointer(corridor.value()),
        hard_pointer(0),
    ];
    let strings = vec!["AeccImpAutoCorridorFeatureLine".to_string(), String::new(), String::new(), name.to_string(), String::new(), code.to_string()];
    put_entity(
        doc,
        "AECC_AUTO_CORRIDOR_FEATURE_LINE",
        common,
        |w: &mut DwgMergedWriter| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                w.write_bit_long(v);
            }
            bits(w, "010101");
            bits(w, "00000010");
            for id in KEY_IDS {
                w.write_bit_long(id);
            }
            bl_byte(w, 0);
            bits(w, &"0".repeat(121));
            w.write_bit_long(0);
            w.write_bit_long(edge);
            bits(w, &carry.tail);
        },
        Body { refs, strings },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::arch::decode::open_entity;

    /// A bit window over a record's merged raw buffer (see
    /// `general_segment_labels::tests::with_record`): `read` receives the
    /// class stream's start and end bit and the raw bytes.
    fn with_record<R>(doc: &crate::CadDocument, handle: Handle, read: impl FnOnce(usize, usize, &[u8]) -> R) -> R {
        let EntityType::Extended(x) = doc.get_entity(handle).unwrap() else {
            panic!("no entity at {handle:?}")
        };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!("not an arch entity") };
        let reader = open_entity(a).unwrap();
        let raw = a.raw_dwg_data.as_deref().unwrap();
        let start = usize::try_from(reader.position_in_bits()).unwrap();
        let end = start + usize::try_from(reader.main_remaining_bits()).unwrap();
        read(start, end, raw)
    }

    /// The record's class stream, as bits.
    fn class_stream(doc: &crate::CadDocument, handle: Handle) -> String {
        with_record(doc, handle, |start, end, raw| {
            (start..end).map(|i| if raw[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()
        })
    }

    /// The record the capture's corridor feature line labeling left
    /// behind rebuilds bit for bit from its fields and its carried tail.
    #[test]
    fn the_corridor_feature_line_rebuilds_bit_for_bit_from_its_fields() {
        let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let mut doc = crate::io::dwg::DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let mut lines = Vec::new();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Arch(a) = &x.data else { continue };
            if a.dxf_name == "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
                lines.push(x.common.handle);
            }
        }
        assert_eq!(lines.len(), 2, "the capture holds two corridor feature lines");
        for h in lines.clone() {
            let (layer, name, code, container, style, corridor, edge, carry) = {
                let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { unreachable!() };
                let ExtendedEntityData::Arch(a) = &x.data else { unreachable!() };
                let strings = a.decode().strings;
                let refs = a.typed_handles();
                (
                    x.common.layer.clone(),
                    strings[3].clone(),
                    strings[5].clone(),
                    Handle::new(refs[2].0),
                    Handle::new(refs[5].0),
                    Handle::new(refs[6].0),
                    a.auto_corridor_feature_line_edge().expect("the captured line names an edge"),
                    CorridorFeatureLineCarry::from_record(&doc, h).expect("the captured line carries a tail"),
                )
            };
            let written = add_corridor_feature_line(&mut doc, corridor, &name, &code, container, style, edge, &carry, Some(&layer))
                .expect("the corridor feature line writes");
            assert_ne!(written.value(), h.value(), "the rebuilt record is a new one");
            assert_eq!(class_stream(&doc, written), class_stream(&doc, h), "the rebuilt class body is the captured one, bit for bit");
        }
    }
}
