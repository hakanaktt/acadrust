//! Which registered applications (APPID records) nothing in the drawing uses.

use super::CadDocument;
use crate::entities::EntityType;
use crate::objects::ObjectType;
use crate::types::Handle;
use crate::xdata::ExtendedData;
use std::collections::{BTreeMap, HashSet};

/// Applications the writers derive extended data for from modelled fields
/// (annotative styles, layer transparency and
/// description), so they stay registered whether or not a record names them.
const WRITER_APPS: [&str; 3] = [
    "AcadAnnotative",
    "AcCmTransparency",
    crate::tables::layer::LAYER_DESCRIPTION_APP,
];

impl CadDocument {
    /// The APPID records that no extended data in the drawing names: the
    /// entities (attributes and mesh vertices included), the verbatim DWG
    /// extended data of objects and table records, their DXF extended data,
    /// and the DXF groups kept verbatim for unsupported records; a record
    /// that owns objects is in use too. These can be removed without leaving
    /// a reference to a missing application or owner.
    pub fn unused_app_ids(&self) -> Vec<Handle> {
        let (mut handles, found) = self.app_usage();
        let mut names: HashSet<String> = found.into_keys().collect();

        names.insert("ACAD".to_owned());
        names.extend(WRITER_APPS.iter().map(|name| name.to_uppercase()));
        // A record that owns objects (its extension dictionary) stays, or
        // they would name a missing owner.
        handles.extend(self.xdic_by_handle.keys().map(|owner| owner.value()));
        handles.extend(
            self.objects
                .keys()
                .filter_map(|h| self.object_owner(*h))
                .map(|owner| owner.value()),
        );
        self.app_ids
            .iter()
            .filter(|app| {
                !handles.contains(&app.handle.value()) && !names.contains(&app.name.to_uppercase())
            })
            .map(|app| app.handle)
            .collect()
    }

    /// Calls `note` with the extended data of every entity, attributes and
    /// mesh vertices included: what the writers put on the entities they write.
    fn each_entity_xdata(&self, note: &mut impl FnMut(&ExtendedData)) {
        for entity in &self.entities {
            note(&entity.common().extended_data());
            match entity.as_ref() {
                EntityType::Insert(insert) => insert
                    .attributes
                    .iter()
                    .for_each(|a| note(&a.common.extended_data())),
                EntityType::PolyfaceMesh(mesh) => {
                    mesh.vertices
                        .iter()
                        .for_each(|v| note(&v.common.extended_data()));
                    mesh.faces
                        .iter()
                        .for_each(|f| note(&f.common.extended_data()));
                }
                EntityType::PolygonMesh(mesh) => mesh
                    .vertices
                    .iter()
                    .for_each(|v| note(&v.common.extended_data())),
                _ => {}
            }
        }
    }

    /// The extended data of compact DWG VERTEX and SEQEND records.
    fn each_subentity_xdata(&self, note: &mut impl FnMut(&ExtendedData)) {
        for (_, data) in self.entities().flat_map(super::subentity_records) {
            if let Some(data) = data {
                note(&data.extended_data);
            }
        }
    }

    /// The extended-data application handles and names (upper case, with
    /// the name as written) the drawing's data refers to.
    fn app_usage(&self) -> (HashSet<u64>, BTreeMap<String, String>) {
        let mut handles = HashSet::new();
        let mut names = BTreeMap::new();
        let mut note = |xdata: &ExtendedData| {
            handles.extend(xdata.raw_dwg_eed.iter().map(|(app, _)| *app));
            for record in xdata.records() {
                names
                    .entry(record.application_name.to_uppercase())
                    .or_insert_with(|| record.application_name.clone());
            }
        };
        self.each_entity_xdata(&mut note);
        self.each_subentity_xdata(&mut note);
        #[expect(clippy::iter_over_hash_type, reason = "fills a set")]
        for xdata in self.object_xdata.values() {
            note(xdata);
        }
        let mut raw_names = Vec::new();
        #[expect(clippy::iter_over_hash_type, reason = "fills a set")]
        for object in self.objects.values() {
            match object {
                ObjectType::Field(field) => note(&field.xdata),
                ObjectType::Unknown {
                    raw_dxf_codes: Some(codes),
                    ..
                } => raw_names.extend(codes.iter()),
                other => {
                    if let Some((_, record)) = other.toolset_record() {
                        raw_names.extend(record.raw_dxf_codes.iter().flatten());
                    }
                }
            }
        }
        for entity in &self.entities {
            match entity.as_ref() {
                EntityType::Unknown(unknown) => {
                    raw_names.extend(unknown.raw_dxf_codes.iter().flatten())
                }
                EntityType::Extended(extended) => {
                    if let Some((_, data)) = extended.data.toolset_record() {
                        raw_names.extend(data.raw_dxf_codes.iter().flatten());
                    }
                }
                _ => {}
            }
        }
        for (code, name) in raw_names {
            if *code == 1001 {
                names
                    .entry(name.to_uppercase())
                    .or_insert_with(|| name.clone());
            }
        }
        #[expect(clippy::iter_over_hash_type, reason = "fills a set")]
        for blocks in self.eed_by_handle.values() {
            handles.extend(blocks.iter().map(|(app, _)| *app));
        }
        (handles, names)
    }

    /// Only for a freshly initialized DWG import target.
    pub(crate) fn remove_default_writer_apps(&mut self) {
        for name in WRITER_APPS {
            self.app_ids.remove(name);
        }
    }

    /// Missing APPIDs needed by entity XDATA or generated table XDATA.
    pub(crate) fn unregistered_xdata_apps(&self) -> Vec<String> {
        // An object the writers leave out (an index cache)
        // must not get a record for its extended data.
        let mut names = BTreeMap::new();
        self.each_entity_xdata(&mut |xdata: &ExtendedData| {
            for record in xdata.records() {
                names
                    .entry(record.application_name.to_uppercase())
                    .or_insert_with(|| record.application_name.clone());
            }
        });
        // Both writers also generate XDATA from layer and style fields.
        // Include explicit records on these entries even for default values.
        let mut require = |handle, app: &str, generated| {
            if generated
                || self
                    .object_xdata
                    .get(&handle)
                    .is_some_and(|data| data.get_record(app).is_some())
            {
                names
                    .entry(app.to_uppercase())
                    .or_insert_with(|| app.to_owned());
            }
        };
        for layer in self.layers.iter() {
            require(
                layer.handle,
                "AcCmTransparency",
                !layer.transparency.is_opaque(),
            );
            require(
                layer.handle,
                crate::tables::layer::LAYER_DESCRIPTION_APP,
                !layer.description.is_empty(),
            );
        }
        for style in self.text_styles.iter() {
            require(style.handle, "AcadAnnotative", style.annotative);
        }
        for style in self.dim_styles.iter() {
            require(style.handle, "AcadAnnotative", style.annotative);
        }
        names
            .into_values()
            .filter(|name| !self.app_ids.contains(name))
            .collect()
    }

    /// Add an APPID record for each application name given (see
    /// [`Self::unregistered_xdata_apps`]).
    pub(crate) fn register_apps(&mut self, names: Vec<String>) {
        for name in names {
            let mut app = crate::tables::AppId::new(name);
            app.handle = self.allocate_handle();
            self.app_ids.add_missing(app);
        }
    }
}

#[cfg(test)]
mod tests {
    use crate::document::CadDocument;
    use crate::entities::{EntityType, Line};
    use crate::tables::{AppId, TableEntry};
    use crate::types::Handle;
    use crate::xdata::ExtendedDataRecord;

    #[test]
    fn only_unnamed_applications_are_unused() {
        let mut doc = CadDocument::new();
        for name in ["USED", "RAW", "IDLE"] {
            let mut app = AppId::new(name);
            app.set_handle(doc.allocate_handle());
            doc.app_ids.add(app).unwrap();
        }
        let raw = doc.app_ids.get("RAW").unwrap().handle;
        let mut line = Line::default();
        line.common
            .extras_mut()
            .extended_data
            .add_record(ExtendedDataRecord::new("used"));
        doc.add_entity(EntityType::Line(line)).unwrap();
        doc.eed_by_handle
            .insert(Handle::new(0x99), vec![(raw.value(), vec![])]);
        let idle = doc.app_ids.get("IDLE").unwrap().handle;
        assert_eq!(doc.unused_app_ids(), vec![idle]);
    }
}
