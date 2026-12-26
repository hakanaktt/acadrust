//! Optional DXF transport for LAYER's DWG-only external block pointer.
//! The NOD holds one XRECORD, with no APPID or changes to LAYER ownership.
//! V1 stores a count, checksum and only the exceptions to the usual alias
//! prefix. No name-based prediction is applied without verifying the entire
//! map. The checksum detects stale data, it does not authenticate the file.

use crate::error::{DxfError, Result};
use crate::objects::{ObjectType, XRecord, XRecordEntry as Entry};
use crate::tables::{BlockRecord, Layer};
use crate::{CadDocument, Handle};
use sha2::{Digest, Sha256};
use std::borrow::Cow;
use std::collections::HashMap;

const KEY: &str = "ACADRUST_XREF_LAYER_LINKS_V1";

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum ReadMode {
    Ignore,
    Restore,
    RecoverUnqualified,
}

fn external(block: &BlockRecord) -> bool {
    block.flags.is_xref || block.flags.is_xref_overlay
}

// The first component of a nested layer name is the host's alias, which
// can differ from the filename. A matching name is only a compression rule.
fn predicted(doc: &CadDocument, layer: &Layer) -> Handle {
    layer
        .name
        .split_once('|')
        .filter(|(alias, rest)| !alias.is_empty() && !rest.is_empty())
        .and_then(|(alias, _)| doc.block_records.get(alias))
        .filter(|block| external(block))
        .map_or(Handle::NULL, |block| block.handle)
}

fn invalid(reason: &str) -> DxfError {
    DxfError::InvalidFormat(format!("{KEY} {reason}"))
}

type Links = HashMap<Handle, Handle>;

// Hash in numeric layer handle order. Integers and UTF-8 byte lengths are
// little-endian u64. A null link has no block name.
fn checksum(doc: &CadDocument, links: &Links) -> Result<String> {
    fn add_name(hash: &mut Sha256, name: &str) {
        hash.update((name.len() as u64).to_le_bytes());
        hash.update(name.as_bytes());
    }
    let mut blocks = HashMap::new();
    for block in doc.block_records.iter() {
        if !block.handle.is_null() && blocks.insert(block.handle, block).is_some() {
            return Err(invalid("duplicate block handle"));
        }
    }
    let mut rows: Vec<_> = doc
        .layers
        .iter()
        .filter_map(|layer| links.get(&layer.handle).map(|target| (layer, target)))
        .collect();
    // A non-dependent row must not share a handle with a restored row.
    if rows.len() != links.len() {
        return Err(invalid("ambiguous layer handle"));
    }
    rows.sort_unstable_by_key(|(layer, _)| layer.handle);
    let mut hash = Sha256::new();
    hash.update(KEY.as_bytes());
    for (layer, target) in rows {
        hash.update(layer.handle.value().to_le_bytes());
        add_name(&mut hash, &layer.name);
        hash.update(target.value().to_le_bytes());
        if !target.is_null() {
            let block = blocks
                .get(target)
                .filter(|b| external(b))
                .ok_or_else(|| invalid("missing or non-XREF target"))?;
            add_name(&mut hash, &block.name);
        }
    }
    Ok(format!("{:x}", hash.finalize()))
}

fn add_row(links: &mut Links, layer: &Layer, target: Handle) -> Result<()> {
    if layer.handle.is_null() || links.insert(layer.handle, target).is_some() {
        return Err(invalid("duplicate or null dependent layer handle"));
    }
    Ok(())
}

pub(super) fn prepare(doc: &mut Cow<'_, CadDocument>) -> Result<()> {
    if doc
        .named_objects_dictionary()
        .is_some_and(|dict| dict.contains_key(KEY))
    {
        return Err(invalid("dictionary key already in use"));
    }
    let mut rows = Links::new();
    for layer in doc.layers.iter().filter(|l| l.flags.xref_dependent) {
        add_row(&mut rows, layer, layer.xref_block_record_handle)?;
    }
    if rows.is_empty() {
        return Ok(());
    }

    let count = i32::try_from(rows.len()).map_err(|_overflow| invalid("too many layers"))?;
    let mut record = XRecord::new();
    record.entries.push(Entry::string(1, KEY));
    record.entries.push(Entry::int32(90, count));
    record.entries.push(Entry::string(1, checksum(doc, &rows)?));
    for layer in doc.layers.iter().filter(|l| l.flags.xref_dependent) {
        let target = layer.xref_block_record_handle;
        if predicted(doc, layer) == target {
            continue;
        }
        // Soft pointers. A single 333 overrides a non-null prediction with NULL.
        if target.is_null() {
            record.entries.push(Entry::handle(333, layer.handle));
        } else {
            record.entries.push(Entry::handle(331, layer.handle));
            record.entries.push(Entry::handle(332, target));
        }
    }

    let doc = doc.to_mut();
    doc.synchronize_handle_allocator();
    record.owner = doc.ensure_named_objects_dictionary();
    record.handle = doc.allocate_handle();
    doc.named_objects_dictionary_mut()
        .ok_or_else(|| invalid("missing root dictionary"))?
        .add_entry(KEY, record.handle);
    doc.objects
        .insert(record.handle, ObjectType::XRecord(record));
    Ok(())
}

fn exceptions(entries: &[Entry]) -> Result<Links> {
    let mut overrides = HashMap::new();
    let mut entries = entries.iter();
    while let Some(entry) = entries.next() {
        let layer = entry
            .value
            .as_handle()
            .ok_or_else(|| invalid("expected layer pointer"))?;
        let target = match entry.code {
            333 => Handle::NULL,
            331 => entries
                .next()
                .filter(|b| b.code == 332)
                .and_then(|b| b.value.as_handle())
                .filter(|h| !h.is_null())
                .ok_or_else(|| invalid("missing external block pointer"))?,
            _ => return Err(invalid("unknown exception code")),
        };
        if overrides.insert(layer, target).is_some() {
            return Err(invalid("duplicate layer exception"));
        }
    }
    Ok(overrides)
}

pub(super) fn restore(doc: &mut CadDocument, mode: ReadMode) -> Result<()> {
    let Some(root) = doc.named_objects_dictionary() else {
        return Ok(());
    };
    let Some(handle) = root.get(KEY) else {
        return Ok(());
    };
    let Some(ObjectType::XRecord(record)) = doc.objects.get(&handle) else {
        return Err(invalid("expected XRECORD"));
    };
    if handle.is_null()
        || record.handle != handle
        || record.owner != root.handle
        || !record.entries_complete
        || root
            .entries
            .iter()
            .filter(|(k, h)| k.eq_ignore_ascii_case(KEY) || *h == handle)
            .count()
            != 1
    {
        return Err(invalid("invalid ownership or incomplete record"));
    }
    let [id, count, hash, tail @ ..] = record.entries.as_slice() else {
        return Err(invalid("missing header"));
    };
    if id.code != 1 || id.value.as_string() != Some(KEY) || count.code != 90 || hash.code != 1 {
        return Err(invalid("unrecognized header"));
    }
    let mut overrides = exceptions(tail)?;
    let mut rows = Links::new();
    for layer in doc.layers.iter() {
        let explicit = overrides.remove(&layer.handle);
        if !layer.flags.xref_dependent {
            if explicit.is_none() {
                continue;
            }
            if mode != ReadMode::RecoverUnqualified
                || layer.name.contains('|')
                || !layer.xref_block_record_handle.is_null()
                || explicit == Some(Handle::NULL)
            {
                return Err(invalid("dependency flag changed"));
            }
        }
        let target = explicit.unwrap_or_else(|| predicted(doc, layer));
        if !layer.xref_block_record_handle.is_null() && layer.xref_block_record_handle != target {
            return Err(invalid("existing layer pointer conflicts"));
        }
        add_row(&mut rows, layer, target)?;
    }
    if rows.is_empty()
        || !overrides.is_empty()
        || count.value.as_i32().and_then(|n| usize::try_from(n).ok()) != Some(rows.len())
    {
        return Err(invalid("dependent layers changed"));
    }
    if hash.value.as_string() != Some(checksum(doc, &rows)?.as_str()) {
        return Err(invalid("stale or conflicting layer links"));
    }

    // Only commit once all references and names have been checked. Consume
    // this transport record so a subsequent edit and save builds a fresh one.
    for layer in doc.layers.iter_mut() {
        if let Some(&target) = rows.get(&layer.handle) {
            layer.flags.xref_dependent = true;
            layer.xref_block_record_handle = target;
        }
    }
    if let Some(root) = doc.named_objects_dictionary_mut() {
        root.remove(KEY);
    }
    doc.objects.remove(&handle);
    Ok(())
}
