//! Records an older DWG version cannot hold, left out together with
//! everything they own.
//!
//! An R2000 write drops `ACAD_TABLESTYLE` (and, without the class,
//! `ACAD_MLEADERSTYLE`) with the styles in them, and a write before R2007
//! drops the `SUN` of a viewport, since only R2007 and later name a
//! viewport's sun. The records these own (a table style's extension
//! dictionary and the records in it, say) must go too: written, they would
//! name an owner the file does not hold.

use std::collections::HashSet;

use crate::document::CadDocument;
use crate::objects::{ClassObjectData, ObjectType};
use crate::types::{DxfVersion, Handle};

/// Removes every SUN object when `document.version` names no viewport's sun
/// (before R2007), and returns their handles.
pub(super) fn drop_suns(document: &mut CadDocument) -> Vec<Handle> {
    if document.version >= DxfVersion::AC1021 {
        return Vec::new();
    }
    let suns: Vec<Handle> = document
        .objects
        .iter()
        .filter(|(_, object)| {
            matches!(
                object,
                ObjectType::ClassObject(value) if matches!(value.data, ClassObjectData::Sun(_))
            )
        })
        .map(|(handle, _)| *handle)
        .collect();
    for handle in &suns {
        document.objects.remove(handle);
    }
    suns
}

/// Removes every object owned, directly or through other objects, by one of
/// `removed` (already gone from `document`).
pub(super) fn drop_owned(document: &mut CadDocument, removed: impl IntoIterator<Item = Handle>) {
    let mut gone: HashSet<Handle> = removed
        .into_iter()
        .filter(|handle| !handle.is_null())
        .collect();
    loop {
        let orphans: Vec<Handle> = document
            .objects
            .keys()
            .filter(|handle| {
                document
                    .object_owner(**handle)
                    .is_some_and(|owner| gone.contains(&owner))
            })
            .copied()
            .collect();
        if orphans.is_empty() {
            return;
        }
        for handle in orphans {
            document.objects.remove(&handle);
            gone.insert(handle);
        }
    }
}
