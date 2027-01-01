//! The vertex ids of a polyline in a file before R2010.
//!
//! An LWPOLYLINE holds an id for each vertex from R2010 on, by which a
//! constraint names its edges. In an older file AutoCAD keeps them in the
//! `ACAD_XREC_ROUNDTRIP` record of the polyline's extension dictionary:
//! `102 VERTEXIDENTIFIER`, then groups 310 of at most 127 bytes with 32-bit
//! numbers, the count of the numbers (the ids and itself) and the ids.

use std::borrow::Cow;
use std::collections::HashMap;

use super::CadDocument;
use crate::entities::EntityType;
use crate::objects::{ObjectType, XRecordEntry, XRecordValue};
use crate::types::{DxfVersion, Handle};

const RECORD: &str = "ACAD_XREC_ROUNDTRIP";
const KEY: &str = "VERTEXIDENTIFIER";
const CHUNK: usize = 127;

fn is_key(entry: &XRecordEntry) -> bool {
    entry.code == 102 && entry.value.as_string() == Some(KEY)
}

/// The place of the key and its chunks among the entries.
fn section(entries: &[XRecordEntry]) -> Option<std::ops::Range<usize>> {
    let start = entries.iter().position(is_key)?;
    let chunks = entries[start + 1..]
        .iter()
        .take_while(|entry| matches!(entry.value, XRecordValue::Chunk(_)))
        .count();
    Some(start..start + 1 + chunks)
}

fn encode(ids: &[i32]) -> Vec<XRecordEntry> {
    let count = ids.len() as i32 + 1;
    let bytes: Vec<u8> = std::iter::once(&count)
        .chain(ids)
        .flat_map(|number| number.to_le_bytes())
        .collect();
    let chunks = bytes
        .chunks(CHUNK)
        .map(|chunk| XRecordEntry::new(310, XRecordValue::Chunk(chunk.to_vec())));
    std::iter::once(XRecordEntry::string(102, KEY))
        .chain(chunks)
        .collect()
}

impl CadDocument {
    /// The entries of the round-trip record of `polyline`; `owned` is
    /// [`Self::owned_dictionaries`], so that a drawing of many polylines is
    /// not walked for each.
    fn round_trip_entries(
        &self,
        polyline: Handle,
        owned: &HashMap<Handle, Handle>,
    ) -> Option<&[XRecordEntry]> {
        let dictionary = self.extension_dictionary_handle_in(polyline, owned)?;
        let Some(ObjectType::Dictionary(dictionary)) = self.objects.get(&dictionary) else {
            return None;
        };
        match self.objects.get(&dictionary.get(RECORD)?)? {
            ObjectType::XRecord(record) => Some(&record.entries),
            _ => None,
        }
    }

    /// The ids an older file keeps for the vertices of `polyline`.
    pub(super) fn stored_vertex_ids(
        &self,
        polyline: Handle,
        owned: &HashMap<Handle, Handle>,
    ) -> Option<Vec<i32>> {
        let entries = self.round_trip_entries(polyline, owned)?;
        let bytes: Vec<u8> = entries[section(entries)?]
            .iter()
            .filter_map(|entry| match &entry.value {
                XRecordValue::Chunk(bytes) => Some(bytes.as_slice()),
                _ => None,
            })
            .flatten()
            .copied()
            .collect();
        let mut numbers = bytes
            .as_chunks::<4>().0.iter()
            .map(|four| i32::from_le_bytes([four[0], four[1], four[2], four[3]]));
        let count = numbers.next()?;
        let ids: Vec<i32> = numbers.collect();
        (count as usize == ids.len() + 1).then_some(ids)
    }

    /// Takes the ids out of the record, and the record out of the extension
    /// dictionary when nothing else is in it.
    fn drop_stored_vertex_ids(&mut self, polyline: Handle) {
        let Some(record) = self.xrecord_mut(polyline, RECORD) else {
            return;
        };
        let Some(range) = section(&record.entries) else {
            return;
        };
        record.entries.drain(range);
        if !record.entries.is_empty() {
            return;
        }
        let handle = record.handle;
        if let Some(ObjectType::Dictionary(dictionary)) = self
            .extension_dictionary_handle(polyline)
            .and_then(|extension| self.objects.get_mut(&extension))
        {
            dictionary.remove(RECORD);
        }
        self.objects.remove(&handle);
        self.reactors_by_handle.remove(&handle);
    }
}

/// Puts the vertex ids where a file of the version holds them.
pub(crate) fn prepare_vertex_ids(document: &mut Cow<'_, CadDocument>, version: DxfVersion) {
    let older = version < DxfVersion::AC1024;
    let owned = document.owned_dictionaries();
    let changed: Vec<(Handle, Vec<i32>)> = document
        .entities()
        .filter_map(|entity| {
            let EntityType::LwPolyline(polyline) = entity else {
                return None;
            };
            let handle = polyline.common.handle;
            let mut ids: Vec<i32> = Vec::new();
            if older {
                if polyline.vertices.iter().all(|vertex| vertex.vertex_id == 0) {
                    return None; // a record it has stays
                }
                ids.extend(polyline.vertices.iter().map(|vertex| vertex.vertex_id));
            }
            let entries = document
                .round_trip_entries(handle, &owned)
                .unwrap_or_default();
            let stored = section(entries).map_or(&[][..], |range| &entries[range]);
            let same = if ids.is_empty() {
                stored.is_empty()
            } else {
                stored == encode(&ids)
            };
            (!same).then_some((handle, ids))
        })
        .collect();
    if changed.is_empty() {
        return;
    }
    let document = document.to_mut();
    for (polyline, ids) in changed {
        document.drop_stored_vertex_ids(polyline);
        if ids.is_empty() {
            continue;
        }
        document.ensure_xrecord(polyline, RECORD);
        if let Some(record) = document.xrecord_mut(polyline, RECORD) {
            record.entries.extend(encode(&ids));
            record.entries_complete = true;
        }
    }
}
