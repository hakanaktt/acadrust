//! The corridor feature line (`AECC_AUTO_CORRIDOR_FEATURE_LINE`): the
//! feature line a corridor's baseline generates, one per link code — the
//! record the application's corridor feature line labeling labels. The
//! line's geometry is the edge it names in its site container (an
//! `AECC_FEATURE_STYLE` holding the corridor's edge topology; read with
//! [`auto_corridor_feature_line_vertices`]); the lines are written with
//! their containers and the feature-style root's entries for them by
//! [`add_corridor_feature_lines_in_site`].
//!
//! Record (capture 2026-12-13, `L2_corridor_labels_done.dwg` 0x238E and
//! 0x2392, both 864 bits and identical but for the name, code, container
//! and style):
//!
//! ```text
//! BL 80, BL 0, BL 80, BL 80, BL 0, BL 0x10025F04, 6 bits 010101 (keyed),
//! 8 bits key count (2 — not a BL), the keys (0x04050045, 0x0F040096,
//! both without a value), BL 0, 121 zero bits, BL 0 (marker), BL edge id,
//! the carried tail (571 bits, identical in both records)
//! references: soft pointer 0, soft pointer 0, the container twice (hard),
//!   soft pointer 0, the feature line style (hard), the corridor (hard),
//!   hard pointer 0
//! texts: "AeccImpAutoCorridorFeatureLine", "", "", name, "", code
//! ```
//!
//! The keyed form and the edge id are the class's
//! [`site_feature_line_edge`](crate::classes::aec::civil::ToolsetEntity::site_feature_line_edge)
//! skeleton, shared with `AECC_AUTO_FEATURE_LINE` — there the keyed form
//! closes with a BL 0x17 and a 103-bit tail, here with the marker, the
//! edge and the carried tail.
//!
// ponytail: the 121-bit zero run and the carried tail are the same in
// every sample (the capture's two records); name the tail's fields once a
// drawing varies them.

use super::support::{bits, bl_byte, hard_pointer, invalid, object, put_entity, put_object, soft_pointer, Body};
use crate::classes::aec::civil::alignment::KEYED;
use crate::classes::aec::civil::FeatureStyleRoot;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::error::DxfError;
use crate::types::Handle;

/// The class ids the capture's records carry as their two keys.
const KEY_IDS: [i32; 2] = [0x0404_A405, 0x0F04_A406];

/// The bits of the version word (BS 0x04BE) that opens a site
/// container's main stream: [`put_object`] writes it before the fields.
const VERSION_BITS: usize = 18;

/// The parts of a corridor feature line's record that are carried, not
/// derived: the bits after the edge id — the same 571 bits in the
/// capture's two records.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CorridorFeatureLineCarry {
    tail: String,
}

impl CorridorFeatureLineCarry {
    /// The carried tail of the corridor feature line at `handle`.
    /// `None` when the record is not a corridor feature line.
    pub fn from_record(doc: &crate::CadDocument, handle: Handle) -> Option<Self> {
        Some(Self { tail: edge_and_tail(doc, handle)?.1 })
    }
}

/// The edge id and the carried tail of the corridor feature line at
/// `handle`, read past the record's mapped head. `None` when the record
/// is not a corridor feature line or its head does not decode.
fn edge_and_tail(doc: &crate::CadDocument, handle: Handle) -> Option<(i32, String)> {
    use crate::classes::aec::civil::bits::Bits;
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else { return None };
    let ExtendedEntityData::Civil(a) = &x.data else { return None };
    if a.dxf_name != "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
        return None;
    }
    let (data, start, end) = a.main_stream()?;
    let mut b = Bits::new(data, start, end);
    for _ in 0..6 {
        b.bit_long()?;
    }
    (b.bits_value(6)? == KEYED).then_some(())?;
    for _ in 0..b.bits_value(8)? {
        crate::classes::aec::civil::alignment::key(&mut b)?;
    }
    b.bit_long()?;
    b.skip(121)?;
    b.bit_long()?;
    let edge = b.bit_long()?;
    let mut tail = String::new();
    while b.remaining() > 0 {
        tail.push(if b.bits_value(1)? == 1 { '1' } else { '0' });
    }
    (b.pos == end).then_some((edge, tail))
}

/// Adds a corridor feature line of `corridor` named `name` with the link
/// code `code`: the record refers to its site `container` (the
/// `AECC_FEATURE_STYLE` holding the corridor's edge topology), its
/// feature line `style` (null for [`Handle::NULL`]) and the corridor
/// itself, and names `edge` in the container's topology as its geometry —
/// the edge `auto_corridor_feature_line_vertices` reads. `carry` is the
/// record's carried tail (see
/// [`CorridorFeatureLineCarry::from_record`]). The line goes on `layer`
/// (the drawing's default when `None`).
#[expect(clippy::too_many_arguments, reason = "one argument per field of the record it writes")]
pub fn add_corridor_feature_line(
    doc: &mut crate::CadDocument,
    corridor: Handle,
    name: &str,
    code: &str,
    container: Handle,
    style: Handle,
    edge: i32,
    carry: &CorridorFeatureLineCarry,
    layer: Option<&str>,
) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("a corridor feature line needs a name"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        hard_pointer(container.value()),
        hard_pointer(container.value()),
        soft_pointer(0),
        hard_pointer(style.value()),
        hard_pointer(corridor.value()),
        hard_pointer(0),
    ];
    let strings = vec!["AeccImpAutoCorridorFeatureLine".to_string(), String::new(), String::new(), name.to_string(), String::new(), code.to_string()];
    put_entity(
        doc,
        "AECC_AUTO_CORRIDOR_FEATURE_LINE",
        common,
        |w: &mut DwgMergedWriter| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                w.write_bit_long(v);
            }
            bits(w, "010101");
            bits(w, "00000010");
            for id in KEY_IDS {
                w.write_bit_long(id);
            }
            bl_byte(w, 0);
            bits(w, &"0".repeat(121));
            w.write_bit_long(0);
            w.write_bit_long(edge);
            bits(w, &carry.tail);
        },
        Body { refs, strings },
    )
}

/// The carried site side of a corridor feature line: the site container
/// (`AECC_FEATURE_STYLE`) the application writes beside the record, and
/// the recorded form of the drawing's feature-style root that lists the
/// container as one of its children. The container's class stream is the
/// recorded corridor-edge topology (one edge, the line's vertices with
/// the application's per-vertex flag words, node hash order and elevation
/// table): carried, not derived — the bits derive from the corridor's own
/// computed geometry, which this crate does not recompute (the same
/// precedent as the record's carried tail and the root's reference
/// words). The references and the owner are derived: the container points
/// to its feature line (a soft pointer, then three nulls) and is owned by
/// the root.
#[derive(Debug, Clone, PartialEq)]
pub struct CorridorFeatureLineSite {
    /// The container's class stream, as bits.
    stream: String,
    /// The container's GUID (32 hex digits) — the root lists it as the
    /// child's text.
    guid: String,
    /// The feature-style root's recorded form after the change, with this
    /// container's child slot carried as 0 (resolved to the written
    /// container's handle when the site is applied).
    root: FeatureStyleRoot,
}

impl CorridorFeatureLineSite {
    /// The carried site of the corridor feature line whose container is
    /// `container`: the container's stream and GUID, and its owner's (the
    /// feature-style root's) recorded form with this container's slot
    /// zeroed. `None` when the record is not a site container of a style
    /// root this crate reads.
    pub fn from_record(doc: &crate::CadDocument, container: Handle) -> Option<Self> {
        let record = object(doc, container)?;
        (record.dxf_name == "AECC_FEATURE_STYLE").then_some(())?;
        (record.feature_style_root().is_none()).then_some(())?;
        let root_record = object(doc, record.owner)?;
        let mut root = root_record.feature_style_root()?;
        let guid = record.decode().strings.first()?.clone();
        (guid.len() == 32 && guid.chars().all(|c| c.is_ascii_hexdigit())).then_some(())?;
        let mut slots = 0;
        for (child, g) in root.children.iter_mut().zip(&root.guids) {
            if *g == guid {
                *child = 0;
                slots += 1;
            }
        }
        (slots == 1).then_some(())?;
        let (data, start, end) = record.main_stream()?;
        // The main stream opens with the class's version word (BS 0x04BE:
        // form 00 plus the 16 payload bits, 18 bits) — put_object writes
        // it, so the carry starts past it.
        let stream: String = (start + VERSION_BITS..end)
            .map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' })
            .collect();
        (!stream.is_empty()).then_some(())?;
        Some(Self { stream, guid, root })
    }
}

/// The recorded root form with every child resolved: a carried container
/// takes its recorded slot, a child the current root already lists takes
/// the current handle, a slot the current root does not list keeps the
/// recorded one. `None` when a slot stays unresolved.
fn merged_root(recorded: &FeatureStyleRoot, current: &FeatureStyleRoot, placed: &[(String, u64)]) -> Option<FeatureStyleRoot> {
    (recorded.children.len() == recorded.guids.len() && recorded.guids.len() == recorded.reference_words.len()).then_some(())?;
    let mut out = recorded.clone();
    for (child, g) in out.children.iter_mut().zip(&out.guids) {
        if let Some(&(_, h)) = placed.iter().find(|(pg, _)| pg == g) {
            *child = h;
        } else if let Some((&h, _)) = current.children.iter().zip(&current.guids).find(|(_, cg)| *cg == g) {
            *child = h;
        }
    }
    out.children.iter().all(|c| *c != 0).then_some(out)
}

/// One corridor feature line with its carried site: the record's fields
/// and the site container the application writes beside it.
#[derive(Clone, Copy, Debug)]
pub struct CorridorFeatureLineEntry<'a> {
    /// The record's name (the capture's: the corridor's link side).
    pub name: &'a str,
    /// The record's link code.
    pub code: &'a str,
    /// The feature line style the record refers to (null for
    /// [`Handle::NULL`]).
    pub style: Handle,
    /// The edge of the entry's site container the record names as its
    /// geometry (the edge [`auto_corridor_feature_line_vertices`] reads).
    pub edge: i32,
    /// The record's carried tail.
    pub carry: &'a CorridorFeatureLineCarry,
    /// The carried site container and recorded root form.
    pub site: &'a CorridorFeatureLineSite,
}

/// Adds the corridor feature lines of `corridor` with their sites: per
/// entry the record (see [`add_corridor_feature_line`]) and its site
/// container (the recorded class stream and GUID carried by the entry's
/// [`CorridorFeatureLineSite`]), then the feature-style root `root`
/// rewritten to the recorded form with every container in its recorded
/// slot. The lines go on `layer` (the drawing's default when `None`).
///
/// All-or-nothing: the recorded root form must fit the drawing's root
/// before anything is written, each container is written only after its
/// line, and the root only after both; a failure removes every record
/// already written and leaves the document as it started.
pub fn add_corridor_feature_lines_in_site(
    doc: &mut crate::CadDocument,
    corridor: Handle,
    root: Handle,
    entries: &[CorridorFeatureLineEntry<'_>],
    layer: Option<&str>,
) -> Result<Vec<(Handle, Handle)>, DxfError> {
    let bad = || invalid("not a feature-style root this crate reads");
    let entry = entries.first().ok_or_else(bad)?;
    let root_owner = object(doc, root).ok_or_else(bad)?.owner;
    let current = object(doc, root).and_then(|o| o.feature_style_root()).ok_or_else(bad)?;
    let recorded = &entry.site.root;
    if entries.iter().any(|e| e.site.root.guids != recorded.guids || e.site.root.reference_words != recorded.reference_words) {
        return Err(invalid("the entries' recorded root forms disagree"));
    }
    let mut placed: Vec<(String, u64)> = entries.iter().map(|e| (e.site.guid.clone(), 0)).collect();
    if recorded.guids.iter().any(|g| !placed.iter().any(|(pg, _)| pg == g) && !current.guids.contains(g)) {
        return Err(invalid("the recorded root form does not fit the drawing's feature-style root"));
    }
    // The containers' handles are reserved before the lines so the lines'
    // references name them; nothing is written until each write succeeds.
    let containers: Vec<Handle> = (0..entries.len()).map(|_| doc.allocate_handle()).collect();
    for (p, c) in placed.iter_mut().zip(&containers) {
        p.1 = c.value();
    }
    let merged = merged_root(recorded, &current, &placed)
        .ok_or_else(|| invalid("the recorded root form does not fit the drawing's feature-style root"))?;
    let mut written: Vec<(Handle, Handle)> = Vec::new();
    for (e, &container) in entries.iter().zip(&containers) {
        let line = match add_corridor_feature_line(doc, corridor, e.name, e.code, container, e.style, e.edge, e.carry, layer) {
            Ok(line) => line,
            Err(err) => {
                restore_site(doc, &written);
                return Err(err);
            }
        };
        let refs = vec![soft_pointer(line.value()), soft_pointer(0), soft_pointer(0), soft_pointer(0)];
        let strings = vec![e.site.guid.clone(), String::new()];
        let stream = e.site.stream.clone();
        if let Err(err) = put_object(doc, "AECC_FEATURE_STYLE", container, root, Vec::new(), |w| {
            bits(w, &stream);
        }, Body { refs, strings }) {
            doc.remove_entity(line);
            restore_site(doc, &written);
            return Err(err);
        }
        written.push((line, container));
    }
    if let Err(e) = super::super::write_feature_style_root(doc, root, root_owner, &merged) {
        restore_site(doc, &written);
        return Err(e);
    }
    Ok(written)
}

/// Removes the lines and containers a failed site write left behind.
fn restore_site(doc: &mut crate::CadDocument, written: &[(Handle, Handle)]) {
    for (line, container) in written {
        doc.objects.remove(container);
        doc.remove_entity(*line);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::decode::open_entity;

    /// A bit window over a record's merged raw buffer (see
    /// `general_segment_labels::tests::with_record`): `read` receives the
    /// class stream's start and end bit and the raw bytes.
    fn with_record<R>(doc: &crate::CadDocument, handle: Handle, read: impl FnOnce(usize, usize, &[u8]) -> R) -> R {
        let EntityType::Extended(x) = doc.get_entity(handle).unwrap() else {
            panic!("no entity at {handle:?}")
        };
        let ExtendedEntityData::Civil(a) = &x.data else { panic!("not an arch entity") };
        let reader = open_entity(a).unwrap();
        let raw = a.raw_dwg_data.as_deref().unwrap();
        let start = usize::try_from(reader.position_in_bits()).unwrap();
        let end = start + usize::try_from(reader.main_remaining_bits()).unwrap();
        read(start, end, raw)
    }

    /// The record's class stream, as bits.
    fn class_stream(doc: &crate::CadDocument, handle: Handle) -> String {
        with_record(doc, handle, |start, end, raw| {
            (start..end).map(|i| if raw[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()
        })
    }

    /// The record the capture's corridor feature line labeling left
    /// behind rebuilds bit for bit from its fields and its carried tail.
    #[test]
    fn the_corridor_feature_line_rebuilds_bit_for_bit_from_its_fields() {
        let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let mut doc = crate::io::dwg::DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg"))
            .unwrap()
            .read()
            .unwrap();
        let mut lines = Vec::new();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name == "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
                lines.push(x.common.handle);
            }
        }
        assert_eq!(lines.len(), 2, "the capture holds two corridor feature lines");
        for h in lines.clone() {
            let (layer, name, code, container, style, corridor, edge, carry) = {
                let EntityType::Extended(x) = doc.get_entity(h).unwrap() else { panic!("expected EntityType::Extended") };
                let ExtendedEntityData::Civil(a) = &x.data else { panic!("expected ExtendedEntityData::Civil") };
                let strings = a.decode().strings;
                let refs = a.typed_handles();
                (
                    x.common.layer.clone(),
                    strings[3].clone(),
                    strings[5].clone(),
                    Handle::new(refs[2].0),
                    Handle::new(refs[5].0),
                    Handle::new(refs[6].0),
                    a.auto_corridor_feature_line_edge().expect("the captured line names an edge"),
                    CorridorFeatureLineCarry::from_record(&doc, h).expect("the captured line carries a tail"),
                )
            };
            let written = add_corridor_feature_line(&mut doc, corridor, &name, &code, container, style, edge, &carry, Some(&layer))
                .expect("the corridor feature line writes");
            assert_ne!(written.value(), h.value(), "the rebuilt record is a new one");
            assert_eq!(class_stream(&doc, written), class_stream(&doc, h), "the rebuilt class body is the captured one, bit for bit");
        }
    }

    /// A civil object's class stream, as bits.
    fn object_stream(doc: &crate::CadDocument, handle: Handle) -> Option<String> {
        let o = object(doc, handle)?;
        let (data, start, end) = o.main_stream()?;
        Some((start..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect())
    }

    /// The capture's two corridor feature lines with their handles.
    fn captured_lines(doc: &crate::CadDocument) -> Vec<Handle> {
        let mut lines = Vec::new();
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name == "AECC_AUTO_CORRIDOR_FEATURE_LINE" {
                lines.push(x.common.handle);
            }
        }
        lines
    }

    /// The two corridor feature lines write with their site containers
    /// and the feature-style root's entries: each container's class
    /// stream is the recorded one bit for bit, and the root carries the
    /// recorded children order, GUIDs and reference words with the
    /// written containers in the recorded slots.
    #[test]
    fn the_corridor_feature_lines_write_with_their_site_containers_and_root() {
        let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let done = crate::io::dwg::DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg")).unwrap().read().unwrap();
        let root = Handle::new(0x1007);
        // The carries, read from the capture: per line its record fields
        // and its site container.
        let mut items: Vec<(String, String, Handle, i32, CorridorFeatureLineCarry, CorridorFeatureLineSite)> = Vec::new();
        let mut captured: Vec<(Handle, Handle, String)> = Vec::new();
        for h in captured_lines(&done) {
            let (name, code, style, container, edge, carry) = {
                let EntityType::Extended(x) = done.get_entity(h).unwrap() else { panic!("expected EntityType::Extended") };
                let ExtendedEntityData::Civil(a) = &x.data else { panic!("expected ExtendedEntityData::Civil") };
                let strings = a.decode().strings;
                let refs = a.typed_handles();
                (
                    strings[3].clone(),
                    strings[5].clone(),
                    Handle::new(refs[5].0),
                    Handle::new(refs[2].0),
                    a.auto_corridor_feature_line_edge().expect("the captured line names an edge"),
                    CorridorFeatureLineCarry::from_record(&done, h).expect("the captured line carries a tail"),
                )
            };
            let site = CorridorFeatureLineSite::from_record(&done, container).expect("the captured container carries a site");
            captured.push((h, container, object_stream(&done, container).expect("the captured container reads")));
            items.push((name, code, style, edge, carry, site));
        }
        assert_eq!(items.len(), 2, "the capture holds two corridor feature lines");
        let entries: Vec<CorridorFeatureLineEntry<'_>> = items.iter().map(|(name, code, style, edge, carry, site)| CorridorFeatureLineEntry {
            name: name.as_str(),
            code: code.as_str(),
            style: *style,
            edge: *edge,
            carry,
            site,
        }).collect();
        // The target: the BEFORE capture (no corridor feature lines, the
        // root without the containers) gains the pair.
        let mut doc = crate::io::dwg::DwgReader::from_file(dir.join("L2_corridor_labels.dwg")).unwrap().read().unwrap();
        let before_root = object(&doc, root).unwrap().feature_style_root().expect("the drawing has a feature-style root");
        assert_eq!(before_root.children.len(), 3, "the before root lists the three styles");
        let written = add_corridor_feature_lines_in_site(&mut doc, Handle::new(3251), root, &entries, Some("0")).expect("the pair writes with its sites");
        for ((line, container), (h, ch, stream)) in written.iter().zip(&captured) {
            assert_ne!(line.value(), h.value(), "the rebuilt line is a new one");
            assert_ne!(container.value(), ch.value(), "the rebuilt container is a new one");
            assert_eq!(&object_stream(&doc, *container).expect("the written container reads"), stream, "the container's class body is the recorded one, bit for bit");
        }
        // The root: the recorded order, GUIDs and words, the written
        // containers in the recorded slots.
        let after = object(&doc, root).unwrap().feature_style_root().expect("the rewritten root reads");
        let recorded_root = &items[0].5.root;
        let guids: Vec<&String> = items.iter().map(|(.., site)| &site.guid).collect();
        assert_eq!(after.guids, recorded_root.guids, "the root keeps the recorded GUIDs");
        assert_eq!(after.reference_words, recorded_root.reference_words, "the root keeps the recorded reference words");
        for (k, (child, guid)) in after.children.iter().zip(&after.guids).enumerate() {
            if guids.contains(&guid) {
                assert!(written.iter().any(|(_, c)| c.value() == *child), "slot {k} took its written container");
            } else {
                assert_eq!(Some(child), recorded_root.children.get(k), "slot {k} keeps the recorded child");
            }
        }
        // The written lines read back through the crate's own reader,
        // naming their containers' edges.
        for (line, _) in &written {
            let vertices = crate::classes::aec::civil::auto_corridor_feature_line_vertices(&doc, *line).expect("the written line's edge reads");
            assert!(vertices.len() >= 2, "the written line's traverse has vertices");
        }
    }

    /// A write the recorded root form does not fit refuses without
    /// writing: one line alone (its recorded root names the second
    /// container the drawing does not have yet) refuses whole.
    #[test]
    fn a_site_write_the_recorded_root_does_not_fit_refuses_without_writing() {
        let Some(dir) = std::env::var_os("CORRIDORLABELS_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let done = crate::io::dwg::DwgReader::from_file(dir.join("L2_corridor_labels_done.dwg")).unwrap().read().unwrap();
        let mut items: Vec<(String, String, Handle, i32, CorridorFeatureLineCarry, CorridorFeatureLineSite)> = Vec::new();
        for h in captured_lines(&done) {
            let EntityType::Extended(x) = done.get_entity(h).unwrap() else { panic!("expected EntityType::Extended") };
            let ExtendedEntityData::Civil(a) = &x.data else { panic!("expected ExtendedEntityData::Civil") };
            let strings = a.decode().strings;
            let refs = a.typed_handles();
            let carry = CorridorFeatureLineCarry::from_record(&done, h).expect("the captured line carries a tail");
            let site = CorridorFeatureLineSite::from_record(&done, Handle::new(refs[2].0)).expect("the captured container carries a site");
            items.push((strings[3].clone(), strings[5].clone(), Handle::new(refs[5].0), a.auto_corridor_feature_line_edge().unwrap(), carry, site));
        }
        // The BEFORE drawing: one entry alone leaves the second
        // container's recorded slot unresolved, so the whole write
        // refuses.
        let mut doc = crate::io::dwg::DwgReader::from_file(dir.join("L2_corridor_labels.dwg")).unwrap().read().unwrap();
        let root = Handle::new(0x1007);
        let before_root = object(&doc, root).unwrap().feature_style_root().unwrap();
        let before_lines = captured_lines(&doc).len();
        let entries: Vec<CorridorFeatureLineEntry<'_>> = items.iter().take(1).map(|(name, code, style, edge, carry, site)| CorridorFeatureLineEntry {
            name: name.as_str(),
            code: code.as_str(),
            style: *style,
            edge: *edge,
            carry,
            site,
        }).collect();
        assert!(matches!(
            add_corridor_feature_lines_in_site(&mut doc, Handle::new(3251), root, &entries, Some("0")),
            Err(DxfError::Parse(_))
        ));
        assert_eq!(captured_lines(&doc).len(), before_lines, "no line was written");
        assert_eq!(object(&doc, root).unwrap().feature_style_root().unwrap(), before_root, "the root is unchanged");
    }
}
