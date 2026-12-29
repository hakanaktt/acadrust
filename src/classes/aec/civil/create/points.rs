//! COGO points, the point database and the `_All Points` group.

use super::groups::{all_points_query, refresh_groups, set_query, write_group, write_group_node, Entry, Group, ALL_POINTS_ID};
use super::support::*;
use crate::classes::aec::civil::cogo::{self, key_code};
use crate::classes::aec::civil::{CogoPoint, PropertyValue};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::types::{Handle, Vector3};
use crate::CadDocument;

/// Text id of the `_All Points` query (the application numbers texts
/// `0x80000000 | n` per session; a written drawing can number its own).
const QUERY_TAG: i32 = 0x8000_0001_u32 as i32;
/// First text id given to point descriptions.
const FIRST_DESCRIPTION_TAG: u32 = 0x8000_0002;

/// Points of the drawing, in database order (empty without a database).
pub fn cogo_points(doc: &CadDocument) -> Vec<CogoPoint> {
    root_node(doc, KEY_POINTS).and_then(|h| object(doc, h)).map(|o| o.cogo_points()).unwrap_or_default()
}

fn finite(p: Vector3) -> bool {
    p.x.is_finite() && p.y.is_finite() && p.z.is_finite()
}

/// Handles of the point support objects, created on the first point.
pub(super) struct Support {
    pub database: Handle,
    pub group_node: Handle,
    pub all_points: Handle,
    pub class_node: u64,
    pub defaults: Defaults,
}

/// The drawing's default point styles and the nodes a point group and the
/// database refer to.
#[derive(Clone, Copy)]
pub(super) struct Defaults {
    pub point_style: u64,
    pub label_style: u64,
    /// Settings node of the create-points command (a point group's).
    pub create_settings: u64,
    /// Class node of COGO points (the database's last reference).
    pub class_node: u64,
}

/// Settings node named `name` (its first text).
fn settings_node(doc: &CadDocument, name: &str) -> Option<(u64, Vec<u64>)> {
    doc.objects.iter().find_map(|(h, o)| match o {
        crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_SETTINGS_NODE" => {
            let d = a.decode();
            (d.strings.first().map(String::as_str) == Some(name)).then(|| (h.value(), d.handles))
        }
        _ => None,
    })
}

/// Finds the defaults in the drawing's settings tree: the points settings
/// node ("AeccPoints") ends with the default label style and point style,
/// the create-points settings node ("AeccCreatePoints") is what a group
/// refers to, and the class node of COGO points is the class node named
/// "AeccDbCogoPoint" (its first text; the parent class node lists every
/// class name). `None` when the drawing has no settings tree; a label
/// style of 0 (none) is accepted.
fn defaults(doc: &CadDocument) -> Option<Defaults> {
    let (_, points) = settings_node(doc, "AeccPoints")?;
    let [.., label_style, point_style] = points[..] else { return None };
    let (create_settings, _) = settings_node(doc, "AeccCreatePoints")?;
    let class_node = doc.objects.iter().find_map(|(h, o)| match o {
        crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_CLASS_NODE" && a.decode().strings.first().map(String::as_str) == Some("AeccDbCogoPoint") => Some(h.value()),
        _ => None,
    })?;
    (point_style != 0).then_some(Defaults { point_style, label_style, create_settings, class_node })
}

pub(super) fn support(doc: &mut CadDocument) -> Result<Support, DxfError> {
    let defaults = match defaults(doc) {
        Some(d) => d,
        None if super::tree::ensure_point_tree(doc)? => defaults(doc).ok_or_else(|| invalid("written point tree cannot be read"))?,
        None => return Err(invalid("drawing has a civil tree without point styles")),
    };
    ensure_civil(doc)?;
    if let (Some(database), Some(group_node)) = (root_node(doc, KEY_POINTS), root_node(doc, KEY_POINT_GROUPS)) {
        let groups = object(doc, group_node).map(|o| o.decode().handles).unwrap_or_default();
        let all_points = groups.into_iter().map(Handle::new).find(|h| object(doc, *h).is_some_and(|o| o.decode().strings.iter().any(|s| s == "AeccImpAllPointsPG")));
        let all_points = all_points.ok_or_else(|| invalid("point group node has no _All Points group"))?;
        let class_node = object(doc, database).and_then(|o| o.decode().handles.last().copied()).unwrap_or(0);
        return Ok(Support { database, group_node, all_points, class_node, defaults });
    }
    let root = ensure_civil(doc)?;
    let database = doc.allocate_handle();
    let group_node = doc.allocate_handle();
    let all_points = doc.allocate_handle();
    write_database(doc, database, root, &[], defaults.class_node, &[])?;
    let all = Entry { id: ALL_POINTS_ID, handle: all_points, name: String::new() };
    write_group_node(doc, group_node, root, &[all], defaults.label_style, defaults.point_style)?;
    let inner = set_query(doc, "Point Group Query - _All Points", QUERY_TAG, all_points_query())?;
    let s = Support { database, group_node, all_points, class_node: defaults.class_node, defaults };
    write_all_points(doc, &s, inner, &[])?;
    set_root_entry(doc, KEY_POINTS, database)?;
    set_root_entry(doc, KEY_POINT_GROUPS, group_node)?;
    Ok(s)
}

/// The `_All Points` group holding `numbers` (ascending); `query` is the
/// inner query statement.
fn write_all_points(doc: &mut CadDocument, s: &Support, query: Handle, numbers: &[u32]) -> Result<(), DxfError> {
    let mut numbers = numbers.to_vec();
    numbers.sort_unstable();
    // Styles and the settings node stay as the group has them.
    let old = object(doc, s.all_points).map(|o| o.decode().handles).unwrap_or_default();
    let keep = |i: usize, new: u64| old.get(i).copied().unwrap_or(new);
    let refs = [keep(0, 0), keep(1, s.defaults.point_style), query.value(), s.database.value(), s.group_node.value(), keep(5, s.defaults.create_settings)];
    let settings = super::groups::group_settings(doc, s.all_points).unwrap_or_default();
    let g = Group { id: ALL_POINTS_ID, serial: 0, name: None, description: "", numbers, extents: None, refs, settings };
    write_group(doc, s.all_points, s.group_node, &g)
}

fn write_database<'a>(doc: &mut CadDocument, handle: Handle, root: Handle, points: &'a [CogoPoint], class_node: u64, keys: &[(String, i32)]) -> Result<(), DxfError> {
    let styled: Vec<&CogoPoint> = points.iter().filter(|p| p.style != 0).collect();
    let labelled: Vec<&CogoPoint> = points.iter().filter(|p| p.label_style != 0).collect();
    let named: Vec<&CogoPoint> = points.iter().filter(|p| p.name.is_some()).collect();
    // A built-in word keeps its id and has no text here.
    let described: Vec<&CogoPoint> = points.iter().filter(|p| p.description.is_some() || p.builtin_description.is_some()).collect();
    let formatted: Vec<&CogoPoint> = points.iter().filter(|p| p.description_format.is_some()).collect();
    // Formats, names and descriptions share the text ids; equal texts share one.
    let mut texts: Vec<&str> = Vec::new();
    let mut tag = |text: &'a str| {
        let i = texts.iter().position(|t| *t == text).unwrap_or_else(|| {
            texts.push(text);
            texts.len() - 1
        });
        (FIRST_DESCRIPTION_TAG + i as u32) as i32
    };
    let format_tags: Vec<i32> = formatted.iter().map(|p| tag(p.description_format.as_deref().unwrap_or(""))).collect();
    let name_tags: Vec<i32> = named.iter().map(|p| tag(p.name.as_deref().unwrap_or(""))).collect();
    let tags: Vec<i32> = described
        .iter()
        .map(|p| match (&p.description, p.builtin_description) {
            (None, Some(id)) => id as i32,
            (d, _) => tag(d.as_deref().unwrap_or("")),
        })
        .collect();
    let mut refs: Vec<Ref> = styled.iter().map(|p| hard_pointer(p.style)).collect();
    refs.extend(labelled.iter().map(|p| hard_pointer(p.label_style)));
    refs.push(soft_pointer(class_node));
    let text_overrides: Vec<&CogoPoint> = points.iter().filter(|p| !p.label_text_overrides.is_empty()).collect();
    refs.extend(text_overrides.iter().flat_map(|p| &p.label_text_overrides).map(|o| soft_pointer(o.component)));
    let mut strings = vec![String::new()];
    strings.extend(formatted.iter().map(|p| p.description_format.clone().unwrap_or_default()));
    for _ in 0..2 {
        strings.extend(named.iter().map(|p| p.name.clone().unwrap_or_default()));
    }
    strings.extend(described.iter().filter_map(|p| p.description.clone()));
    // Property values by slot, one entry per key in key order, points in
    // database order; each entry's key text, then its text values.
    /// A key's values by point number.
    type ValuesByNumber<'a> = Vec<(u32, &'a PropertyValue)>;
    let mut slots: Vec<Vec<(i32, ValuesByNumber<'_>)>> = vec![Vec::new(); 13];
    for (text, key) in keys {
        let values: Vec<(u32, &PropertyValue)> = points.iter().filter_map(|p| p.properties.iter().find(|(k, _)| k == text).map(|(_, v)| (p.number, v))).collect();
        if let (false, Some(slot)) = (values.is_empty(), PropertyValue::slot(key_code(*key))) {
            slots[slot].push((*key, values));
        }
    }
    for (key, values) in slots.iter().flatten() {
        strings.extend(keys.iter().find(|k| k.1 == *key).map(|k| k.0.clone()));
        strings.extend(values.iter().filter_map(|(_, v)| match v {
            PropertyValue::Text(t) => Some(t.clone()),
            _ => None,
        }));
    }
    strings.extend(text_overrides.iter().flat_map(|p| &p.label_text_overrides).map(|o| o.text.clone()));
    let list = |w: &mut DwgMergedWriter, v: &[&CogoPoint]| {
        w.write_bit_long(v.len() as i32);
        for p in v {
            w.write_bit_long(p.number as i32);
        }
    };
    put_object(
        doc,
        "AECC_POINT_NODE",
        handle,
        root,
        Vec::new(),
        |w| {
            w.write_bit_long(KEY_POINTS);
            w.write_bit_long(0);
            w.write_bit_long(0);
            bits(w, "010");
            w.write_bit_long(points.len() as i32);
            for p in points {
                w.write_bit_long(1);
                w.write_bit_double(p.position.x);
                w.write_bit_double(p.position.y);
                w.write_bit_double(p.position.z);
                w.write_bit_long(p.number as i32);
                w.write_bit_short((cogo::RECORD_MARKER ^ p.marker_flags) as i16);
            }
            list(w, &styled);
            list(w, &labelled);
            w.write_bit_long(formatted.len() as i32);
            for (p, tag) in formatted.iter().zip(&format_tags) {
                w.write_bit_long(p.number as i32);
                w.write_bit_long(*tag);
            }
            // Names by number, then the same keyed by name.
            for by_name in [false, true] {
                w.write_bit_long(named.len() as i32);
                for (p, tag) in named.iter().zip(&name_tags) {
                    let pair = [p.number as i32, *tag];
                    w.write_bit_long(pair[by_name as usize]);
                    w.write_bit_long(pair[!by_name as usize]);
                }
            }
            w.write_bit_long(described.len() as i32);
            for (p, tag) in described.iter().zip(&tags) {
                w.write_bit_long(p.number as i32);
                w.write_bit_long(*tag);
            }
            for (k, slot) in slots.iter().enumerate() {
                if k == cogo::LABEL_OFFSET_SLOT {
                    let set: Vec<&CogoPoint> = points.iter().filter(|p| !p.label_offsets.is_empty()).collect();
                    w.write_bit_long(set.len() as i32);
                    for p in set {
                        w.write_bit_long(p.number as i32);
                        w.write_bit_long(p.label_offsets.len() as i32);
                        for (component, offset) in &p.label_offsets {
                            w.write_bit_long(*component);
                            w.write_bit_double(offset.x);
                            w.write_bit_double(offset.y);
                            w.write_bit_double(offset.z);
                        }
                    }
                    continue;
                }
                if k == cogo::LABEL_TEXT_SLOT {
                    w.write_bit_long(text_overrides.len() as i32);
                    for p in &text_overrides {
                        w.write_bit_long(p.number as i32);
                        w.write_bit_long(p.label_text_overrides.len() as i32);
                        for o in &p.label_text_overrides {
                            w.write_bit_long(o.justification);
                        }
                    }
                    continue;
                }
                if k == cogo::LEADER_SLOT {
                    let set: Vec<(u32, i32)> = points.iter().filter_map(|p| p.leader_attachment.map(|a| (p.number, a))).collect();
                    w.write_bit_long(set.len() as i32);
                    for (number, a) in set {
                        w.write_bit_long(number as i32);
                        w.write_bit_long(a);
                    }
                    continue;
                }
                if cogo::OVERRIDE_SLOTS.contains(&k) {
                    let set: Vec<(u32, f64)> = points.iter().filter_map(|p| p.overrides.get(k).map(|v| (p.number, v))).collect();
                    w.write_bit_long(set.len() as i32);
                    for (number, v) in set {
                        w.write_bit_long(number as i32);
                        w.write_bit_double(v);
                    }
                    continue;
                }
                w.write_bit_long(slot.len() as i32);
                for (key, values) in slot {
                    w.write_bit_long(key | 0x4000_0000);
                    w.write_bit_long(values.len() as i32);
                    for (number, value) in values {
                        w.write_bit_long(*number as i32);
                        match value {
                            PropertyValue::Integer(v) => w.write_bit_long(*v),
                            PropertyValue::Double(v) => w.write_bit_double(*v),
                            PropertyValue::Boolean(v) => w.write_bit(*v),
                            PropertyValue::Choice(v) => w.write_bit_long(*v as i32),
                            PropertyValue::Text(_) => {}
                        }
                    }
                }
            }
        },
        Body { refs, strings },
    )
}

/// Rewrites the database and `_All Points` from `points`.
pub(super) fn store_points(doc: &mut CadDocument, points: &[CogoPoint]) -> Result<(), DxfError> {
    let s = support(doc)?;
    store(doc, &s, points)
}

/// Rewrites the database and `_All Points` from `points`.
fn store(doc: &mut CadDocument, s: &Support, points: &[CogoPoint]) -> Result<(), DxfError> {
    let root = root(doc).ok_or_else(|| invalid("drawing has no root tree node"))?;
    let keys = super::user_properties::property_keys(doc, s.class_node);
    write_database(doc, s.database, root, points, s.class_node, &keys)?;
    let held: Vec<i32> = keys.iter().filter(|(t, _)| points.iter().any(|p| p.properties.iter().any(|(k, _)| k == t))).map(|k| k.1).collect();
    super::user_properties::sync_users(doc, s.class_node, s.database.value(), &held)?;
    let query = object(doc, s.all_points).and_then(|o| o.decode().handles.get(2).copied()).map(Handle::new).unwrap_or(Handle::NULL);
    let numbers: Vec<u32> = points.iter().map(|p| p.number).collect();
    write_all_points(doc, s, query, &numbers)?;
    refresh_groups(doc, s, points)
}

fn put_point(doc: &mut CadDocument, handle: Option<Handle>, number: u32, layer: Option<&str>) -> Result<Handle, DxfError> {
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = match handle.and_then(|h| doc.get_entity(h)) {
        Some(e) => e.common().clone(),
        None => EntityCommon {
            handle: doc.allocate_handle(),
            owner_handle: doc.header.model_space_block_handle,
            layer: layer.into(),
            layer_handle: Some(layer_handle),
            ..EntityCommon::default()
        },
    };
    put_entity(
        doc,
        "AECC_COGO_POINT",
        common,
        |w| {
            w.write_bit_short(VERSION);
            w.write_bit_long(number as i32);
            bits(w, "001010");
        },
        Body { refs: Vec::new(), strings: Vec::new() },
    )
}

/// Adds a COGO point. `number` `None` takes the next free number;
/// `style` `None` gives it the drawing's default point style. A drawing
/// without the civil settings and style tree gets the point style, class
/// and settings nodes a point needs (`tree.rs`); a drawing with a tree
/// that has no point styles returns an error.
pub fn add_cogo_point(
    doc: &mut CadDocument,
    number: Option<u32>,
    position: Vector3,
    description: Option<&str>,
    style: Option<Handle>,
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    if !finite(position) {
        return Err(invalid("point position must be finite"));
    }
    if layer.is_some_and(|l| doc.layers.get(l).is_none()) {
        return Err(invalid("layer does not exist"));
    }
    let mut points = cogo_points(doc);
    let number = number.unwrap_or_else(|| points.iter().map(|p| p.number).max().unwrap_or(0) + 1);
    if number == 0 || number > i32::MAX as u32 || points.iter().any(|p| p.number == number) {
        return Err(invalid("point number is zero or already used"));
    }
    let s = support(doc)?;
    points.push(CogoPoint {
        number,
        position,
        style: style.map_or(s.defaults.point_style, |h| h.value()),
        label_style: s.defaults.label_style,
        description: description.map(str::to_string),
        name: None,
        description_format: None,
        ..Default::default()
    });
    store(doc, &s, &points)?;
    put_point(doc, None, number, layer)
}

/// Adds many COGO points at once: as [`add_cogo_point`] for each, but the
/// point database and its groups are read and written once, so a point
/// file of tens of thousands of points takes one pass instead of one per
/// point. A point's number is `None`, zero, or one already used (in the
/// drawing or earlier in `new`) takes the number after the highest so far.
/// Each point gets the default styles and `layer`. Returns the handles in
/// the order of `new`.
pub fn add_cogo_points(
    doc: &mut CadDocument,
    new: &[(Option<u32>, Vector3, Option<&str>)],
    layer: Option<&str>,
) -> Result<Vec<Handle>, DxfError> {
    if new.iter().any(|(_, p, _)| !finite(*p)) {
        return Err(invalid("point position must be finite"));
    }
    if layer.is_some_and(|l| doc.layers.get(l).is_none()) {
        return Err(invalid("layer does not exist"));
    }
    if new.is_empty() {
        return Ok(Vec::new());
    }
    let mut points = cogo_points(doc);
    let mut used: std::collections::HashSet<u32> = points.iter().map(|p| p.number).collect();
    let mut highest = used.iter().copied().max().unwrap_or(0);
    let s = support(doc)?;
    let mut numbers = Vec::with_capacity(new.len());
    for &(number, position, description) in new {
        let number = match number.filter(|n| *n != 0 && !used.contains(n)) {
            Some(n) => n,
            None => highest + 1,
        };
        if number > i32::MAX as u32 {
            return Err(invalid("point number is too large"));
        }
        used.insert(number);
        highest = highest.max(number);
        numbers.push(number);
        points.push(CogoPoint {
            number,
            position,
            style: s.defaults.point_style,
            label_style: s.defaults.label_style,
            description: description.map(str::to_string),
            name: None,
            description_format: None,
            ..Default::default()
        });
    }
    store(doc, &s, &points)?;
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let commons = numbers
        .iter()
        .map(|_| EntityCommon {
            handle: doc.allocate_handle(),
            owner_handle: doc.header.model_space_block_handle,
            layer: layer.into(),
            layer_handle: Some(layer_handle),
            ..EntityCommon::default()
        })
        .collect();
    let body = Body { refs: Vec::new(), strings: Vec::new() };
    put_new_entities(
        doc,
        "AECC_COGO_POINT",
        commons,
        |i, w| {
            w.write_bit_short(VERSION);
            w.write_bit_long(numbers[i] as i32);
            bits(w, "001010");
        },
        &body,
    )
}

/// The stored elevation of a point made without one (`.` at the
/// elevation prompt).
pub const NO_ELEVATION: f64 = -1.0e20;

/// The next point number setting of the create-points settings node, a
/// long key of the node's settings list (`BL 0, B 1, BL count, count x
/// key` after its children).
const KEY_NEXT_POINT_NUMBER: u32 = 0x0100_5408;

/// The layer setting of the create-points settings node (a soft pointer
/// key: the record is the node's reference in the order of its reference
/// keys).
const KEY_POINT_LAYER: u32 = 0x0F00_5416;

/// One key of a settings list: its key, value, the bit span of the value
/// and, for a key that takes a reference, its index among those.
pub(super) struct SettingKey {
    key: u32,
    value: crate::classes::aec::civil::alignment::KeyValue,
    span: std::ops::Range<usize>,
    /// The key and its value.
    pub(super) whole: std::ops::Range<usize>,
    pub(super) reference: Option<usize>,
}

/// The create-points settings node, its record and its settings list.
fn create_settings(doc: &CadDocument) -> Option<(Handle, NodeTail, Vec<SettingKey>)> {
    let node = Handle::new(settings_node(doc, "AeccCreatePoints")?.0);
    let (tail, keys) = settings_keys(doc, node)?;
    Some((node, tail, keys))
}

/// A settings node's record and its settings list: after the node's
/// children, `BL 0, B 1, BL n, n x key` (keys as class keys).
pub(super) fn settings_keys(doc: &CadDocument, node: Handle) -> Option<(NodeTail, Vec<SettingKey>)> {
    use crate::classes::aec::civil::alignment::{read_key, KeyValue};
    use crate::classes::aec::civil::bits::Bits;
    let tail = read_node(doc, node)?;
    let bytes = bit_bytes(&tail.bits);
    let end = tail.bits.len();
    let mut b = Bits::new(&bytes, 0, end);
    (b.bit_long()? == 0).then_some(())?;
    // `B 0`: the node keeps no settings of its own (the defaults apply).
    if !b.bit()? {
        return Some((tail, Vec::new()));
    }
    let mut keys = Vec::new();
    let mut references = 0;
    for _ in 0..b.bit_long()? {
        let at = b.pos;
        let (key, value) = read_key(&mut b)?;
        let mut k = Bits::new(&bytes, at, end);
        k.bit_long()?;
        let reference = KeyValue::has_reference(key).then(|| {
            references += 1;
            references - 1
        });
        keys.push(SettingKey { key, value, span: k.pos..b.pos, whole: at..b.pos, reference });
    }
    Some((tail, keys))
}

/// The settings of the drawing's point creation tools (the create-points
/// settings node): what the toolbar's parameter table shows under Default
/// Layer, Points Creation, Default Name Format and Point Identity. A
/// setting the node does not keep reads as the application's default.
#[derive(Clone, Debug, PartialEq)]
pub struct PointCreationSettings {
    /// The layer new points go on; `None` for the current layer.
    pub layer: Option<String>,
    /// Local coordinates: 0 easting-northing, 1 northing-easting, 2 x-y,
    /// 3 y-x.
    pub local_coordinates: i32,
    /// Grid coordinates: 0 easting-northing, 1 northing-easting.
    pub grid_coordinates: i32,
    /// Geographic coordinates: 0 latitude-longitude, 1 longitude-latitude.
    pub geographic_coordinates: i32,
    /// Prompt for elevations, point names and descriptions: 0 automatic,
    /// 1 automatic - object, 2 manual, 3 none.
    pub prompt_elevations: i32,
    pub prompt_names: i32,
    pub prompt_descriptions: i32,
    pub default_elevation: f64,
    pub default_description: String,
    /// Match on description parameters ($1, $2, ...).
    pub match_description_parameters: bool,
    pub disable_description_keys: bool,
    pub echo_coordinates: bool,
    /// Name templates, `<[Next Counter(CP)]>` and the like.
    pub point_group_name_template: String,
    pub point_name_template: String,
    pub next_point_number: u32,
    pub use_sequential_numbering: bool,
    pub point_number_offset: u32,
    /// Sequence point numbers from.
    pub start_point_number: u32,
    /// If point numbers are supplied: 0 use, 1 ignore, 2 add an offset.
    pub supplied_numbers: i32,
    pub force_names: bool,
    /// If point numbers already exist: 0 renumber, 1 merge, 2 overwrite,
    /// 3 notify.
    pub existing_numbers: i32,
    /// If point names already exist: 0 use name template, 1 counter,
    /// 3 notify.
    pub existing_names: i32,
    /// If point numbers need to be assigned: 0 use the next point number,
    /// 1 sequence from.
    pub assign_numbers: i32,
}

impl Default for PointCreationSettings {
    fn default() -> Self {
        Self {
            layer: None,
            local_coordinates: 1,
            grid_coordinates: 1,
            geographic_coordinates: 0,
            prompt_elevations: 2,
            prompt_names: 3,
            prompt_descriptions: 2,
            default_elevation: 0.0,
            default_description: String::new(),
            match_description_parameters: true,
            disable_description_keys: false,
            echo_coordinates: true,
            point_group_name_template: "Point Group - (<[Next Counter(CP)]>)".into(),
            point_name_template: "Point - (<[Next Counter(CP)]>)".into(),
            next_point_number: 1,
            use_sequential_numbering: true,
            point_number_offset: 1,
            start_point_number: 100,
            supplied_numbers: 0,
            force_names: false,
            existing_numbers: 3,
            existing_names: 3,
            assign_numbers: 0,
        }
    }
}

// The keys of the create-points settings (measured one by one: PC00-PC23).
const KEY_LOCAL_COORDINATES: u32 = 0x0D00_5401;
const KEY_GRID_COORDINATES: u32 = 0x0D00_5402;
const KEY_GEOGRAPHIC_COORDINATES: u32 = 0x0D00_5403;
const KEY_PROMPT_ELEVATIONS: u32 = 0x0D00_5405;
const KEY_PROMPT_DESCRIPTIONS: u32 = 0x0D00_5406;
const KEY_PROMPT_NAMES: u32 = 0x0D00_5407;
const KEY_USE_SEQUENTIAL: u32 = 0x0300_5409;
const KEY_ECHO_COORDINATES: u32 = 0x0300_540A;
const KEY_DEFAULT_ELEVATION: u32 = 0x0200_540B;
const KEY_DEFAULT_DESCRIPTION: u32 = 0x0400_540C;
const KEY_NUMBER_OFFSET: u32 = 0x0100_540F;
const KEY_START_NUMBER: u32 = 0x0100_5410;
const KEY_SUPPLIED_NUMBERS: u32 = 0x0D00_5411;
const KEY_EXISTING_NUMBERS: u32 = 0x0D00_5412;
const KEY_ASSIGN_NUMBERS: u32 = 0x0D00_5413;
const KEY_MATCH_PARAMETERS: u32 = 0x0300_5414;
const KEY_DISABLE_KEYS: u32 = 0x0300_5415;
const KEY_POINT_NAME_TEMPLATE: u32 = 0x0400_5419;
const KEY_EXISTING_NAMES: u32 = 0x0D00_5420;
const KEY_FORCE_NAMES: u32 = 0x0300_5422;
const KEY_GROUP_NAME_TEMPLATE: u32 = 0x0400_502A;

/// Name template fields as the settings store them (a property id and a
/// format code) and as they read.
const TEMPLATE_FIELDS: &[(&str, &str)] = &[("<[67112990(2449)]>", "<[Next Counter(CP)]>")];

fn template_read(stored: &str) -> String {
    TEMPLATE_FIELDS.iter().fold(stored.to_string(), |t, (code, shown)| t.replace(code, shown))
}

fn template_stored(shown: &str) -> String {
    TEMPLATE_FIELDS.iter().fold(shown.to_string(), |t, (code, shown)| t.replace(shown, code))
}

/// The drawing's point creation settings; `None` when the drawing has no
/// create-points settings node.
pub fn point_creation_settings(doc: &CadDocument) -> Option<PointCreationSettings> {
    use crate::classes::aec::civil::alignment::KeyValue;
    let (_, tail, keys) = create_settings(doc)?;
    let mut s = PointCreationSettings { layer: point_creation_layer(doc), ..Default::default() };
    let mut text = 0;
    for k in &keys {
        let at_text = text;
        if k.key >> 24 == 0x04 {
            text += 1;
        }
        let text_value = || tail.texts.get(at_text).cloned().unwrap_or_default();
        match (k.key, &k.value) {
            (KEY_LOCAL_COORDINATES, KeyValue::Long(v)) => s.local_coordinates = *v,
            (KEY_GRID_COORDINATES, KeyValue::Long(v)) => s.grid_coordinates = *v,
            (KEY_GEOGRAPHIC_COORDINATES, KeyValue::Long(v)) => s.geographic_coordinates = *v,
            (KEY_PROMPT_ELEVATIONS, KeyValue::Long(v)) => s.prompt_elevations = *v,
            (KEY_PROMPT_DESCRIPTIONS, KeyValue::Long(v)) => s.prompt_descriptions = *v,
            (KEY_PROMPT_NAMES, KeyValue::Long(v)) => s.prompt_names = *v,
            (KEY_USE_SEQUENTIAL, KeyValue::Byte(v)) => s.use_sequential_numbering = *v != 0,
            (KEY_ECHO_COORDINATES, KeyValue::Byte(v)) => s.echo_coordinates = *v != 0,
            (KEY_DEFAULT_ELEVATION, KeyValue::Double(v)) => s.default_elevation = *v,
            (KEY_DEFAULT_DESCRIPTION, _) => s.default_description = text_value(),
            (KEY_NEXT_POINT_NUMBER, KeyValue::Long(v)) => s.next_point_number = u32::try_from(*v).ok()?,
            (KEY_NUMBER_OFFSET, KeyValue::Long(v)) => s.point_number_offset = u32::try_from(*v).ok()?,
            (KEY_START_NUMBER, KeyValue::Long(v)) => s.start_point_number = u32::try_from(*v).ok()?,
            (KEY_SUPPLIED_NUMBERS, KeyValue::Long(v)) => s.supplied_numbers = *v,
            (KEY_EXISTING_NUMBERS, KeyValue::Long(v)) => s.existing_numbers = *v,
            (KEY_ASSIGN_NUMBERS, KeyValue::Long(v)) => s.assign_numbers = *v,
            (KEY_MATCH_PARAMETERS, KeyValue::Byte(v)) => s.match_description_parameters = *v != 0,
            (KEY_DISABLE_KEYS, KeyValue::Byte(v)) => s.disable_description_keys = *v != 0,
            (KEY_POINT_NAME_TEMPLATE, _) => s.point_name_template = template_read(&text_value()),
            (KEY_EXISTING_NAMES, KeyValue::Long(v)) => s.existing_names = *v,
            (KEY_FORCE_NAMES, KeyValue::Byte(v)) => s.force_names = *v != 0,
            (KEY_GROUP_NAME_TEMPLATE, _) => s.point_group_name_template = template_read(&text_value()),
            _ => {}
        }
    }
    Some(s)
}

/// Writes the drawing's point creation settings into its create-points
/// settings node: each setting's key is rewritten in place, a name
/// template the node does not keep yet is added (after the node's keys,
/// its text after the texts of the node's other text keys), the layer is
/// the node's layer reference (`None` clears it). Fails when the drawing
/// has no such node, or the layer does not exist.
#[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
pub fn set_point_creation_settings(doc: &mut CadDocument, s: &PointCreationSettings) -> Result<(), DxfError> {
    let bad = || invalid("the create-points settings cannot be written");
    // A drawing without points has no settings tree yet: write it, as the
    // first point does.
    if create_settings(doc).is_none() {
        support(doc)?;
    }
    let (node, tail, keys) = create_settings(doc).ok_or_else(bad)?;
    let layer = match &s.layer {
        Some(name) => doc.layers.get(name).map(|l| l.handle.value()).ok_or_else(|| invalid("layer does not exist"))?,
        None => 0,
    };
    let long = |v: i32| bit_long_text(v);
    let byte = |b: bool| format!("{:08b}", u8::from(b));
    let double = |v: f64| -> String {
        if v.to_bits() == 0 {
            "10".into()
        } else if v == 1.0 {
            "01".into()
        } else {
            std::iter::once("00".to_string()).chain(v.to_le_bytes().iter().map(|b| format!("{b:08b}"))).collect()
        }
    };
    let values_of = |s: &PointCreationSettings| -> Vec<(u32, String)> { vec![
        (KEY_LOCAL_COORDINATES, long(s.local_coordinates)),
        (KEY_GRID_COORDINATES, long(s.grid_coordinates)),
        (KEY_GEOGRAPHIC_COORDINATES, long(s.geographic_coordinates)),
        (KEY_PROMPT_ELEVATIONS, long(s.prompt_elevations)),
        (KEY_PROMPT_DESCRIPTIONS, long(s.prompt_descriptions)),
        (KEY_PROMPT_NAMES, long(s.prompt_names)),
        (KEY_USE_SEQUENTIAL, byte(s.use_sequential_numbering)),
        (KEY_ECHO_COORDINATES, byte(s.echo_coordinates)),
        (KEY_DEFAULT_ELEVATION, double(s.default_elevation)),
        (KEY_NEXT_POINT_NUMBER, long(s.next_point_number as i32)),
        (KEY_NUMBER_OFFSET, long(s.point_number_offset as i32)),
        (KEY_START_NUMBER, long(s.start_point_number as i32)),
        (KEY_SUPPLIED_NUMBERS, long(s.supplied_numbers)),
        (KEY_EXISTING_NUMBERS, long(s.existing_numbers)),
        (KEY_ASSIGN_NUMBERS, long(s.assign_numbers)),
        (KEY_MATCH_PARAMETERS, byte(s.match_description_parameters)),
        (KEY_DISABLE_KEYS, byte(s.disable_description_keys)),
        (KEY_EXISTING_NAMES, long(s.existing_names)),
        (KEY_FORCE_NAMES, byte(s.force_names)),
    ] };
    let values = values_of(s);
    let texts: Vec<(u32, String)> = vec![
        (KEY_DEFAULT_DESCRIPTION, s.default_description.clone()),
        (KEY_POINT_NAME_TEMPLATE, template_stored(&s.point_name_template)),
        (KEY_GROUP_NAME_TEMPLATE, template_stored(&s.point_group_name_template)),
    ];
    let defaults = PointCreationSettings::default();
    let mut list = String::new();
    let mut new_texts = Vec::new();
    let mut count = 0usize;
    for k in &keys {
        let key_bits = &tail.bits[k.whole.start..k.span.start];
        count += 1;
        if let Some((_, v)) = values.iter().find(|(key, _)| *key == k.key) {
            list += key_bits;
            list += v;
            continue;
        }
        list += &tail.bits[k.whole.clone()];
        if k.key >> 24 == 0x04 {
            let at = new_texts.len();
            new_texts.push(texts.iter().find(|(key, _)| *key == k.key).map_or_else(|| tail.texts.get(at).cloned().unwrap_or_default(), |t| t.1.clone()));
        }
    }
    // Settings the node does not keep, when they are not the defaults: a
    // node without settings of its own (`B 0`) keeps none.
    for ((key, v), (_, default)) in values.iter().zip(values_of(&defaults)) {
        if *v != default && !keys.iter().any(|k| k.key == *key) {
            list += &bit_long_text(*key as i32);
            list += v;
            count += 1;
        }
    }
    if s.default_description != defaults.default_description && !keys.iter().any(|k| k.key == KEY_DEFAULT_DESCRIPTION) {
        list += &bit_long_text(KEY_DEFAULT_DESCRIPTION as i32);
        new_texts.push(s.default_description.clone());
        count += 1;
    }
    let add_layer = layer != 0 && !keys.iter().any(|k| k.key == KEY_POINT_LAYER);
    if add_layer {
        list += &bit_long_text(KEY_POINT_LAYER as i32);
        count += 1;
    }
    // Name templates the node does not keep, when they are not the
    // defaults.
    for (key, shown, default) in [
        (KEY_POINT_NAME_TEMPLATE, &s.point_name_template, &defaults.point_name_template),
        (KEY_GROUP_NAME_TEMPLATE, &s.point_group_name_template, &defaults.point_group_name_template),
    ] {
        if shown != default && !keys.iter().any(|k| k.key == key) {
            list += &bit_long_text(key as i32);
            new_texts.push(template_stored(shown));
            count += 1;
        }
    }
    let text_keys = keys.iter().filter(|k| k.key >> 24 == 0x04).count();
    new_texts.extend(tail.texts.iter().skip(text_keys).cloned());
    // The `BL 0, B` before the count, as stored.
    let (head, kept, after_count) = {
        let bytes = bit_bytes(&tail.bits);
        let mut b = crate::classes::aec::civil::bits::Bits::new(&bytes, 0, tail.bits.len());
        b.bit_long().ok_or_else(bad)?;
        let kept = b.bit().ok_or_else(bad)?;
        let head = b.pos;
        if kept {
            b.bit_long().ok_or_else(bad)?;
        }
        (head, kept, b.pos)
    };
    let bits_text = if kept {
        let end = keys.last().map_or(after_count, |k| k.whole.end);
        format!("{}{}{}{}", &tail.bits[..head], bit_long_text(count as i32), list, &tail.bits[end..])
    } else if count == 0 {
        return Ok(());
    } else {
        // A node with settings of its own: `B 1`, the count and the keys,
        // then a `B 0` before what followed (as the application writes it).
        format!("{}1{}{}0{}", &tail.bits[..head - 1], bit_long_text(count as i32), list, &tail.bits[head..])
    };
    let layer_ref = keys.iter().find(|k| k.key == KEY_POINT_LAYER).and_then(|k| k.reference);
    let mut refs_tail: Vec<Ref> = tail.refs.iter().enumerate().map(|(i, r)| Ref(r.0, if Some(i) == layer_ref { layer } else { r.1 })).collect();
    if add_layer {
        refs_tail.push(soft_pointer(layer));
    }
    let o = object(doc, node).ok_or_else(bad)?;
    let (dxf, owner, reactors) = (o.dxf_name.clone(), o.owner, o.reactors.clone());
    let mut refs: Vec<Ref> = tail.children.iter().map(|c| soft_owner(c.1)).collect();
    refs.extend(refs_tail);
    let mut strings = tail.own;
    strings.extend(tail.names);
    strings.extend(new_texts);
    put_object(
        doc,
        &dxf,
        node,
        owner,
        reactors,
        |w| {
            w.write_bit_long(tail.key);
            w.write_bit_long(tail.children.len() as i32);
            for c in &tail.children {
                w.write_bit_long(c.0);
            }
            bits(w, &bits_text);
        },
        Body { refs, strings },
    )
}

/// Root settings: whether the drawing's coordinate transformation (its
/// geographic data's local-to-grid transformation) is applied.
const KEY_APPLY_TRANSFORMATION: u32 = 0x0303_448C;

/// Whether the drawing settings apply the drawing's coordinate
/// transformation (local to grid coordinates); `None` when the drawing has
/// no root settings node or the node keeps no such setting.
pub fn transformation_applied(doc: &CadDocument) -> Option<bool> {
    use crate::classes::aec::civil::alignment::KeyValue;
    let node = doc.objects.iter().find_map(|(h, o)| match o {
        crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_ROOT_SETTINGS_NODE" => Some(*h),
        _ => None,
    })?;
    let (_, keys) = settings_keys(doc, node)?;
    match keys.into_iter().find(|k| k.key == KEY_APPLY_TRANSFORMATION)?.value {
        KeyValue::Byte(b) => Some(b != 0),
        _ => None,
    }
}

/// The precisions (decimal places) the drawing's ambient settings give
/// each kind of value: the root settings' keys (measured: setting each of
/// the nineteen to its own value changes its word alone; the metric
/// template keeps distance 3, elevation 3, grade 2, slope 2, Corridor-5c
/// acceleration 3, angle 4, area 2, coordinate 4, dimension 3, direction
/// 6, distance 4, elevation 3, grade 3, grade/slope 3, grid coordinate 4,
/// latitude/longitude 6, pressure 2, slope 3, speed 0, station 2, time 3,
/// unitless 4, volume 2). `None` for a precision the drawing does not
/// keep (the application's default applies).
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct AmbientPrecision {
    pub distance: Option<u32>,
    pub elevation: Option<u32>,
    pub grade: Option<u32>,
    pub slope: Option<u32>,
    pub acceleration: Option<u32>,
    pub angle: Option<u32>,
    pub area: Option<u32>,
    pub coordinate: Option<u32>,
    pub dimension: Option<u32>,
    pub direction: Option<u32>,
    pub grade_slope: Option<u32>,
    pub grid_coordinate: Option<u32>,
    pub lat_long: Option<u32>,
    pub pressure: Option<u32>,
    pub speed: Option<u32>,
    pub station: Option<u32>,
    pub time: Option<u32>,
    pub unitless: Option<u32>,
    pub volume: Option<u32>,
    /// How angles are written: 2707 decimal degrees (`0.5000`), 2708 the
    /// degrees padded to three digits (`000.5000`) (measured: the metric
    /// template keeps 2708, Corridor-5c 2707; direction and
    /// latitude/longitude keep the same word beside theirs).
    pub angle_format: Option<u32>,
    /// How directions are written: 2468 decimal degrees (`30.000000
    /// (d)`), 2469 degrees, minutes and seconds (`30°00'00"`), 2470 the
    /// same spaced (`30° 00' 00"`), 2471 packed in a decimal (`30.0000
    /// (dms)`) (measured: the format set to each in turn changes this word
    /// alone).
    pub direction_format: Option<u32>,
}

pub fn ambient_precision(doc: &CadDocument) -> AmbientPrecision {
    use crate::classes::aec::civil::alignment::KeyValue;
    let node = doc.objects.iter().find_map(|(h, o)| match o {
        crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_ROOT_SETTINGS_NODE" => Some(*h),
        _ => None,
    });
    let keys = node.and_then(|n| settings_keys(doc, n)).map(|k| k.1).unwrap_or_default();
    let get = |key: u32| match keys.iter().find(|k| k.key == key)?.value {
        KeyValue::Long(v) => u32::try_from(v).ok(),
        _ => None,
    };
    AmbientPrecision {
        distance: get(0x0103_4081),
        elevation: get(0x0103_40C1),
        grade: get(0x0103_4581),
        slope: get(0x0103_4281),
        acceleration: get(0x0103_4341),
        angle: get(0x0103_4181),
        area: get(0x0103_4101),
        coordinate: get(0x0103_4041),
        dimension: get(0x0103_4541),
        direction: get(0x0103_41C1),
        grade_slope: get(0x0103_4241),
        grid_coordinate: get(0x0103_4061),
        lat_long: get(0x0103_4201),
        pressure: get(0x0103_47C1),
        speed: get(0x0103_4301),
        station: get(0x0103_42C1),
        time: get(0x0103_46C1),
        unitless: get(0x0103_4401),
        volume: get(0x0103_4141),
        angle_format: match keys.iter().find(|k| k.key == 0x0D03_4191).map(|k| &k.value) {
            Some(KeyValue::Long(v)) => u32::try_from(*v).ok(),
            _ => None,
        },
        direction_format: match keys.iter().find(|k| k.key == 0x0D03_41C3).map(|k| &k.value) {
            Some(KeyValue::Long(v)) => u32::try_from(*v).ok(),
            _ => None,
        },
    }
}

/// The weed vertices settings a drawing keeps (its `AeccWeedFeatures`
/// command node), the values the Weed Vertices window starts with for
/// feature lines from objects and from an alignment alike (measured: the
/// metric template keeps angle 0.5 degrees, grade 0.2%, length 10 and 3D
/// distance 0.1, which the window shows from objects; Corridor-5c keeps
/// grade 0.01% and length 5, which it shows from an alignment and from
/// objects). Angle in radians, grade as a ratio.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct WeedSettings {
    pub angle_on: bool,
    pub angle: f64,
    pub grade_on: bool,
    pub grade: f64,
    pub length_on: bool,
    pub length: f64,
    pub distance_on: bool,
    pub distance: f64,
}

/// The drawing's weed vertices settings; `None` when the drawing has no
/// such node.
pub fn weed_settings(doc: &CadDocument) -> Option<WeedSettings> {
    use crate::classes::aec::civil::alignment::KeyValue;
    let (_, keys) = settings_keys(doc, Handle::new(settings_node(doc, "AeccWeedFeatures")?.0))?;
    let double = |key: u32| match keys.iter().find(|k| k.key == key)?.value {
        KeyValue::Double(v) => Some(v),
        _ => None,
    };
    // ponytail: the switches 0x133..0x136 are taken in the values' order
    // (all on in every drawing measured).
    let on = |key: u32| !matches!(keys.iter().find(|k| k.key == key).map(|k| &k.value), Some(KeyValue::Byte(0)));
    Some(WeedSettings {
        angle_on: on(0x0303_8133),
        angle: double(0x0203_8130)?,
        grade_on: on(0x0303_8134),
        grade: double(0x0203_8131)?,
        length_on: on(0x0303_8135),
        length: double(0x0203_8132)?,
        distance_on: on(0x0303_8136),
        distance: double(0x0203_8137)?,
    })
}

/// The create-points settings node, its record and the bit span of the
/// next point number's value in the record's tail, with the value.
fn next_number_setting(doc: &CadDocument) -> Option<(Handle, NodeTail, std::ops::Range<usize>, u32)> {
    let (node, tail, keys) = create_settings(doc)?;
    let k = keys.into_iter().find(|k| k.key == KEY_NEXT_POINT_NUMBER)?;
    let crate::classes::aec::civil::alignment::KeyValue::Long(v) = k.value else { return None };
    Some((node, tail, k.span, u32::try_from(v).ok()?))
}

/// The layer the drawing's point creation settings put new points on;
/// `None` when they name none (the current layer then).
pub fn point_creation_layer(doc: &CadDocument) -> Option<String> {
    let (_, tail, keys) = create_settings(doc)?;
    let index = keys.iter().find(|k| k.key == KEY_POINT_LAYER)?.reference?;
    let handle = tail.refs.get(index)?.1;
    doc.layers.iter().find(|l| l.handle.value() == handle).map(|l| l.name.clone())
}

/// `bits` ("0"/"1" text, first bit first) packed into bytes.
pub(super) fn bit_bytes(bits: &str) -> Vec<u8> {
    bits.as_bytes().chunks(8).map(|c| c.iter().enumerate().fold(0u8, |b, (i, d)| b | (u8::from(*d == b'1') << (7 - i)))).collect()
}

/// A bit long as "0"/"1" text.
fn bit_long_text(v: i32) -> String {
    match v {
        0 => "10".to_string(),
        1..=255 => format!("01{v:08b}"),
        _ => std::iter::once("00".to_string()).chain(v.to_le_bytes().iter().map(|b| format!("{b:08b}"))).collect(),
    }
}

/// Sets the drawing's next point number when its create-points settings
/// keep one (a drawing without the setting leaves it to the application).
fn set_next_number(doc: &mut CadDocument, next: u32) -> Result<(), DxfError> {
    let Some((node, n, span, _)) = next_number_setting(doc) else { return Ok(()) };
    #[expect(clippy::string_slice, reason = "bit strings hold only '0' and '1'")]
    let bits_text = format!("{}{}{}", &n.bits[..span.start], bit_long_text(next as i32), &n.bits[span.end..]);
    let o = object(doc, node).ok_or_else(|| invalid("settings node cannot be read"))?;
    let (dxf, owner, reactors) = (o.dxf_name.clone(), o.owner, o.reactors.clone());
    let mut refs: Vec<Ref> = n.children.iter().map(|c| soft_owner(c.1)).collect();
    refs.extend(n.refs);
    let mut strings = n.own;
    strings.extend(n.names);
    strings.extend(n.texts);
    put_object(
        doc,
        &dxf,
        node,
        owner,
        reactors,
        |w| {
            w.write_bit_long(n.key);
            w.write_bit_long(n.children.len() as i32);
            for c in &n.children {
                w.write_bit_long(c.0);
            }
            bits(w, &bits_text);
        },
        Body { refs, strings },
    )
}

/// The number a new point takes: the drawing's next point number setting
/// (the first free number from it), else one above the highest.
fn next_number(doc: &CadDocument, points: &[CogoPoint]) -> u32 {
    let used = |n: u32| points.iter().any(|p| p.number == n);
    let mut n = next_number_setting(doc).map(|s| s.3).filter(|n| *n > 0).unwrap_or_else(|| points.iter().map(|p| p.number).max().unwrap_or(0) + 1);
    while used(n) {
        n += 1;
    }
    n
}

/// Adds a COGO point as the point creation commands do: it takes the
/// drawing's next point number and advances it, and has no point or label
/// style of its own (its point group's draw it). `position.z` is
/// [`NO_ELEVATION`] for a point without an elevation. Returns the point and
/// its number.
pub fn create_cogo_point(doc: &mut CadDocument, position: Vector3, description: Option<&str>, layer: Option<&str>) -> Result<(Handle, u32), DxfError> {
    if !finite(position) {
        return Err(invalid("point position must be finite"));
    }
    if layer.is_some_and(|l| doc.layers.get(l).is_none()) {
        return Err(invalid("layer does not exist"));
    }
    let mut points = cogo_points(doc);
    let number = next_number(doc, &points);
    let s = support(doc)?;
    points.push(CogoPoint { number, position, description: description.map(str::to_string), ..Default::default() });
    store(doc, &s, &points)?;
    let point = put_point(doc, None, number, layer)?;
    set_next_number(doc, number + 1)?;
    Ok((point, number))
}

/// Changes a point's number, position and description.
pub fn set_cogo_point(doc: &mut CadDocument, point: Handle, number: u32, position: Vector3, description: Option<&str>) -> Result<(), DxfError> {
    if !finite(position) || number == 0 || number > i32::MAX as u32 {
        return Err(invalid("point number or position is invalid"));
    }
    let old = point_number(doc, point)?;
    let mut points = cogo_points(doc);
    if number != old && points.iter().any(|p| p.number == number) {
        return Err(invalid("point number already used"));
    }
    let p = points.iter_mut().find(|p| p.number == old).ok_or_else(|| invalid("point is not in the database"))?;
    p.number = number;
    p.position = position;
    p.description = description.map(str::to_string);
    let s = support(doc)?;
    store(doc, &s, &points)?;
    put_point(doc, Some(point), number, None).map(|_| ())
}

/// Moves many points at once: as [`set_cogo_point`] for each, keeping its
/// number and description, but the point database is read and written once.
/// A refusal (a position that is not finite, a point moved twice or not in
/// the database) leaves the drawing as it was.
pub fn set_cogo_point_positions(doc: &mut CadDocument, positions: &[(Handle, Vector3)]) -> Result<(), DxfError> {
    if positions.is_empty() {
        return Ok(());
    }
    let mut given = std::collections::HashMap::with_capacity(positions.len());
    for &(point, position) in positions {
        if !finite(position) {
            return Err(invalid("point position must be finite"));
        }
        if given.insert(point_number(doc, point)?, position).is_some() {
            return Err(invalid("a point is moved twice"));
        }
    }
    let mut points = cogo_points(doc);
    for p in &mut points {
        if let Some(position) = given.remove(&p.number) {
            p.position = position;
        }
    }
    if !given.is_empty() {
        return Err(invalid("point is not in the database"));
    }
    let s = support(doc)?;
    store(doc, &s, &points)
}

/// Names a point (`None` removes its name). Names are unique in the
/// drawing, case ignored.
pub fn set_cogo_point_name(doc: &mut CadDocument, point: Handle, name: Option<&str>) -> Result<(), DxfError> {
    set_cogo_point_names(doc, &[(point, name)])
}

/// Names many points at once: as [`set_cogo_point_name`] for each, but the
/// point database is read and written once, so a point file of thousands of
/// named points takes one pass instead of one per point. The names are
/// unique once all of them are given, so two points can swap theirs. A
/// refusal (an empty name, one another point has, a point named twice or not
/// in the database) leaves the drawing as it was.
pub fn set_cogo_point_names(doc: &mut CadDocument, names: &[(Handle, Option<&str>)]) -> Result<(), DxfError> {
    if names.is_empty() {
        return Ok(());
    }
    let mut given = std::collections::HashMap::with_capacity(names.len());
    let mut wanted = std::collections::HashSet::with_capacity(names.len());
    for &(point, name) in names {
        if name.is_some_and(|n| n.trim().is_empty()) {
            return Err(invalid("a point name needs text"));
        }
        if name.is_some_and(|n| !wanted.insert(n.to_ascii_lowercase())) {
            return Err(invalid("point name already used"));
        }
        if given.insert(point_number(doc, point)?, name).is_some() {
            return Err(invalid("a point is named twice"));
        }
    }
    let mut points = cogo_points(doc);
    for p in &mut points {
        if let Some(name) = given.remove(&p.number) {
            p.name = name.map(str::to_string);
        } else if p.name.as_deref().is_some_and(|n| wanted.contains(&n.to_ascii_lowercase())) {
            return Err(invalid("point name already used"));
        }
    }
    if !given.is_empty() {
        return Err(invalid("point is not in the database"));
    }
    let s = support(doc)?;
    store(doc, &s, &points)
}

/// Gives a point the label style `style` (an `AECC_LABEL_COLLECTOR_STYLE`
/// of the drawing's point label styles).
pub fn set_cogo_point_label_style(doc: &mut CadDocument, point: Handle, style: Handle) -> Result<(), DxfError> {
    if object(doc, style).is_none_or(|o| o.dxf_name != "AECC_LABEL_COLLECTOR_STYLE") {
        return Err(invalid("not a label style"));
    }
    let number = point_number(doc, point)?;
    let mut points = cogo_points(doc);
    let p = points.iter_mut().find(|p| p.number == number).ok_or_else(|| invalid("point is not in the database"))?;
    p.label_style = style.value();
    let s = support(doc)?;
    store(doc, &s, &points)
}

/// Removes the point's own label style, the application's `LabelStyleId
/// = ObjectId.Null` (the appcheck3 `LN_cogopoint_labeloff_1.dwg` stage,
/// md5 `db588c8356266ed764cb80eefa22bc0f`): the point leaves the
/// database's labelled list and reads back the point group's label
/// style. The application's saved label-off is the `AECC_POINT_NODE`
/// record's alone — 56 -> 51 bytes, md5 `60b9570a…` -> `c916896a…`,
/// while the `AECC_COGO_POINT` entity record stays byte-identical and
/// the `_All Points` group record is left as the stage has it — so this
/// rewrites the point database record only.
pub fn remove_cogo_point_label(doc: &mut CadDocument, point: Handle) -> Result<(), DxfError> {
    let number = point_number(doc, point)?;
    let mut points = cogo_points(doc);
    let p = points.iter_mut().find(|p| p.number == number).ok_or_else(|| invalid("point is not in the database"))?;
    p.label_style = 0;
    let s = support(doc)?;
    let root = root(doc).ok_or_else(|| invalid("drawing has no root tree node"))?;
    let keys = super::user_properties::property_keys(doc, s.class_node);
    write_database(doc, s.database, root, &points, s.class_node, &keys)
}

/// Removes a point from the drawing and from the database.
pub fn remove_cogo_point(doc: &mut CadDocument, point: Handle) -> Result<(), DxfError> {
    let number = point_number(doc, point)?;
    let s = support(doc)?;
    let points: Vec<CogoPoint> = cogo_points(doc).into_iter().filter(|p| p.number != number).collect();
    store(doc, &s, &points)?;
    doc.remove_entity(point);
    Ok(())
}

pub(super) fn point_number(doc: &CadDocument, point: Handle) -> Result<u32, DxfError> {
    match doc.get_entity(point) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(d) => d.cogo_point_number(),
            _ => None,
        },
        _ => None,
    }
    .ok_or_else(|| invalid("handle is not a COGO point"))
}

/// The elevation limits of a command's build options (keys 0x03012B05
/// exclude below, 0x02012B06 minimum, 0x03012B07 exclude above, 0x02012B08
/// maximum) in the settings node named `command`, a key it lacks taken from
/// the nodes it inherits from (its owners). No limits when no node keeps
/// them.
pub(super) fn command_elevation_limits(doc: &CadDocument, command: &str) -> crate::classes::aec::civil::ElevationLimits {
    use crate::classes::aec::civil::alignment::KeyValue;
    use crate::classes::aec::civil::ElevationLimits;
    let mut at = settings_node(doc, command).map(|n| Handle::new(n.0));
    let (mut below, mut minimum, mut above, mut maximum) = (None, None, None, None);
    while let Some(node) = at {
        for k in settings_keys(doc, node).map(|(_, keys)| keys).unwrap_or_default() {
            match (k.key, k.value) {
                (0x0301_2B05, KeyValue::Byte(v)) => below = below.or(Some(v != 0)),
                (0x0201_2B06, KeyValue::Double(v)) => minimum = minimum.or(Some(v)),
                (0x0301_2B07, KeyValue::Byte(v)) => above = above.or(Some(v != 0)),
                (0x0201_2B08, KeyValue::Double(v)) => maximum = maximum.or(Some(v)),
                _ => {}
            }
        }
        at = object(doc, node).map(|o| o.owner).filter(|o| object(doc, *o).is_some_and(|a| a.dxf_name == "AECC_SETTINGS_NODE"));
    }
    let flag = |on: Option<bool>, f: i32| if on == Some(true) { f } else { 0 };
    ElevationLimits { flags: flag(below, ElevationLimits::EXCLUDE_MINIMUM) | flag(above, ElevationLimits::EXCLUDE_MAXIMUM), minimum: minimum.unwrap_or(0.0), maximum: maximum.unwrap_or(0.0) }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// A drawing with stand-in settings and class nodes (not the reference
    /// application's records: only the texts and references the point
    /// writer looks up) and two stand-in style objects.
    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let root = ensure_civil(&mut doc).unwrap();
        let [point_style, label_style, points, create, class] = [(); 5].map(|_| doc.allocate_handle());
        let node = |name: &str, refs: Vec<u64>| Body { refs: refs.into_iter().map(hard_pointer).collect(), strings: vec![name.into()] };
        put_object(&mut doc, "AECC_SETTINGS_NODE", point_style, root, Vec::new(), |_| {}, node("style", vec![])).unwrap();
        put_object(&mut doc, "AECC_SETTINGS_NODE", label_style, root, Vec::new(), |_| {}, node("label", vec![])).unwrap();
        put_object(&mut doc, "AECC_SETTINGS_NODE", points, root, Vec::new(), |_| {}, node("AeccPoints", vec![label_style.value(), point_style.value()])).unwrap();
        put_object(&mut doc, "AECC_SETTINGS_NODE", create, root, Vec::new(), |_| {}, node("AeccCreatePoints", vec![])).unwrap();
        put_object(&mut doc, "AECC_CLASS_NODE", class, root, Vec::new(), |_| {}, node("AeccDbCogoPoint", vec![])).unwrap();
        doc
    }

    /// The create-points settings read from their keys and written back
    /// in place, a name template the node does not keep added.
    #[test]
    fn creation_settings_of_a_node_without_settings() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let root = ensure_civil(&mut doc).unwrap();
        let h = doc.allocate_handle();
        // `BL 0, B 0, BL 0`, as a new drawing's settings tree writes it.
        put_object(
            &mut doc,
            "AECC_SETTINGS_NODE",
            h,
            root,
            Vec::new(),
            |w| {
                w.write_bit_long(0x8000_1234u32 as i32);
                w.write_bit_long(0);
                bits(w, "10010");
            },
            Body { refs: Vec::new(), strings: vec!["AeccCreatePoints".into(), String::new()] },
        )
        .unwrap();
        assert_eq!(point_creation_settings(&doc).unwrap(), PointCreationSettings::default());
        // Defaults write nothing.
        set_point_creation_settings(&mut doc, &PointCreationSettings::default()).unwrap();
        let t = PointCreationSettings {
            prompt_descriptions: 0,
            prompt_elevations: 3,
            default_description: "OTO".into(),
            default_elevation: 7.5,
            next_point_number: 50,
            layer: Some("0".into()),
            ..Default::default()
        };
        set_point_creation_settings(&mut doc, &t).unwrap();
        assert_eq!(point_creation_settings(&round_trip(&doc)).unwrap(), t);
    }

    #[test]
    fn creation_settings_read_and_write() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let root = ensure_civil(&mut doc).unwrap();
        let h = doc.allocate_handle();
        let list = [KEY_LOCAL_COORDINATES, 1, KEY_DEFAULT_DESCRIPTION, KEY_POINT_LAYER].map(|v| bit_long_text(v as i32)).concat();
        put_object(
            &mut doc,
            "AECC_SETTINGS_NODE",
            h,
            root,
            Vec::new(),
            |w| {
                w.write_bit_long(0x8000_1234u32 as i32);
                w.write_bit_long(0);
                bits(w, &format!("101{}{list}", bit_long_text(3)));
            },
            Body { refs: vec![soft_pointer(0)], strings: vec!["AeccCreatePoints".into(), String::new(), "D".into(), String::new()] },
        )
        .unwrap();
        let s = point_creation_settings(&doc).unwrap();
        assert_eq!((s.local_coordinates, s.default_description.as_str(), s.layer.clone()), (1, "D", None));
        let t = PointCreationSettings {
            local_coordinates: 3,
            default_description: "E".into(),
            layer: Some("0".into()),
            point_name_template: "P <[Next Counter(CP)]>".into(),
            ..s
        };
        set_point_creation_settings(&mut doc, &t).unwrap();
        assert_eq!(point_creation_settings(&round_trip(&doc)).unwrap(), t);
    }

    fn round_trip(doc: &CadDocument) -> CadDocument {
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        let n = N.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path = std::env::temp_dir().join(format!("civil-points-{}-{n}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn handle_of(doc: &CadDocument, number: u32) -> Handle {
        doc.entities()
            .find_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(d) if d.cogo_point_number() == Some(number) => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            })
            .unwrap()
    }

    #[test]
    fn a_new_drawing_gets_its_point_style_and_settings() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        add_cogo_point(&mut doc, Some(1), Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let back = round_trip(&doc);
        let style = cogo_points(&back)[0].style;
        assert_ne!(style, 0);
        // The default point label style of the label styles a new drawing
        // gets.
        assert_eq!(cogo_points(&back)[0].label_style, super::super::labels::default_label_style(&back, super::super::labels::POINT_LABELS).unwrap());
        for key in [31, 5, 45] {
            assert!(root_node(&back, key).is_some(), "root key {key}");
        }
        // The written style reads back with its six components and marker.
        let o = object(&back, Handle::new(style)).unwrap();
        let (data, start, end) = o.main_stream().unwrap();
        let handles = o.decode().handles;
        let components = crate::classes::aec::civil::style::components(data, start, end, &handles);
        assert_eq!(components.len(), 6);
        assert!(components[0].visible && !components[2].visible);
        assert_eq!(crate::classes::aec::civil::style::marker(data, start, end).map(|m| (m.kind, m.absolute)), Some((3, false)));
    }

    #[test]
    fn many_points_are_added_at_once() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        add_cogo_point(&mut doc, Some(2), Vector3::new(0.0, 0.0, 0.0), None, None, None).unwrap();
        let new = [
            (Some(10), Vector3::new(1.0, 2.0, 3.0), Some("IPS")),
            (Some(2), Vector3::new(4.0, 5.0, 6.0), None),
            (Some(10), Vector3::new(7.0, 8.0, 9.0), None),
            (None, Vector3::new(1.0, 1.0, 1.0), None),
        ];
        let handles = add_cogo_points(&mut doc, &new, None).unwrap();
        assert_eq!(handles.len(), 4);
        let back = round_trip(&doc);
        let mut numbers: Vec<u32> = cogo_points(&back).iter().map(|p| p.number).collect();
        numbers.sort_unstable();
        // The used 2 and the repeated 10 take the next numbers.
        assert_eq!(numbers, [2, 10, 11, 12, 13]);
        let p = cogo_points(&back).into_iter().find(|p| p.number == 10).unwrap();
        assert_eq!((p.position.z, p.description.as_deref()), (3.0, Some("IPS")));
        assert_ne!(p.style, 0);
    }

    #[test]
    fn creation_settings_are_written_to_a_drawing_without_points() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let mut s = point_creation_settings(&doc).unwrap_or_default();
        s.layer = Some("0".into());
        set_point_creation_settings(&mut doc, &s).unwrap();
        assert_eq!(point_creation_layer(&round_trip(&doc)).as_deref(), Some("0"));
    }

    #[test]
    fn created_points_take_the_next_number_and_their_groups_styles() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        add_cogo_point(&mut doc, Some(4), Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let (_, n) = create_cogo_point(&mut doc, Vector3::new(5.0, 6.0, NO_ELEVATION), Some("D 3"), None).unwrap();
        assert_eq!(n, 5);
        let back = round_trip(&doc);
        let p = cogo_points(&back).into_iter().find(|p| p.number == 5).unwrap();
        assert_eq!((p.style, p.label_style, p.position.z, p.description.as_deref()), (0, 0, NO_ELEVATION, Some("D 3")));
        // A written tree keeps no settings of its own: no layer is named.
        assert_eq!(point_creation_layer(&back), None);
    }

    #[test]
    fn description_formats_read_back_and_survive_a_new_point() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        create_cogo_point(&mut doc, Vector3::new(1.0, 2.0, 3.0), Some("TREE OAK"), None).unwrap();
        create_cogo_point(&mut doc, Vector3::new(4.0, 2.0, 3.0), Some("TREE"), None).unwrap();
        let mut points = cogo_points(&doc);
        // Equal formats share one text id, as the application writes them.
        points[0].description_format = Some("$0 KEY".into());
        points[1].description_format = Some("$0 KEY".into());
        store_points(&mut doc, &points).unwrap();
        create_cogo_point(&mut doc, Vector3::new(7.0, 2.0, 3.0), Some("X"), None).unwrap();
        let back = cogo_points(&round_trip(&doc));
        let formats: Vec<Option<&str>> = back.iter().map(|p| p.description_format.as_deref()).collect();
        assert_eq!(formats, [Some("$0 KEY"), Some("$0 KEY"), None]);
        assert_eq!(back[0].description.as_deref(), Some("TREE OAK"));
        assert_eq!(back[0].full_description().as_deref(), Some("TREE KEY"));
        let mh = CogoPoint { description: Some("MH1".into()), description_format: Some("MANHOLE $1".into()), ..back[2].clone() };
        assert_eq!(mh.full_description().as_deref(), Some("MANHOLE "));
    }

    #[test]
    fn pinned_labels_and_label_text_overrides_survive_a_rewrite() {
        use crate::classes::aec::civil::LabelTextOverride;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        create_cogo_point(&mut doc, Vector3::new(1.0, 2.0, 3.0), Some("A"), None).unwrap();
        create_cogo_point(&mut doc, Vector3::new(4.0, 2.0, 3.0), Some("B"), None).unwrap();
        let mut points = cogo_points(&doc);
        points[0].marker_flags |= 0x0800;
        points[0].label_offsets = vec![(63, Vector3::new(6.0, 4.5, 3.0))];
        let overrides = vec![
            LabelTextOverride { component: 0x24BA, justification: 4, text: "OVR8".into() },
            LabelTextOverride { component: 0x24BB, justification: 6, text: String::new() },
        ];
        points[1].label_text_overrides = overrides.clone();
        store_points(&mut doc, &points).unwrap();
        let back = cogo_points(&round_trip(&doc));
        assert_eq!(back.len(), 2);
        assert_eq!(back[0].marker_flags & 0x0800, 0x0800);
        assert_eq!(back[0].label_offsets, points[0].label_offsets);
        assert_eq!(back[1].label_text_overrides, overrides);
        assert_eq!(back[1].description.as_deref(), Some("B"));
    }

    #[test]
    fn bit_long_text_reads_back() {
        for v in [0, 1, 255, 256, 1234, 777_777, -5] {
            let t = bit_long_text(v);
            let bytes = bit_bytes(&t);
            assert_eq!(crate::classes::aec::civil::bits::Bits::new(&bytes, 0, t.len()).bit_long(), Some(v));
        }
    }

    #[test]
    fn a_tree_without_point_styles_is_refused_unchanged() {
        let mut doc = CadDocument::new();
        let root = ensure_civil(&mut doc).unwrap();
        let styles = doc.allocate_handle();
        put_object(&mut doc, "AECC_TREE_NODE", styles, root, Vec::new(), |_| {}, Body { refs: Vec::new(), strings: Vec::new() }).unwrap();
        set_root_entry(&mut doc, 31, styles).unwrap();
        let before = doc.objects.len();
        add_cogo_point(&mut doc, None, Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap_err();
        assert_eq!(doc.objects.len(), before);
    }

    #[test]
    fn points_round_trip() {
        let mut doc = drawing();
        add_cogo_point(&mut doc, Some(1), Vector3::new(100.0, 200.0, 10.0), Some("TEST"), None, None).unwrap();
        add_cogo_point(&mut doc, None, Vector3::new(150.0, 250.0, 12.0), None, None, None).unwrap();
        add_cogo_point(&mut doc, Some(5), Vector3::new(200.0, 210.0, 14.0), Some("TEST"), None, None).unwrap();
        add_cogo_point(&mut doc, Some(5), Vector3::ZERO, None, None, None).unwrap_err();
        add_cogo_point(&mut doc, None, Vector3::new(f64::NAN, 0.0, 0.0), None, None, None).unwrap_err();
        let back = round_trip(&doc);
        let points = cogo_points(&back);
        let summary: Vec<_> = points.iter().map(|p| (p.number, p.position, p.description.clone())).collect();
        assert_eq!(
            summary,
            vec![
                (1, Vector3::new(100.0, 200.0, 10.0), Some("TEST".into())),
                (2, Vector3::new(150.0, 250.0, 12.0), None),
                (5, Vector3::new(200.0, 210.0, 14.0), Some("TEST".into())),
            ]
        );
        assert!(points.iter().all(|p| p.style != 0 && p.label_style != 0));
        let group = object(&back, root_node(&back, KEY_POINT_GROUPS).unwrap()).unwrap().decode().handles[0];
        assert_eq!(object(&back, Handle::new(group)).unwrap().point_group_numbers(), vec![1, 2, 5]);

        let mut doc = back;
        let p2 = handle_of(&doc, 2);
        set_cogo_point(&mut doc, p2, 7, Vector3::new(1.0, 2.0, 3.0), Some("X")).unwrap();
        let p1 = handle_of(&doc, 1);
        remove_cogo_point(&mut doc, p1).unwrap();
        let back = round_trip(&doc);
        let summary: Vec<_> = cogo_points(&back).iter().map(|p| (p.number, p.position, p.description.clone())).collect();
        assert_eq!(summary, vec![(7, Vector3::new(1.0, 2.0, 3.0), Some("X".into())), (5, Vector3::new(200.0, 210.0, 14.0), Some("TEST".into()))]);
        assert_eq!(handle_of(&back, 7), p2);
        let group = object(&back, root_node(&back, KEY_POINT_GROUPS).unwrap()).unwrap().decode().handles[0];
        assert_eq!(object(&back, Handle::new(group)).unwrap().point_group_numbers(), vec![5, 7]);
    }

    #[test]
    fn number_list_groups_follow_their_points() {
        let mut doc = drawing();
        for n in 1..=6 {
            add_cogo_point(&mut doc, Some(n), Vector3::new(10.0 * n as f64, 5.0, n as f64), None, None, None).unwrap();
        }
        let g = crate::classes::aec::civil::add_point_group(&mut doc, "G", Some("even"), &[2, 4, 6, 8]).unwrap();
        crate::classes::aec::civil::add_point_group(&mut doc, "g", None, &[1]).unwrap_err();
        let back = round_trip(&doc);
        assert_eq!(object(&back, g).unwrap().point_group_numbers(), vec![2, 4, 6]);
        let group_node = root_node(&back, KEY_POINT_GROUPS).unwrap();
        let names: Vec<_> = super::super::groups::entries(&back, group_node).unwrap().into_iter().map(|e| e.name).collect();
        assert_eq!(names, vec!["".to_string(), "G".into()]);

        // A new point with a listed number joins; a removed one leaves.
        let mut doc = back;
        add_cogo_point(&mut doc, Some(8), Vector3::new(1.0, 1.0, 1.0), None, None, None).unwrap();
        let p4 = handle_of(&doc, 4);
        remove_cogo_point(&mut doc, p4).unwrap();
        crate::classes::aec::civil::set_point_group(&mut doc, g, "H", None, &[1, 8]).unwrap();
        let back = round_trip(&doc);
        assert_eq!(object(&back, g).unwrap().point_group_numbers(), vec![1, 8]);
        let all = object(&back, group_node).unwrap().decode().handles[0];
        assert_eq!(object(&back, Handle::new(all)).unwrap().point_group_numbers(), vec![1, 2, 3, 5, 6, 8]);
    }

    #[test]
    fn elevation_and_description_groups_select_their_points() {
        use crate::classes::aec::civil::{add_point_group_query, set_point_group_query, Comparison, PointQuery};
        let mut doc = drawing();
        for (n, (z, d)) in [(10.0, "TEST"), (11.0, "test"), (20.0, "TEXT"), (26.0, "ABC"), (30.0, "TE"), (12.0, "TESTS")].iter().enumerate() {
            add_cogo_point(&mut doc, Some(n as u32 + 1), Vector3::new(10.0 * n as f64, 0.0, *z), Some(d), None, None).unwrap();
        }
        let text = |v: &[&str]| PointQuery::RawDescription(v.iter().map(|t| t.to_string()).collect());
        let cases = [
            ("GA", text(&["TEST"]), vec![1, 2]),
            ("GB", text(&["te*"]), vec![1, 2, 3, 5, 6]),
            ("GJ", text(&["T?ST"]), vec![1, 2]),
            ("GK", text(&["TEST", "ABC"]), vec![1, 2, 4]),
            ("GE", PointQuery::Elevation(Comparison::Greater, 25.0), vec![4, 5]),
            ("GF", PointQuery::Elevation(Comparison::Less, 12.0), vec![1, 2]),
            ("GG", PointQuery::Elevation(Comparison::GreaterOrEqual, 26.0), vec![4, 5]),
            ("GH", PointQuery::Elevation(Comparison::LessOrEqual, 11.0), vec![1, 2]),
            ("GI", PointQuery::Elevation(Comparison::Equal, 20.0), vec![3]),
        ];
        let groups: Vec<_> = cases.iter().map(|(n, q, _)| add_point_group_query(&mut doc, n, None, q).unwrap()).collect();
        add_point_group_query(&mut doc, "X", None, &text(&["A,B"])).unwrap_err();
        add_point_group_query(&mut doc, "X", None, &text(&["A#"])).unwrap_err();
        let back = round_trip(&doc);
        for (g, (_, _, want)) in groups.iter().zip(&cases) {
            assert_eq!(&object(&back, *g).unwrap().point_group_numbers(), want);
        }
        // Serials count up in creation order from 2 (`_All Points` has 0).
        let serials: Vec<i32> = groups.iter().map(|g| super::super::groups::serial(&back, *g).unwrap()).collect();
        assert_eq!(serials, (2..2 + groups.len() as i32).collect::<Vec<_>>());

        // Members follow edits: point 4 drops to 5 and leaves GE, point 7
        // with "abc" joins GK; GA becomes an elevation group.
        let mut doc = back;
        let p4 = handle_of(&doc, 4);
        set_cogo_point(&mut doc, p4, 4, Vector3::new(30.0, 0.0, 5.0), Some("ABC")).unwrap();
        add_cogo_point(&mut doc, Some(7), Vector3::new(70.0, 0.0, 40.0), Some("abc"), None, None).unwrap();
        set_point_group_query(&mut doc, groups[0], "GA", None, &PointQuery::Elevation(Comparison::Less, 10.5)).unwrap();
        let back = round_trip(&doc);
        assert_eq!(object(&back, groups[4]).unwrap().point_group_numbers(), vec![5, 7]);
        assert_eq!(object(&back, groups[3]).unwrap().point_group_numbers(), vec![1, 2, 4, 7]);
        assert_eq!(object(&back, groups[0]).unwrap().point_group_numbers(), vec![1, 4]);
    }

    #[test]
    fn names_ranges_and_exclusions_select_their_points() {
        use crate::classes::aec::civil::{add_point_group_query, set_cogo_point_name, Comparison, PointQuery};
        let mut doc = drawing();
        let mut points = Vec::new();
        for (n, (z, d)) in [(10.0, "TEST"), (11.0, "test"), (20.0, "TEXT"), (26.0, "ABC"), (30.0, "TE"), (12.0, "TESTS")].iter().enumerate() {
            points.push(add_cogo_point(&mut doc, Some(n as u32 + 1), Vector3::new(10.0 * n as f64, 0.0, *z), Some(d), None, None).unwrap());
        }
        set_cogo_point_name(&mut doc, points[4], Some("N1")).unwrap();
        set_cogo_point_name(&mut doc, points[5], Some("n2")).unwrap();
        assert!(set_cogo_point_name(&mut doc, points[0], Some("n1")).is_err(), "names are unique, case ignored");
        let b = |q: PointQuery| Box::new(q);
        let text = |v: &[&str]| v.iter().map(|t| t.to_string()).collect::<Vec<_>>();
        let cases = [
            ("GC", PointQuery::FullDescription(text(&["TEST"])), vec![1, 2]),
            ("GD", PointQuery::Names(text(&["N1"])), vec![5]),
            ("XA", PointQuery::Excluding(Some(b(PointQuery::Numbers(vec![3]))), b(PointQuery::Numbers(vec![5]))), vec![3]),
            ("XB", PointQuery::Excluding(Some(b(PointQuery::Elevation(Comparison::Greater, 20.0))), b(PointQuery::Elevation(Comparison::Less, 27.0))), vec![5]),
            ("XC", PointQuery::Excluding(Some(b(PointQuery::RawDescription(text(&["TEST", "ABC"])))), b(PointQuery::Numbers(vec![1]))), vec![2, 4]),
            ("XE", PointQuery::ElevationRange(10.5, 20.25), vec![2, 3, 6]),
            ("XF", PointQuery::Excluding(Some(b(PointQuery::Names(text(&["n*"])))), b(PointQuery::FullDescription(text(&["TE"])))), vec![6]),
            ("XG", PointQuery::Excluding(None, b(PointQuery::Numbers(vec![2]))), vec![1, 3, 4, 5, 6]),
            ("XJ", PointQuery::Excluding(Some(b(PointQuery::Numbers(vec![1]))), b(PointQuery::ElevationRange(10.0, 11.0))), vec![]),
        ];
        let groups: Vec<_> = cases.iter().map(|(n, q, _)| add_point_group_query(&mut doc, n, None, q).unwrap()).collect();
        let nested = PointQuery::Excluding(None, b(PointQuery::Excluding(None, b(PointQuery::Numbers(vec![1])))));
        add_point_group_query(&mut doc, "X", None, &nested).unwrap_err();
        add_point_group_query(&mut doc, "X", None, &PointQuery::ElevationRange(5.0, 1.0)).unwrap_err();
        let back = round_trip(&doc);
        let names: Vec<_> = cogo_points(&back).iter().map(|p| p.name.clone()).collect();
        assert_eq!(names, [None, None, None, None, Some("N1".into()), Some("n2".into())]);
        for (g, (_, _, want)) in groups.iter().zip(&cases) {
            assert_eq!(&object(&back, *g).unwrap().point_group_numbers(), want);
        }
        // The queries read back: a point added later joins the groups that
        // select it.
        let mut doc = back;
        add_cogo_point(&mut doc, Some(7), Vector3::new(70.0, 0.0, 15.0), Some("TEST"), None, None).unwrap();
        let back = round_trip(&doc);
        assert_eq!(object(&back, groups[5]).unwrap().point_group_numbers(), vec![2, 3, 6, 7]);
        assert_eq!(object(&back, groups[4]).unwrap().point_group_numbers(), vec![2, 4, 7]);
        assert_eq!(object(&back, groups[0]).unwrap().point_group_numbers(), vec![1, 2, 7]);
    }

}
