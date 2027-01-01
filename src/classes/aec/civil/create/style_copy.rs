//! A style duplicated under a new name in its own drawing (Civil 3D's
//! CopyAsSibling) and a style copied from another drawing with the styles
//! it uses (ExportTo with the Ignore rule), as Civil 3D 2026 writes them
//! (measured on its metric template, saved as 2018).
//!
//! A copy is the source record with a new key in the collection and the
//! copy's name; its settings, keys, components, texts and its created-by
//! and modified-by stay the source's. Civil 3D writes the settings keys of
//! a copy in another order; a key list is read by key, so the copy keeps
//! the source's order. Measured besides:
//!
//! - a profile style owns (hard ownership, key 0x12010131) an
//!   `AECC_VALIGNMENT_STYLE_EXTENSION`; the duplicate gets a copy of it
//!   with no owner, made and last changed by the user at the time of the
//!   copy;
//! - an assembly style refers (keys 0x10048001 to 0x10048005) to five
//!   marker styles named by GUID; the duplicate refers to copies of them,
//!   each under a new GUID;
//! - a copy into another drawing keeps the source's key when the
//!   collection has no child under it, and drops its reference template
//!   (the reference after its settings keys'); the layers, linetypes and
//!   styles it uses that the target has (by name) are the target's, as
//!   they are.

use super::support::*;
use crate::classes::aec::civil::alignment::KeyValue;
use crate::classes::aec::civil::bits::Bits;
use crate::classes::aec::civil::style::spans;
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::objects::ObjectType;
use crate::types::Handle;
use crate::CadDocument;
use std::collections::HashMap;

/// The style kinds [`duplicate_style`] copies: alignment, profile, profile
/// view, section view, profile view band set, code set, surface, corridor
/// and assembly styles.
const SIBLING_KINDS: [&str; 9] = [
    "AECC_ALIGNMENT_STYLE",
    "AECC_PROFILE_STYLE",
    "AECC_PROFILE_VIEW_STYLE",
    "AECC_SECTION_VIEW_STYLE",
    "AECC_PROFILE_VIEW_BAND_STYLE_SET",
    "AECC_ROADWAY_STYLE_SET",
    "AECC_SURFACE_STYLE",
    "AECC_CORRIDOR_STYLE",
    "AECC_ASSEMBLY_STYLE",
];

/// A band style's keys whose label style its duplicate keeps (measured: a
/// sectional data band lists its incremental label style under 0x1001B660
/// and 0x1001700A; the copy's first key gets the copy, the second keeps
/// the source's).
const BAND_KEPT_KEYS: u32 = 0x1001_7000;

/// The assembly style's keys of its own marker styles.
const ASSEMBLY_MARKERS: std::ops::RangeInclusive<u32> = 0x1004_8001..=0x1004_8005;

fn text_id(id: u32) -> bool {
    id & 0x8000_0000 != 0
}

/// A style record as written: its fields after the version word, its key
/// in the collection, references and texts.
struct Record {
    dxf: String,
    owner: Handle,
    reactors: Vec<Handle>,
    bits: Vec<bool>,
    /// The bits of the record's opening key (BL).
    id_len: usize,
    id: u32,
    refs: Vec<Ref>,
    strings: Vec<String>,
}

fn record(doc: &CadDocument, h: Handle) -> Option<Record> {
    let o = object(doc, h)?;
    let (data, start, end) = fields_of(o)?;
    let mut b = Bits::new(data, start, end);
    let id = b.bit_long()? as u32;
    Some(Record {
        dxf: o.dxf_name.clone(),
        owner: o.owner,
        reactors: o.reactors.clone(),
        bits: (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect(),
        id_len: b.pos - start,
        id,
        refs: refs_of(o)?,
        strings: o.decode().strings,
    })
}

fn write_record(doc: &mut CadDocument, handle: Handle, r: &Record, owner: Handle, id: u32, refs: Vec<Ref>, strings: Vec<String>) -> Result<(), DxfError> {
    put_object(doc, &r.dxf, handle, owner, r.reactors.clone(), |w| {
        w.write_bit_long(id as i32);
        r.bits[r.id_len..].iter().for_each(|b| w.write_bit(*b));
    }, Body { refs, strings })
}

/// Settings keys, each with the index of its reference when it takes one.
type Keys = Vec<(u32, Option<usize>)>;

/// A style's settings keys and the index of its reference template;
/// `None` for a record that is not a style read here, or one whose header
/// lists child keys (no capture copies one).
fn style_keys(doc: &CadDocument, h: Handle) -> Option<(Keys, usize)> {
    let (data, start, end) = object(doc, h)?.main_stream()?;
    let s = spans(data, start, end)?;
    (s.header == 0).then_some(())?;
    let mut at = 0;
    let keys = s
        .keys
        .iter()
        .map(|k| {
            let r = KeyValue::has_reference(k.0).then(|| {
                at += 1;
                at - 1
            });
            (k.0, r)
        })
        .collect();
    Some((keys, s.refs - 1))
}

/// The texts of a copy named `name`: a record under a text id opens its
/// texts with its name, one under a number has none.
fn named(r: &Record, name: &str) -> Vec<String> {
    let mut strings = r.strings.clone();
    if text_id(r.id) && !strings.is_empty() {
        strings[0] = name.to_string();
    } else {
        strings.insert(0, name.to_string());
    }
    strings
}

/// A key for a new child of `collection`: `keep` when the collection has
/// no child under it, else the next text id of the range of `range` (the
/// 0x8000xxxx range when that is not a text id).
fn free_id(doc: &CadDocument, collection: Handle, keep: Option<u32>, range: u32) -> Result<u32, DxfError> {
    let node = read_node(doc, collection).ok_or_else(|| invalid("style collection cannot be read"))?;
    let used = |id: u32| node.children.iter().any(|c| c.0 as u32 == id);
    if let Some(id) = keep.filter(|id| !used(*id)) {
        return Ok(id);
    }
    let range = if text_id(range) { range & 0xFFFF_0000 } else { 0x8000_0000 };
    Ok(node.children.iter().map(|c| c.0 as u32).filter(|k| k & 0xFFFF_0000 == range).max().unwrap_or(range) + 1)
}

/// The child of `collection` named `name` (a text id's name, any case),
/// or under the number `id` (a style named by the application's own
/// texts).
fn child_named(doc: &CadDocument, collection: Handle, id: u32, name: &str) -> Option<u64> {
    let node = read_node(doc, collection)?;
    if !text_id(id) {
        return node.children.iter().find(|c| c.0 as u32 == id).map(|c| c.1);
    }
    node.children.iter().filter(|c| text_id(c.0 as u32)).zip(&node.names).find(|(_, n)| n.eq_ignore_ascii_case(name)).map(|(c, _)| c.1)
}

/// The name a collection keeps for its child `style` (empty for a child
/// under a number) and the child's key.
fn name_in(doc: &CadDocument, collection: Handle, style: Handle) -> Option<(String, u32)> {
    let node = read_node(doc, collection)?;
    let mut names = node.names.iter();
    for c in &node.children {
        let name = if text_id(c.0 as u32) { names.next().cloned() } else { None };
        if c.1 == style.value() {
            return Some((name.unwrap_or_default(), c.0 as u32));
        }
    }
    None
}

/// A GUID (version 4) for a style Civil 3D names by one.
fn new_guid() -> String {
    use std::hash::{BuildHasher, Hasher};
    // Each RandomState is seeded apart, so the two halves are random bits.
    let half = || std::collections::hash_map::RandomState::new().build_hasher().finish();
    let (a, b) = (half(), half());
    let b = (b & 0x3FFF_FFFF_FFFF_FFFF) | 0x8000_0000_0000_0000;
    format!("{:08x}-{:04x}-4{:03x}-{:04x}-{:012x}", a >> 32, (a >> 16) & 0xFFFF, a & 0xFFF, b >> 48, b & 0xFFFF_FFFF_FFFF)
}

/// Adds a duplicate of `style` named `name` to its collection, as Civil
/// 3D's CopyAsSibling writes it (see the module notes): alignment,
/// profile, profile view, section view, profile view band set, code set,
/// surface, corridor and assembly styles. Records the copy owns are
/// stamped with `user` at `now` (UTC seconds since 1970).
///
/// Refused for any other kind, an empty name or one the collection has.
/// A profile view band style's duplicate uses copies of its label styles
/// (and their components), each under a new GUID, listed with their text
/// components in the root settings node.
pub fn duplicate_style(doc: &mut CadDocument, style: Handle, name: &str, user: &str, now: f64) -> Result<Handle, DxfError> {
    let r = record(doc, style).ok_or_else(|| invalid("not a style record this crate reads"))?;
    let band = r.dxf.starts_with("AECC_PROFILE_VIEW_") && r.dxf.ends_with("_BAND_STYLE");
    if !band && !SIBLING_KINDS.contains(&r.dxf.as_str()) {
        return Err(invalid("not a style kind this crate duplicates"));
    }
    if name.trim().is_empty() {
        return Err(invalid("a style needs a name"));
    }
    let collection = r.owner;
    name_in(doc, collection, style).ok_or_else(|| invalid("the style is not listed in its collection"))?;
    if super::site::collection_styles(doc, collection).iter().any(|s| s.0.eq_ignore_ascii_case(name)) {
        return Err(invalid("a style of that name exists"));
    }
    let (keys, _) = style_keys(doc, style).ok_or_else(|| invalid("style record cannot be read"))?;
    // What the copy owns: records it holds by hard ownership, and an
    // assembly style's marker styles. Read all before writing anything.
    let mut owned = Vec::new();
    let mut markers = Vec::new();
    let mut labels = Vec::new();
    for (key, at) in &keys {
        let Some(at) = at else { continue };
        let target = r.refs.get(*at).ok_or_else(|| invalid("style references cannot be read"))?;
        if target.1 == 0 {
            continue;
        }
        if target.0 == DwgReferenceType::HardOwnership {
            let o = record(doc, Handle::new(target.1)).filter(|o| o.dxf == "AECC_VALIGNMENT_STYLE_EXTENSION").ok_or_else(|| invalid("the style owns a record of a kind no capture copies"))?;
            let times = super::site::style_times(object(doc, Handle::new(target.1)).ok_or_else(|| invalid("owned record lost"))?);
            if o.strings.len() < 3 || times.len() != 2 {
                return Err(invalid("owned record cannot be read"));
            }
            owned.push((*at, o, times));
        } else if r.dxf == "AECC_ASSEMBLY_STYLE" && ASSEMBLY_MARKERS.contains(key) {
            let m = record(doc, Handle::new(target.1)).filter(|m| m.dxf == "AECC_ROADWAYMARKER_STYLE").ok_or_else(|| invalid("an assembly style's marker is not a marker style"))?;
            name_in(doc, m.owner, Handle::new(target.1)).ok_or_else(|| invalid("an assembly style's marker is not listed in its collection"))?;
            markers.push((*at, m));
        } else if band && key & 0xFFFF_F000 != BAND_KEPT_KEYS && object(doc, Handle::new(target.1)).is_some_and(|o| o.dxf_name == "AECC_LABEL_COLLECTOR_STYLE") {
            labels.push((*at, Handle::new(target.1)));
        }
    }
    // Checked before anything is written.
    if !labels.is_empty() {
        root_list(doc)?;
    }
    let mut refs = r.refs.clone();
    for (at, mut o, times) in owned {
        // Measured: the copy has no owner, is made and last changed by the
        // user (its second and third texts), both times the copy's.
        for k in times {
            super::site::set_time(&mut o.bits, k, now);
        }
        o.strings[1] = user.to_string();
        o.strings[2] = user.to_string();
        let h = doc.allocate_handle();
        let (id, strings, own_refs) = (o.id, o.strings.clone(), o.refs.clone());
        write_record(doc, h, &o, Handle::new(0), id, own_refs, strings)?;
        refs[at].1 = h.value();
    }
    let handle = doc.allocate_handle();
    for (at, m) in markers {
        let guid = new_guid();
        let id = free_id(doc, m.owner, None, m.id)?;
        let h = doc.allocate_handle();
        write_record(doc, h, &m, m.owner, id, m.refs.clone(), named(&m, &guid))?;
        add_node_child(doc, m.owner, id as i32, h, &guid)?;
        refs[at].1 = h.value();
    }
    // A band style's copy uses copies of its label styles, each named by
    // a new GUID in the label style's own collection, and the root
    // settings list each of them and their text components.
    let mut listed = Vec::new();
    for (at, label) in labels {
        let h = super::label_style::copy_label_style(doc, label, &new_guid(), true, |_| {})?;
        listed.push(h.value());
        let components = object(doc, h).map(|o| o.label_style_components()).unwrap_or_default();
        for c in components {
            stamp(doc, Handle::new(c), user, now)?;
            if object(doc, Handle::new(c)).is_some_and(|o| o.dxf_name == "AECC_LABEL_TEXT_STYLE") {
                listed.push(c);
            }
        }
        refs[at].1 = h.value();
    }
    let id = free_id(doc, collection, None, r.id)?;
    write_record(doc, handle, &r, collection, id, refs, named(&r, name))?;
    add_node_child(doc, collection, id as i32, handle, name)?;
    if !listed.is_empty() {
        list_in_root(doc, &listed)?;
    }
    Ok(handle)
}

/// Marks a copied label style component made and last changed by `user`
/// at `now` (measured: Civil 3D stamps each component of a band style
/// duplicate's label styles, the label styles keep the source's).
fn stamp(doc: &mut CadDocument, h: Handle, user: &str, now: f64) -> Result<(), DxfError> {
    let bad = || invalid("a label style component cannot be read");
    let mut o = record(doc, h).ok_or_else(bad)?;
    let times = super::site::style_times(object(doc, h).ok_or_else(bad)?);
    let at = if text_id(o.id) { 2 } else { 1 };
    if times.len() != 2 || o.strings.len() < at + 2 {
        return Err(bad());
    }
    for k in times {
        super::site::set_time(&mut o.bits, k, now);
    }
    o.strings[at] = user.to_string();
    o.strings[at + 1] = user.to_string();
    let (owner, id, refs, strings) = (o.owner, o.id, o.refs.clone(), o.strings.clone());
    write_record(doc, h, &o, owner, id, refs, strings)
}

/// Each entry of the root settings' list of label styles and their text
/// components carries this value.
const ROOT_LISTED: u32 = 0x0D03_43C1;

/// The root settings node's list of label styles and their text
/// components (measured on the #1480 captures, Civil 3D 2026): after the
/// settings keys one bit, `BL n` and `n x BL 0x0D0343C1`, the list's soft
/// pointers after the keys' references. Returns the node, its record, the
/// bit the count starts at, the number of the keys' references and `n`.
fn root_list(doc: &CadDocument) -> Result<(Handle, NodeTail, usize, usize, usize), DxfError> {
    let bad = || invalid("the root settings' list of label styles cannot be read");
    let node = root_node(doc, super::tree::KEY_SETTINGS).ok_or_else(bad)?;
    let (tail, keys) = super::points::settings_keys(doc, node).ok_or_else(bad)?;
    let at = keys.last().ok_or_else(bad)?.whole.end + 1;
    let key_refs = keys.iter().filter(|k| k.reference.is_some()).count();
    let bytes = super::points::bit_bytes(&tail.bits);
    let mut b = Bits::new(&bytes, at, tail.bits.len());
    let n = usize::try_from(b.bit_long().ok_or_else(bad)?).ok().ok_or_else(bad)?;
    for _ in 0..n {
        if b.bit_long().ok_or_else(bad)? as u32 != ROOT_LISTED {
            return Err(bad());
        }
    }
    if b.pos != tail.bits.len() || tail.refs.len() != key_refs + n {
        return Err(bad());
    }
    Ok((node, tail, at, key_refs, n))
}

/// Adds `new` to the root settings' list, first and in falling handle
/// order, as Civil 3D lists a style's new label styles.
fn list_in_root(doc: &mut CadDocument, new: &[u64]) -> Result<(), DxfError> {
    let (node, tail, at, key_refs, n) = root_list(doc)?;
    let mut new = new.to_vec();
    new.sort_unstable_by(|a, b| b.cmp(a));
    let o = object(doc, node).ok_or_else(|| invalid("root settings lost"))?;
    let (dxf, owner, reactors) = (o.dxf_name.clone(), o.owner, o.reactors.clone());
    let mut refs: Vec<Ref> = tail.children.iter().map(|c| soft_owner(c.1)).collect();
    refs.extend(tail.refs[..key_refs].iter().cloned());
    refs.extend(new.iter().map(|h| soft_pointer(*h)));
    refs.extend(tail.refs[key_refs..].iter().cloned());
    let mut strings = tail.own.clone();
    strings.extend(tail.names.iter().cloned());
    strings.extend(tail.texts.iter().cloned());
    let count = n + new.len();
    let head: String = tail.bits.chars().take(at).collect();
    put_object(doc, &dxf, node, owner, reactors, |w| {
        w.write_bit_long(tail.key);
        w.write_bit_long(tail.children.len() as i32);
        for c in &tail.children {
            w.write_bit_long(c.0);
        }
        bits(w, &head);
        w.write_bit_long(count as i32);
        for _ in 0..count {
            w.write_bit_long(ROOT_LISTED as i32);
        }
    }, Body { refs, strings })
}

/// The keys leading from the style tree to the node `node`.
fn path_of(doc: &CadDocument, node: Handle) -> Option<Vec<i32>> {
    let styles = root_node(doc, super::tree::KEY_STYLES)?;
    let mut path = Vec::new();
    let mut at = node;
    while at != styles {
        let parent = object(doc, at)?.owner;
        path.push(read_node(doc, parent)?.children.iter().find(|c| c.1 == at.value())?.0);
        at = parent;
        (path.len() <= 8).then_some(())?;
    }
    path.reverse();
    Some(path)
}

fn node_at(doc: &CadDocument, path: &[i32]) -> Option<Handle> {
    let mut at = root_node(doc, super::tree::KEY_STYLES)?;
    for key in path {
        at = read_node(doc, at)?.children.iter().find(|c| c.0 == *key).map(|c| c.1).filter(|h| *h != 0).map(Handle::new)?;
    }
    Some(at)
}

/// A copy from `source` into `target` under way: source handles and the
/// target's records that stand for them.
struct Export<'a> {
    source: &'a CadDocument,
    map: HashMap<u64, u64>,
}

impl Export<'_> {
    /// The target's record for the source's `h`: the same-named one the
    /// target has, else a copy.
    fn bring(&mut self, target: &mut CadDocument, h: u64) -> Result<u64, DxfError> {
        if h == 0 {
            return Ok(0);
        }
        if let Some(t) = self.map.get(&h) {
            return Ok(*t);
        }
        let t = self.resolve(target, Handle::new(h))?;
        self.map.insert(h, t);
        Ok(t)
    }

    fn resolve(&mut self, target: &mut CadDocument, h: Handle) -> Result<u64, DxfError> {
        let source = self.source;
        if let Some(l) = source.layers.iter().find(|l| l.handle == h) {
            if let Some(t) = target.layers.get(&l.name) {
                return Ok(t.handle.value());
            }
            let mut layer = l.clone();
            source.normalize_imported_layer_defaults(&mut layer);
            if !layer.material.is_null() || !layer.plotstyle_handle.is_null() {
                return Err(invalid("a layer the style uses has a material or plot style; copy it first"));
            }
            if let Some(lt) = source.line_types.get(&layer.line_type) {
                self.bring(target, lt.handle.value())?;
            }
            layer.handle = target.allocate_handle();
            let t = layer.handle.value();
            target.layers.add(layer)?;
            return Ok(t);
        }
        if let Some(l) = source.line_types.iter().find(|l| l.handle == h) {
            if let Some(t) = target.line_types.get(&l.name) {
                return Ok(t.handle.value());
            }
            if l.elements.iter().any(|e| e.complex.is_some()) {
                return Err(invalid("a complex linetype the style uses is not in the target; copy it first"));
            }
            let mut lt = l.clone();
            lt.handle = target.allocate_handle();
            let t = lt.handle.value();
            target.line_types.add(lt)?;
            return Ok(t);
        }
        if let Some(s) = source.text_styles.iter().find(|s| s.handle == h) {
            if let Some(t) = target.text_styles.get(&s.name) {
                return Ok(t.handle.value());
            }
            let mut ts = s.clone();
            ts.handle = target.allocate_handle();
            let t = ts.handle.value();
            target.text_styles.add(ts)?;
            return Ok(t);
        }
        if let Some(b) = source.block_records.iter().find(|b| b.handle == h) {
            return target.block_records.get(&b.name).map(|t| t.handle.value()).ok_or_else(|| invalid("a block the style uses is not in the target; copy it first"));
        }
        if let Some(ObjectType::Material(m)) = source.objects.get(&h) {
            return target
                .objects
                .values()
                .find_map(|o| match o {
                    ObjectType::Material(t) if t.name.eq_ignore_ascii_case(&m.name) => Some(t.handle.value()),
                    _ => None,
                })
                .ok_or_else(|| invalid("a material the style uses is not in the target"));
        }
        let o = object(source, h).ok_or_else(|| invalid("the style refers to a record that is not a style, layer, linetype, text style, block or material"))?;
        let collection = o.owner;
        let (name, id) = name_in(source, collection, h).ok_or_else(|| invalid("the style refers to a record that is not a style of a collection"))?;
        let path = path_of(source, collection).ok_or_else(|| invalid("the style refers to a style outside the style tree"))?;
        let to = node_at(target, &path).ok_or_else(|| invalid("the target has no collection for a style the style uses"))?;
        if let Some(t) = child_named(target, to, id, &name) {
            return Ok(t);
        }
        self.copy(target, h, to, &name)
    }

    /// Writes a copy of the source's style `h` into the target collection
    /// `to`.
    fn copy(&mut self, target: &mut CadDocument, h: Handle, to: Handle, name: &str) -> Result<u64, DxfError> {
        let mut r = record(self.source, h).ok_or_else(|| invalid("a style the style uses cannot be read"))?;
        if r.dxf.starts_with("AECC_LABEL_") {
            return Err(invalid("a label style the style uses is not in the target; no capture shows how its copy is listed in the root settings"));
        }
        if r.dxf == "AECC_PROFILE_VIEW_BAND_STYLE_SET" {
            clear_band_ids(self.source, h, &mut r)?;
        } else if r.dxf.ends_with("_BAND_STYLE_SET") {
            return Err(invalid("a section view band set's copy into another drawing has no capture"));
        }
        let (_, template) = style_keys(self.source, h).ok_or_else(|| invalid("a style the style uses cannot be read"))?;
        let handle = target.allocate_handle();
        self.map.insert(h.value(), handle.value());
        let refs = self.refs(target, &r.refs, Some(template), handle)?;
        let id = free_id(target, to, Some(r.id), r.id)?;
        write_record(target, handle, &r, to, id, refs, r.strings.clone())?;
        add_node_child(target, to, id as i32, handle, name)?;
        Ok(handle.value())
    }

    /// `refs` with the target's records: owned records copied for `owner`,
    /// the reference template (at `template`) dropped.
    fn refs(&mut self, target: &mut CadDocument, refs: &[Ref], template: Option<usize>, owner: Handle) -> Result<Vec<Ref>, DxfError> {
        let mut out = Vec::with_capacity(refs.len());
        for (i, r) in refs.iter().enumerate() {
            let value = if Some(i) == template {
                0
            } else if r.0 == DwgReferenceType::HardOwnership && r.1 != 0 {
                self.owned(target, Handle::new(r.1), owner)?
            } else {
                self.bring(target, r.1)?
            };
            out.push(Ref(r.0, value));
        }
        Ok(out)
    }

    /// A copy of the owned record `h` for `owner`, its references the
    /// target's.
    fn owned(&mut self, target: &mut CadDocument, h: Handle, owner: Handle) -> Result<u64, DxfError> {
        let r = record(self.source, h).ok_or_else(|| invalid("a record the style owns cannot be read"))?;
        let handle = target.allocate_handle();
        self.map.insert(h.value(), handle.value());
        let refs = self.refs(target, &r.refs, None, handle)?;
        write_record(target, handle, &r, owner, r.id, refs, r.strings.clone())?;
        Ok(handle.value())
    }
}

/// A profile view band set's class data: `BL n` and n band rows in the
/// profile view's row grammar (gap, flags, weeding, stagger, height, 258
/// bits, two `BL` lists, the row id, major and minor interval). A copy
/// into another drawing writes each row's id 0 (measured on the #1480
/// captures: rows 1, 2 and 3 of a three-band set and the row 1 of a
/// one-band set; a set whose rows hold 0 is copied as it is).
fn clear_band_ids(doc: &CadDocument, h: Handle, r: &mut Record) -> Result<(), DxfError> {
    let bad = || invalid("a band set's rows cannot be read");
    let o = object(doc, h).ok_or_else(bad)?;
    let (data, start, end) = o.main_stream().ok_or_else(bad)?;
    let (_, first, _) = fields_of(o).ok_or_else(bad)?;
    let class = crate::classes::aec::civil::style::class_layout(data, start, end).ok_or_else(bad)?.0;
    let mut b = Bits::new(data, class, end);
    let mut ids = Vec::new();
    for _ in 0..b.bit_long().ok_or_else(bad)? {
        b.bit_double().ok_or_else(bad)?;
        b.bit_long().ok_or_else(bad)?;
        b.bit_double().ok_or_else(bad)?;
        b.bit_long().ok_or_else(bad)?;
        b.bit_double().ok_or_else(bad)?;
        b.pos += 258;
        for _ in 0..2 {
            for _ in 0..b.bit_long().ok_or_else(bad)? {
                b.bit_long().ok_or_else(bad)?;
            }
        }
        let at = b.pos;
        b.bit_long().ok_or_else(bad)?;
        ids.push(at - first..b.pos - first);
        b.bit_double().ok_or_else(bad)?;
        b.bit_double().ok_or_else(bad)?;
    }
    if b.pos > end {
        return Err(bad());
    }
    // `BL 0` is the two bits 10.
    for span in ids.into_iter().rev() {
        r.bits.splice(span, [true, false]);
    }
    Ok(())
}

/// Copies the style `style` of `source` into the same collection of
/// `target` with the styles, layers, linetypes and text styles it uses
/// that `target` lacks (by name in the same collection, by key for a
/// style named by the application's own texts), as Civil 3D's ExportTo
/// with the Ignore rule writes it (see the module notes); what `target`
/// has is used as it is. Returns the copy.
///
/// Refused, with `target` left as it was, when `target` has a style of
/// that name in the collection, lacks the collection, or the copy would
/// need a block, a material or a complex linetype it lacks, a label style
/// it lacks or a section view band set (no capture shows either).
pub fn copy_style_from(target: &mut CadDocument, source: &CadDocument, style: Handle) -> Result<Handle, DxfError> {
    let o = object(source, style).ok_or_else(|| invalid("not a style record of the source"))?;
    let (name, id) = name_in(source, o.owner, style).ok_or_else(|| invalid("the style is not listed in its collection"))?;
    let path = path_of(source, o.owner).ok_or_else(|| invalid("the style is not in the source's style tree"))?;
    let to = node_at(target, &path).ok_or_else(|| invalid("the target has no collection for the style"))?;
    if child_named(target, to, id, &name).is_some() {
        return Err(invalid("the target has a style of that name"));
    }
    // Work on a copy so a refusal half way leaves the target as it was.
    let mut work = target.clone();
    let mut export = Export { source, map: HashMap::new() };
    let copy = export.copy(&mut work, style, to, &name)?;
    *target = work;
    Ok(Handle::new(copy))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::create::default_styles::{ensure_assembly_styles, KEY_ASSEMBLY_STYLES};
    use crate::types::DxfVersion;

    fn civil_doc() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_assembly_styles(&mut doc).unwrap();
        doc
    }

    fn assembly_style(doc: &CadDocument) -> Handle {
        Handle::new(super::super::site::default_style_of(doc, KEY_ASSEMBLY_STYLES).unwrap())
    }

    fn back(doc: &CadDocument) -> CadDocument {
        let bytes = crate::io::dwg::DwgWriter::write_to_vec(doc).unwrap();
        crate::io::dwg::DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap()
    }

    #[test]
    fn a_duplicate_is_its_source_under_a_new_name_and_key() {
        let mut doc = civil_doc();
        let source = assembly_style(&doc);
        let copy = duplicate_style(&mut doc, source, "Basic 2", "me", 1.8e9).unwrap();
        let (s, c) = (record(&doc, source).unwrap(), record(&doc, copy).unwrap());
        assert_eq!(c.owner, s.owner);
        assert_ne!(c.id, s.id);
        assert_eq!(c.bits[c.id_len..], s.bits[s.id_len..]);
        // The source sits under a number (no name text): the copy's name
        // opens the source's texts.
        assert!(!text_id(s.id) && text_id(c.id));
        assert_eq!(c.strings[0], "Basic 2");
        assert_eq!(c.strings[1..], s.strings[..]);
        assert_eq!(name_in(&doc, c.owner, copy), Some(("Basic 2".to_string(), c.id)));
        // The assembly's markers are copies under new GUIDs, the rest of the
        // references the source's.
        let (keys, _) = style_keys(&doc, source).unwrap();
        for (key, at) in keys {
            let Some(at) = at else { continue };
            let (a, b) = (s.refs[at].1, c.refs[at].1);
            if ASSEMBLY_MARKERS.contains(&key) && a != 0 {
                let (ma, mb) = (record(&doc, Handle::new(a)).unwrap(), record(&doc, Handle::new(b)).unwrap());
                assert_ne!(a, b);
                assert_eq!(ma.bits[ma.id_len..], mb.bits[mb.id_len..]);
                let guid = name_in(&doc, mb.owner, Handle::new(b)).unwrap().0;
                assert_eq!((guid.len(), &guid[14..15]), (36, "4"));
                assert_ne!(guid, ma.strings[0]);
            } else {
                assert_eq!(a, b);
            }
        }
        // Refusals: the name taken, another kind.
        duplicate_style(&mut doc, source, "basic 2", "me", 1.8e9).expect_err("a name the collection has");
        let marker = Handle::new(c.refs.iter().find(|r| r.1 != 0).unwrap().1);
        duplicate_style(&mut doc, marker, "M", "me", 1.8e9).expect_err("not a kind duplicated");
        // It reads back.
        let doc = back(&doc);
        assert_eq!(name_in(&doc, record(&doc, copy).unwrap().owner, copy).unwrap().0, "Basic 2");
    }

    #[test]
    fn a_style_copied_from_another_drawing_uses_what_the_target_has() {
        let source = civil_doc();
        let style = assembly_style(&source);
        // The target lacks the style itself (renamed away) but has its markers.
        let mut target = civil_doc();
        let theirs = assembly_style(&target);
        let collection = object(&target, theirs).unwrap().owner;
        let (name, id) = name_in(&source, object(&source, style).unwrap().owner, style).unwrap();
        assert!(copy_style_from(&mut target, &source, style).is_err(), "the style itself is there");
        let r = record(&target, theirs).unwrap();
        remove_node_child(&mut target, collection, theirs).unwrap();
        let other = free_id(&target, collection, None, r.id).unwrap();
        add_node_child(&mut target, collection, other as i32, theirs, "Basic (target)").unwrap();
        let markers = target.objects.len();

        let copy = copy_style_from(&mut target, &source, style).unwrap();
        let (s, c) = (record(&source, style).unwrap(), record(&target, copy).unwrap());
        assert_eq!((c.id, c.bits.clone(), c.strings.clone()), (id, s.bits.clone(), s.strings.clone()));
        assert_eq!(name_in(&target, collection, copy).unwrap().0, name);
        // Only the style came along: its markers are the target's own.
        assert_eq!(target.objects.len(), markers + 1);
        assert_eq!(c.refs.iter().map(|r| r.1).collect::<Vec<_>>(), s.refs.iter().map(|r| r.1).collect::<Vec<_>>());

        // Into a drawing without the markers, they come along too.
        let mut bare = civil_doc();
        let theirs = assembly_style(&bare);
        let r = record(&bare, theirs).unwrap();
        for m in r.refs.iter().filter(|m| m.1 != 0) {
            let o = object(&bare, Handle::new(m.1)).unwrap().owner;
            remove_node_child(&mut bare, o, Handle::new(m.1)).unwrap();
            bare.objects.remove(&Handle::new(m.1));
        }
        remove_node_child(&mut bare, collection, theirs).unwrap();
        bare.objects.remove(&theirs);
        let copy = copy_style_from(&mut bare, &source, style).unwrap();
        let c = record(&bare, copy).unwrap();
        for (a, b) in s.refs.iter().zip(&c.refs).filter(|(a, _)| a.1 != 0) {
            let (ma, mb) = (record(&source, Handle::new(a.1)).unwrap(), record(&bare, Handle::new(b.1)).unwrap());
            assert_eq!((ma.id, ma.bits, ma.strings), (mb.id, mb.bits, mb.strings));
        }
        back(&bare);
    }

    /// A record as [`normal`] gives it: class, owner, settings keys, the
    /// bits after the keys, the other references and the texts.
    type NormalRecord = (String, u64, Vec<String>, Vec<bool>, Vec<(u64, u8)>, Vec<String>);

    /// A record as compared with a capture: class, owner, settings keys
    /// in key order (a reference as the record it points to when that is
    /// one of `old`'s, else "new"; times left out with `times` false),
    /// the bits after the keys, the other references and the texts in
    /// order of value.
    fn normal(doc: &CadDocument, old: &CadDocument, h: u64, times: bool) -> NormalRecord {
        let o = object(doc, Handle::new(h)).unwrap_or_else(|| panic!("no record {h:X}"));
        let (data, start, end) = o.main_stream().unwrap();
        let s = spans(data, start, end).unwrap();
        let refs = o.typed_handles();
        let mut at = s.header;
        let mut keys = Vec::new();
        for k in &s.keys {
            let r = KeyValue::has_reference(k.0).then(|| {
                at += 1;
                let (v, kind) = refs[at - 1];
                if v == 0 || old.objects.contains_key(&Handle::new(v)) || old.layers.iter().any(|l| l.handle.value() == v) { format!("{v:X}/{kind}") } else { format!("new/{kind}") }
            });
            if times || k.0 >> 24 != 0x16 {
                keys.push(format!("{:08X}={:?} {:?}", k.0, k.1, r));
            }
        }
        keys.sort();
        let tail = (s.keys.last().map_or(s.end, |k| k.3)..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
        let mut strings = o.decode().strings;
        strings.sort();
        (o.dxf_name.clone(), o.owner.value(), keys, tail, refs[at..].to_vec(), strings)
    }

    /// The band style duplicates of the #1480 captures (`I1480_BANDS`
    /// holds siblings-2/3.dwg and bands-1/2/3.dwg): the band style, its
    /// label style copies and their components as Civil 3D's but for the
    /// GUID names, and the root settings list them.
    #[test]
    #[ignore = "needs the Civil 3D captures in I1480_BANDS"]
    fn band_style_duplicates_match_civil_3d_captures() {
        let dir = std::env::var("I1480_BANDS").unwrap();
        // GUID names left out, the references to new records as one.
        let guidless = |old: &CadDocument, mut n: NormalRecord| {
            n.5.retain(|t| t.len() != 36);
            if !old.objects.contains_key(&Handle::new(n.1)) {
                n.1 = u64::MAX;
            }
            n.4.iter_mut().filter(|r| r.0 != 0 && !old.objects.contains_key(&Handle::new(r.0))).for_each(|r| r.0 = u64::MAX);
            n
        };
        for (before, after, source, theirs) in [("siblings-2.dwg", "siblings-3.dwg", 0x317A, 0x70CD), ("bands-1.dwg", "bands-2.dwg", 0x3175, 0x709B), ("bands-2.dwg", "bands-3.dwg", 0x316A, 0x70C2)] {
            let (one, two) = (read(&dir, before), read(&dir, after));
            let mut doc = one.clone();
            let name = name_in(&two, object(&two, Handle::new(theirs)).unwrap().owner, Handle::new(theirs)).unwrap().0;
            let ours = duplicate_style(&mut doc, Handle::new(source), &name, "Dell", 1.8e9).unwrap().value();
            assert_eq!(normal(&doc, &one, ours, true), normal(&two, &one, theirs, true), "{name}");
            let (a, b) = (record(&doc, Handle::new(ours)).unwrap(), record(&two, Handle::new(theirs)).unwrap());
            let mut listed = 0;
            for (x, y) in a.refs.iter().zip(&b.refs).filter(|(x, y)| x.1 != y.1) {
                assert_eq!(normal(&doc, &one, x.1, true).0, "AECC_LABEL_COLLECTOR_STYLE");
                assert_eq!(guidless(&one, normal(&doc, &one, x.1, true)), guidless(&one, normal(&two, &one, y.1, true)), "{name}: {:X} / {:X}", x.1, y.1);
                let (p, q) = (object(&doc, Handle::new(x.1)).unwrap().label_style_components(), object(&two, Handle::new(y.1)).unwrap().label_style_components());
                assert_eq!(p.len(), q.len());
                for (c, d) in p.iter().zip(&q) {
                    // Stamped at the copy's time.
                    assert_eq!(guidless(&one, normal(&doc, &one, *c, false)), guidless(&one, normal(&two, &one, *d, false)), "{name}: component {c:X} / {d:X}");
                    listed += (normal(&doc, &one, *c, true).0 == "AECC_LABEL_TEXT_STYLE") as usize;
                }
                listed += 1;
            }
            let (_, _, _, _, n) = root_list(&doc).unwrap();
            let (_, _, _, _, m) = root_list(&two).unwrap();
            let (_, _, _, _, k) = root_list(&one).unwrap();
            assert_eq!((n - k, listed), (m - k - if after == "siblings-3.dwg" { 2 } else { 0 }, n - k), "{name}");
            back(&doc);
        }
    }

    /// The band set exports of the #1480 captures (`I1480_BANDS` holds
    /// export-bands-1/2.dwg and the stock template as src1.dwg): each set
    /// as Civil 3D's, its rows' ids 0, and nothing else written.
    #[test]
    #[ignore = "needs the Civil 3D captures in I1480_BANDS"]
    fn band_set_exports_match_civil_3d_captures() {
        let dir = std::env::var("I1480_BANDS").unwrap();
        let (src, target, after) = (read(&dir, "src1.dwg"), read(&dir, "export-bands-1.dwg"), read(&dir, "export-bands-2.dwg"));
        let mut doc = target.clone();
        for (source, theirs) in [(0x3DCF, 0x70BB), (0x4929, 0x70DF)] {
            let ours = copy_style_from(&mut doc, &src, Handle::new(source)).unwrap();
            let (o, t) = (record(&doc, ours).unwrap(), record(&after, Handle::new(theirs)).unwrap());
            assert_eq!((o.id, o.owner, &o.bits), (t.id, t.owner, &t.bits), "{source:X}");
            assert_eq!(normal(&doc, &target, ours.value(), true), normal(&after, &target, theirs, true), "{source:X}");
        }
        assert_eq!(doc.objects.len(), target.objects.len() + 2);
        back(&doc);
    }

    fn read(dir: &str, name: &str) -> CadDocument {
        crate::io::dwg::DwgReader::from_file(std::path::Path::new(dir).join(name)).unwrap().read().unwrap()
    }

    /// Checks the writers against the issue #1480 captures (Civil 3D 2026,
    /// metric template, 2018): `I1480_DIR` holds siblings-1/2.dwg,
    /// export-target-1/2.dwg and export-clash-1/2.dwg.
    #[test]
    #[ignore = "needs the Civil 3D captures in I1480_DIR"]
    fn matches_civil_3d_captures() {
        let dir = std::env::var("I1480_DIR").unwrap();
        let (one, two) = (read(&dir, "siblings-1.dwg"), read(&dir, "siblings-2.dwg"));
        let mut doc = one.clone();
        // Source, Civil 3D's copy and the names its owned records take.
        let pairs = [(0x4B4C, 0x709B), (0x2E74, 0x709D), (0x42C6, 0x709E), (0x495A, 0x709F), (0x316F, 0x70AC), (0x4316, 0x70AD), (0x2591, 0x70AE), (0xCD0, 0x70AF), (0xCC8, 0x70B0)];
        for (source, theirs) in pairs {
            let name = name_in(&two, object(&two, Handle::new(theirs)).unwrap().owner, Handle::new(theirs)).unwrap().0;
            let ours = duplicate_style(&mut doc, Handle::new(source), &name, "Dell", 1.8e9).unwrap().value();
            assert_eq!(normal(&doc, &one, ours, true), normal(&two, &one, theirs, true), "{name}");
            // Owned and referred-to copies: as Civil 3D's but for names and times.
            let key_refs = |doc: &CadDocument, h: u64| {
                let (keys, _) = style_keys(doc, Handle::new(h)).unwrap();
                let refs = object(doc, Handle::new(h)).unwrap().typed_handles();
                let mut out: Vec<(u32, u64)> = keys.iter().filter_map(|(k, at)| at.map(|at| (*k, refs[at].0))).collect();
                out.sort();
                out
            };
            for (x, y) in key_refs(&doc, ours).iter().zip(&key_refs(&two, theirs)).filter(|(x, y)| x.1 != y.1) {
                assert_eq!(x.0, y.0);
                let (mut p, mut q) = (normal(&doc, &one, x.1, false), normal(&two, &one, y.1, false));
                if p.0 == "AECC_ROADWAYMARKER_STYLE" {
                    p.5.retain(|t| t.len() != 36);
                    q.5.retain(|t| t.len() != 36);
                }
                assert_eq!(p, q, "{name}: {:X} / {:X}", x.1, y.1);
            }
            assert_eq!(name_in(&doc, object(&doc, Handle::new(ours)).unwrap().owner, Handle::new(ours)).unwrap().0, name);
        }
        let read_back = back(&doc);
        for (source, _) in pairs {
            assert!(style_keys(&read_back, Handle::new(source)).is_some());
        }

        let (target, after) = (read(&dir, "export-target-1.dwg"), read(&dir, "export-target-2.dwg"));
        let mut doc = target.clone();
        for (source, theirs) in [(0x200A, 0x70BB), (0x213E, 0x70DF), (0x309D, 0x70FF)] {
            let ours = copy_style_from(&mut doc, &one, Handle::new(source)).unwrap();
            let (o, t) = (record(&doc, ours).unwrap(), record(&after, Handle::new(theirs)).unwrap());
            assert_eq!((o.id, o.owner), (t.id, t.owner));
            // The collection lists it where Civil 3D does.
            let (a, b) = (read_node(&doc, o.owner).unwrap(), read_node(&after, t.owner).unwrap());
            let swap = |c: &(i32, u64)| (c.0, if c.1 == ours.value() { theirs } else { c.1 });
            assert_eq!((a.children.iter().map(swap).collect::<Vec<_>>(), a.names), (b.children, b.names));
            assert_eq!(normal(&doc, &target, ours.value(), true), normal(&after, &target, theirs, true));
        }
        // Nothing but the three styles came in.
        assert_eq!(doc.objects.len(), target.objects.len() + 3);
        assert_eq!(doc.layers.len(), target.layers.len());
        copy_style_from(&mut doc, &one, Handle::new(0x200A)).expect_err("the target has it");

        let clash = read(&dir, "export-clash-1.dwg");
        let mut doc = clash.clone();
        for source in [0x200A, 0x213E, 0x309D] {
            copy_style_from(&mut doc, &one, Handle::new(source)).unwrap();
        }
        assert_eq!(doc.layers.get("C-ROAD-PROF-GRID").map(|l| (l.handle, l.color)), clash.layers.get("C-ROAD-PROF-GRID").map(|l| (l.handle, l.color)));
        let before = doc.objects.len();
        // A one-band set: its band styles are in the target, its row id goes.
        copy_style_from(&mut doc, &one, Handle::new(0x316F)).unwrap();
        assert_eq!(doc.objects.len(), before + 1);
        back(&doc);
    }
}

