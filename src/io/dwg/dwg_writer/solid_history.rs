//! Solid history kept the pre-R2007 way, written into a DWG of R2007 or
//! later the way those versions hold it.
//!
//! Before R2007 a 3DSOLID (REGION, BODY, SURFACE) names its history object
//! (an `AcDbShHistory` whose owner is the solid) from an
//! `ACAD_XREC_ROUNDTRIP` XRECORD in its extension dictionary:
//! `102 ACAD_SOLID_HIST`, then the history as a hard owner (`360`). From
//! R2007 the solid names its history itself, through its history handle, and
//! a file that keeps the record and a null handle has a history object whose
//! owner does not name it.

use std::borrow::Cow;

use crate::document::CadDocument;
use crate::entities::EntityType;
use crate::objects::ObjectType;
use crate::types::{DxfVersion, Handle};

/// The extension dictionary entry of a newer version's data kept in an
/// older file.
const ROUNDTRIP: &str = "ACAD_XREC_ROUNDTRIP";
/// The key the round-trip record gives a solid's history under
/// (`ACAD_SOLID_HIST`, `ACAD_SOLID_HIST1`, ...).
const SOLID_HISTORY: &str = "ACAD_SOLID_HIST";
/// A round-trip record's key group and its hard-owner reference group.
const KEY: i32 = 102;
const HARD_OWNER: i32 = 360;
/// The first version whose solids hold a history handle.
const HISTORY_HANDLE_FROM: DxfVersion = DxfVersion::AC1021;

/// Moves each solid's history from its round-trip record into its history
/// handle, dropping the record (and the extension dictionary, when that
/// leaves it empty).
pub(super) fn fold(document: &mut Cow<'_, CadDocument>) {
    if document.version < HISTORY_HANDLE_FROM {
        return;
    }
    let doc: &CadDocument = document.as_ref();
    let folds: Vec<Fold> = doc
        .entities()
        .filter_map(|entity| fold_of(doc, entity))
        .collect();
    if folds.is_empty() {
        return;
    }
    let document = document.to_mut();
    for fold in folds {
        match document.get_entity_mut(fold.entity) {
            Some(EntityType::Solid3D(e)) => e.history_handle = Some(fold.history),
            Some(EntityType::Region(e)) => e.history_handle = Some(fold.history),
            Some(EntityType::Body(e)) => e.history_handle = Some(fold.history),
            Some(EntityType::Surface(e)) => e.history_handle = Some(fold.history),
            _ => continue,
        }
        let mut now_empty = false;
        if let Some(ObjectType::Dictionary(entries)) = document.objects.get_mut(&fold.dictionary) {
            entries.entries.retain(|(name, handle)| {
                !(name.eq_ignore_ascii_case(ROUNDTRIP) && *handle == fold.record)
            });
            entries
                .hard_owner_entries
                .retain(|name| !name.eq_ignore_ascii_case(ROUNDTRIP));
            now_empty = entries.entries.is_empty();
        }
        document.objects.remove(&fold.record);
        if now_empty {
            document.objects.remove(&fold.dictionary);
            document.xdic_by_handle.remove(&fold.entity);
            if let Some(entity) = document.get_entity_mut(fold.entity) {
                entity.common_mut().extras_mut().xdictionary_handle = None;
            }
        }
    }
}

/// A solid whose history its round-trip record names: the solid, its
/// extension dictionary, the record and the history.
struct Fold {
    entity: Handle,
    dictionary: Handle,
    record: Handle,
    history: Handle,
}

fn fold_of(document: &CadDocument, entity: &EntityType) -> Option<Fold> {
    let current = match entity {
        EntityType::Solid3D(e) => e.history_handle,
        EntityType::Region(e) => e.history_handle,
        EntityType::Body(e) => e.history_handle,
        EntityType::Surface(e) => e.history_handle,
        _ => return None,
    };
    if current.is_some_and(|handle| !handle.is_null()) {
        return None;
    }
    let handle = entity.common().handle;
    let dictionary = entity
        .common()
        .xdictionary_handle()
        .or_else(|| document.extension_dictionary_handle(handle))?;
    let Some(ObjectType::Dictionary(entries)) = document.objects.get(&dictionary) else {
        return None;
    };
    let record = entries.get(ROUNDTRIP)?;
    let Some(ObjectType::XRecord(xrecord)) = document.objects.get(&record) else {
        return None;
    };
    // Only a record that holds the solid's history and nothing else.
    let mut keys = xrecord
        .entries
        .iter()
        .filter(|entry| entry.code == KEY)
        .filter_map(|entry| entry.value.as_string())
        .peekable();
    if keys.peek().is_none() || !keys.all(|key| key.starts_with(SOLID_HISTORY)) {
        return None;
    }
    let history = xrecord
        .entries
        .iter()
        .find(|entry| entry.code == HARD_OWNER)
        .and_then(|entry| entry.value.as_handle())?;
    let Some(ObjectType::DynamicBlock(object)) = document.objects.get(&history) else {
        return None;
    };
    (object.owner == handle).then_some(Fold {
        entity: handle,
        dictionary,
        record,
        history,
    })
}
