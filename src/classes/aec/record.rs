//! Complete reading and writing of Arch and MEP class bodies, and adding new
//! ones. The reader and writer are [`crate::classes::record`].

use super::{ToolsetEntity, ToolsetObject};
use crate::classes::record::{encode, encoding, invalid, with_entity_body};
use crate::classes::{DxfClass, ProxyFlags, Toolset};
use crate::entities::{EntityCommon, EntityType, ExtendedEntity, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::objects::ObjectType;
use crate::types::{DxfVersion, Handle};
use crate::CadDocument;

#[cfg(feature = "arch")]
pub(in crate::classes) use crate::classes::record::{from_text, quoted};
pub use crate::classes::record::{
    convert_native_records, set_native_record, set_native_records, AecClassTag, AecField, AecRecord, AecValue,
    SchemaNumbers,
};

/// An object to add: the DXF name of its class, its owner and its class body.
pub struct NewObject {
    pub dxf_name: &'static str,
    /// The owner. The caller lists the object there: a dictionary is the only
    /// reactor of the objects it lists, other owners are none.
    pub owner: Handle,
    pub record: AecRecord,
}

const BASE_APPLICATION: &str = "AecBase80|Product Desc: Autodesk Architectural Desktop 2007 |Company: Autodesk,Inc. |WEB Address: www.autodesk.com";

const MEP_APPLICATION: &str =
    "Aecb{}80|Product Desc: AutoCAD® MEP 2008 |Company: Autodesk,Inc. |WEB Address: www.autodesk.com";

/// The name that a class of `toolset` gives for its application.
fn application(toolset: Option<Toolset>, cpp: &str) -> String {
    let name = match toolset {
        _ if cpp.starts_with("AecDbMass") => "AecBaseEx80",
        Some(Toolset::Arch) => "AecArchBase80",
        Some(Toolset::Mep) => {
            let has = |words: &[&str]| words.iter().any(|word| cpp.contains(word));
            let part = match () {
                _ if has(&["Schematic", "Plumbing"]) => "Plumbing",
                _ if has(&["Duct"]) => "Hvac",
                _ if has(&["Pipe"]) => "Pipe",
                _ if has(&["Conduit", "CableTray", "Elec", "Wire", "Device", "Panel"]) => "Elec",
                _ => return MEP_APPLICATION.replacen("{}", "BldSrv", 1),
            };
            return MEP_APPLICATION.replacen("{}", &format!("{part}Base"), 1);
        }
        _ => "AecBase80",
    };
    BASE_APPLICATION.replacen("AecBase80", name, 1)
}

/// The class number of an object class, registered as its own application
/// does when the drawing does not know the class yet.
fn register_base_class(document: &mut CadDocument, name: &str, cpp: &str, entity: bool) -> Result<i16, DxfError> {
    if !document.classes.contains(name) {
        let mut class = if entity { DxfClass::new_entity(name, cpp) } else { DxfClass::new(name, cpp) };
        let toolset = crate::classes::toolset_of(name, cpp, "");
        class.application_name = application(toolset, cpp);
        class.proxy_flags = ProxyFlags(if entity { 893 } else { 129 });
        class.dwg_version = 23;
        class.maintenance_version = 3;
        #[cfg(all(feature = "arch", feature = "mechanical"))]
        if toolset == Some(Toolset::Mechanical) {
            class.application_name = crate::classes::mechanical::application(cpp);
            class.proxy_flags = ProxyFlags(1024);
            class.dwg_version = 33;
            class.maintenance_version = 152;
        }
        #[cfg(all(feature = "arch", feature = "plant"))]
        if toolset == Some(Toolset::Plant) {
            let schematic = !cpp.starts_with("AcPpDb3d");
            class.application_name = crate::classes::plant::application(cpp).into();
            class.proxy_flags = ProxyFlags::NONE;
            (class.dwg_version, class.maintenance_version) = if schematic { (27, 2) } else { (29, 6) };
        }
        document.classes.add_or_update(class);
    }
    document
        .classes
        .get_by_name(name)
        .map(|class| class.class_number)
        .ok_or_else(|| invalid("AEC class was not registered"))
}

/// Adds objects of AEC classes and returns their handles: all of
/// them, or none when one does not follow the layout of its class.
///
/// For drawings from AC1024 on.
pub fn add_native_objects(document: &mut CadDocument, new: &[NewObject]) -> Result<Vec<Handle>, DxfError> {
    let handles: Vec<_> = new.iter().map(|_| document.allocate_handle()).collect();
    add_native_objects_as(document, &handles, new)?;
    Ok(handles)
}

/// [`add_native_objects`] with handles allocated before, for objects that
/// refer to each other.
pub(in crate::classes) fn add_native_objects_as(
    document: &mut CadDocument,
    handles: &[Handle],
    new: &[NewObject],
) -> Result<(), DxfError> {
    let version = document.version;
    if version < DxfVersion::AC1024 {
        return Err(invalid("an object of this class needs a drawing of version AC1024 or later"));
    }
    let mut places = Vec::with_capacity(new.len());
    for (object, handle) in new.iter().zip(handles) {
        places.push((register_base_class(document, object.dxf_name, &object.record.class_name, false)?, *handle));
    }
    let text = encoding(&document.header.code_page);
    // The writer indexes the whole drawing, so all objects share one.
    let mut writer = DwgObjectWriter::new(document)?;
    let mut added = Vec::with_capacity(new.len());
    for (NewObject { dxf_name, owner, record }, (type_code, handle)) in new.iter().zip(places) {
        let mut object = ToolsetObject::new(*dxf_name, handle, *owner);
        object.cpp_class_name = record.class_name.clone();
        let listed = |object: &NewObject, handle: &Handle| handle == owner && lists(&object.record.class_name);
        let lists_it = match document.objects.get(owner) {
            Some(ObjectType::Dictionary(_)) => true,
            Some(owner) => owner.toolset_record().is_some_and(|(_, owner)| lists(&owner.cpp_class_name)),
            None => new.iter().zip(handles).any(|(object, handle)| listed(object, handle)),
        };
        if lists_it {
            object.reactors.push(*owner);
        }
        let body = encode(record, version, text)?;
        let (raw, bits) = writer.new_aec_object(type_code, handle, *owner, &object.reactors, body);
        object.raw_dwg_data = Some(raw);
        object.raw_dwg_handle_bits = bits;
        object.raw_dwg_version = Some(version);
        if object.native_record()? != *record {
            return Err(invalid("the written record does not read back the same"));
        }
        added.push(object);
    }
    drop(writer);
    let wrapped = added.into_iter().map(|object| {
        let handle = object.handle;
        let app = document
            .classes
            .get_by_name(&object.dxf_name)
            .map(|c| c.application_name.as_str())
            .unwrap_or("");
        let toolset = crate::classes::toolset_of(&object.dxf_name, &object.cpp_class_name, app)
            .unwrap_or(Toolset::Aec);
        let wrapped = ObjectType::from_toolset(toolset, object).unwrap_or_else(ObjectType::Aec);
        (handle, wrapped)
    });
    document.objects.extend(wrapped);
    Ok(())
}

/// Whether objects of the class are dictionaries with more data.
fn lists(cpp: &str) -> bool {
    matches!(cpp, "AcmBom" | "AcmDataDictionary")
}

/// Adds entities of AEC classes, each with its DXF name and class body, and
/// returns their handles: all of them, or none when one does not follow the
/// layout of its class. One without a handle gets one; one without an owner
/// goes into model space.
///
/// For drawings from AC1024 on.
pub fn add_native_entities(
    document: &mut CadDocument,
    new: Vec<(&'static str, EntityCommon, AecRecord)>,
) -> Result<Vec<Handle>, DxfError> {
    let version = document.version;
    if version < DxfVersion::AC1024 {
        return Err(invalid("an entity of this class needs a drawing of version AC1024 or later"));
    }
    let mut placed = Vec::with_capacity(new.len());
    for (dxf_name, mut common, record) in new {
        let type_code = register_base_class(document, dxf_name, &record.class_name, true)?;
        if common.handle.is_null() {
            common.handle = document.allocate_handle();
        }
        if common.owner_handle.is_null() {
            common.owner_handle = document.header.model_space_block_handle;
        }
        placed.push((type_code, dxf_name, common, record));
    }
    let text = encoding(&document.header.code_page);
    let mut writer = DwgObjectWriter::new(document)?;
    let mut added = Vec::with_capacity(placed.len());
    for (type_code, dxf_name, common, record) in placed {
        let (raw, bits) = writer.new_aec_entity(type_code, &common, encode(&record, version, text)?);
        let mut data = ToolsetEntity::from_parts(dxf_name, record.class_name.clone(), None);
        data.dwg_type_code = type_code;
        data = with_entity_body(&data, version, raw, bits);
        if data.native_record()? != record {
            return Err(invalid("the written record does not read back the same"));
        }
        #[cfg(feature = "arch")]
        data.decode_fields();
        let toolset = crate::classes::toolset_of(dxf_name, &record.class_name, "").unwrap_or(Toolset::Aec);
        let data = ExtendedEntityData::from_toolset(toolset, data).unwrap_or_else(ExtendedEntityData::Aec);
        added.push(EntityType::Extended(Box::new(ExtendedEntity { common, data })));
    }
    drop(writer);
    added.into_iter().map(|entity| document.add_entity(entity)).collect()
}

#[cfg(all(test, feature = "arch"))]
mod tests {
    use super::*;
    use crate::types::Vector3;

    #[test]
    fn an_edited_wall_and_its_style_are_saved() {
        use crate::{DwgReader, DwgWriter};
        let mut document =
            super::super::arch::wall(Vector3::ZERO, Vector3::new(4000.0, 0.0, 0.0), 200.0, 3000.0, None).unwrap();
        let (handle, mut wall) = document
            .entities()
            .find_map(|entity| match entity {
                EntityType::Extended(entity) => {
                    let (_, data) = entity.data.toolset_record()?;
                    Some((entity.common.handle, data.native_record().unwrap()))
                }
                _ => None,
            })
            .unwrap();
        let body = wall.body_mut().unwrap();
        assert_eq!(body.real("width"), Some(200.0));
        assert_eq!(body.real("length"), Some(4000.0));
        let style = body.reference("style").unwrap();
        assert!(body.set("height", AecValue::Real(2750.5)));
        assert!(!body.set("height", AecValue::Long(1)));
        set_native_record(&mut document, handle, &wall).unwrap();

        let record = |document: &CadDocument| document.objects[&style].toolset_record().unwrap().1.native_record();
        let mut wall_style = record(&document).unwrap();
        assert!(wall_style.body_mut().unwrap().set("name", AecValue::Text("Partition".into())));
        set_native_record(&mut document, style, &wall_style).unwrap();

        let bytes = DwgWriter::write_to_vec(&document).unwrap();
        let saved = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        assert_eq!(record(&saved).unwrap(), wall_style);
        let Some(EntityType::Extended(entity)) = saved.get_entity(handle) else { panic!("the wall is gone") };
        assert_eq!(entity.data.toolset_record().unwrap().1.native_record().unwrap(), wall);
    }
}
