//! Civil records kept as proxies, made the records they stand for.
//!
//! A program that does not know the civil classes saves their records as
//! `ACAD_PROXY_OBJECT` and `ACAD_PROXY_ENTITY`, and a DXF has no other form
//! for them. A proxy holds the class body bit for bit: its fields, its string
//! stream and its references. The civil application takes it back when it
//! opens the drawing, and [`adopt_proxies`] does the same.

use super::support::{hard_pointer, invalid, soft_owner, soft_pointer, Ref};
use crate::classes::{toolset_of, Toolset, ToolsetEntity, ToolsetObject};
use crate::document::CadDocument;
use crate::entities::{EntityType, ExtendedEntity, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_writers::aux_header_writer::dwg_internal_version;
use crate::io::dwg::dwg_stream_writers::{object_writer::DwgObjectWriter, DwgMergedWriter};
use crate::objects::{ObjectType, ProxyObjectReference, ProxyPayload, ProxyReferenceKind};
use crate::types::{DxfVersion, Handle};

/// Turns every proxy of a civil class into the record it stands for and
/// returns how many there were.
///
/// Only a body in the form of the drawing's own version is a record of its
/// class here; a DWG save writes a proxy as that class for the same reason.
/// When one is in another form, or holds DXF groups, all stay proxies: a civil
/// tree is of one form. So does everything in a drawing before 2007, whose
/// records keep their texts between the fields.
pub fn adopt_proxies(doc: &mut CadDocument) -> Result<usize, DxfError> {
    if doc.version < DxfVersion::AC1021 {
        return Ok(0);
    }
    // Class number, DXF name and C++ name of the drawing's civil classes.
    let classes: Vec<(i16, String, String)> = doc
        .classes
        .iter()
        .filter(|c| toolset_of(&c.dxf_name, &c.cpp_class_name, &c.application_name) == Some(Toolset::Civil))
        .map(|c| (c.class_number, c.dxf_name.clone(), c.cpp_class_name.clone()))
        .collect();
    if classes.is_empty() {
        return Ok(0);
    }
    let class_of = |id: i32| classes.iter().find(|c| i32::from(c.0) == id);
    let filed = i32::from(dwg_internal_version(doc.version));
    let whole = |from_dxf: bool, groups: &[(i32, String)], release: i32| !from_dxf && groups.is_empty() && release == filed;

    let mut objects: Vec<Handle> = Vec::new();
    for (handle, object) in crate::document::in_key_order(&doc.objects) {
        if let ObjectType::ProxyObject(p) = object {
            if class_of(p.class_id).is_none() {
                continue;
            }
            if !whole(p.from_dxf, &p.dxf_data, p.dwg_version) {
                return Ok(0);
            }
            objects.push(*handle);
        }
    }
    let mut entities: Vec<Handle> = Vec::new();
    for entity in doc.entities() {
        let EntityType::Extended(x) = entity else { continue };
        let ExtendedEntityData::Proxy(p) = &x.data else { continue };
        if class_of(p.class_id).is_none() {
            continue;
        }
        if !whole(p.from_dxf, &p.dxf_data, p.dwg_version) {
            return Ok(0);
        }
        entities.push(x.common.handle);
    }
    if objects.is_empty() && entities.is_empty() {
        return Ok(0);
    }

    let mut made_objects: Vec<ToolsetObject> = Vec::with_capacity(objects.len());
    let mut made_entities: Vec<ExtendedEntity> = Vec::with_capacity(entities.len());
    let mut writer = DwgObjectWriter::new(doc)?;
    for handle in &objects {
        let Some(ObjectType::ProxyObject(p)) = doc.objects.get(handle) else { continue };
        let Some((number, dxf, cpp)) = class_of(p.class_id) else { continue };
        let (raw, handle_bits) = writer.encode_civil_object_with(*number, *handle, p.owner, &p.reactors, &p.xdictionary_handle, |w| {
            write_body(w, &p.payload, &p.text_payload, &p.object_ids);
        });
        let mut object = ToolsetObject::new(dxf.as_str(), *handle, p.owner);
        object.cpp_class_name.clone_from(cpp);
        object.reactors.clone_from(&p.reactors);
        object.xdictionary_handle = p.xdictionary_handle;
        object.raw_dwg_data = Some(raw);
        object.raw_dwg_handle_bits = handle_bits;
        object.raw_dwg_version = Some(doc.version);
        made_objects.push(object);
    }
    for handle in &entities {
        let Some(EntityType::Extended(x)) = doc.get_entity(*handle) else { continue };
        let ExtendedEntityData::Proxy(p) = &x.data else { continue };
        let Some((number, dxf, cpp)) = class_of(p.class_id) else { continue };
        let mut common = x.common.clone();
        // A DXF keeps the picture with the proxy, a DWG with the entity.
        if common.graphic_data.as_deref().is_none_or(<[u8]>::is_empty) && p.graphics.bit_count > 0 {
            common.graphic_data = Some(p.graphics.data());
        }
        let (raw, handle_bits) = writer.encode_aec_entity(*number, &common, |w| {
            write_body(w, &p.payload, &p.text_payload, &p.object_ids);
        });
        let mut data = ToolsetEntity::from_parts(dxf.as_str(), cpp.as_str(), common.graphic_data.as_deref());
        data.dwg_type_code = *number;
        data.dwg_handle_bits = handle_bits;
        data.dwg_source_version = Some(doc.version);
        data.raw_dwg_data = Some(raw);
        made_entities.push(ExtendedEntity { common, data: ExtendedEntityData::Civil(data) });
    }
    drop(writer);

    let adopted = made_objects.len() + made_entities.len();
    for object in made_objects {
        doc.objects.insert(object.handle, ObjectType::Civil(object));
    }
    for entity in made_entities {
        let slot = doc.get_entity_mut(entity.common.handle).ok_or_else(|| invalid("a civil proxy left the drawing"))?;
        *slot = EntityType::Extended(Box::new(entity));
    }
    // The classes are known again.
    for (_, dxf, _) in &classes {
        if let Some(class) = doc.classes.get_mut_by_name(dxf) {
            class.was_zombie = false;
        }
    }
    Ok(adopted)
}

/// A proxy's class body as the record's: fields, texts and references, each
/// as stored.
fn write_body(w: &mut DwgMergedWriter, fields: &ProxyPayload, texts: &ProxyPayload, references: &[ProxyObjectReference]) {
    let bit = |data: &[u8], at: usize| data[at / 8] & (0x80 >> (at % 8)) != 0;
    let data = fields.data();
    for at in 0..fields.bit_count as usize {
        w.write_bit(bit(&data, at));
    }
    let data = texts.data();
    for at in 0..texts.bit_count as usize {
        w.write_text_bit(bit(&data, at));
    }
    for r in references {
        let h = r.handle.value();
        let r = match r.kind {
            ProxyReferenceKind::SoftOwnership => soft_owner(h),
            ProxyReferenceKind::HardOwnership => Ref(DwgReferenceType::HardOwnership, h),
            ProxyReferenceKind::SoftPointer => soft_pointer(h),
            ProxyReferenceKind::HardPointer => hard_pointer(h),
            ProxyReferenceKind::Undefined => Ref(DwgReferenceType::Undefined, h),
        };
        w.write_handle(r.0, r.1);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::add_alignment;
    use crate::types::Vector2;
    use crate::{DwgReader, DwgWriter, DxfReader, DxfWriter};
    use std::io::Cursor;

    fn alignments(doc: &CadDocument) -> Vec<(String, Vec<crate::classes::aec::civil::AlignmentElement>)> {
        doc.entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_ALIGNMENT" => {
                        Some((a.decode().strings.get(3).cloned().unwrap_or_default(), a.alignment_elements()?))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// A DXF holds civil records as proxies. Once they are taken back, the
    /// alignment in it reads as before and another one can be added beside it.
    #[test]
    fn a_drawing_from_a_dxf_takes_its_civil_records_back() {
        for version in [DxfVersion::AC1021, DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
            let points = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0), Vector2::new(200.0, 50.0)];
            let mut doc = CadDocument::new();
            doc.version = version;
            add_alignment(&mut doc, "First", &points, None).unwrap();
            let before = alignments(&doc);
            assert_eq!(before.len(), 1);

            let dxf = DxfWriter::new(&doc).write_to_vec().unwrap();
            let mut doc = DxfReader::from_reader(Cursor::new(dxf)).unwrap().read().unwrap();
            assert_eq!(alignments(&doc).len(), 0, "{version:?}: a DXF has proxies");
            let adopted = adopt_proxies(&mut doc).unwrap();
            assert!(adopted > 2, "{version:?}: {adopted}");
            assert_eq!(adopt_proxies(&mut doc).unwrap(), 0);
            assert_eq!(alignments(&doc), before, "{version:?}");
            add_alignment(&mut doc, "Second", &points, None).unwrap();

            let dwg = DwgWriter::write_to_vec(&doc).unwrap();
            let doc = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
            let names: Vec<String> = alignments(&doc).into_iter().map(|a| a.0).collect();
            assert_eq!(names, ["First", "Second"], "{version:?}");
            assert!(!doc.objects.values().any(|o| matches!(o, ObjectType::ProxyObject(_))));
        }
    }

    /// A body in the form of another version is no record of this drawing.
    #[test]
    fn proxies_of_another_version_stay() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        add_alignment(&mut doc, "First", &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)], None).unwrap();
        let dxf = DxfWriter::new(&doc).write_to_vec().unwrap();
        let mut doc = DxfReader::from_reader(Cursor::new(dxf)).unwrap().read().unwrap();
        doc.version = DxfVersion::AC1024;
        let before = doc.objects.clone();
        assert_eq!(adopt_proxies(&mut doc).unwrap(), 0);
        assert!(doc.objects == before && alignments(&doc).is_empty());
    }

    /// Proxies of other programs stay as they are.
    #[test]
    fn other_proxies_are_left_alone() {
        let mut doc = CadDocument::new();
        let handle = doc.allocate_handle();
        let proxy = crate::objects::ProxyObject { handle, class_id: 499, dwg_version: 33, ..Default::default() };
        doc.objects.insert(handle, ObjectType::ProxyObject(Box::new(proxy.clone())));
        assert_eq!(adopt_proxies(&mut doc).unwrap(), 0);
        assert_eq!(doc.objects.get(&handle), Some(&ObjectType::ProxyObject(Box::new(proxy))));
    }
}
