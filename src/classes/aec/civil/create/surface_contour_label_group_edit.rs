//! The surface contour label group's restyle and erase, encoded from the
//! application's own stage pairs (the stages6b lane's contour leg,
//! 2026-12-17): `LN_ctr41_1_2` → `LN_ctr41_2_2` (the group's
//! `LabelGroup.StyleId` set to the major contour style) and
//! `LN_ctr41_2_2` → `LN_ctr41_3_2` (`Erase()` on the group).

use super::label_group_edit::{reencodes, same_record_bits};
use super::support::{hard_pointer, invalid, object, put_entity, soft_pointer, Body};
use crate::classes::ToolsetEntity;
use crate::classes::aec::civil::bits::Bits;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::objects::ProxyPayload;
use crate::types::{DxfVersion, Handle};
use crate::CadDocument;

const CLASS_DXF: &str = "AECC_SURFACE_CONTOUR_LABEL_GROUP";

/// The group's qualified form — the update's carriers (the common
/// fields, the decoded record, the reference list and the class texts),
/// as [`super::station_elevation_labels::qualify`] for the station
/// elevation label.
type ContourQualified = (
    crate::entities::EntityCommon,
    crate::classes::aec::civil::labels::LabelGroupRecord,
    Vec<(u64, u8)>,
    Vec<String>,
);

/// The surface contour label group as the create's form: the common
/// fields, the decoded record, the reference list and the class texts —
/// the update's carriers. All of it before anything is written
/// (all-or-nothing): the record must be one this crate reads and
/// re-encode bit for bit.
fn qualify(doc: &CadDocument, group: Handle) -> Result<ContourQualified, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
        return Err(invalid("the surface contour label group was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a surface contour label group"));
    };
    if a.dxf_name != CLASS_DXF {
        return Err(invalid("the record is not a surface contour label group"));
    }
    let Some((record, start, end)) = a.label_group_record_at() else {
        return Err(invalid("the group's record is not one this crate reads"));
    };
    let data = a.raw_dwg_data.clone().unwrap_or_default();
    if !reencodes(&data, &record, start, end) {
        return Err(invalid("the group's record does not re-encode bit for bit"));
    }
    Ok((x.common.clone(), record, a.typed_handles(), a.decode().strings))
}

/// Sets the drawing's surface contour label group's style (`group`,
/// `style`) — the application's `LabelGroup.StyleId` assignment. The
/// capture (`LN_ctr41_1_2` → `LN_ctr41_2_2`, md5s `e1c6b518…` /
/// `34d73ecd…`) shows what that leaves in the file: the group's record
/// body is untouched (the style is not class-body data) and the create's
/// null hard slot 3 — the group's own StyleId slot, between the surface
/// soft slot and the per-label hard slots — is filled with the style.
/// Every other reference stays verbatim, and the naming surface is not
/// written (its own save delta between those stages is save churn: the
/// same region already differs between the application's unchanged-copy
/// and create stages, with the reference list identical).
///
/// Refused, by name: a `group` that is not a surface contour label
/// group, a record that is not one this crate reads or does not
/// re-encode bit for bit, a `style` that is not a civil object this
/// crate reads, and a reference list that is not the create's base
/// form (surface soft at slot 2) or whose StyleId slot is not the
/// create's null hard reference — no captured stage restyles a group
/// that already names a style.
pub fn set_surface_contour_label_group_style(
    doc: &mut CadDocument,
    group: Handle,
    style: Handle,
) -> Result<(), DxfError> {
    if object(doc, style).is_none() {
        return Err(invalid("the group's style is not a civil object this crate reads"));
    }
    let (common, record, refs, strings) = qualify(doc, group)?;
    if refs.len() < 7 {
        return Err(invalid("the group's reference list is not the create's base form"));
    }
    if refs[2].1 != 4 {
        return Err(invalid("the group's surface slot is not the create's soft reference"));
    }
    if refs[3] != (0, 5) {
        return Err(invalid(
            "the group's style slot is not the create's null hard reference (the captured restyle fills that null; a group that already names a style is out of form)",
        ));
    }
    let mut new_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    new_refs[3] = hard_pointer(style.value());
    put_entity(doc, CLASS_DXF, common, |w| {
        crate::classes::aec::civil::labels::write_record(w, &record)
    }, Body { refs: new_refs, strings })?;
    Ok(())
}

/// Removes an existing surface contour label group (`group`) from the
/// drawing — the application's `Erase()` on such a group. The capture
/// (`LN_ctr41_2_2` → `LN_ctr41_3_2`, md5s `34d73ecd…` / `03e5afc2…`)
/// shows what that leaves in the file: the group's record disappears and
/// the naming surface's class-body reference to the group is removed —
/// the slot itself, not zeroed (the surface's reference list loses the
/// group soft slot; a band or section label group's deletion zeroes the
/// slot instead, and keeps it). The repaired record is computed before
/// the group is removed (all-or-nothing), and every naming entity
/// qualifies first: it must re-encode bit for bit with its references
/// unmutated.
///
/// Refused, by name: a `group` that is not a surface contour label
/// group, a record that is not one this crate reads or does not
/// re-encode bit for bit, a naming entity that is not a civil record or
/// does not re-encode bit for bit.
pub fn remove_surface_contour_label_group(doc: &mut CadDocument, group: Handle) -> Result<(), DxfError> {
    qualify(doc, group)?;
    struct Repair {
        owner: Handle,
        data: ToolsetEntity,
        raw: Vec<u8>,
        handle_bits: i64,
    }
    let namers: Vec<Handle> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) if x.common.handle != group => match &x.data {
                ExtendedEntityData::Civil(a) => a
                    .typed_handles()
                    .iter()
                    .any(|(h, _)| *h == group.value())
                    .then_some(x.common.handle),
                _ => None,
            },
            _ => None,
        })
        .collect();
    let mut repairs = Vec::new();
    if !namers.is_empty() {
        let mut writer = DwgObjectWriter::new(doc)?;
        for owner in namers {
            let Some(EntityType::Extended(x)) = doc.get_entity(owner) else {
                return Err(invalid("the group's naming entity was not found"));
            };
            let ExtendedEntityData::Civil(a) = &x.data else {
                return Err(invalid("the group's naming entity is not a civil record"));
            };
            let common = &x.common;
            let data = a.clone();
            let (raw0, _) = writer.encode_aec_entity_with_references(common, &data, |_| {})?;
            if !same_record_bits(&raw0, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
                return Err(invalid("the group's naming entity does not re-encode bit for bit"));
            }
            // The slot removal drops the removed reference with its
            // carried form, so every surviving reference keeps the form
            // the record's own bytes used. The payload rides along: the
            // group's presence lives in the namer's trailer marker (see
            // [`label_group_trailer_at`]), and removing the last naming
            // slot reverts it.
            let trailer_at = label_group_trailer_at(&data);
            let (raw, handle_bits) =
                writer.encode_aec_entity_with_reference_edits(common, &data, |refs, forms, payload| {
                    for i in (0..refs.len()).rev() {
                        if refs[i].handle == group {
                            refs.remove(i);
                            if forms.len() == refs.len() + 1 {
                                forms.remove(i);
                            }
                        }
                    }
                    if let Some(at) = trailer_at {
                        revert_trailer_marker(payload, at);
                    }
                })?;
            repairs.push(Repair { owner, data, raw, handle_bits });
        }
    }
    if doc.remove_entity(group).is_none() {
        return Err(invalid("the surface contour label group was not found"));
    }
    for repair in repairs {
        let Some(EntityType::Extended(x)) = doc.get_entity_mut(repair.owner) else {
            continue;
        };
        let ExtendedEntityData::Civil(a) = &mut x.data else {
            continue;
        };
        *a = repair.data;
        a.raw_dwg_data = Some(repair.raw);
        a.dwg_handle_bits = repair.handle_bits;
        a.dwg_source_version = Some(DxfVersion::AC1032);
    }
    Ok(())
}

/// Where the namer's post-definitions trailer marker's tag starts, as a
/// bit offset within the record's payload, or `None` when the record's
/// definitions cannot be walked to it. The offset is found with the
/// crate's own readers ([`crate::classes::aec::civil::tin::definitions_at`]
/// and the definitions read), which self-align: the tag sits after the
/// definitions, the marker's raw long header and its reactors long.
fn label_group_trailer_at(data: &ToolsetEntity) -> Option<usize> {
    let (stream, start, end) = data.main_stream()?;
    let at = crate::classes::aec::civil::tin::definitions_at(stream, start, end)?;
    let mut bits = Bits::new(stream, start, end);
    bits.pos = at;
    crate::classes::aec::civil::tin::read_definitions(&mut bits)?;
    bits.raw_long()?;
    bits.bit_long()?;
    Some(bits.pos - start)
}

/// Reverts the trailer marker's extended form to the plain one, in
/// place, at the record's own [`label_group_trailer_at`] offset. While
/// a contour label group names the surface the marker reads the
/// extended tag — 6 bits `010000` (16), a byte 18, an extra format
/// byte 5 — where the plain form reads 6 bits `100010` (34) and byte 5
/// with no format byte; proved on the LN_ctr41 stages, where the tag is
/// extended exactly while the group exists (the restyle save, which
/// edits only the group's style, keeps it). Removing the group's
/// naming slot reverts the tag, so the 8-bit format byte is spliced
/// out and every bit after it shifts by 8. A record whose bytes do not
/// carry the expected tag at the offset is left untouched.
fn revert_trailer_marker(payload: &mut ProxyPayload, tag_at: usize) -> bool {
    let bytes = payload.data();
    let bits: Vec<bool> = bytes
        .iter()
        .flat_map(|b| (0..8).rev().map(move |i| (b >> i) & 1 == 1))
        .collect();
    if bits.len() < tag_at + 22 {
        return false;
    }
    let value = |at: usize, n: usize| bits[at..at + n].iter().fold(0u8, |acc, &bit| (acc << 1) | bit as u8);
    if value(tag_at, 6) != 16 || value(tag_at + 6, 8) != 18 || value(tag_at + 14, 8) != 5 {
        return false;
    }
    let mut out = bits[..tag_at].to_vec();
    out.extend([true, false, false, false, true, false]); // 34
    out.extend([false, false, false, false, false, true, false, true]); // 5
    out.extend_from_slice(&bits[tag_at + 22..]);
    let packed: Vec<u8> = out
        .chunks(8)
        .map(|chunk| chunk.iter().enumerate().fold(0u8, |acc, (i, &bit)| acc | ((bit as u8) << (7 - i))))
        .collect();
    let bit_count = payload.bit_count.checked_sub(8).unwrap_or(payload.bit_count);
    *payload = ProxyPayload::from_bits(&packed, bit_count);
    true
}
