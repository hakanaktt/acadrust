//! Gravity pipe networks: the network, its structures and its pipes.
//!
//! A network part refers to a family of the drawing's parts list and to
//! the part definition (`AECC_NETWORK_PART_DEF`) of its size, which holds
//! the catalog data of that size. The writer places the parts list's null
//! structure and its 12 inch corrugated metal pipe, whose part definitions
//! it writes when the drawing lacks them.

use super::assembly::{ensure_name_template, entity_common, run};
use super::label_group_edit::same_record_bits;
use super::network_content::*;
use super::network_families::{PIPES, STRUCTURES};
use super::network_sizes::{PIPE_SIZES, SIZE_TEMPLATES};
use super::network_structure_sizes::STRUCTURE_SIZES;
use super::profile::new_identifier;
use super::support::*;
use crate::classes::arch::{ArchEntityData, native_record_layout, polyline_from_type6, write_bytes_at_bit};
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData, ProxyGraphicRecord, ProxyGraphics};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::objects::{Dictionary, ObjectType};
use crate::types::{Handle, Vector3};
use crate::CadDocument;

/// Named-objects entry holding the part definitions, keyed by size.
const PART_DEFS: &str = "AECC_NETWORK_PART_DEFS";
/// Root key of the part catalog node, the parts lists' owner.
const KEY_PART_CATALOG: i32 = 0x136;
const STRUCTURE_TEMPLATE: (i32, &str) = (0x125, "Structure - (<[67112990(2449)]>)");
const PIPE_TEMPLATE: (i32, &str) = (0x126, "Pipe - (<[67112990(2449)]>)");

/// A part family the writer places (one size of it): its name, its id in
/// the catalog, the key of its size's part definition and that
/// definition's record and texts, a structure's texts and record runs
/// (the runs after its axes up to its identifier and after it), and the
/// body its definition's blocks hold.
pub(super) struct Family {
    pub(super) name: &'static str,
    pub(super) family: &'static str,
    pub(super) key: &'static str,
    pub(super) definition: (usize, &'static str),
    pub(super) definition_strings: &'static [&'static str],
    pub(super) strings: &'static [&'static str],
    pub(super) record: Option<((usize, &'static str), (usize, &'static str))>,
    pub(super) body: FamilyBody,
}

/// The body of a structure size, about the insertion point (its top).
// ponytail: the application's bodies are the catalog's generated solids;
// the writer writes a cylinder or box of the size's extents instead.
pub(super) enum FamilyBody {
    /// Pipes: none.
    None,
    /// A sphere of this radius, in one block the definition refers to twice.
    Sphere(f64),
    /// A cylinder down from the insertion point, in two blocks.
    Cylinder { radius: f64, depth: f64 },
    /// A box, in two blocks.
    Box { min: [f64; 3], max: [f64; 3] },
}

const NULL_STRUCTURE: Family = Family {
    name: "Null Structure",
    family: "D45435F0-874A-4754-BF5E-FE9D18BE870F",
    key: "D45435F0874A4754BF5EFE9D18BE870FSBSH0SBSD0",
    definition: STRUCTURE_DEFINITION,
    definition_strings: STRUCTURE_DEFINITION_STRINGS,
    strings: STRUCTURE_STRINGS,
    record: None,
    body: FamilyBody::Sphere(0.5),
};
const CORRUGATED_PIPE_12: Family = Family {
    name: "Corrugated Metal Pipe",
    family: "481DD6EF-B926-428E-99B7-A5BE30A17E59",
    key: "481DD6EFB926428E99B7A5BE30A17E591815E08D5B6A42B087113F4839A38301",
    definition: PIPE_DEFINITION,
    definition_strings: PIPE_DEFINITION_STRINGS,
    strings: PIPE_STRINGS,
    record: None,
    body: FamilyBody::None,
};

pub(super) fn texts(t: &[&str]) -> Vec<String> {
    t.iter().map(|s| s.to_string()).collect()
}

pub(super) fn hard_owner(h: u64) -> Ref {
    Ref(DwgReferenceType::HardOwnership, h)
}

pub(super) fn arch_entity(doc: &CadDocument, handle: Handle) -> Option<&ArchEntityData> {
    match doc.get_entity(handle)? {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Arch(a) => Some(a),
            _ => None,
        },
        _ => None,
    }
}

/// The drawing's first parts list (`AECC_NETWORK_PART_LIST`).
fn parts_list(doc: &CadDocument) -> Option<Handle> {
    doc.objects
        .iter()
        .filter(|(_, o)| matches!(o, ObjectType::Arch(a) if a.dxf_name == "AECC_NETWORK_PART_LIST"))
        .map(|(h, _)| *h)
        .min_by_key(|h| h.value())
}

/// The style and rules of a family of `list`: its family item names the
/// catalog id; its size filter (the item's first reference) refers to
/// `0, style, rules, ...`.
fn family_style(doc: &CadDocument, list: Handle, family: &str) -> Option<(u64, u64)> {
    let item = doc.objects.values().find_map(|o| match o {
        ObjectType::Arch(a) if a.dxf_name == "AECC_NETWORK_PART_FAMILY_ITEM" && a.owner == list && a.decode().strings.iter().any(|s| s == family) => Some(a),
        _ => None,
    })?;
    let filter = object(doc, Handle::new(*item.decode().handles.first()?))?;
    let refs = filter.decode().handles;
    Some((*refs.get(1)?, *refs.get(2)?)).filter(|(s, _)| *s != 0)
}

/// The application's default parts list (with its catalog node under the
/// root and the default pipe and structure styles) when the drawing has no
/// parts list. Its size filters name no rules.
fn ensure_parts_list(doc: &mut CadDocument) -> Result<Handle, DxfError> {
    if let Some(list) = parts_list(doc) {
        return Ok(list);
    }
    if root_node(doc, KEY_PART_CATALOG).is_some() {
        return Err(invalid("drawing has a part catalog without a parts list"));
    }
    super::default_styles::ensure_pipe_network_styles(doc)?;
    let root = ensure_civil(doc)?;
    let handles = super::templates::write_templates(doc, root, PARTS_LIST)?;
    set_root_entry(doc, KEY_PART_CATALOG, handles[0])?;
    Ok(handles[1])
}

/// The part definition of `part`, written when the drawing lacks it.
fn ensure_definition(doc: &mut CadDocument, part: &Family) -> Result<Handle, DxfError> {
    ensure_definition_with(doc, part.key, part.definition, part.definition_strings, |doc| body_refs(doc, &part.body))
}

/// The references a part definition makes to the blocks of `body`: none
/// for a pipe, one block twice for a sphere, two blocks otherwise.
pub(super) fn body_refs(doc: &mut CadDocument, body: &FamilyBody) -> Result<Vec<Ref>, DxfError> {
    use crate::entities::acis::primitives::{build_box, build_cylinder, build_sphere};
    let solid = || match *body {
        FamilyBody::None => None,
        FamilyBody::Sphere(r) => Some(build_sphere([0.0, 0.0, -r], r)),
        FamilyBody::Cylinder { radius, depth } => Some(build_cylinder([0.0, 0.0, -depth], radius, depth)),
        FamilyBody::Box { min, max } => Some(build_box([(min[0] + max[0]) / 2.0, (min[1] + max[1]) / 2.0, (min[2] + max[2]) / 2.0], max[0] - min[0], max[1] - min[1], max[2] - min[2])),
    };
    Ok(match body {
        FamilyBody::None => Vec::new(),
        FamilyBody::Sphere(_) => vec![hard_pointer(body_block(doc, solid())?.value()); 2],
        _ => vec![hard_pointer(body_block(doc, solid())?.value()), hard_pointer(body_block(doc, solid())?.value())],
    })
}

/// The part definition keyed `key`, written when the drawing lacks it, under
/// the named-objects entry `AECC_NETWORK_PART_DEFS` (a dictionary keyed by
/// size; gravity and pressure parts share it) with the references `refs`
/// makes. The record does not open with the version word.
pub(super) fn ensure_definition_with(
    doc: &mut CadDocument,
    key: &str,
    definition: (usize, &str),
    strings: &[&str],
    refs: impl FnOnce(&mut CadDocument) -> Result<Vec<Ref>, DxfError>,
) -> Result<Handle, DxfError> {
    let nod = doc.header.named_objects_dict_handle;
    let dict = match doc.named_objects_dictionary().and_then(|d| d.get(PART_DEFS)) {
        Some(h) => h,
        None => {
            let h = doc.allocate_handle();
            let mut d = Dictionary::new();
            d.handle = h;
            d.owner = nod;
            doc.objects.insert(h, ObjectType::Dictionary(d));
            match doc.objects.get_mut(&nod) {
                Some(ObjectType::Dictionary(n)) => n.add_entry(PART_DEFS, h),
                _ => return Err(invalid("drawing has no named objects dictionary")),
            }
            h
        }
    };
    match doc.objects.get(&dict) {
        Some(ObjectType::Dictionary(d)) => {
            if let Some(h) = d.get(key) {
                return Ok(h);
            }
        }
        _ => return Err(invalid("the part definitions entry is not a dictionary")),
    }
    let refs = refs(doc)?;
    let handle = doc.allocate_handle();
    put_plain_object(doc, "AECC_NETWORK_PART_DEF", handle, dict, vec![dict], |w| run(w, definition.0, definition.1), Body { refs, strings: texts(strings) })?;
    if let Some(ObjectType::Dictionary(d)) = doc.objects.get_mut(&dict) {
        d.add_entry(key, handle);
    }
    Ok(handle)
}

/// An anonymous block (`*U<n>`) holding a part's body: a solid sphere of
/// `radius` touching the insertion point from below, on layer 0. The
/// application places it at each part of the size and takes the part's
/// extents from it.
fn body_block(doc: &mut CadDocument, body: Option<crate::entities::acis::SatDocument>) -> Result<Handle, DxfError> {
    use crate::entities::{Block, BlockEnd, Solid3D};
    use crate::tables::BlockRecord;
    let name = (0..).map(|i| format!("*U{i}")).find(|n| !doc.block_records.contains(n)).unwrap_or_default();
    let (record, start, end) = (doc.allocate_handle(), doc.allocate_handle(), doc.allocate_handle());
    let mut br = BlockRecord::new(&name);
    br.handle = record;
    br.block_entity_handle = start;
    br.block_end_handle = end;
    br.flags.anonymous = true;
    doc.block_records.add(br).map_err(|e| invalid(&format!("cannot add the part body's block: {e}")))?;
    let mut marker = Block::new(&name, Vector3::ZERO);
    marker.common.handle = start;
    marker.common.owner_handle = record;
    doc.add_entity(EntityType::Block(marker))?;
    let mut solid = Solid3D::new();
    solid.common.owner_handle = record;
    if let Some(body) = body {
        solid.set_sat_document(&body);
    }
    doc.add_entity(EntityType::Solid3D(solid))?;
    let mut tail = BlockEnd::new();
    tail.common.handle = end;
    tail.common.owner_handle = record;
    doc.add_entity(EntityType::BlockEnd(tail))?;
    Ok(record)
}

/// The network record (`AECC_NETWORK`, an entity in model space):
///
/// ```text
/// NETWORK_EMPTY (no parts yet) or NETWORK_WITH_PARTS, BL pipe count,
/// BL structure count, NETWORK_END
/// references: 5 x hard 0, parts list (hard), soft 0, hard owner 0,
///   the pipes, the structures (hard)
/// texts: "AeccImpNetwork", "", name, "", structure name template, ...,
///   pipe name template, ...
/// ```
fn write_network(doc: &mut CadDocument, common: EntityCommon, name: &str, list: u64, pipes: &[u64], structures: &[u64]) -> Result<Handle, DxfError> {
    let mut refs = vec![hard_pointer(0); 5];
    refs.extend([hard_pointer(list), soft_pointer(0), hard_owner(0)]);
    refs.extend(pipes.iter().chain(structures).map(|h| hard_pointer(*h)));
    let mut strings = texts(NETWORK_STRINGS);
    strings[2] = name.to_string();
    let head = if pipes.is_empty() && structures.is_empty() { NETWORK_EMPTY } else { NETWORK_WITH_PARTS };
    put_entity(
        doc,
        "AECC_NETWORK",
        common,
        |w| {
            run(w, head.0, head.1);
            w.write_bit_long(pipes.len() as i32);
            w.write_bit_long(structures.len() as i32);
            run(w, NETWORK_END.0, NETWORK_END.1);
        },
        Body { refs, strings },
    )
}

/// A network read back from its record: entity data, name, parts list,
/// pipes and structures.
pub(super) struct Network {
    common: EntityCommon,
    name: String,
    list: u64,
    pub pipes: Vec<u64>,
    pub structures: Vec<u64>,
}

pub(super) fn read_network(doc: &CadDocument, network: Handle) -> Option<Network> {
    let a = arch_entity(doc, network).filter(|a| a.dxf_name == "AECC_NETWORK")?;
    let common = doc.get_entity(network)?.common().clone();
    let refs: Vec<u64> = a.typed_handles().iter().map(|r| r.0).collect();
    let kind = |h: &&u64| arch_entity(doc, Handle::new(**h)).map(|e| e.dxf_name.clone());
    let parts = refs.get(8..)?;
    Some(Network {
        common,
        name: a.decode().strings.get(2)?.clone(),
        list: *refs.get(5)?,
        pipes: parts.iter().filter(|h| kind(h).as_deref() == Some("AECC_PIPE")).copied().collect(),
        structures: parts.iter().filter(|h| kind(h).as_deref() == Some("AECC_STRUCTURE")).copied().collect(),
    })
}

/// Adds an empty gravity pipe network named `name` on `layer` (layer "0"
/// when `None`) that uses the drawing's first parts list; a drawing
/// without one gets the application's default parts list.
pub fn add_pipe_network(doc: &mut CadDocument, name: &str, layer: Option<&str>) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("a pipe network needs a name"));
    }
    let list = ensure_parts_list(doc)?;
    let common = entity_common(doc, layer)?;
    ensure_name_template(doc, STRUCTURE_TEMPLATE)?;
    ensure_name_template(doc, PIPE_TEMPLATE)?;
    write_network(doc, common, name, list.value(), &[], &[])
}

/// Writes a part with `write` (given its entity data, references and
/// number in the network) and adds it to the network's lists.
fn place(doc: &mut CadDocument, network: Handle, part: &Family, structure: bool, write: impl FnOnce(&mut CadDocument, EntityCommon, Vec<Ref>, usize) -> Result<Handle, DxfError>) -> Result<Handle, DxfError> {
    place_with(doc, network, part, structure, None, write)
}

/// [`place`] with the part definition `definition` (the family's own one
/// when `None`).
pub(super) fn place_with(doc: &mut CadDocument, network: Handle, part: &Family, structure: bool, definition: Option<Handle>, write: impl FnOnce(&mut CadDocument, EntityCommon, Vec<Ref>, usize) -> Result<Handle, DxfError>) -> Result<Handle, DxfError> {
    let mut net = read_network(doc, network).ok_or_else(|| invalid("not a pipe network"))?;
    let (style, rules) = family_style(doc, Handle::new(net.list), part.family).ok_or_else(|| invalid("the network's parts list lacks the part's family"))?;
    let definition = match definition {
        Some(h) => h,
        None => ensure_definition(doc, part)?,
    };
    let common = entity_common(doc, Some(&net.common.layer))?;
    let refs = vec![
        hard_pointer(0),
        hard_pointer(0),
        soft_pointer(0),
        hard_owner(0),
        hard_pointer(definition.value()),
        hard_pointer(style),
        hard_pointer(network.value()),
        soft_pointer(0),
        soft_pointer(0),
        hard_pointer(0),
        hard_pointer(rules),
    ];
    let number = if structure { net.structures.len() } else { net.pipes.len() } + 1;
    let handle = write(doc, common, refs, number)?;
    if structure {
        net.structures.push(handle.value());
    } else {
        net.pipes.push(handle.value());
    }
    write_network(doc, net.common, &net.name, net.list, &net.pipes, &net.structures)?;
    Ok(handle)
}

/// Adds a null structure to `network` at `position`, turned by `rotation`
/// (radians) about Z. The structure record (`AECC_STRUCTURE`):
///
/// ```text
/// STRUCTURE_HEAD, 3BD insertion point, 3 x 3BD axes (X, Y, Z),
/// STRUCTURE_RECORD, identifier (see [`write_id`]), STRUCTURE_TAIL
/// references: hard 0, hard 0, soft 0, hard owner 0, part definition,
///   style, network, soft 0, soft 0, hard 0, rules (the style and rules of
///   the family's size in the parts list)
/// texts: STRUCTURE_STRINGS with the name "Structure - (n)"
/// ```
///
/// The outline and extents cached in the record are the application's for
/// a structure at the origin; the application recomputes them, the rim
/// and the sump from the insertion point.
pub fn add_structure(doc: &mut CadDocument, network: Handle, position: Vector3, rotation: f64) -> Result<Handle, DxfError> {
    if ![position.x, position.y, position.z, rotation].iter().all(|v| v.is_finite()) {
        return Err(invalid("a structure needs a finite position and rotation"));
    }
    place(doc, network, &NULL_STRUCTURE, true, |doc, common, refs, n| {
        let id = new_identifier(common.handle.value());
        let mut strings = texts(STRUCTURE_STRINGS);
        strings[6] = format!("Structure - ({n})");
        let (c, s) = (rotation.cos(), rotation.sin());
        put_entity(
            doc,
            "AECC_STRUCTURE",
            common,
            |w| {
                run(w, STRUCTURE_HEAD.0, STRUCTURE_HEAD.1);
                for v in [position.x, position.y, position.z, c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0] {
                    w.write_bit_double(v);
                }
                run_range(w, STRUCTURE_RECORD.1, 0, STRUCTURE_RECORD.0 - 2);
                write_id(w, &id);
                run_range(w, STRUCTURE_TAIL.1, 0, OUTLINE.0);
                // The cached plan outline: a circle of radius 0.5 about
                // the insertion point, four quarter arcs from the top
                // going counterclockwise (x, y, bulge, flag).
                let bulge = (std::f64::consts::PI / 8.0).tan();
                for (dx, dy) in [(0.0, 0.5), (-0.5, 0.0), (0.0, -0.5), (0.5, 0.0)] {
                    for v in [position.x + dx, position.y + dy, bulge] {
                        w.write_2bits(0);
                        w.write_raw_double(v);
                    }
                    w.write_bit(false);
                }
                run_range(w, STRUCTURE_TAIL.1, OUTLINE.1, STRUCTURE_TAIL.0);
            },
            Body { refs, strings },
        )
    })
}

/// Names of the structure and pipe families the writer places (one size
/// each, the size the application's default parts list gives a new part).
pub fn network_part_families() -> Vec<&'static str> {
    std::iter::once(NULL_STRUCTURE.name).chain(STRUCTURES.iter().map(|f| f.name)).chain(PIPES.iter().map(|f| f.name)).collect()
}

/// Adds a structure of the family `name` (one of
/// [`network_part_families`]) to `network` at `position`, turned by
/// `rotation` (radians) about Z. A family other than the null structure
/// is written as the application writes it at the origin:
///
/// ```text
/// STRUCTURE_HEAD, 3BD insertion point, 3 x 3BD axes, the family's run up
/// to the identifier, identifier, the family's run after it (part record
/// and the outline and extents the application caches for the origin)
/// texts: the family's, with the name "Structure - (n)"
/// ```
///
/// The application recomputes the cached outline, extents, rim and sump
/// from the insertion point when it opens the drawing.
pub fn add_structure_of_family(doc: &mut CadDocument, network: Handle, name: &str, position: Vector3, rotation: f64) -> Result<Handle, DxfError> {
    if name == NULL_STRUCTURE.name {
        return add_structure(doc, network, position, rotation);
    }
    let family = STRUCTURES.iter().find(|f| f.name == name).ok_or_else(|| invalid("no structure family of that name"))?;
    family.record.ok_or_else(|| invalid("the family has no structure record"))?;
    if ![position.x, position.y, position.z, rotation].iter().all(|v| v.is_finite()) {
        return Err(invalid("a structure needs a finite position and rotation"));
    }
    place(doc, network, family, true, |doc, common, refs, n| write_structure_record(doc, family, common, refs, n, position, rotation))
}

/// The record of a structure of `family` (not the null structure): see
/// [`add_structure_of_family`].
pub(super) fn write_structure_record(doc: &mut CadDocument, family: &Family, common: EntityCommon, refs: Vec<Ref>, n: usize, position: Vector3, rotation: f64) -> Result<Handle, DxfError> {
    let (before, after) = family.record.ok_or_else(|| invalid("the family has no structure record"))?;
    let id = new_identifier(common.handle.value());
    let mut strings = texts(family.strings);
    strings[6] = format!("Structure - ({n})");
    let (c, s) = (rotation.cos(), rotation.sin());
    put_entity(
        doc,
        "AECC_STRUCTURE",
        common,
        |w| {
            run(w, STRUCTURE_HEAD.0, STRUCTURE_HEAD.1);
            for v in [position.x, position.y, position.z, c, s, 0.0, -s, c, 0.0, 0.0, 0.0, 1.0] {
                w.write_bit_double(v);
            }
            run(w, before.0, before.1);
            write_id(w, &id);
            run(w, after.0, after.1);
        },
        Body { refs, strings },
    )
}

/// Adds a pipe of the family `name` (one of [`network_part_families`]) from
/// `start` to `end` to `network`, not connected to structures; its record
/// is a corrugated metal pipe's (see [`add_pipe`]) with the family's name.
pub fn add_pipe_of_family(doc: &mut CadDocument, network: Handle, name: &str, start: Vector3, end: Vector3) -> Result<Handle, DxfError> {
    let family = PIPES.iter().find(|f| f.name == name).ok_or_else(|| invalid("no pipe family of that name"))?;
    write_pipe(doc, network, family, start, end)
}

/// A pipe size of the catalog (see [`add_pipe_of_size`]): its family's
/// name, catalog row, size name, the template its part definition starts
/// from (an index into `SIZE_TEMPLATES`; none for the family's own record)
/// and the changes to that definition: (bit, bits removed, bits inserted,
/// their hex).
pub(super) struct PipeSize {
    pub(super) family: &'static str,
    pub(super) row: &'static str,
    pub(super) name: &'static str,
    pub(super) template: Option<usize>,
    pub(super) patch: &'static [(u16, u16, u16, &'static str)],
}

/// A part definition a pipe size starts from where its family's own record
/// lists its fields in another order (the application writes the sizes it
/// adds to a family that way).
pub(super) struct PipeSizeTemplate {
    pub(super) family: &'static str,
    pub(super) key_suffix: &'static str,
    pub(super) definition: (usize, &'static str),
    pub(super) definition_strings: &'static [&'static str],
}

/// The pipe sizes of the default catalog for the pipe family `family` (one
/// of [`network_part_families`]), by the names the application gives them
/// ("15 inch Corrugated Metal Pipe", "36 x 24 inch Concrete Box Culvert").
pub fn network_pipe_sizes(family: &str) -> Vec<&'static str> {
    PIPE_SIZES.iter().filter(|s| s.family == family).map(|s| s.name).collect()
}

/// Adds a pipe of the catalog size `size` (one of [`network_pipe_sizes`])
/// from `start` to `end` to `network`, not connected to structures; the
/// parts list need not hold the size. Its part definition, keyed by family
/// id, catalog row and the family's flow and material fields:
///
/// ```text
/// the family's definition with the size's changes: the size's values
/// (inner diameter or width and height, wall thickness, body sizes) and
/// the cross section geometry the catalog computes from them
/// texts: the family's, with the row id and the size name
/// ```
pub fn add_pipe_of_size(doc: &mut CadDocument, network: Handle, size: &str, start: Vector3, end: Vector3) -> Result<Handle, DxfError> {
    let sized = PIPE_SIZES.iter().find(|s| s.name == size).ok_or_else(|| invalid("no pipe size of that name"))?;
    let family = PIPES.iter().find(|f| f.name == sized.family).ok_or_else(|| invalid("no pipe family of that name"))?;
    #[expect(clippy::string_slice, reason = "pipe family keys are constant ASCII text of at least 64 characters")]
    let (suffix, (bits, hex), template_strings) = match sized.template {
        Some(i) => {
            let t = &SIZE_TEMPLATES[i];
            debug_assert_eq!(t.family, sized.family, "a size starts from a template of its own family");
            (t.key_suffix, t.definition, t.definition_strings)
        }
        None => (&family.key[64..], family.definition, family.definition_strings),
    };
    let key = format!("{}{}{suffix}", family.family.replace('-', ""), sized.row.replace('-', ""));
    let definition = patched(bits, hex, sized.patch);
    let mut strings: Vec<&str> = template_strings.to_vec();
    for (context, value) in [("Catalog_BasicTableRowID", sized.row), ("Catalog_PartSizeName", sized.name)] {
        let i = strings.iter().position(|s| *s == context).ok_or_else(|| invalid("the family's definition lacks a size field"))?;
        strings[i + 2] = value;
    }
    let definition = ensure_definition_with(doc, &key, (definition.0, &definition.1), &strings, |_| Ok(Vec::new()))?;
    place_with(doc, network, family, false, Some(definition), |doc, common, refs, n| write_pipe_record(doc, family, common, refs, n, start, end))
}

/// The `bits` long run `hex` with `patch` applied (in bit order): at each
/// bit, the bits removed replaced by those inserted.
fn patched(bits: usize, hex: &str, patch: &[(u16, u16, u16, &str)]) -> (usize, String) {
    let bit = |h: &str, i: usize| h.as_bytes().get(i / 4).and_then(|c| (*c as char).to_digit(16)).is_some_and(|v| v >> (3 - i % 4) & 1 == 1);
    let mut out: Vec<bool> = Vec::with_capacity(bits + 512);
    let mut at = 0;
    for (pos, removed, inserted, ins) in patch {
        out.extend((at..*pos as usize).map(|i| bit(hex, i)));
        out.extend((0..*inserted as usize).map(|i| bit(ins, i)));
        at = *pos as usize + *removed as usize;
    }
    out.extend((at..bits).map(|i| bit(hex, i)));
    let hex = out.chunks(4).map(|c| char::from_digit(c.iter().enumerate().fold(0, |v, (i, b)| v | (u32::from(*b) << (3 - i))), 16).unwrap_or('0')).collect();
    (out.len(), hex)
}

/// Adds a 12 inch corrugated metal pipe from `start` to `end` to
/// `network`, not connected to structures. The pipe record (`AECC_PIPE`):
///
/// ```text
/// PIPE_HEAD, identifier (see [`write_id`]), PIPE_RECORD, 3BD start,
/// 3BD end, PIPE_TAIL
/// references and texts as a structure's (name "Pipe - (n)")
/// ```
///
/// The application recomputes the length, slope and extents from the ends.
pub fn add_pipe(doc: &mut CadDocument, network: Handle, start: Vector3, end: Vector3) -> Result<Handle, DxfError> {
    write_pipe(doc, network, &CORRUGATED_PIPE_12, start, end)
}

fn write_pipe(doc: &mut CadDocument, network: Handle, family: &Family, start: Vector3, end: Vector3) -> Result<Handle, DxfError> {
    if ![start.x, start.y, start.z, end.x, end.y, end.z].iter().all(|v| v.is_finite()) || start.distance(&end) < 1e-9 {
        return Err(invalid("a pipe needs two distinct finite ends"));
    }
    place(doc, network, family, false, |doc, common, refs, n| write_pipe_record(doc, family, common, refs, n, start, end))
}

fn write_pipe_record(doc: &mut CadDocument, family: &Family, common: EntityCommon, refs: Vec<Ref>, n: usize, start: Vector3, end: Vector3) -> Result<Handle, DxfError> {
    {
        let id = new_identifier(common.handle.value());
        let mut strings = texts(PIPE_STRINGS);
        strings[2] = family.name.to_string();
        strings[6] = format!("Pipe - ({n})");
        put_entity(
            doc,
            "AECC_PIPE",
            common,
            |w| {
                run_range(w, PIPE_HEAD.1, 0, PIPE_HEAD.0 - 2);
                write_id(w, &id);
                run(w, PIPE_RECORD.0, PIPE_RECORD.1);
                for v in [start.x, start.y, start.z, end.x, end.y, end.z] {
                    w.write_bit_double(v);
                }
                run(w, PIPE_TAIL.0, PIPE_TAIL.1);
            },
            Body { refs, strings },
        )
    }
}

/// A part's identifier: a version-4 GUID (Windows byte order), then the
/// two bits `10`. The constant run before it (`PIPE_HEAD`,
/// `STRUCTURE_RECORD`) is written without its last two bits, the start of
/// the sample's own identifier. Any other two bits after the GUID make the
/// application regenerate the drawing endlessly or discard the part.
fn write_id(w: &mut crate::io::dwg::dwg_stream_writers::DwgMergedWriter, id: &[u8; 16]) {
    id.iter().for_each(|b| w.write_byte(*b));
    w.write_bit(true);
    w.write_bit(false);
}

/// Bit range of the cached plan outline in `STRUCTURE_TAIL`.
const OUTLINE: (usize, usize) = (473, 1269);

/// Bits `from..to` of the constant run `hex`.
pub(super) fn run_range(w: &mut crate::io::dwg::dwg_stream_writers::DwgMergedWriter, hex: &str, from: usize, to: usize) {
    for i in from..to {
        let v = hex.as_bytes().get(i / 4).and_then(|c| (*c as char).to_digit(16)).unwrap_or(0);
        w.write_bit(v >> (3 - i % 4) & 1 == 1);
    }
}

/// A record's reference as written, from its kind code.
pub(super) fn typed(r: (u64, u8)) -> Ref {
    let kind = match r.1 {
        2 => DwgReferenceType::SoftOwnership,
        3 => DwgReferenceType::HardOwnership,
        4 => DwgReferenceType::SoftPointer,
        5 => DwgReferenceType::HardPointer,
        _ => DwgReferenceType::Undefined,
    };
    Ref(kind, r.0)
}

/// Index of a part's first connector reference: after hard 0, hard 0,
/// soft 0, hard owner 0, part definition and style.
const FIRST_CONNECTOR: usize = 6;

/// A pipe or structure with its connector count raised to `connectors.len()`
/// and `connectors` as its connector references (after the style),
/// rewriting the record's count field and keeping every other bit.
fn set_connectors(doc: &mut CadDocument, part: Handle, structure: bool, connectors: &[u64]) -> Result<(), DxfError> {
    let refused = || invalid("the part's record is not laid out as a pipe or structure");
    let a = arch_entity(doc, part).ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let (at, after, count) = crate::classes::civil::network_connector_count(data, start, end, structure).ok_or_else(refused)?;
    let count = usize::try_from(count).map_err(|_out_of_range| refused())?;
    let mut refs: Vec<Ref> = a.typed_handles().into_iter().map(typed).collect();
    (refs.len() >= FIRST_CONNECTOR + count).then_some(()).ok_or_else(refused)?;
    refs.splice(FIRST_CONNECTOR..FIRST_CONNECTOR + count, connectors.iter().map(|h| hard_pointer(*h)));
    let bit = |p: usize| data[p / 8] >> (7 - p % 8) & 1 == 1;
    let (head, tail): (Vec<bool>, Vec<bool>) = ((start..at).map(bit).collect(), (after..end).map(bit).collect());
    let strings = a.decode().strings;
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(part).ok_or_else(refused)?.common().clone();
    put_entity(
        doc,
        &dxf,
        common,
        |w| {
            head.iter().for_each(|b| w.write_bit(*b));
            w.write_bit_long(connectors.len() as i32);
            tail.iter().for_each(|b| w.write_bit(*b));
        },
        Body { refs, strings },
    )?;
    Ok(())
}

/// The connector references of a part (see [`set_connectors`]).
fn connectors_of(doc: &CadDocument, part: Handle, structure: bool) -> Option<Vec<u64>> {
    let a = arch_entity(doc, part)?;
    let (data, start, end) = a.main_stream()?;
    let (.., count) = crate::classes::civil::network_connector_count(data, start, end, structure)?;
    let refs = a.typed_handles();
    Some(refs.get(FIRST_CONNECTOR..FIRST_CONNECTOR + usize::try_from(count).ok()?)?.iter().map(|r| r.0).collect())
}

/// A connector (`AECC_NETWORK_PART_CONNECTOR`, an entity on the network's
/// layer) of `part`, paired with the connector `pair` of the part it
/// meets — a connector written in the same call (an oracle connector's
/// pair is never null, Quantities-6: 180/180 paired):
///
/// ```text
/// CONNECTOR (constant)
/// references: soft 0, hard owner 0, pair (soft), part (hard)
/// texts: "AeccImpNetworkPartConnector", "", ""
/// ```
fn write_connector(doc: &mut CadDocument, handle: Handle, layer: &str, pair: u64, part: Handle) -> Result<Handle, DxfError> {
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon { handle, owner_handle: doc.header.model_space_block_handle, layer: layer.into(), layer_handle: Some(layer_handle), ..EntityCommon::default() };
    put_entity(
        doc,
        "AECC_NETWORK_PART_CONNECTOR",
        common,
        |w| run(w, CONNECTOR.0, CONNECTOR.1),
        Body { refs: vec![soft_pointer(0), hard_owner(0), soft_pointer(pair), hard_pointer(part.value())], strings: texts(CONNECTOR_STRINGS) },
    )
}

/// Connects the ends of `pipe` to the structures `start` and `end` (an end
/// given `None` stays open). The pipe must have no connections yet and the
/// structures must be in its network.
///
/// A connected pipe carries one connector per CONNECTED end, start then
/// end; an open end carries none (an oracle pipe with an open end holds
/// one connector, Quantities-6 PP33/PP34: writing an open-end connector
/// made the record carry a null pair reference the application's audit
/// flags). A structure has one per pipe it meets, in the order the pipes
/// were connected. Each connector is paired with the one of the part it
/// meets. The structures keep the positions they have: the application
/// places a connected structure on the lowest pipe end it meets when the
/// network is edited.
pub fn connect_pipe(doc: &mut CadDocument, pipe: Handle, start: Option<Handle>, end: Option<Handle>) -> Result<(), DxfError> {
    let p = arch_entity(doc, pipe).filter(|a| a.dxf_name == "AECC_PIPE").ok_or_else(|| invalid("not a pipe"))?;
    let network = p.typed_handles().get(6).map(|r| r.0);
    if start.is_none() && end.is_none() {
        return Err(invalid("a connection needs a structure"));
    }
    if start.is_some() && start == end {
        return Err(invalid("a pipe cannot meet one structure at both ends"));
    }
    if connectors_of(doc, pipe, false).ok_or_else(|| invalid("the pipe's record is not laid out as a pipe"))?.len() != 0 {
        return Err(invalid("the pipe is connected already"));
    }
    for s in [start, end].into_iter().flatten() {
        let st = arch_entity(doc, s).filter(|a| a.dxf_name == "AECC_STRUCTURE").ok_or_else(|| invalid("not a structure"))?;
        let at = connectors_of(doc, s, true).ok_or_else(|| invalid("the structure's record is not laid out as a structure"))?.len();
        if st.typed_handles().get(FIRST_CONNECTOR + at).map(|r| r.0) != network {
            return Err(invalid("the structure is not in the pipe's network"));
        }
    }
    let layer = doc.get_entity(pipe).map(|e| e.common().layer.clone()).unwrap_or_default();
    // One connector on the pipe per connected end, start then end; the
    // open end writes nothing (no connector, no null pair reference).
    let mut ends: Vec<u64> = Vec::new();
    for structure in [start, end].into_iter().flatten() {
        let own = doc.allocate_handle();
        let other = doc.allocate_handle();
        write_connector(doc, other, &layer, own.value(), structure)?;
        let mut list = connectors_of(doc, structure, true).unwrap_or_default();
        list.push(other.value());
        set_connectors(doc, structure, true, &list)?;
        write_connector(doc, own, &layer, other.value(), pipe)?;
        ends.push(own.value());
    }
    set_connectors(doc, pipe, false, &ends)
}

/// Names a pipe or structure `name` (what the drawing's part list shows).
/// The writer names parts `Pipe - (n)` / `Structure - (n)` by their place
/// in the network; the application may rename a part afterwards (it
/// suffixes a duplicate with ` (1)`) — this writes that name.
///
/// The name goes to the slot the record's own layout pins: the text after
/// the record's `AeccNetworkPartDataField` groups, the one slot rule the
/// read and the write side share. Records this crate writes list no
/// fields, so the name
/// stays at `strings[6]`; the application's carriers hold it past their
/// field groups (Pipe Networks-3B census: no-group pipes with an extra
/// description text `strings[7]`, three number-field groups `strings[25]`,
/// a headwall's one text-field group `strings[13]`), so a re-saved
/// app-written record keeps the name in its slot and a renamed part can be
/// renamed again whatever text its slot holds. A record whose layout does
/// not pin the slot is refused: the slot is never invented.
///
/// The record keeps every bit; only the name text changes. Names are not
/// checked for uniqueness: the application resolves a duplicate on open.
pub fn set_network_part_name(doc: &mut CadDocument, part: Handle, name: &str) -> Result<(), DxfError> {
    let refused = || invalid("not a pipe network part");
    if name.trim().is_empty() {
        return Err(invalid("a part name needs text"));
    }
    let a = arch_entity(doc, part).filter(|a| a.dxf_name == "AECC_PIPE" || a.dxf_name == "AECC_STRUCTURE").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut strings = a.decode().strings;
    let structure = a.dxf_name == "AECC_STRUCTURE";
    let slot = super::super::network::part_name_slot(&data, start, end, &strings, structure).ok_or_else(refused)?;
    strings[slot] = name.to_string();
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(part).ok_or_else(refused)?.common().clone();
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(typed).collect();
    put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    Ok(())
}

/// The `BD` bits of `value` (0 is the two-bit code `10`, 1 is `01`,
/// anything else `00` and the raw little-endian double).
fn bd_bits(value: f64) -> Vec<bool> {
    match value {
        0.0 => vec![true, false],
        1.0 => vec![false, true],
        _ => {
            let mut out = vec![false, false];
            out.extend(
                value
                    .to_le_bytes()
                    .iter()
                    .flat_map(|b| (0..8).map(move |i| b >> (7 - i) & 1 == 1)),
            );
            out
        }
    }
}

/// Replaces the `BD` span `at` of `bits` with `value` (the span's length
/// may change: a 0 or 1 takes 2 bits where another value takes 66).
fn patch_bd(bits: &mut Vec<bool>, at: (usize, usize), value: f64) {
    bits.splice(at.0..at.1, bd_bits(value));
}

/// Replaces the raw-double span `at` of `bits` with `value` (64
/// little-endian bits, the plan arcs' coordinate form).
fn patch_raw(bits: &mut Vec<bool>, at: (usize, usize), value: f64) {
    let raw: Vec<bool> = value
        .to_le_bytes()
        .iter()
        .flat_map(|b| (0..8).map(move |i| b >> (7 - i) & 1 == 1))
        .collect();
    bits.splice(at.0..at.1, raw);
}

/// One record patch: a `BD` word or a raw double (the plan arcs'
/// coordinate form), with the span it replaces.
enum Patch {
    Bd((usize, usize), f64),
    Raw((usize, usize), f64),
}

impl Patch {
    fn at(&self) -> usize {
        match self {
            Patch::Bd(at, _) | Patch::Raw(at, _) => at.0,
        }
    }
}

/// Applies the patches of one record, from the record's end backwards: a
/// patch's length may differ from its span's, and the spans of the
/// earlier patches were read from the record as it was.
fn apply_patches(bits: &mut Vec<bool>, mut patches: Vec<Patch>) {
    patches.sort_by_key(|p| std::cmp::Reverse(p.at()));
    for patch in patches {
        match patch {
            Patch::Bd(at, value) => patch_bd(bits, at, value),
            Patch::Raw(at, value) => patch_raw(bits, at, value),
        }
    }
}

/// A record's class body bits, references and texts (what
/// [`qualifies_values`] compares).
#[derive(PartialEq)]
struct ValueSnapshot {
    bits: Vec<bool>,
    refs: Vec<(u64, u8)>,
    texts: Vec<String>,
}

/// A part record's class body bits, references and texts.
fn value_snapshot(doc: &CadDocument, handle: Handle) -> Option<ValueSnapshot> {
    let a = arch_entity(doc, handle)?;
    let (data, start, end) = a.main_stream()?;
    Some(ValueSnapshot {
        bits: (start..end)
            .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
            .collect(),
        refs: a.typed_handles(),
        texts: a.decode().strings,
    })
}

/// Writes `bits` over `handle`'s record, keeping its references, texts,
/// handle, layer and graphic data.
fn write_part_bits(doc: &mut CadDocument, handle: Handle, bits: &[bool]) -> Result<(), DxfError> {
    let refused = || invalid("the part's record is not one this crate reads");
    let a = arch_entity(doc, handle).ok_or_else(refused)?;
    let strings = a.decode().strings;
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(typed).collect();
    write_part_body(doc, handle, bits, refs, strings)
}

/// Writes `bits`, `refs` and `strings` over `handle`'s record, keeping
/// its handle, layer and graphic data.
fn write_part_body(
    doc: &mut CadDocument,
    handle: Handle,
    bits: &[bool],
    refs: Vec<Ref>,
    strings: Vec<String>,
) -> Result<(), DxfError> {
    let refused = || invalid("the part's record is not one this crate reads");
    let a = arch_entity(doc, handle).ok_or_else(refused)?;
    let dxf = a.dxf_name.clone();
    let common = doc.get_entity(handle).ok_or_else(refused)?.common().clone();
    put_entity(
        doc,
        &dxf,
        common,
        |w| bits.iter().for_each(|b| w.write_bit(*b)),
        Body { refs, strings },
    )?;
    Ok(())
}

/// The part's record qualifies: on a copy of the drawing it is rewritten
/// as it is and must re-encode bit for bit, so the drawing itself is
/// touched only after every record of the call has qualified.
fn qualifies_values(doc: &CadDocument, handle: Handle) -> Result<(), DxfError> {
    let before = value_snapshot(doc, handle)
        .ok_or_else(|| invalid("the record is not one this crate reads"))?;
    let mut copy = doc.clone();
    write_part_bits(&mut copy, handle, &before.bits)?;
    let after = value_snapshot(&copy, handle)
        .ok_or_else(|| invalid("the record is not one this crate reads"))?;
    (before == after)
        .then_some(())
        .ok_or_else(|| invalid("the record does not re-encode bit for bit"))
}

/// The pipes meeting `structure`: (pipe, which end: `false` start, `true`
/// end), in the pipes' record order. A pipe's connector names the
/// structure's connector it meets in its pair reference. `None` when any
/// pipe's record cannot be read for its connectors — whether a pipe meets
/// the structure cannot be told, so the caller refuses rather than write
/// past it.
fn connected_pipe_ends(doc: &CadDocument, structure: Handle) -> Option<Vec<(Handle, bool)>> {
    let mine = connectors_of(doc, structure, true)?;
    let mut out = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else {
            continue;
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            continue;
        };
        if a.dxf_name != "AECC_PIPE" {
            continue;
        }
        let pipe = x.common.handle;
        for (k, c) in connectors_of(doc, pipe, false)?.into_iter().enumerate() {
            let pairs = arch_entity(doc, Handle::new(c))
                .and_then(|a| a.typed_handles().get(2).map(|r| r.0));
            if pairs.is_some_and(|p| mine.contains(&p)) {
                out.push((pipe, k == 1));
            }
        }
    }
    Some(out)
}

/// The outline arcs' coordinate spans of this crate's own structure
/// record (four quarter arcs about the insertion point, as
/// [`add_structure`] writes them: the record run, the identifier, the
/// tail's prefix, then four arcs of two raw coordinates, a bulge and a
/// flag, then the tail's closing run). `None` for any other form — the
/// application's records carry their own cached plan, which stays as the
/// record's own bits (the application recomputes it from the insertion
/// point when it opens the drawing).
fn outline_slots(
    data: &[u8],
    start: usize,
    slots: &crate::classes::civil::StructureSlots,
    end: usize,
) -> Option<Vec<[(usize, usize); 2]>> {
    // The record run holds the part record's words with the connector
    // count last: its length is the create form's less the two bits of
    // the count's `BL 0` plus the count word the record actually keeps
    // (`connect_pipe`'s rewrite grows it to a `BL n`).
    let (count_at, count_after, _) =
        crate::classes::civil::network_connector_count(data, start, end, true)?;
    let mut bits = crate::classes::civil::Bits::new(data, slots.after_axes, end);
    bits.skip(STRUCTURE_RECORD.0 - 4 + (count_after - count_at))?;
    bits.skip(130)?;
    bits.skip(OUTLINE.0)?;
    let coord = |bits: &mut crate::classes::civil::Bits<'_>| {
        let at = bits.pos;
        bits.skip(2)?;
        bits.skip(64)?;
        Some((at + 2, at + 66))
    };
    let mut arcs = Vec::new();
    for _ in 0..4 {
        let x = coord(&mut bits)?;
        let y = coord(&mut bits)?;
        bits.skip(2 + 64)?;
        bits.skip(1)?;
        arcs.push([x, y]);
    }
    (bits.pos + STRUCTURE_TAIL.0 - OUTLINE.1 == end).then_some(arcs)
}

/// A connected pipe's end an insertion move translates: the pipe, the
/// end's two coordinate spans and where they move.
struct EndMove {
    pipe: Handle,
    coords: [(usize, usize); 2],
    to: [f64; 2],
}

/// One structure's in-place value edit: which of its stored values to set
/// (`None` keeps the recorded value).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StructureValuesUpdate {
    /// The insertion point. Its Z is the elevation the application reads
    /// back as the structure's `RimElevation` (captured: `Location.Z` ==
    /// `RimElevation` in every read).
    pub insertion: Option<Vector3>,
    /// The rotation (radians) about the Z axis.
    pub rotation: Option<f64>,
}

/// Edits the stored values of an existing `structure` this crate reads
/// (the layout `add_structure` writes and the application's save form
/// alike): `update` sets its insertion point and/or its rotation, the
/// application's properties-grid edit of such a structure.
///
/// The map (Civil 3D 2027, Pipe Networks-3B scratch copies, one typed
/// edit per stage): the record's insertion point holds X, Y and the
/// elevation the application reads back as the rim (`Location.Z` ==
/// `RimElevation` in every read); a rim edit writes that one `BD` and the
/// record's `RimToSumpHeight` word (the application's own, at a slot its
/// head layout does not pin for this writer — an edited record keeps the
/// source's, and the application recomputes the rim, sump and cached plan
/// from the insertion point when it opens the drawing); a rotation edit
/// rewrites the X and Y axes; an insertion move rewrites the cached plan
/// arcs about the insertion point (the application rewrites its four arc
/// vertices) and moves the X and Y of every connected pipe's end with it,
/// each end keeping its offset from the structure (captured: the
/// application's move took the connected pipe's start X with it, its Z
/// and everything else standing). The record qualifies first: on a copy
/// of the drawing it is rewritten as it is and must re-encode bit for
/// bit, so the drawing itself is written only after every record of the
/// call has qualified (all-or-nothing: a move qualifies the structure and
/// every connected pipe before any of them is written).
///
/// Refused, by name: a `structure` that is not a structure this crate
/// reads, whose record is not laid out as a structure, or does not
/// re-encode bit for bit; a pipe whose record is not laid out as a pipe
/// (whether it meets the structure cannot be told) or does not re-encode
/// bit for bit; an insertion point or rotation that is not finite.
///
/// Not claimed: the record's sump and `RimToSumpHeight` words (this
/// crate's structure record holds no sump field and the application's
/// head layout does not pin the words for this writer; the application
/// derives a structure's sump from its part definition and the connected
/// pipes' inverts, and rewrites `RimToSumpHeight` on its own edit), a
/// connected pipe end's elevation move (see [`set_pipe_values`]) and the
/// network's cached per-part data (the application rewrites it on its own
/// save; the records this crate writes hold none).
pub fn set_structure_values(
    doc: &mut CadDocument,
    structure: Handle,
    update: &StructureValuesUpdate,
) -> Result<(), DxfError> {
    let refused = || invalid("not a pipe network structure this crate reads");
    if let Some(p) = update.insertion {
        if ![p.x, p.y, p.z].iter().all(|v| v.is_finite()) {
            return Err(invalid(
                "the structure's insertion point is not a finite position",
            ));
        }
    }
    if update.rotation.is_some_and(|r| !r.is_finite()) {
        return Err(invalid("the structure's rotation is not a finite angle"));
    }
    let a = arch_entity(doc, structure)
        .filter(|a| a.dxf_name == "AECC_STRUCTURE")
        .ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let slots = crate::classes::civil::structure_slots(data, start, end)
        .ok_or_else(|| invalid("the structure's record is not laid out as a structure"))?;
    let old: [f64; 3] = (0..3)
        .map(|k| crate::classes::civil::bd_at_span(data, slots.insertion[k]))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(refused)?
        .try_into()
        .unwrap();
    let new = update
        .insertion
        .unwrap_or(Vector3::new(old[0], old[1], old[2]));
    let moved = update.insertion.is_some() && new != Vector3::new(old[0], old[1], old[2]);
    let arcs = if moved {
        outline_slots(data, start, &slots, end)
    } else {
        None
    };
    // The connected pipes' ends move with an insertion move, each keeping
    // its offset from the structure.
    let mut ends: Vec<EndMove> = Vec::new();
    if moved {
        let (dx, dy) = (new.x - old[0], new.y - old[1]);
        let refused = || {
            invalid("a pipe's record is not laid out as a pipe (whether it meets the structure cannot be told)")
        };
        for (pipe, is_end) in connected_pipe_ends(doc, structure).ok_or_else(refused)? {
            let a = arch_entity(doc, pipe).ok_or_else(refused)?;
            let (pdata, pstart, pend) = a.main_stream().ok_or_else(refused)?;
            let pslots =
                crate::classes::civil::pipe_slots(pdata, pstart, pend).ok_or_else(refused)?;
            let which = if is_end { pslots.end } else { pslots.start };
            let at = [which[0], which[1]].map(|s| {
                crate::classes::civil::bd_at_span(pdata, s)
                    .ok_or_else(refused)
                    .unwrap()
            });
            ends.push(EndMove { pipe, coords: [which[0], which[1]], to: [at[0] + dx, at[1] + dy] });
        }
    }
    // The records as they will be written: the structure's, then every
    // connected pipe's. The patches of one record apply from its end
    // backwards; the walks' spans are positions in
    // the drawing's data, the bits vector is the record alone.
    let rel = |s: (usize, usize)| (s.0 - start, s.1 - start);
    let mut bits: Vec<bool> = (start..end)
        .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
        .collect();
    let mut patches: Vec<Patch> = Vec::new();
    if update.insertion.is_some() {
        for (k, v) in [new.x, new.y, new.z].iter().enumerate() {
            patches.push(Patch::Bd(rel(slots.insertion[k]), *v));
        }
    }
    if let Some(r) = update.rotation {
        let (c, s) = (r.cos(), r.sin());
        for (k, v) in [c, s, 0.0, -s, c, 0.0].iter().enumerate() {
            patches.push(Patch::Bd(rel(slots.axes[k]), *v));
        }
    }
    if let Some(arcs) = arcs {
        let (dx, dy) = (new.x - old[0], new.y - old[1]);
        for arc in arcs {
            for (k, d) in [(0usize, dx), (1, dy)] {
                let span = arc[k];
                let v = crate::classes::civil::raw_at_span(data, span)
                    .ok_or_else(|| invalid("the structure's plan arc does not read"))?
                    + d;
                patches.push(Patch::Raw(rel(span), v));
            }
        }
    }
    apply_patches(&mut bits, patches);
    let mut edits: Vec<(Handle, Vec<bool>)> = vec![(structure, bits)];
    for EndMove { pipe, coords, to } in ends {
        let refused = || invalid("a pipe's record is not laid out as a pipe");
        let a = arch_entity(doc, pipe).ok_or_else(refused)?;
        let (pdata, pstart, pend) = a.main_stream().ok_or_else(refused)?;
        let mut pbits: Vec<bool> = (pstart..pend)
            .map(|p| pdata[p / 8] >> (7 - p % 8) & 1 == 1)
            .collect();
        apply_patches(
            &mut pbits,
            vec![
                Patch::Bd((coords[0].0 - pstart, coords[0].1 - pstart), to[0]),
                Patch::Bd((coords[1].0 - pstart, coords[1].1 - pstart), to[1]),
            ],
        );
        edits.push((pipe, pbits));
    }
    // No-op edits write nothing; every changed record qualifies before
    // anything is written.
    edits.retain(|(h, bits)| value_snapshot(doc, *h).is_some_and(|s| s.bits != *bits));
    for (handle, _) in &edits {
        qualifies_values(doc, *handle)?;
    }
    for (handle, bits) in &edits {
        write_part_bits(doc, *handle, bits)?;
    }
    Ok(())
}

/// One pipe's in-place value edit: which of its ends to set (`None` keeps
/// the recorded value).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PipeValuesUpdate {
    /// Where the pipe starts.
    pub start: Option<Vector3>,
    /// Where the pipe ends.
    pub end: Option<Vector3>,
}

/// Edits the stored ends of an existing `pipe` this crate reads (the
/// layout `add_pipe` writes and the application's save form alike):
/// `update` sets the pipe's start and/or its end, the application's
/// in-place edit of a pipe's start/end elevation or position (the
/// application's properties grid exposes the ends' elevations through
/// them; its `Slope` is a read-only derived member).
///
/// The map (Civil 3D 2027, Pipe Networks-3B scratch copies, one typed
/// edit per stage): the record's last six `BD`s are its start and end;
/// an end edit is those three words (the application additionally
/// refreshes its cached slope and length words, which it recomputes from
/// the ends when it opens the drawing — this crate's records hold the
/// create form's words and keep them). The pipe qualifies first: on a
/// copy of the drawing it is rewritten as it is and must re-encode bit
/// for bit.
///
/// Refused, by name: a `pipe` that is not a pipe this crate reads, whose
/// record is not laid out as a pipe, or does not re-encode bit for bit;
/// an end that is not a finite position; an edit that would leave the two
/// ends equal (a pipe needs two distinct ends, the create writer's rule);
/// and a move of an end a connector ties to a structure — the
/// application's own edit moves the connected structure with the end (its
/// rim follows by the structure's own recompute, which the captures show
/// is not a function of the pipe's move alone) and that recompute is not
/// claimed here.
///
/// Not claimed: the application's cached slope/length words beside an end
/// edit and the connected structure's rim recompute (see the refusal
/// above); a pipe's size or part is not edited here.
pub fn set_pipe_values(
    doc: &mut CadDocument,
    pipe: Handle,
    update: &PipeValuesUpdate,
) -> Result<(), DxfError> {
    let refused = || invalid("not a pipe network pipe this crate reads");
    for p in [update.start, update.end].into_iter().flatten() {
        if ![p.x, p.y, p.z].iter().all(|v| v.is_finite()) {
            return Err(invalid("the pipe's end is not a finite position"));
        }
    }
    let a = arch_entity(doc, pipe)
        .filter(|a| a.dxf_name == "AECC_PIPE")
        .ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let slots = crate::classes::civil::pipe_slots(data, start, end)
        .ok_or_else(|| invalid("the pipe's record is not laid out as a pipe"))?;
    let old_start: [f64; 3] = (0..3)
        .map(|k| crate::classes::civil::bd_at_span(data, slots.start[k]))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(refused)?
        .try_into()
        .unwrap();
    let old_end: [f64; 3] = (0..3)
        .map(|k| crate::classes::civil::bd_at_span(data, slots.end[k]))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(refused)?
        .try_into()
        .unwrap();
    let old_start = Vector3::new(old_start[0], old_start[1], old_start[2]);
    let old_end = Vector3::new(old_end[0], old_end[1], old_end[2]);
    let new_start = update.start.unwrap_or(old_start);
    let new_end = update.end.unwrap_or(old_end);
    if new_start.distance(&new_end) < 1e-9 {
        return Err(invalid("a pipe needs two distinct ends"));
    }
    // The application's own end edit moves the connected structure with
    // the end (its rim follows by the structure's own recompute); a
    // connected pipe's tied end is not edited here.
    let connected = !connectors_of(doc, pipe, false)
        .unwrap_or_default()
        .is_empty();
    if connected
        && (update.start.is_some_and(|p| p != old_start)
            || update.end.is_some_and(|p| p != old_end))
    {
        return Err(invalid("the pipe is connected to a structure: the application moves the structure with a connected end by its own recompute, which is not claimed here"));
    }
    let mut bits: Vec<bool> = (start..end)
        .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
        .collect();
    let mut patches: Vec<Patch> = Vec::new();
    if let Some(p) = update.start {
        for (k, v) in [p.x, p.y, p.z].iter().enumerate() {
            patches.push(Patch::Bd(
                (slots.start[k].0 - start, slots.start[k].1 - start),
                *v,
            ));
        }
    }
    if let Some(p) = update.end {
        for (k, v) in [p.x, p.y, p.z].iter().enumerate() {
            patches.push(Patch::Bd(
                (slots.end[k].0 - start, slots.end[k].1 - start),
                *v,
            ));
        }
    }
    apply_patches(&mut bits, patches);
    let unchanged = value_snapshot(doc, pipe).is_some_and(|s| s.bits == bits);
    qualifies_values(doc, pipe)?;
    if !unchanged {
        write_part_bits(doc, pipe, &bits)?;
    }
    Ok(())
}

/// A pipe's slope with its sign convention named. The captured edit
/// (`SetSlopeHoldStart(0.02)`) is `Rise(0.02)` — the pipe's end rose from
/// its start — while the application's `Slope` property reads the fall of
/// the same record, `-0.02`: the setter's argument and the property's
/// read differ in sign, and this type names the one a caller means.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum PipeSlope {
    /// The end rises from the start: end Z − start Z = rise × plan length.
    Rise(f64),
    /// The end falls from the start: end Z − start Z = −(fall × plan length).
    Fall(f64),
}

/// Edits the slope of an existing `pipe` this crate reads (the layout
/// `add_pipe` writes and the application's save form alike): `slope` sets
/// the pipe's rise or fall over its plan length, the application's
/// `SetSlopeHoldStart` edit — the start end is held and the end's Z is
/// recomputed.
///
/// The map (Civil 3D 2027, one typed edit on a scratch copy of a tutorial
/// pipe network): `SetSlopeHoldStart(0.02)` left the record's start end
/// bit for bit and rewrote the end's Z to
/// `start Z + 0.02 × plan length` exactly (the plan length is the
/// hypotenuse of the ends' X and Y differences; the end's X and Y
/// stand), and no other word of the record changed but the record's head
/// key block — the per-save stamp the application rewrites and reorders
/// on its own save, which stays as the record's own bits here. No
/// structure record changed (every other pipe and all ten structures of
/// the capture are byte-identical), so a connected pipe's slope edit is
/// written to the pipe alone.
///
/// The pipe qualifies first: on a copy of the drawing it is rewritten as
/// it is and must re-encode bit for bit, so the drawing itself is
/// touched only after the record has qualified. A zero-change edit (the
/// slope the record already has) writes nothing.
///
/// Refused, by name: a `pipe` that is not a pipe this crate reads, whose
/// record is not laid out as a pipe, or does not re-encode bit for bit; a
/// slope that is not a finite number; and a pipe whose ends have no plan
/// length (a vertical pipe: the slope acts over the plan length, and
/// there is none).
///
/// Not claimed: the application's per-save key block beside the edit
/// (carried as the record's own bits) and any cached slope and length
/// words the application may refresh when it reopens the drawing (no
/// word of the capture's record changed but the end's Z and the keys).
pub fn set_pipe_slope(doc: &mut CadDocument, pipe: Handle, slope: PipeSlope) -> Result<(), DxfError> {
    let rise = match slope {
        PipeSlope::Rise(r) => r,
        PipeSlope::Fall(f) => -f,
    };
    if !rise.is_finite() {
        return Err(invalid("the pipe's slope is not a finite number"));
    }
    let refused = || invalid("not a pipe network pipe this crate reads");
    let a = arch_entity(doc, pipe)
        .filter(|a| a.dxf_name == "AECC_PIPE")
        .ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let slots = crate::classes::civil::pipe_slots(data, start, end)
        .ok_or_else(|| invalid("the pipe's record is not laid out as a pipe"))?;
    let start_at: [f64; 3] = (0..3)
        .map(|k| crate::classes::civil::bd_at_span(data, slots.start[k]))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(refused)?
        .try_into()
        .unwrap();
    let end_at: [f64; 3] = (0..3)
        .map(|k| crate::classes::civil::bd_at_span(data, slots.end[k]))
        .collect::<Option<Vec<_>>>()
        .ok_or_else(refused)?
        .try_into()
        .unwrap();
    let plan = ((end_at[0] - start_at[0]).powi(2) + (end_at[1] - start_at[1]).powi(2)).sqrt();
    if plan == 0.0 {
        return Err(invalid("the pipe is vertical: its slope acts over the plan length, and there is none"));
    }
    let new_end_z = start_at[2] + rise * plan;
    if new_end_z == end_at[2] {
        return Ok(());
    }
    let mut bits: Vec<bool> = (start..end)
        .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
        .collect();
    apply_patches(
        &mut bits,
        vec![Patch::Bd((slots.end[2].0 - start, slots.end[2].1 - start), new_end_z)],
    );
    qualifies_values(doc, pipe)?;
    write_part_bits(doc, pipe, &bits)?;
    Ok(())
}

/// A part definition's catalog text: the value of the field group whose
/// code is `code` (the groups the read side's module docs describe:
/// `AeccNetworkPartDataField`, empty text, code, description, context,
/// unit, value).
fn definition_text<'a, S: AsRef<str>>(strings: &'a [S], code: &str) -> Option<&'a str> {
    (0..strings.len().saturating_sub(6))
        .find(|&i| {
            strings[i].as_ref() == "AeccNetworkPartDataField"
                && strings.get(i + 2).is_some_and(|s| s.as_ref() == code)
        })
        .and_then(|i| strings.get(i + 6)).map(|s| s.as_ref())
}

/// A part definition's `PipeInnerDiameter` field, in inches (the read
/// side's number-field walk of the definition's record).
fn definition_inner_diameter(doc: &CadDocument, definition: Handle) -> Option<f64> {
    let o = object(doc, definition)?;
    let (data, start, end) = o.main_stream()?;
    let strings = o.decode().strings;
    crate::classes::civil::network::number_field_slots(data, start, end, &strings)
        .into_iter()
        .find(|f| f.1 == "PipeInnerDiameter")
        .map(|f| f.4)
}

/// Sets the part size of an existing `pipe` this crate reads to the
/// catalog size `size` (one of [`network_pipe_sizes`]) of the pipe's own
/// family: the application's same-family `SwapPartFamilyAndSize` edit.
///
/// The map (Civil 3D 2027, one typed swap on a scratch copy of a tutorial
/// pipe network, an 18 inch Concrete Pipe swapped to the 12 inch size of
/// the same family): the record's part-definition reference (its fifth
/// reference, hard pointer) names the size's part definition — the
/// application wrote the size's definition beside the swap, this writer
/// ensures it by the same construction [`add_pipe_of_size`] uses, keyed
/// by family id and catalog row, and reuses one already present; the
/// description text the two record forms keep as their third carrier text
/// becomes the family's name (the capture's swap wrote "Concrete Pipe"
/// there); and both end Zs are lowered by
/// `(old − new) inner diameter / 24` feet — half the inner-diameter
/// change — so the pipe's inverts stand and its slope and plan length do
/// not move (the capture moved both ends by exactly 0.25 feet for
/// 18 → 12 inch). No other bit of the pipe record changed in the capture.
///
/// All-or-nothing: nothing is written before the pipe's expected form
/// qualifies — the as-is record is rewritten as it is on a copy of the
/// drawing and must re-encode bit for bit, and the expected form (new
/// definition reference, description, end Zs) is written to a copy, the
/// size's definition ensured there, and must read back exactly as
/// intended — and only then are the size's definition and the edited
/// record written. A size that is already the pipe's writes nothing.
///
/// Refused, by name: a `pipe` that is not a pipe this crate reads, whose
/// record is not laid out as a pipe, or does not re-encode bit for bit; a
/// size of no such name in the catalog; a pipe whose part definition is
/// not a definition this crate reads, names another family (its
/// `Catalog_PartName` differs from the size's family's), or keeps no
/// readable `PipeInnerDiameter` (the invert-keeping move cannot be
/// derived); and a record whose carrier texts do not read.
///
/// Not claimed: the network record's cached per-part data (the
/// application rewrites it on its own save; the capture's swap moved 10
/// bits of it, the records this crate writes hold none), and a
/// structure's part family or size swap — the capture's Eccentric →
/// Concentric Cylindrical swap rebuilds the structure's whole part record
/// in the application's own form (the record grows by 500 bits and two
/// texts join its stream), a form this crate's structure records do not
/// take.
pub fn set_pipe_part_size(doc: &mut CadDocument, pipe: Handle, size: &str) -> Result<(), DxfError> {
    let sized = PIPE_SIZES.iter().find(|s| s.name == size).ok_or_else(|| invalid("no pipe size of that name"))?;
    let family = PIPES.iter().find(|f| f.name == sized.family).ok_or_else(|| invalid("no pipe family of that name"))?;
    #[expect(clippy::string_slice, reason = "pipe family keys are constant ASCII text of at least 64 characters")]
    let (suffix, (bits_len, hex), template_strings) = match sized.template {
        Some(i) => (
            SIZE_TEMPLATES[i].key_suffix,
            SIZE_TEMPLATES[i].definition,
            SIZE_TEMPLATES[i].definition_strings,
        ),
        None => (&family.key[64..], family.definition, family.definition_strings),
    };
    let mut target_strings: Vec<&str> = template_strings.to_vec();
    for (context, value) in [("Catalog_BasicTableRowID", sized.row), ("Catalog_PartSizeName", sized.name)] {
        let i = target_strings.iter().position(|s| *s == context).ok_or_else(|| invalid("the family's definition lacks a size field"))?;
        target_strings[i + 2] = value;
    }
    let target_part_name = definition_text(&target_strings, "PrtNm")
        .ok_or_else(|| invalid("the family's definition lacks a part name"))?;
    let key = format!("{}{}{suffix}", family.family.replace('-', ""), sized.row.replace('-', ""));
    let refused = || invalid("not a pipe network pipe this crate reads");
    let a = arch_entity(doc, pipe)
        .filter(|a| a.dxf_name == "AECC_PIPE")
        .ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let slots = crate::classes::civil::pipe_slots(data, start, end)
        .ok_or_else(|| invalid("the pipe's record is not laid out as a pipe"))?;
    let refs = a.typed_handles();
    let definition = crate::classes::civil::network::part_definition(&refs)
        .ok_or_else(|| invalid("the pipe's part definition is not one this crate reads"))?;
    if object(doc, Handle::new(definition))
        .filter(|o| o.dxf_name == "AECC_NETWORK_PART_DEF")
        .is_none()
    {
        return Err(invalid("the pipe's part definition is not one this crate reads"));
    }
    let cur_strings = object(doc, Handle::new(definition))
        .and_then(|o| Some((o.decode().strings.clone(), o.main_stream()?)))
        .ok_or_else(|| invalid("the pipe's part definition is not one this crate reads"))?;
    if definition_text(&cur_strings.0, "PrtNm") != Some(target_part_name) {
        return Err(invalid(
            "the size belongs to another pipe family than the pipe's part definition names",
        ));
    }
    let old_dia = crate::classes::civil::network::number_field_slots(cur_strings.1 .0, cur_strings.1 .1, cur_strings.1 .2, &cur_strings.0)
        .into_iter()
        .find(|f| f.1 == "PipeInnerDiameter")
        .map(|f| f.4)
        .ok_or_else(|| invalid("the pipe's part definition keeps no readable inner diameter"))?;
    let old_start_z = crate::classes::civil::bd_at_span(data, slots.start[2]).ok_or_else(refused)?;
    let old_end_z = crate::classes::civil::bd_at_span(data, slots.end[2]).ok_or_else(refused)?;
    // The size's definition is ensured on a copy of the drawing first and
    // its inner diameter read there (the read side's number-field walk of
    // the definition's record), so the invert-keeping move is derived
    // before anything is written.
    qualifies_values(doc, pipe)?;
    let mut copy = doc.clone();
    let copy_def =
        ensure_definition_with(&mut copy, &key, (bits_len, hex), &target_strings, |_| Ok(Vec::new()))?;
    let target_dia = definition_inner_diameter(&copy, copy_def)
        .ok_or_else(|| invalid("the size's part definition keeps no readable inner diameter"))?;
    let drop = (old_dia - target_dia) / 24.0;
    let mut bits: Vec<bool> = (start..end)
        .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
        .collect();
    let mut patches: Vec<Patch> = Vec::new();
    if old_start_z - drop != old_start_z {
        patches.push(Patch::Bd(
            (slots.start[2].0 - start, slots.start[2].1 - start),
            old_start_z - drop,
        ));
    }
    if old_end_z - drop != old_end_z {
        patches.push(Patch::Bd((slots.end[2].0 - start, slots.end[2].1 - start), old_end_z - drop));
    }
    apply_patches(&mut bits, patches);
    let mut texts = a.decode().strings;
    if texts.len() < 3 {
        return Err(invalid("the pipe's carrier texts do not read"));
    }
    texts[2] = sized.family.to_string();
    // The expected record as it will read back: the same walk, with the
    // ensured definition's reference in the part definition's place.
    let expected = |def: Handle| ValueSnapshot {
        refs: {
            let mut r = refs.clone();
            r[4].0 = def.value();
            r
        },
        bits: bits.clone(),
        texts: texts.clone(),
    };
    // Nothing is written before the expected form qualifies: the expected
    // form written to the copy (the size's definition ensured there) must
    // read back exactly as intended.
    let wanted = expected(copy_def);
    write_part_body(
        &mut copy,
        pipe,
        &bits,
        wanted.refs.iter().map(|r| typed(*r)).collect(),
        texts.clone(),
    )?;
    let after = value_snapshot(&copy, pipe)
        .ok_or_else(|| invalid("the record is not one this crate reads"))?;
    if after != wanted {
        return Err(invalid("the pipe's record does not re-encode bit for bit"));
    }
    // Commit: the same construction on the drawing gives the definition
    // the same handle and the same inner diameter, and an unchanged
    // record writes nothing.
    let def = ensure_definition_with(doc, &key, (bits_len, hex), &target_strings, |_| Ok(Vec::new()))?;
    if definition_inner_diameter(doc, def) != Some(target_dia) {
        return Err(invalid("the size's part definition keeps no readable inner diameter"));
    }
    let wanted = expected(def);
    if value_snapshot(doc, pipe).is_some_and(|s| s == wanted) {
        return Ok(());
    }
    write_part_body(doc, pipe, &bits, wanted.refs.iter().map(|r| typed(*r)).collect(), texts)?;
    Ok(())
}

/// Sets the part size of an existing `structure` this crate reads to a
/// catalog size of the structure's own family (the application's
/// same-family `SwapPartFamilyAndSize` edit): `family` is one of
/// [`network_part_families`] with a structure record and
/// [`network_structure_size_fields`], `fields` the size fields (code and
/// value; the fields not given keep the family's own size).
///
/// The map (Civil 3D 2027, one typed swap on a scratch copy of a tutorial
/// pipe network, a 44 x 6 x 37 inch Concrete Rectangular Headwall swapped
/// to the 56 x 6 x 37 inch size of the same family): the record's
/// part-definition reference (its fifth reference, hard pointer) names
/// the size's part definition — the application wrote the size's
/// definition beside the swap, this writer ensures it by the same
/// construction [`add_structure_of_size`] uses, keyed by family id and
/// size fields, and reuses one already present; the record's second
/// carrier text becomes the family's name (the capture's swap wrote
/// "Concrete Rectangular Headwall" there). Every other bit of the
/// structure record the capture carried, this writer carries: the record
/// does not change length or layout on a same-family size swap, its
/// insertion point and axes stand, and its cached place outline is the
/// application's own recompute — the application rewrites it from the
/// insertion point when it opens the drawing (the create path's own
/// rule, [`add_structure`]'s cached outline), so those bits are the
/// record's own carried value here, not words this writer derives.
///
/// All-or-nothing: nothing is written before the structure's expected
/// form qualifies — the as-is record is rewritten as it is on a copy of
/// the drawing and must re-encode bit for bit, and the expected form (new
/// definition reference, family text) is written to a copy, the size's
/// definition ensured there, and must read back exactly as intended — and
/// only then are the size's definition and the edited record written. A
/// size that is already the structure's writes nothing.
///
/// Refused, by name: a `structure` that is not a structure this crate
/// reads, whose record is not laid out as a structure, or does not
/// re-encode bit for bit; a family with no structure record, a field
/// that is not one of the family's size fields, a value the catalog does
/// not list, a size the catalog rejects; a structure whose part
/// definition is not a definition this crate reads or names another
/// family (its `Catalog_PartName` differs from the target family's); and
/// a record whose carrier texts do not read.
///
/// Not claimed: the application's per-save key block beside the edit
/// (carried as the record's own bits) and the cached place outline's
/// rewrite for the new size (see the map; the capture's swap rewrote 153
/// bits of that cache, all of them the four corner points the application
/// re-derives from the insertion point and the size).
pub fn set_structure_part_size(doc: &mut CadDocument, structure: Handle, family: &str, fields: &[(&str, f64)]) -> Result<(), DxfError> {
    let sizes = STRUCTURE_SIZES.iter().find(|s| s.family == family).ok_or_else(|| invalid("no structure family of that name"))?;
    let part = STRUCTURES.iter().find(|f| f.name == family).ok_or_else(|| invalid("no structure family of that name"))?;
    part.record.ok_or_else(|| invalid("the family has no structure record"))?;
    let sized = super::network_structure_sizes::sized_structure(part, sizes, fields)?;
    let target_part_name = definition_text(&sized.texts, "PrtNm")
        .ok_or_else(|| invalid("the family's definition lacks a part name"))?;
    let refused = || invalid("not a pipe network structure this crate reads");
    let a = arch_entity(doc, structure)
        .filter(|a| a.dxf_name == "AECC_STRUCTURE")
        .ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    crate::classes::civil::structure_slots(data, start, end)
        .ok_or_else(|| invalid("the structure's record is not laid out as a structure"))?;
    let refs = a.typed_handles();
    let definition = crate::classes::civil::network::part_definition(&refs)
        .ok_or_else(|| invalid("the structure's part definition is not one this crate reads"))?;
    let Some(def_object) = object(doc, Handle::new(definition)).filter(|o| o.dxf_name == "AECC_NETWORK_PART_DEF") else {
        return Err(invalid("the structure's part definition is not one this crate reads"));
    };
    let cur_strings = def_object.decode().strings;
    if definition_text(&cur_strings, "PrtNm") != Some(target_part_name) {
        return Err(invalid(
            "the size belongs to another structure family than the structure's part definition names",
        ));
    }
    if definition_text(&cur_strings, "PrtSN") == definition_text(&sized.texts, "PrtSN") {
        return Ok(());
    }
    // The size's definition is ensured on a copy of the drawing first, so
    // the expected form qualifies before anything is written.
    qualifies_values(doc, structure)?;
    let mut copy = doc.clone();
    let copy_def = ensure_definition_with(&mut copy, &sized.key, (sized.definition.0, &sized.definition.1), &sized.texts.iter().map(|s| s.as_str()).collect::<Vec<_>>(), |doc| body_refs(doc, &sized.body))?;
    let mut texts = a.decode().strings;
    if texts.len() < 3 {
        return Err(invalid("the structure's carrier texts do not read"));
    }
    texts[2] = part.name.to_string();
    let bits: Vec<bool> = (start..end)
        .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
        .collect();
    // The expected record as it will read back: the record as it stands,
    // with the ensured definition's reference in the part definition's
    // place and the family's name in the second carrier text.
    let expected = |def: Handle| ValueSnapshot {
        refs: {
            let mut r = refs.clone();
            r[4].0 = def.value();
            r
        },
        bits: bits.clone(),
        texts: texts.clone(),
    };
    let wanted = expected(copy_def);
    write_part_body(
        &mut copy,
        structure,
        &bits,
        wanted.refs.iter().map(|r| typed(*r)).collect(),
        texts.clone(),
    )?;
    let after = value_snapshot(&copy, structure)
        .ok_or_else(|| invalid("the record is not one this crate reads"))?;
    if after != wanted {
        return Err(invalid("the structure's record does not re-encode bit for bit"));
    }
    // Commit: the same construction on the drawing gives the definition
    // the same handle, and an unchanged record writes nothing.
    let def = ensure_definition_with(doc, &sized.key, (sized.definition.0, &sized.definition.1), &sized.texts.iter().map(|s| s.as_str()).collect::<Vec<_>>(), |doc| body_refs(doc, &sized.body))?;
    let wanted = expected(def);
    if value_snapshot(doc, structure).is_some_and(|s| s == wanted) {
        return Ok(());
    }
    let before = value_snapshot(doc, structure)
        .ok_or_else(|| invalid("the record is not one this crate reads"))?;
    write_part_body(doc, structure, &bits, wanted.refs.iter().map(|r| typed(*r)).collect(), texts)?;
    if value_snapshot(doc, structure).is_some_and(|s| s == wanted) {
        return Ok(());
    }
    // The write did not land as intended: restore the record as it stood.
    write_part_body(doc, structure, &before.bits, before.refs.iter().map(|r| typed(*r)).collect(), before.texts)?;
    Err(invalid("the structure's record does not re-encode bit for bit"))
}

/// A record a delete removes, qualified before anything moves: the
/// record re-encodes bit for bit through this crate's own writer.
struct RemovedRecord {
    handle: Handle,
    common: EntityCommon,
    data: ArchEntityData,
}

/// A survivor's repair, pre-encoded before anything moves: the record is
/// written again with every reference naming a removed handle either
/// dropped (`RefDrop` — a naming slot leaves the stream) or nulled in
/// place (`PairNull` — the slot and its kind stay, the handle goes to
/// zero, the connector's paired-end form). `NetworkRefresh` carries the
/// network's data-stream field refresh (see `NetworkRefreshFields`);
/// `ViewSlotNull` carries the profile view's graph-list form (the gone
/// graph part's slot nulled in place, the packed tail entry dropped).
enum SurvivorRepair {
    RefDrop {
        handle: Handle,
        common: EntityCommon,
        data: ArchEntityData,
    },
    PairNull {
        handle: Handle,
        common: EntityCommon,
        data: ArchEntityData,
    },
    NetworkRefresh {
        handle: Handle,
        common: EntityCommon,
        data: ArchEntityData,
        fields: NetworkRefreshFields,
    },
    ViewSlotNull {
        handle: Handle,
        common: EntityCommon,
        data: ArchEntityData,
    },
}

/// The network record's data-stream fields the application's own save
/// refreshes when a part is deleted, decoded from the entdel d9 captures
/// (the pipe pair `ENTDEL_d9pipe_1.dwg` → `ENTDEL_d9pipe_2.dwg` and the
/// structure pair `ENTDEL_d9structure_1.dwg` → `ENTDEL_d9structure_2.dwg`).
/// All edits are in place — the data-stream length never moves.
///
/// The fields are located by the record's own typed field walk
/// ([`ArchEntityData::network_fields`], the decode model merged on
/// main): the walk arrives at the deleted-pipe counter and the
/// surviving-structure count by position, past the summary blob it
/// names as a sized-but-uninterpreted span — never by an offset taken
/// from one file and never by a value search, so a network with other
/// parts or a longer name still lands on its own fields.
///
/// The two cached summary spans the application also rewrites on every
/// part delete (a pipe's delete: bytes 740-742 and 767-774; a
/// structure's: 740-743 and 766-774) stay a named gap: the walk places
/// the summary blob as a named span and no model decodes its inside, so
/// the rebuilt record keeps the before-file's bytes there and the proof
/// tests pin the residual.
#[derive(Clone, Copy)]
struct NetworkRefreshFields {
    /// `true` for a structure's delete, `false` for a pipe's.
    structure_delete: bool,
    /// The network's surviving `AECC_STRUCTURE` records (the count the
    /// record's reference stream names after this delete).
    structure_count: u8,
    /// The removed structure's own surface elevation — the higher of
    /// the two levels its cached preview's profile mark carries. The
    /// preview rewrite's refusal gate; `None` on a pipe's delete (the
    /// preview never moves then) or a structure whose preview does not
    /// decode to exactly two levels.
    removed_structure_elevation: Option<f64>,
    /// The first surviving structure's own surface elevation, in
    /// ascending handle order — the value the crown band re-caches.
    reference_elevation: Option<f64>,
}

/// The preview's polyline shape the rewrite knows: the points per
/// polyline record, the decode model's pinned form on all four
/// captures (`tests/rt_decode_network_fields.rs`). A preview of
/// another shape is not rewritten — its bytes stay.
const PREVIEW_POLY_COUNTS: [usize; 6] = [5, 5, 2, 2, 2, 2];

/// The crown band — the preview points a structure's delete moves —
/// named by `(owner, index)`, the identity the record gives every
/// point: the owning polyline record's position among the preview's
/// polyline records, and the point's position within it. The nine
/// positions the decode model pins on all four captures (`tests/`
/// `rt_decode_network_fields.rs`) — the preview's greatest elevation,
/// its top edge with the corner marks that close it. A point is never
/// picked by its elevation value.
const CROWN_BAND: [(usize, usize); 9] = [
    (0, 2),
    (0, 3),
    (1, 0),
    (1, 3),
    (1, 4),
    (2, 0),
    (2, 1),
    (5, 0),
    (5, 1),
];

/// Writes `width` bits, MSB first, at an absolute bit position.
fn write_bits_at(data: &mut [u8], bit: usize, width: usize, value: u64) {
    for index in 0..width {
        let at = bit + index;
        let set = (value >> (width - 1 - index)) & 1 == 1;
        let mask = 0x80 >> (at % 8);
        if set {
            data[at / 8] |= mask;
        } else {
            data[at / 8] &= !mask;
        }
    }
}

/// Writes one BD value at a bit position: `10` for 0.0, `01` for 1.0,
/// `00` plus the raw little-endian f64 otherwise.
fn write_bd_at(data: &mut [u8], bit: usize, value: f64, what: &str) -> Result<(), DxfError> {
    if data.len() * 8 < bit + 2 {
        return Err(invalid(&format!("the {what} field sits past the record's end")));
    }
    if value == 0.0 {
        write_bits_at(data, bit, 2, 0b10);
        return Ok(());
    }
    if value == 1.0 {
        write_bits_at(data, bit, 2, 0b01);
        return Ok(());
    }
    write_bits_at(data, bit, 2, 0b00);
    if !write_bytes_at_bit(data, (bit + 2) as i64, &value.to_le_bytes()) {
        return Err(invalid(&format!("the {what} field sits past the record's end")));
    }
    Ok(())
}

/// Applies the network's mapped field refresh to its encoded record:
/// the deleted-pipe counter and the structure count, at the spans the
/// record's own typed field walk located
/// ([`ArchEntityData::network_fields`]).
fn write_network_fields(
    raw: &mut [u8],
    fields: &NetworkRefreshFields,
    counter_at: usize,
    count_at: usize,
) -> Result<(), DxfError> {
    if raw.len() * 8 < counter_at + 2 || raw.len() * 8 < count_at + 10 {
        return Err(invalid("the network record is shorter than its field walk"));
    }
    // The deleted-pipe counter and the structure count.
    let deleted_pipes = if fields.structure_delete { 0.0 } else { 1.0 };
    write_bd_at(raw, counter_at, deleted_pipes, "deleted-pipe counter")?;
    write_bits_at(raw, count_at, 2, 0b01);
    write_bits_at(raw, count_at + 2, 8, u64::from(fields.structure_count));
    Ok(())
}

fn qualify_removed(doc: &CadDocument, handle: Handle, dxf: &str, what: &str) -> Result<RemovedRecord, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid(&format!("the {what} was not found")));
    };
    let ExtendedEntityData::Arch(a) = &x.data else {
        return Err(invalid(&format!("the {what} is not a civil record")));
    };
    if a.dxf_name != dxf {
        return Err(invalid(&format!("the {what} is not a record of class {dxf}")));
    }
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw, _) = writer.encode_architecture_entity_with_references(&x.common, a, |_| {})?;
    if !same_record_bits(&raw, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
        return Err(invalid(&format!("the {what} does not re-encode bit for bit")));
    }
    Ok(RemovedRecord { handle, common: x.common.clone(), data: a.clone() })
}

/// The connector records of a part, qualified (the part's own connector
/// slots, the count the record's own layout pins, `None` for a record
/// that is not laid out as the class).
fn qualified_connectors(doc: &CadDocument, part: Handle, structure: bool, what: &str) -> Result<Vec<RemovedRecord>, DxfError> {
    let Some(handles) = connectors_of(doc, part, structure) else {
        return Err(invalid(&format!("the {what}'s record is not laid out as a {what}")));
    };
    handles
        .into_iter()
        .map(|h| qualify_removed(doc, Handle::new(h), "AECC_NETWORK_PART_CONNECTOR", "connector of the part"))
        .collect()
}

/// One part's delete pieces: the part, its connectors, and the
/// `AECC_GRAPH_PROFILE_NETWORK_PART` records that name it — every record
/// qualified; `network_erased` tells the scan that the part's network
/// goes with this delete too, so its naming the part asks no repair.
fn collect_part_cascade(
    doc: &CadDocument,
    part: Handle,
    structure: bool,
    erased_extra: &[u64],
) -> Result<(Vec<RemovedRecord>, Vec<SurvivorRepair>), DxfError> {
    let what = if structure { "structure" } else { "pipe" };
    let dxf = if structure { "AECC_STRUCTURE" } else { "AECC_PIPE" };
    let mut removed = vec![qualify_removed(doc, part, dxf, what)?];
    removed.extend(qualified_connectors(doc, part, structure, what)?);
    let repairs = collect_namers(doc, erased_extra, &mut removed, structure)?;
    Ok((removed, repairs))
}

/// One network survivor repair, its record qualified first and its
/// data-stream field refresh computed from the surviving structures it
/// still names (the delete kind picks the deleted-pipe counter).
fn network_repair(
    doc: &CadDocument,
    handle: Handle,
    erased_extra: &[u64],
    removed: &[RemovedRecord],
    structure: bool,
) -> Result<SurvivorRepair, DxfError> {
    let r = qualify_removed(doc, handle, "AECC_NETWORK", "network of the removed part")?;
    let fields = network_refresh_fields(doc, &r.data, erased_extra, removed, structure)?;
    Ok(SurvivorRepair::NetworkRefresh {
        handle: r.handle,
        common: r.common,
        data: r.data,
        fields,
    })
}

/// One profile-view survivor repair, its record qualified first: the
/// view's graph-list form (the gone graph part's slot nulled in place,
/// its packed tail entry dropped) instead of a plain reference drop.
fn view_slot_repair(doc: &CadDocument, handle: Handle) -> Result<SurvivorRepair, DxfError> {
    let r = qualify_removed(doc, handle, "AECC_PROFILE_VIEW", "profile view of the removed graph part")?;
    Ok(SurvivorRepair::ViewSlotNull {
        handle: r.handle,
        common: r.common,
        data: r.data,
    })
}

/// One survivor repair, its record qualified first: `null` chooses the
/// pair-slot form (the handle goes to zero, the slot and its kind stay)
/// over the reference-dropping form.
fn survivor_repair(doc: &CadDocument, handle: Handle, dxf: &str, what: &str, null: bool) -> Result<SurvivorRepair, DxfError> {
    let r = qualify_removed(doc, handle, dxf, what)?;
    let (common, data) = (r.common, r.data);
    Ok(match null {
        true => SurvivorRepair::PairNull { handle: r.handle, common, data },
        false => SurvivorRepair::RefDrop { handle: r.handle, common, data },
    })
}

/// The survivors that name any record of `removed` — the list grows as
/// the scan runs: an `AECC_GRAPH_PROFILE_NETWORK_PART` namer goes with
/// the part (qualified, pushed onto `removed`, its own namers scanned
/// in turn), a connector's paired connector is repaired by nulling its
/// pair slot in place, an `AECC_NETWORK` or `AECC_PROFILE_VIEW` namer by
/// dropping its references; any other namer is refused by name.
fn collect_namers(
    doc: &CadDocument,
    erased_extra: &[u64],
    removed: &mut Vec<RemovedRecord>,
    structure: bool,
) -> Result<Vec<SurvivorRepair>, DxfError> {
    let mut repairs: Vec<SurvivorRepair> = Vec::new();
    let is_removed = |removed: &Vec<RemovedRecord>, h: u64| erased_extra.contains(&h) || removed.iter().any(|r| r.handle.value() == h);
    // Every removed record's namers, one scan per record; the records a
    // scan pushes (the graph parts) get their own scan when the walk
    // reaches them.
    let mut index = 0;
    while index < removed.len() {
        let named = removed[index].handle.value();
        index += 1;
        for e in doc.entities() {
            let EntityType::Extended(x) = e else { continue };
            let ExtendedEntityData::Arch(a) = &x.data else { continue };
            let handle = x.common.handle;
            if is_removed(removed, handle.value()) || !a.typed_handles().iter().any(|(h, _)| *h == named) {
                continue;
            }
            match a.dxf_name.as_str() {
                "AECC_GRAPH_PROFILE_NETWORK_PART" => removed.push(qualify_removed(
                    doc,
                    handle,
                    "AECC_GRAPH_PROFILE_NETWORK_PART",
                    "graph part of the removed part",
                )?),
                "AECC_NETWORK" => repairs.push(network_repair(doc, handle, erased_extra, removed, structure)?),
                "AECC_NETWORK_PART_CONNECTOR" => {
                    repairs.push(survivor_repair(doc, handle, "AECC_NETWORK_PART_CONNECTOR", "paired connector", true)?)
                }
                "AECC_PROFILE_VIEW" => repairs.push(view_slot_repair(doc, handle)?),
                other => {
                    return Err(invalid(&format!(
                        "a record of class {other} names the removed record {named:X} back"
                    )))
                }
            }
        }
    }
    repairs.sort_by_key(repair_handle);
    repairs.dedup_by_key(|r| repair_handle(r));
    Ok(repairs)
}

fn repair_handle(r: &SurvivorRepair) -> u64 {
    match r {
        SurvivorRepair::RefDrop { handle, .. } | SurvivorRepair::PairNull { handle, .. } => handle.value(),
        SurvivorRepair::NetworkRefresh { handle, .. } | SurvivorRepair::ViewSlotNull { handle, .. } => handle.value(),
    }
}

/// The length of the profile view's packed tail list — the final run of
/// the record's own references naming graph-part records — the value its
/// graph-list count field carries before the delete. `None` when the
/// view names no graph part or more than the byte-form count carries.
fn graph_list_tail_run(doc: &CadDocument, data: &ArchEntityData) -> Option<u8> {
    let is_graph_part = |h: u64| {
        matches!(
            doc.get_entity(Handle::new(h)),
            Some(EntityType::Extended(x)) if matches!(
                &x.data,
                ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_GRAPH_PROFILE_NETWORK_PART"
            )
        )
    };
    let mut run = 0usize;
    for (h, _) in data.typed_handles().iter().rev() {
        if !is_graph_part(*h) {
            break;
        }
        run += 1;
    }
    u8::try_from(run).ok().filter(|run| *run > 0)
}

/// The profile view's graph-list count slot and its after value: the
/// slot located by the record's own typed class-body walk
/// ([`ArchEntityData::profile_view_body`], the decode model merged on
/// main), the after value the packed tail list's before length minus
/// the nulled slots. The walked count must read the packed tail
/// list's before length — the value the record's own references
/// carry — or the walk and the reference stream disagree and the byte
/// stays. `None` when the body does not fit the walk, the view names
/// no graph part, or the nulled count outgrows the list.
fn graph_list_count_slot(
    doc: &CadDocument,
    data: &ArchEntityData,
    nulled: usize,
) -> Option<(usize, u8)> {
    let expected = graph_list_tail_run(doc, data)?;
    let after = expected.checked_sub(u8::try_from(nulled).ok()?)?;
    let body = data.profile_view_body()?;
    (body.graph_list_count == i32::from(expected)).then_some((body.count_at, after))
}

/// The network's data-stream field refresh, from the surviving structures
/// the network itself names (its own typed reference stream): the
/// structure count the count field follows, the removed structure's own
/// surface elevation (the preview rewrite's refusal gate), and the first
/// surviving structure's own surface elevation in ascending handle order
/// (the value the crown band re-caches) — each structure's surface the
/// higher of the two levels its own cached preview carries.
fn network_refresh_fields(
    doc: &CadDocument,
    network: &ArchEntityData,
    erased_extra: &[u64],
    removed: &[RemovedRecord],
    structure: bool,
) -> Result<NetworkRefreshFields, DxfError> {
    let is_removed =
        |h: u64| erased_extra.contains(&h) || removed.iter().any(|r| r.handle.value() == h);
    let mut survivors: Vec<u64> = network
        .typed_handles()
        .iter()
        .map(|(h, _)| *h)
        .filter(|h| *h != 0 && !is_removed(*h))
        .filter(|h| matches!(doc.get_entity(Handle::new(*h)), Some(EntityType::Extended(x)) if matches!(&x.data, ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_STRUCTURE")))
        .collect();
    survivors.sort_unstable();
    let count = survivors.len();
    let removed_structure_elevation = removed
        .iter()
        .find(|r| r.data.dxf_name == "AECC_STRUCTURE")
        .and_then(|r| structure_preview_surface(&r.data));
    let reference_elevation = survivors
        .first()
        .and_then(|&h| structure_surface_elevation(doc, Handle::new(h)));
    u8::try_from(count)
        .map(|structure_count| NetworkRefreshFields {
            structure_delete: structure,
            structure_count,
            removed_structure_elevation,
            reference_elevation,
        })
        .map_err(|_out_of_range| invalid("the network names more surviving structures than its count field carries"))
}

/// The elevation a structure record carries for the network's
/// reference: the higher of the two levels its cached preview's
/// profile mark carries — the structure's surface above its invert —
/// decoded from the preview's own polylines, not from any one file's
/// offsets. `None` when the preview does not decode or does not carry
/// exactly two levels; the caller keeps its bytes then and the
/// elevation copies stay a named gap.
fn structure_preview_surface(data: &ArchEntityData) -> Option<f64> {
    let record = native_record_layout(data)?;
    let graphics = ProxyGraphics::decode(&record.preview)?;
    let mut levels: Vec<f64> = Vec::new();
    for item in &graphics.records {
        let ProxyGraphicRecord::Unknown { record_type: 6, data: payload } = item else {
            continue;
        };
        for point in polyline_from_type6(payload)? {
            if !levels.contains(&point.y) {
                levels.push(point.y);
            }
        }
    }
    if levels.len() != 2 {
        return None;
    }
    Some(if levels[0] > levels[1] { levels[0] } else { levels[1] })
}

/// The elevation of the structure `handle` carries for the network's
/// reference (see [`structure_preview_surface`]).
fn structure_surface_elevation(doc: &CadDocument, handle: Handle) -> Option<f64> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return None;
    };
    let ExtendedEntityData::Arch(a) = &x.data else {
        return None;
    };
    structure_preview_surface(a)
}

/// Moves the network's cached preview onto the new reference elevation
/// on a structure's delete: the crown band — the preview's greatest
/// elevation, its top edge with the corner marks that close it —
/// re-caches the first surviving structure's own surface. The moved
/// points are picked by the identity the record gives every point —
/// `(owner, index)`, the owning polyline record's position and the
/// point's position within it, the decode model's pinned band on all
/// four captures — never by their elevation value; the removed
/// structure's own surface elevation gates the rewrite, for a preview
/// whose band does not stand at that elevation is not the removed
/// structure's box. `false` when the fields carry no elevations, the
/// record layout does not fit, the graphic does not decode and
/// re-encode exactly as it stands, the preview is not the pinned
/// shape, or the band does not stand at the removed structure's
/// surface; the caller keeps the bytes then and the copies stay a
/// named gap.
fn rewrite_network_preview(raw: &mut [u8], data: &ArchEntityData, fields: &NetworkRefreshFields) -> bool {
    let (Some(from), Some(to)) = (fields.removed_structure_elevation, fields.reference_elevation) else {
        return false;
    };
    let Some(record) = native_record_layout(data) else {
        return false;
    };
    let Some(mut graphics) = ProxyGraphics::decode(&record.preview) else {
        return false;
    };
    // The graphic must re-encode exactly as it stands before any point
    // moves; a graphic this decode cannot reproduce byte for byte is
    // not one this rewrite may touch in place.
    if !matches!(graphics.encode(), Some(roundtrip) if roundtrip == record.preview) {
        return false;
    }
    // The preview's points, the identity the record gives each —
    // owner and index — and the pinned shape; a preview of another
    // shape is not one this rewrite knows where the band is on.
    let Some(points) = data.network_preview_points() else {
        return false;
    };
    let mut per_owner: Vec<usize> = Vec::new();
    for point in &points {
        match per_owner.get_mut(point.owner) {
            Some(count) => *count += 1,
            None => per_owner.push(1),
        }
    }
    if per_owner != PREVIEW_POLY_COUNTS {
        return false;
    }
    // The gate: every band point stands at the removed structure's own
    // surface elevation, or this is not that structure's box.
    let base = |owner: usize| -> usize { PREVIEW_POLY_COUNTS[..owner].iter().sum() };
    if !CROWN_BAND.iter().all(|&(owner, index)| points[base(owner) + index].point.y == from) {
        return false;
    }
    // The band moves: the pinned (owner, index) positions' elevations
    // re-cache the new reference elevation, in the graphic's own
    // payload bytes (each point's `y` the middle 8 of its 24-byte XYZ
    // run).
    let mut owner = 0usize;
    for item in &mut graphics.records {
        let ProxyGraphicRecord::Unknown { record_type: 6, data: payload } = item else {
            continue;
        };
        let mut index = 0usize;
        let mut at = 4usize;
        while at + 24 <= payload.len() {
            if CROWN_BAND.contains(&(owner, index)) {
                payload[at + 8..at + 16].copy_from_slice(&to.to_le_bytes());
            }
            index += 1;
            at += 24;
        }
        owner += 1;
    }
    let Some(encoded) = graphics.encode() else {
        return false;
    };
    if encoded.len() != record.preview.len() {
        return false;
    }
    write_bytes_at_bit(raw, record.preview_bit, &encoded)
}

/// Encodes every repair against the drawing as it stands (before
/// anything is removed): a `RefDrop` drops the references naming a
/// removed handle, a `PairNull` nulls their handles in place, a
/// `NetworkRefresh` drops them and refreshes the network's mapped
/// data-stream fields on the encoded record, and a `ViewSlotNull`
/// writes the profile view's graph-list form (the first naming
/// reference of each removed handle — the slot table's entry — nulled
/// in place with its payload byte count zeroed, every later naming
/// reference — the packed tail list's entry — dropped; the graph-list
/// count byte follows the part down, located by the record's own
/// typed class-body walk — see [`graph_list_count_slot`]; a body the
/// walk does not fit keeps the before-file's bytes there).
fn encode_repairs(doc: &CadDocument, removed: &[u64], repairs: &[SurvivorRepair]) -> Result<Vec<(Handle, Vec<u8>, i64)>, DxfError> {
    let named = |h: u64| removed.contains(&h);
    repairs
        .iter()
        .map(|r| {
            match r {
                SurvivorRepair::RefDrop { handle, common, data } | SurvivorRepair::PairNull { handle, common, data } => {
                    let null = matches!(r, SurvivorRepair::PairNull { .. });
                    let mut writer = DwgObjectWriter::new(doc)?;
                    let (raw, written) = writer.encode_architecture_entity_with_references(common, data, |refs| {
                        if null {
                            for r in refs.iter_mut() {
                                if named(r.handle.value()) {
                                    r.handle = Handle::new(0);
                                }
                            }
                        } else {
                            refs.retain(|r| !named(r.handle.value()));
                        }
                    })?;
                    Ok((*handle, raw, written))
                }
                SurvivorRepair::NetworkRefresh { handle, common, data, fields } => {
                    let mut writer = DwgObjectWriter::new(doc)?;
                    let (mut raw, written) = writer.encode_architecture_entity_with_references(common, data, |refs| {
                        refs.retain(|r| !named(r.handle.value()));
                    })?;
                    // The deleted-pipe counter and the structure count,
                    // located by the record's own typed field walk (the
                    // decode models merged on main): the walk arrives at
                    // both by position, past the summary blob it names as
                    // a sized span. A body the walk does not fit, or whose
                    // walked count disagrees with the surviving structures
                    // the record's reference stream names, keeps its
                    // bytes: the fields stay a named gap then.
                    if let Some(fields_walk) = data.network_fields() {
                        if i32::from(fields.structure_count) + i32::from(fields.structure_delete)
                            == fields_walk.structure_count
                        {
                            write_network_fields(&mut raw, fields, fields_walk.counter_at, fields_walk.count_at)?;
                        }
                    }
                    // The cached preview's crown band moves to the new
                    // reference elevation on a structure's delete; a
                    // rewrite that refuses keeps the bytes and the
                    // copies stay a named gap.
                    rewrite_network_preview(&mut raw, data, fields);
                    Ok((*handle, raw, written))
                }
                SurvivorRepair::ViewSlotNull { handle, common, data } => {
                    let mut writer = DwgObjectWriter::new(doc)?;
                    let mut nulled: Vec<u64> = Vec::new();
                    let (mut raw, written) = writer.encode_architecture_entity_with_reference_edits(common, data, |refs, forms, _| {
                        let mut index = 0;
                        while index < refs.len() {
                            let target = refs[index].handle.value();
                            if named(target) {
                                if nulled.contains(&target) {
                                    // The packed tail list's entry leaves the stream.
                                    refs.remove(index);
                                    forms.remove(index);
                                    continue;
                                }
                                // The slot table's entry nulls in place,
                                // the payload byte count zeroed with the
                                // handle.
                                nulled.push(target);
                                refs[index].handle = Handle::new(0);
                                if let Some(form) = forms[index].as_mut() {
                                    form.byte_count = 0;
                                }
                            }
                            index += 1;
                        }
                    })?;
                    // The graph-list count follows the gone part down:
                    // the record's own typed class-body walk (the decode
                    // model merged on main) locates the byte-form `BL`
                    // of the packed tail list's before length (the value
                    // the record still carries — see
                    // [`graph_list_count_slot`]), and the write is that
                    // value minus the nulled slots. A body the walk does
                    // not fit, or whose walked count disagrees with the
                    // packed tail list the record's own references
                    // carry, keeps its bytes: the count stays the
                    // before-file's then, never an offset or a value
                    // search.
                    if let Some((count_at, after)) = graph_list_count_slot(doc, data, nulled.len()) {
                        if raw.len() * 8 < count_at + 10 {
                            return Err(invalid("the view's graph-list count sits past the record's end"));
                        }
                        write_bits_at(&mut raw, count_at + 2, 8, u64::from(after));
                    }
                    Ok((*handle, raw, written))
                }
            }
        })
        .collect()
}

/// Writes a pre-encoded repair back into its record.
fn apply_repair(doc: &mut CadDocument, version: crate::types::DxfVersion, repair: (Handle, Vec<u8>, i64)) -> Result<(), DxfError> {
    let (handle, raw, written) = repair;
    let Some(EntityType::Extended(x)) = doc.get_entity_mut(handle) else {
        return Err(invalid("a repaired record was not found"));
    };
    let ExtendedEntityData::Arch(a) = &mut x.data else {
        return Err(invalid("a repaired record is not a civil record"));
    };
    a.raw_dwg_data = Some(raw);
    a.dwg_handle_bits = written;
    a.dwg_source_version = Some(version);
    Ok(())
}

/// Removes the pipe `pipe` the way the application's own deletion does —
/// the entdel capture's d9pipe pair (`ENTDEL_d9pipe_1.dwg` →
/// `ENTDEL_d9pipe_2.dwg`, the pipe at handle `4778`): the pipe's record
/// goes, its two connector records (`AECC_NETWORK_PART_CONNECTOR`, the
/// slots its own layout lists) go with it, and the
/// `AECC_GRAPH_PROFILE_NETWORK_PART` record that names it hard goes too.
/// The capture's census: `AeccDbPipe` 2→1, `AeccDbGraphProfileNetworkPart`
/// 5→4, `AeccDbNetworkPartConnector` 8→6 — pure removals, the application
/// added nothing. The survivors repair their naming references: the
/// network drops the pipe from its parts list, the paired connectors
/// (the meeting ends' own connectors) null their pair slots in place —
/// the slot and its kind stay, the handle goes to zero, the rebuilt
/// record is the application's bit for bit — and the profile view drops
/// the references naming the gone graph part.
///
/// Two residuals of the application's save stay named, pinned by the
/// proof test: the network's rebuilt record carries the reference-
/// stream repair only — its length and its strings are the
/// application's, but the payload byte at offset 740 stays at the
/// before-file's value where the application's save moves it one down
/// (a field this crate's reader does not map) — and the profile view's
/// two slot groups treat the gone graph part differently (the
/// application nulls its graph-list slot in place and drops the tail
/// entry, one reference longer than the rebuilt record; the crate's
/// reader does not name either slot group, so the rebuilt record drops
/// both references). The application also regenerates a part-definition
/// object at a fresh handle on that save (`AECC_NETWORK_PART_DEF`, new
/// children, the surviving structure and its dictionary re-pointed);
/// the rebuilt file keeps the before-file's definition chain.
///
/// Refused, by name: a `pipe` that is not a civil record or is a record
/// of another class; a record that is not laid out as a pipe; the pipe's,
/// a connector's or a naming record's failing the bit-for-bit
/// re-encode; any entity of another class naming the pipe, a connector
/// or a graph part back.
pub fn remove_pipe(doc: &mut CadDocument, pipe: Handle) -> Result<(), DxfError> {
    remove_network_part(doc, pipe, false)
}

/// Removes the structure `structure` the way the application's own
/// deletion does — the entdel capture's d9structure pair
/// (`ENTDEL_d9structure_1.dwg` → `ENTDEL_d9structure_2.dwg`, the
/// structure at handle `4773`): the structure's record goes, its two
/// connector records go with it, and the graph part that names it goes
/// too. The capture's census: `AeccDbStructure` 3→2,
/// `AeccDbGraphProfileNetworkPart` 5→4, `AeccDbNetworkPartConnector`
/// 8→6 — pure removals. The survivors repair as the pipe's delete does
/// (the network drops the structure from its parts list, the paired
/// connectors null their pair slots, the profile view drops the gone
/// graph part's references); the same two residuals stay named and
/// pinned by the proof tests, and the object census does not move.
///
/// Refused, by name: as [`remove_pipe`], for a structure.
pub fn remove_structure(doc: &mut CadDocument, structure: Handle) -> Result<(), DxfError> {
    remove_network_part(doc, structure, true)
}

fn remove_network_part(doc: &mut CadDocument, part: Handle, structure: bool) -> Result<(), DxfError> {
    let version = doc.version;
    let (removed, repairs) = collect_part_cascade(doc, part, structure, &[])?;
    // The closed family: every entity naming a removed record is either
    // removed itself or a collected repair.
    let removed_handles: Vec<u64> = removed.iter().map(|r| r.handle.value()).collect();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(a) = &x.data else { continue };
        let h = x.common.handle.value();
        if removed_handles.contains(&h) || repairs.iter().any(|r| repair_handle(r) == h) {
            continue;
        }
        if a.typed_handles().iter().any(|(rh, _)| removed_handles.contains(rh)) {
            return Err(invalid(&format!(
                "a record of class {} names the removed records back",
                a.dxf_name
            )));
        }
    }
    // Every repair is encoded before anything moves, then the removals,
    // all-or-nothing: the connectors, the graph parts, the part.
    let encoded = encode_repairs(doc, &removed_handles, &repairs)?;
    for r in &removed {
        if doc.remove_entity(r.handle).is_none() {
            return Err(invalid("a removed record was not found"));
        }
    }
    for (handle, raw, written) in encoded {
        apply_repair(doc, version, (handle, raw, written))?;
    }
    Ok(())
}

/// Removes the pipe network `network` the way the application's own
/// deletion does — the entdel capture's d9network pair
/// (`ENTDEL_d9network_1.dwg` → `ENTDEL_d9network_2.dwg`, the network at
/// handle `4C68`, "Storm Sewer Network"): the network's record goes and
/// its whole family goes with it — every pipe, every structure, every
/// connector and every graph part. The capture's census:
/// `AeccDbNetwork` 1→0, `AeccDbNetworkPartConnector` 28→0, `AeccDbPipe`
/// 7→0, `AeccDbStructure` 8→0 — the forty-four records the network
/// names and they name each other, a pure removal, the application
/// added nothing, and no survivor entity names any of them back (the
/// only record of the application's after-file that named them, the
/// root settings node `8C`, is an object whose reference repair this
/// crate's writer cannot make yet — named and pinned by the proof test,
/// the entdel35 §3 pattern).
///
/// Refused, by name: a `network` that is not a civil record or not a
/// pipe network this crate reads; a record that does not re-encode bit
/// for bit; a part region holding a record that is not a pipe or a
/// structure; any entity of another class naming a removed record back;
/// a paired connector of a removed connector surviving (the pair holder
/// must go with its part).
pub fn remove_network(doc: &mut CadDocument, network: Handle) -> Result<(), DxfError> {
    let version = doc.version;
    let erased = network.value();
    // The network record, qualified; its parts, read back by class.
    let net = qualify_removed(doc, network, "AECC_NETWORK", "network")?;
    let Some(read) = read_network(doc, network) else {
        return Err(invalid("the record is not a pipe network this crate reads"));
    };
    // The part region must be pipes and structures and nothing else
    // (the null references the list carries hold no record).
    let region: Vec<u64> = net
        .data
        .typed_handles()
        .iter()
        .skip(8)
        .map(|(h, _)| *h)
        .filter(|h| *h != 0)
        .collect();
    for h in &region {
        let class = match doc.get_entity(Handle::new(*h)) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Arch(a) => a.dxf_name.as_str(),
                _ => "",
            },
            _ => "",
        };
        if class != "AECC_PIPE" && class != "AECC_STRUCTURE" {
            return Err(invalid(&format!("the network's parts hold a record of class {class}")));
        }
    }
    let mut removed: Vec<RemovedRecord> = vec![net];
    let mut repairs: Vec<SurvivorRepair> = Vec::new();
    for h in read.pipes.iter().chain(read.structures.iter()) {
        let structure = read.structures.contains(h);
        let (mut part_removed, mut part_repairs) = collect_part_cascade(doc, Handle::new(*h), structure, &[erased])?;
        removed.append(&mut part_removed);
        repairs.append(&mut part_repairs);
    }
    repairs.sort_by_key(repair_handle);
    repairs.dedup_by_key(|r| repair_handle(r));
    // The closed family over everything this delete removes; a repair
    // whose record a later part's scan removed goes (the pair slot of a
    // connector that goes with its own part is no repair).
    let removed_handles: Vec<u64> = removed.iter().map(|r| r.handle.value()).collect();
    repairs.retain(|r| !removed_handles.contains(&repair_handle(r)));
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Arch(a) = &x.data else { continue };
        let h = x.common.handle.value();
        if removed_handles.contains(&h) || repairs.iter().any(|r| repair_handle(r) == h) {
            continue;
        }
        if a.typed_handles().iter().any(|(rh, _)| removed_handles.contains(rh)) {
            return Err(invalid(&format!(
                "a record of class {} names the removed records back",
                a.dxf_name
            )));
        }
    }
    let encoded = encode_repairs(doc, &removed_handles, &repairs)?;
    for r in &removed {
        if doc.remove_entity(r.handle).is_none() {
            return Err(invalid("a removed record was not found"));
        }
    }
    for (handle, raw, written) in encoded {
        apply_repair(doc, version, (handle, raw, written))?;
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::DxfClass;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// A parts list with the two families the writer places, as the
    /// application lays it out: list, family item (catalog id among its
    /// texts, size filter first), size filter (`0, style, rules`).
    fn with_parts_list(doc: &mut CadDocument) -> [u64; 4] {
        let root = ensure_civil(doc).unwrap();
        for name in ["AECC_NETWORK_PART_CATALOG_DEF_NODE", "AECC_NETWORK_PART_LIST", "AECC_NETWORK_PART_FAMILY_ITEM", "AECC_PART_SIZE_FILTER", "AECC_PIPE_STYLE"] {
            doc.classes.add_or_update(DxfClass::new(name, name));
        }
        let [catalog, list] = [(); 2].map(|_| doc.allocate_handle());
        put_object(doc, "AECC_NETWORK_PART_CATALOG_DEF_NODE", catalog, root, Vec::new(), |_| {}, Body { refs: vec![soft_owner(list.value())], strings: Vec::new() }).unwrap();
        put_object(doc, "AECC_NETWORK_PART_LIST", list, catalog, Vec::new(), |_| {}, Body { refs: Vec::new(), strings: vec![String::new()] }).unwrap();
        let mut styles = [0; 4];
        for (i, family) in [NULL_STRUCTURE.family, CORRUGATED_PIPE_12.family].into_iter().enumerate() {
            let [item, filter, style, rules] = [(); 4].map(|_| doc.allocate_handle());
            for h in [style, rules] {
                put_object(doc, "AECC_PIPE_STYLE", h, root, Vec::new(), |_| {}, Body { refs: Vec::new(), strings: Vec::new() }).unwrap();
            }
            put_object(doc, "AECC_NETWORK_PART_FAMILY_ITEM", item, list, Vec::new(), |_| {}, Body { refs: vec![soft_owner(filter.value()), soft_pointer(0)], strings: vec![String::new(), family.to_string()] }).unwrap();
            put_object(doc, "AECC_PART_SIZE_FILTER", filter, item, Vec::new(), |_| {}, Body { refs: vec![soft_pointer(0), hard_pointer(style.value()), hard_pointer(rules.value())], strings: Vec::new() }).unwrap();
            styles[2 * i] = style.value();
            styles[2 * i + 1] = rules.value();
        }
        styles
    }

    #[test]
    fn networks_list_their_parts_and_parts_keep_their_places() {
        let v = Vector3::new;
        // A drawing without a parts list gets the default one and its
        // styles.
        let mut fresh = CadDocument::new();
        fresh.version = DxfVersion::AC1032;
        let n0 = add_pipe_network(&mut fresh, "N", None).unwrap();
        let list = parts_list(&fresh).unwrap();
        assert_eq!(read_network(&fresh, n0).unwrap().list, list.value());
        assert_eq!(fresh.objects.values().filter(|o| matches!(o, ObjectType::Arch(a) if a.dxf_name == "AECC_NETWORK_PART_FAMILY_ITEM" && a.owner == list)).count(), 33);
        assert!(family_style(&fresh, list, NULL_STRUCTURE.family).is_some());
        let s0 = add_structure(&mut fresh, n0, v(0.0, 0.0, 0.0), 0.0).unwrap();
        // A part's identifier (365 bits in for a structure at the origin):
        // a version-4 GUID, then `10`.
        let a = arch_entity(&fresh, s0).unwrap();
        let (d, start, end) = a.main_stream().unwrap();
        let bits: String = (start..end).map(|i| if d[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect();
        assert_eq!((&bits[365 + 56..365 + 60], &bits[365 + 64..365 + 66], &bits[365 + 128..365 + 130]), ("0100", "10", "10"));
        // The size's body: an anonymous block the definition refers to twice.
        let def = Handle::new(a.typed_handles()[4].0);
        let body = object(&fresh, def).unwrap().typed_handles();
        assert_eq!(body.len(), 2);
        let block = fresh.block_records.iter().find(|b| b.handle.value() == body[0].0).unwrap();
        assert!(block.name.starts_with("*U") && block.flags.anonymous);
        assert!(block.entity_handles.iter().any(|h| matches!(fresh.get_entity(*h), Some(EntityType::Solid3D(_)))));
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let styles = with_parts_list(&mut doc);
        add_pipe_network(&mut doc, "", None).unwrap_err();
        let n = add_pipe_network(&mut doc, "NW1", None).unwrap();
        let s1 = add_structure(&mut doc, n, v(10.0, 20.0, 3.0), 0.5).unwrap();
        let s2 = add_structure(&mut doc, n, v(100.0, 20.0, 2.0), 0.0).unwrap();
        let p1 = add_pipe(&mut doc, n, v(10.0, 20.0, -2.0), v(100.0, 20.0, -3.0)).unwrap();
        add_pipe(&mut doc, n, v(1.0, 1.0, 1.0), v(1.0, 1.0, 1.0)).unwrap_err();
        assert!(add_pipe(&mut doc, s1, v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0)).is_err(), "not a network");
        // Connections: one connector per connected end on the pipe (p1:
        // start, end — both meet a structure; p2: one — its far end stays
        // open and carries no connector), one per pipe on a structure,
        // each paired with the other part's.
        let p2 = add_pipe(&mut doc, n, v(100.0, 20.0, -3.0), v(150.0, 20.0, -4.0)).unwrap();
        assert!(connect_pipe(&mut doc, p1, None, None).is_err());
        assert!(connect_pipe(&mut doc, p1, Some(s1), Some(s1)).is_err());
        assert!(connect_pipe(&mut doc, p1, Some(p2), None).is_err(), "not a structure");
        connect_pipe(&mut doc, p1, Some(s1), Some(s2)).unwrap();
        connect_pipe(&mut doc, p2, Some(s2), None).unwrap();
        assert!(connect_pipe(&mut doc, p1, Some(s1), None).is_err(), "connected already");
        let path = std::env::temp_dir().join(format!("civil-networks-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let net = read_network(&back, n).unwrap();
        assert_eq!(net.name, "NW1");
        assert_eq!(net.structures, vec![s1.value(), s2.value()]);
        assert_eq!(net.pipes, vec![p1.value(), p2.value()]);
        let s = arch_entity(&back, s1).unwrap();
        assert_eq!(s.structure_position(), Some(v(10.0, 20.0, 3.0)));
        assert!((s.network_part_rotation().unwrap() - 0.5).abs() < 1e-12);
        assert_eq!(s.decode().strings[6], "Structure - (1)");
        assert_eq!(arch_entity(&back, s2).unwrap().decode().strings[6], "Structure - (2)");
        let p = arch_entity(&back, p1).unwrap();
        assert_eq!(p.pipe_ends(), Some((v(10.0, 20.0, -2.0), v(100.0, 20.0, -3.0))));
        let refs: Vec<u64> = p.typed_handles().iter().map(|r| r.0).collect();
        assert_eq!((refs[5], refs[8], refs[12]), (styles[2], n.value(), styles[3]));
        let pair = |c: u64| arch_entity(&back, Handle::new(c)).unwrap().typed_handles().iter().map(|r| r.0).collect::<Vec<u64>>();
        let ends = connectors_of(&back, p1, false).unwrap();
        assert_eq!(ends.len(), 2);
        assert_eq!(connectors_of(&back, s1, true).unwrap(), vec![pair(ends[0])[2]]);
        assert_eq!(pair(pair(ends[0])[2])[3], s1.value());
        let at_s2 = connectors_of(&back, s2, true).unwrap();
        assert_eq!(at_s2, vec![pair(ends[1])[2], pair(connectors_of(&back, p2, false).unwrap()[0])[2]]);
        // An open end carries no connector of its own (Quantities-6
        // PP33/PP34): p2 holds ONE connector and no connector in the
        // drawing carries a null pair reference (the application's audit
        // flags one).
        let p2_ends = connectors_of(&back, p2, false).unwrap();
        assert_eq!(p2_ends.len(), 1);
        assert_ne!(pair(p2_ends[0])[2], 0);
        assert_ne!(pair(ends[0])[2], 0);
        assert_ne!(pair(ends[1])[2], 0);
        assert_eq!(arch_entity(&back, s2).unwrap().structure_position(), Some(v(100.0, 20.0, 2.0)));
        // One part definition per size, keyed by it.
        let defs = back.named_objects_dictionary().and_then(|d| d.get(PART_DEFS)).unwrap();
        let ObjectType::Dictionary(d) = &back.objects[&defs] else { panic!() };
        assert_eq!(d.len(), 2);
        assert_eq!(d.get(CORRUGATED_PIPE_12.key), Some(Handle::new(refs[4])));
        assert_eq!(object(&back, Handle::new(refs[4])).unwrap().decode().strings[7], "Inner Pipe Diameter");
        // The name templates of structures and pipes, beside an assembly's.
        let mut with_group = doc.clone();
        ensure_name_template(&mut with_group, (0x0E80, "Group - (<[67112990(2449)]>)")).unwrap();
        let head = root_node(&with_group, 0x8C).unwrap();
        assert_eq!(object(&with_group, head).unwrap().typed_handles().len(), 4);
    }

    #[test]
    fn structures_and_pipes_of_other_families() {
        let v = Vector3::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let n = add_pipe_network(&mut doc, "NF", None).unwrap();
        assert!(network_part_families().contains(&"Concentric Cylindrical Structure"));
        let s = add_structure_of_family(&mut doc, n, "Concentric Cylindrical Structure", v(50.0, 0.0, 0.0), 0.0).unwrap();
        let t = add_structure_of_family(&mut doc, n, "Rectangular Junction Structure NF", v(100.0, 0.0, 0.0), 0.0).unwrap();
        let p = add_pipe_of_family(&mut doc, n, "PVC Pipe", v(50.0, 0.0, -4.0), v(100.0, 0.0, -4.5)).unwrap();
        add_structure_of_family(&mut doc, n, "PVC Pipe", v(0.0, 0.0, 0.0), 0.0).unwrap_err();
        add_pipe_of_family(&mut doc, n, "Null Structure", v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0)).unwrap_err();
        connect_pipe(&mut doc, p, Some(s), Some(t)).unwrap();
        let path = std::env::temp_dir().join(format!("civil-families-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(arch_entity(&back, s).unwrap().structure_position(), Some(v(50.0, 0.0, 0.0)));
        assert_eq!(arch_entity(&back, t).unwrap().structure_position(), Some(v(100.0, 0.0, 0.0)));
        let pipe = arch_entity(&back, p).unwrap();
        assert_eq!(pipe.pipe_ends(), Some((v(50.0, 0.0, -4.0), v(100.0, 0.0, -4.5))));
        assert_eq!(pipe.decode().strings[2], "PVC Pipe");
        // Each family's size has its own definition, a structure's with two body blocks.
        let def = object(&back, Handle::new(arch_entity(&back, s).unwrap().typed_handles()[4].0)).unwrap();
        let blocks: Vec<u64> = def.typed_handles().iter().map(|r| r.0).filter(|h| back.block_records.iter().any(|b| b.handle.value() == *h)).collect();
        assert_eq!(blocks.len(), 2);
        assert_ne!(blocks[0], blocks[1]);
    }

    #[test]
    fn pipes_of_catalog_sizes_get_their_own_part_definitions() {
        // A patch replaces, removes and inserts bits in order.
        assert_eq!(patched(8, "a5", &[(1, 2, 1, "8"), (6, 0, 4, "f")]), (11, "cfa".to_string()));
        let v = Vector3::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let n = add_pipe_network(&mut doc, "N", None).unwrap();
        let sizes = network_pipe_sizes("Corrugated Metal Pipe");
        assert_eq!(sizes.len(), 25);
        assert!(network_pipe_sizes("Concrete Box Culvert").contains(&"36 x 24 inch Concrete Box Culvert"));
        add_pipe_of_size(&mut doc, n, "13 inch Corrugated Metal Pipe", v(0.0, 0.0, 0.0), v(1.0, 0.0, 0.0)).unwrap_err();
        let p = add_pipe_of_size(&mut doc, n, "15 inch Corrugated Metal Pipe", v(0.0, 0.0, -5.0), v(100.0, 0.0, -6.0)).unwrap();
        let q = add_pipe_of_size(&mut doc, n, "15 inch Corrugated Metal Pipe", v(0.0, 20.0, -5.0), v(100.0, 20.0, -6.0)).unwrap();
        let path = std::env::temp_dir().join(format!("civil-pipe-sizes-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        // Both pipes share the size's definition, keyed by family and row.
        let defs = match back.named_objects_dictionary().and_then(|d| d.get(PART_DEFS)).and_then(|h| back.objects.get(&h)) {
            Some(ObjectType::Dictionary(d)) => d.clone(),
            _ => panic!("no part definitions"),
        };
        let key = "481DD6EFB926428E99B7A5BE30A17E598AEAAAC3CFFE4D85B96403680E46A993";
        let def = defs.get(key).unwrap();
        for pipe in [p, q] {
            assert_eq!(Handle::new(arch_entity(&back, pipe).unwrap().typed_handles()[4].0), def);
        }
        let texts = object(&back, def).unwrap().decode().strings;
        assert!(texts.iter().any(|t| t == "15 inch Corrugated Metal Pipe"));
        assert!(texts.iter().any(|t| t == "8AEAAAC3-CFFE-4D85-B964-03680E46A993"));
        // The inner diameter field (a raw double 154 bits in) holds the
        // size's 15 inches.
        let (data, start, _) = object(&back, def).unwrap().main_stream().unwrap();
        let bytes: Vec<u8> = (0..8).map(|k| (0..8).fold(0u8, |b, i| b << 1 | (data[(start + 154 + 8 * k + i) / 8] >> (7 - (start + 154 + 8 * k + i) % 8) & 1))).collect();
        assert_eq!(f64::from_le_bytes(bytes.try_into().unwrap()), 15.0);
    }

    /// Bit-string helpers for application-shaped carrier records (the
    /// encodings the read side's module docs describe).
    fn bl(v: u32) -> String {
        match v {
            0 => "10".to_string(),
            1..=255 => format!("01{v:08b}"),
            _ => format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>()),
        }
    }

    fn bs(v: u16) -> String {
        match v {
            0 => "10".to_string(),
            1..=255 => format!("01{v:08b}"),
            _ => format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>()),
        }
    }

    fn bd(v: f64) -> String {
        format!("00{}", v.to_le_bytes().iter().map(|b| format!("{b:08b}")).collect::<String>())
    }

    /// One part-record field after the list's `BL 0`: kind, the two bits,
    /// the type and its value bits.
    fn field(kind: u16, two: &str, ty: u8, value: &str) -> String {
        format!("{}{}{}{}{}{two}{}{}{}{value}{}", bl(0), bl(80), bs(0x04BE), bl(0), bs(kind), bl(0), "00001000", format!("{ty:08b}"), bl(1))
    }

    /// A carrier record's head: class header without keys, the 3-bit tag
    /// and the GUID.
    fn part_head() -> String {
        format!("{}{}{}{}{}{}01010100000000010{}", bl(80), bl(0), bl(80), bl(80), bl(0), bl(0), "0".repeat(128))
    }

    /// A structure's part record whose field list holds `fields` (`n`
    /// fields).
    fn structure_record(fields: &str, n: u32) -> String {
        format!("{}{}{}{}{}{}{}{fields}{}{}", part_head(), "0".repeat(794), bl(80), bs(0x04BE), bl(80), bl(80), bl(n), bl(0), "0".repeat(256))
    }

    /// A pipe's part record whose field list holds `fields` (`n` fields).
    fn pipe_record(fields: &str, n: u32) -> String {
        format!("{}{}{}{}{}{}{}{fields}{}{}", part_head(), "0".repeat(26), bl(80), bs(0x04BE), bl(80), bl(80), bl(n), bl(0), "0".repeat(256))
    }

    /// A bit string as written.
    fn bits_of(bits: &str) -> Vec<bool> {
        bits.chars().map(|c| c == '1').collect()
    }

    /// One `AeccNetworkPartDataField` group of a text stream.
    fn group(code: &str, desc: &str, context: &str, unit: &str, text: Option<&str>) -> Vec<String> {
        let mut g: Vec<String> = ["AeccNetworkPartDataField", "", code, desc, context, unit].map(String::from).to_vec();
        g.extend(text.map(String::from));
        g
    }

    /// Re-bodies a part with an application-shaped record: `bits` and
    /// `strings` as given, references kept.
    fn rebody(doc: &mut CadDocument, part: Handle, bits: Vec<bool>, strings: Vec<String>) {
        let a = arch_entity(doc, part).unwrap();
        let refs: Vec<Ref> = a.typed_handles().into_iter().map(typed).collect();
        let dxf = a.dxf_name.clone();
        let common = doc.get_entity(part).unwrap().common().clone();
        put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings }).unwrap();
    }

    /// A record's main-stream bits as written.
    fn record_bits(doc: &CadDocument, part: Handle) -> Vec<bool> {
        let a = arch_entity(doc, part).unwrap();
        let (data, start, end) = a.main_stream().unwrap();
        (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect()
    }

    /// The application's carriers hold the name where the record's layout
    /// pins it — past the `AeccNetworkPartDataField` groups its field list
    /// frames (Pipe Networks-3B census: a no-group pipe with an extra
    /// description text 7, a headwall's one text-field group 13, a
    /// catalog-size pipe's three number-field groups 25; this crate's own
    /// no-group records 6). The slot is the read side's too, so a renamed
    /// part keeps reading its name and can be renamed again whatever its
    /// slot holds; a record whose layout pins no slot is refused (#675,
    /// the reviews of #693).
    #[test]
    fn part_names_go_to_the_slot_the_record_pins() {
        let v = Vector3::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let n = add_pipe_network(&mut doc, "NW-SLOTS", None).unwrap();
        let s = add_structure(&mut doc, n, v(0.0, 0.0, 0.0), 0.0).unwrap();
        let p1 = add_pipe(&mut doc, n, v(0.0, 0.0, -2.0), v(50.0, 0.0, -2.0)).unwrap();
        let p2 = add_pipe(&mut doc, n, v(50.0, 0.0, -2.0), v(100.0, 0.0, -2.0)).unwrap();

        // This crate's own records list no fields: the name stays at
        // strings[6], and a part can be renamed again and again, the
        // second time to a name without the part-list prefix.
        set_network_part_name(&mut doc, s, "Storm 1").unwrap();
        set_network_part_name(&mut doc, s, "Storm 2").unwrap();
        set_network_part_name(&mut doc, p1, "Storm 1").unwrap();
        set_network_part_name(&mut doc, p1, "Storm 2").unwrap();
        assert_eq!(arch_entity(&doc, s).unwrap().decode().strings[6], "Storm 2");
        assert_eq!(arch_entity(&doc, p1).unwrap().decode().strings[6], "Storm 2");

        // The application's normal pipe: one description text before the
        // `AeccNetworkPartRecord` word (the writer's extra "leightk" text
        // in the sample), so the name sits one text later. The writer's
        // zero-field record bits stand.
        let mut normal = texts(PIPE_STRINGS);
        normal.insert(3, "leightk".into());
        let bits = record_bits(&doc, p2);
        rebody(&mut doc, p2, bits, normal);
        assert_eq!(arch_entity(&doc, p2).unwrap().decode().strings[7], "Pipe - (1)");
        set_network_part_name(&mut doc, p2, "Storm 1").unwrap();
        set_network_part_name(&mut doc, p2, "Storm 2").unwrap();
        assert_eq!(arch_entity(&doc, p2).unwrap().decode().strings[7], "Storm 2");

        // The headwall's carrier: one text-field group at the writer's
        // name slot (its "Reinforced Concrete" value is the group's
        // seventh text), the name after it.
        let mut headwall: Vec<String> = ["AeccImpStructure", "", "44 x 6 x 37 inch Concrete Rectangular Headwall", "AeccNetworkPartRecord", "", ""].iter().map(|s| s.to_string()).collect();
        headwall.extend(group("Mat", "Material", "Material_Type", "", Some("Reinforced Concrete")));
        headwall.extend(["Storm 1", "XC_STORM", "EG"].map(String::from));
        rebody(&mut doc, s, bits_of(&structure_record(&field(301, "00", 0x82, "0"), 1)), headwall);
        set_network_part_name(&mut doc, s, "MAIN-01").unwrap();
        assert_eq!(arch_entity(&doc, s).unwrap().decode().strings[13], "MAIN-01");
        set_network_part_name(&mut doc, s, "Storm 2").unwrap();
        assert_eq!(arch_entity(&doc, s).unwrap().decode().strings[13], "Storm 2");
        assert_eq!(arch_entity(&doc, s).unwrap().decode().strings[12], "Reinforced Concrete");

        // A catalog-size pipe: three number-field groups, the name past
        // them.
        let mut sized: Vec<String> = ["AeccImpPipe", "", "24 inch Concrete Pipe", "leightk", "AeccNetworkPartRecord", "", ""].iter().map(|s| s.to_string()).collect();
        sized.extend(group("ACDW", "Darcy Weisbach Factor", "FlowAnalysis_DarcyWeisbach", "", None));
        sized.extend(group("ACHW", "Hazen Williams Coefficient", "FlowAnalysis_HazenWilliams", "", None));
        sized.extend(group("MCR", "Minimum Curve Radius", "MinCurveRadius", "in", None));
        sized.extend(["MAIN-02", "XC_STORM", "EG", "Catalog Item"].map(String::from));
        let fields = [&0.013f64, &100.0, &75.0].map(|d| field(104, "10", 0x80, &format!("1{}", bd(*d)))).concat();
        rebody(&mut doc, p2, bits_of(&pipe_record(&fields, 3)), sized);
        set_network_part_name(&mut doc, p2, "MAIN-02").unwrap();
        assert_eq!(arch_entity(&doc, p2).unwrap().decode().strings[25], "MAIN-02");

        // The read side reads the same slots: a renamed part keeps its
        // name.
        assert_eq!(arch_entity(&doc, s).unwrap().network_part_name().as_deref(), Some("Storm 2"));
        assert_eq!(arch_entity(&doc, p2).unwrap().network_part_name().as_deref(), Some("MAIN-02"));

        // The re-saved records keep the names in their slots.
        let path = std::env::temp_dir().join(format!("civil-part-slots-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let a = arch_entity(&back, s).unwrap();
        assert_eq!((a.decode().strings[6].as_str(), a.decode().strings[12].as_str(), a.decode().strings[13].as_str()), ("AeccNetworkPartDataField", "Reinforced Concrete", "Storm 2"));
        let a = arch_entity(&back, p2).unwrap();
        assert_eq!((a.decode().strings[7].as_str(), a.decode().strings[25].as_str()), ("AeccNetworkPartDataField", "MAIN-02"));
        assert_eq!(arch_entity(&back, s).unwrap().network_part_name().as_deref(), Some("Storm 2"));
        assert_eq!(arch_entity(&back, p2).unwrap().network_part_name().as_deref(), Some("MAIN-02"));

        // A record without the `AeccNetworkPartRecord` word, and a record
        // whose field list does not read: the layout pins no slot, the
        // rename is refused.
        let bits = record_bits(&doc, p1);
        rebody(&mut doc, p1, bits, vec![String::new(); 8]);
        assert!(set_network_part_name(&mut doc, p1, "Storm 3").is_err());
        rebody(&mut doc, p1, vec![false; 512], texts(PIPE_STRINGS));
        assert!(set_network_part_name(&mut doc, p1, "Storm 3").is_err());
    }

    /// The value update writers: a rotation rewrites the axes, an
    /// insertion move drags the connected pipes' ends and the plan arcs,
    /// a zero-change update writes nothing, an open pipe's ends edit, and
    /// every refusal (including a last record's) fires before any record
    /// is written.
    #[test]
    fn structure_and_pipe_values_edit_in_place() {
        let v = Vector3::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let n = add_pipe_network(&mut doc, "NW-VAL", None).unwrap();
        let s1 = add_structure(&mut doc, n, v(10.0, 20.0, 3.0), 0.0).unwrap();
        let s2 = add_structure(&mut doc, n, v(110.0, 20.0, 2.0), 0.0).unwrap();
        let s3 = add_structure(&mut doc, n, v(160.0, 20.0, 2.0), 0.0).unwrap();
        let p1 = add_pipe(&mut doc, n, v(10.0, 20.0, -2.0), v(110.0, 20.0, -3.0)).unwrap();
        let p2 = add_pipe(&mut doc, n, v(110.0, 20.0, -3.0), v(160.0, 20.0, -4.0)).unwrap();
        connect_pipe(&mut doc, p1, Some(s1), Some(s2)).unwrap();
        connect_pipe(&mut doc, p2, Some(s2), Some(s3)).unwrap();
        let bits_of = |doc: &CadDocument, h: Handle| {
            let a = arch_entity(doc, h).unwrap();
            let (data, start, end) = a.main_stream().unwrap();
            (start..end)
                .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
                .collect::<Vec<bool>>()
        };

        // A zero-change update writes nothing (a connected pipe's
        // zero-change update included).
        let before = bits_of(&doc, s1);
        set_structure_values(
            &mut doc,
            s1,
            &StructureValuesUpdate {
                insertion: None,
                rotation: None,
            },
        )
        .unwrap();
        assert_eq!(bits_of(&doc, s1), before);
        let p1_before = bits_of(&doc, p1);
        set_pipe_values(
            &mut doc,
            p1,
            &PipeValuesUpdate {
                start: None,
                end: None,
            },
        )
        .unwrap();
        assert_eq!(bits_of(&doc, p1), p1_before);

        // A rotation rewrites the axes; the insertion point and the
        // connected pipes stand.
        set_structure_values(
            &mut doc,
            s1,
            &StructureValuesUpdate {
                insertion: None,
                rotation: Some(0.5),
            },
        )
        .unwrap();
        let a = arch_entity(&doc, s1).unwrap();
        assert!((a.network_part_rotation().unwrap() - 0.5).abs() < 1e-12);
        assert_eq!(a.structure_position(), Some(v(10.0, 20.0, 3.0)));
        assert_eq!(
            arch_entity(&doc, p1).unwrap().pipe_ends(),
            Some((v(10.0, 20.0, -2.0), v(110.0, 20.0, -3.0)))
        );

        // An insertion move drags the connected pipe's start (X and Y; Z
        // is the pipe's own), leaves the far pipe alone and moves the
        // plan arcs (the null structure's circle keeps its shape about
        // the new insertion point).
        set_structure_values(
            &mut doc,
            s1,
            &StructureValuesUpdate {
                insertion: Some(v(15.0, 22.0, 3.0)),
                rotation: None,
            },
        )
        .unwrap();
        assert_eq!(
            arch_entity(&doc, s1).unwrap().structure_position(),
            Some(v(15.0, 22.0, 3.0))
        );
        assert_eq!(
            arch_entity(&doc, p1).unwrap().pipe_ends(),
            Some((v(15.0, 22.0, -2.0), v(110.0, 20.0, -3.0)))
        );
        assert_eq!(
            arch_entity(&doc, p2).unwrap().pipe_ends(),
            Some((v(110.0, 20.0, -3.0), v(160.0, 20.0, -4.0)))
        );
        let a = arch_entity(&doc, s1).unwrap();
        let (data, start, end) = a.main_stream().unwrap();
        let slots = crate::classes::civil::structure_slots(data, start, end).unwrap();
        for (i, arc) in outline_slots(&data, start, &slots, end)
            .unwrap()
            .iter()
            .enumerate()
        {
            for (k, want) in [
                [(0usize, 15.0), (1, 22.5)],
                [(0, 14.5), (1, 22.0)],
                [(0, 15.0), (1, 21.5)],
                [(0, 15.5), (1, 22.0)],
            ][i]
            {
                let at = crate::classes::civil::raw_at_span(data, arc[k]).unwrap();
                assert!(
                    (at - want).abs() < 1e-9,
                    "arc {i} coordinate {at} != {want}"
                );
            }
        }

        // An open pipe's ends edit; a connected pipe's end move is
        // refused (the application moves the structure with the end), as
        // are the out-of-form inputs.
        let p3 = add_pipe(&mut doc, n, v(0.0, 0.0, 0.0), v(5.0, 0.0, -1.0)).unwrap();
        set_pipe_values(
            &mut doc,
            p3,
            &PipeValuesUpdate {
                start: Some(v(1.0, 1.0, 1.0)),
                end: None,
            },
        )
        .unwrap();
        assert_eq!(
            arch_entity(&doc, p3).unwrap().pipe_ends(),
            Some((v(1.0, 1.0, 1.0), v(5.0, 0.0, -1.0)))
        );
        assert!(set_pipe_values(
            &mut doc,
            p1,
            &PipeValuesUpdate {
                start: Some(v(0.0, 0.0, 0.0)),
                end: None
            }
        )
        .is_err());
        assert!(
            set_pipe_values(
                &mut doc,
                p3,
                &PipeValuesUpdate {
                    start: Some(v(5.0, 0.0, -1.0)),
                    end: None
                }
            )
            .is_err(),
            "the two ends would be equal"
        );
        assert!(set_pipe_values(
            &mut doc,
            p3,
            &PipeValuesUpdate {
                start: Some(v(f64::NAN, 0.0, 0.0)),
                end: None
            }
        )
        .is_err());
        assert!(set_structure_values(
            &mut doc,
            s1,
            &StructureValuesUpdate {
                insertion: Some(v(f64::NAN, 0.0, 0.0)),
                rotation: None
            }
        )
        .is_err());
        assert!(set_structure_values(
            &mut doc,
            s1,
            &StructureValuesUpdate {
                insertion: None,
                rotation: Some(f64::NAN)
            }
        )
        .is_err());
        assert!(
            set_structure_values(
                &mut doc,
                p1,
                &StructureValuesUpdate {
                    insertion: None,
                    rotation: None
                }
            )
            .is_err(),
            "not a structure"
        );
        assert!(
            set_pipe_values(
                &mut doc,
                s1,
                &PipeValuesUpdate {
                    start: None,
                    end: None
                }
            )
            .is_err(),
            "not a pipe"
        );
        // A record that is not laid out as a pipe is refused (the zeros
        // do not walk as a pipe record), and a connected record is
        // refused by name even on a pipe of the drawing that carries no
        // connector of its own.
        rebody(&mut doc, p3, vec![false; 512], texts(PIPE_STRINGS));
        assert!(set_pipe_values(
            &mut doc,
            p3,
            &PipeValuesUpdate {
                start: Some(v(2.0, 2.0, 2.0)),
                end: None
            }
        )
        .is_err());
        let p2_bits = bits_of(&doc, p2);
        rebody(&mut doc, p3, p2_bits, texts(PIPE_STRINGS));
        assert!(set_pipe_values(
            &mut doc,
            p3,
            &PipeValuesUpdate {
                start: Some(v(2.0, 2.0, 2.0)),
                end: None
            }
        )
        .is_err());
        let p5 = add_pipe(&mut doc, n, v(0.0, 40.0, 0.0), v(5.0, 40.0, -1.0)).unwrap();
        let p5_bits = bits_of(&doc, p5);
        rebody(&mut doc, p3, p5_bits, texts(PIPE_STRINGS));
        set_pipe_values(
            &mut doc,
            p3,
            &PipeValuesUpdate {
                start: Some(v(2.0, 2.0, 2.0)),
                end: None,
            },
        )
        .unwrap();
        assert_eq!(
            arch_entity(&doc, p3).unwrap().pipe_ends(),
            Some((v(2.0, 2.0, 2.0), v(5.0, 40.0, -1.0)))
        );

        // All-or-nothing: with a pipe whose record cannot be read for its
        // connectors (whether it meets the structure cannot be told),
        // the structure move is refused and every record keeps its bits.
        let p4 = add_pipe(&mut doc, n, v(15.0, 22.0, -2.0), v(60.0, 22.0, -2.0)).unwrap();
        connect_pipe(&mut doc, p4, Some(s1), None).unwrap();
        rebody(&mut doc, p4, vec![false; 512], texts(PIPE_STRINGS));
        let (s1b, p1b) = (bits_of(&doc, s1), bits_of(&doc, p1));
        assert!(set_structure_values(
            &mut doc,
            s1,
            &StructureValuesUpdate {
                insertion: Some(v(25.0, 22.0, 3.0)),
                rotation: None
            }
        )
        .is_err());
        assert_eq!(bits_of(&doc, s1), s1b);
        assert_eq!(bits_of(&doc, p1), p1b);

        // The edits roundtrip through a file.
        let path =
            std::env::temp_dir().join(format!("civil-part-values-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(
            arch_entity(&back, s1).unwrap().structure_position(),
            Some(v(15.0, 22.0, 3.0))
        );
        assert!(
            (arch_entity(&back, s1)
                .unwrap()
                .network_part_rotation()
                .unwrap()
                - 0.5)
                .abs()
                < 1e-12
        );
        assert_eq!(
            arch_entity(&back, p1).unwrap().pipe_ends(),
            Some((v(15.0, 22.0, -2.0), v(110.0, 20.0, -3.0)))
        );
        // A zero-change update after the roundtrip writes nothing.
        let s1 = Handle::new(s1.value());
        let before = bits_of(&back, s1);
        set_structure_values(
            &mut back,
            s1,
            &StructureValuesUpdate {
                insertion: None,
                rotation: None,
            },
        )
        .unwrap();
        assert_eq!(bits_of(&back, s1), before);
    }

    /// The pipe slope update writer: a rise recomputes the end's Z over
    /// the plan length exactly and holds the start, a connected pipe's
    /// structures stand, a fall negates, the same edit again and after a
    /// file roundtrip writes nothing, and every refusal fires before any
    /// record is written.
    #[test]
    fn pipe_slope_edits_in_place() {
        let v = Vector3::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let n = add_pipe_network(&mut doc, "NW-SLOPE", None).unwrap();
        let s1 = add_structure(&mut doc, n, v(0.0, 0.0, 3.0), 0.0).unwrap();
        let s2 = add_structure(&mut doc, n, v(100.0, 0.0, 2.0), 0.0).unwrap();
        let p = add_pipe(&mut doc, n, v(0.0, 0.0, -2.0), v(100.0, 0.0, -3.0)).unwrap();
        connect_pipe(&mut doc, p, Some(s1), Some(s2)).unwrap();
        let bits_of = |doc: &CadDocument, h: Handle| {
            let a = arch_entity(doc, h).unwrap();
            let (data, start, end) = a.main_stream().unwrap();
            (start..end)
                .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
                .collect::<Vec<bool>>()
        };

        // A rise of 0.02 holds the start and recomputes the end's Z to
        // start Z + 0.02 x plan length exactly; the end's X and Y and the
        // connected structures stand.
        let (start0, end0) = arch_entity(&doc, p).unwrap().pipe_ends().unwrap();
        let (s1_bits, s2_bits, p_bits) = (bits_of(&doc, s1), bits_of(&doc, s2), bits_of(&doc, p));
        set_pipe_slope(&mut doc, p, PipeSlope::Rise(0.02)).unwrap();
        let (start1, end1) = arch_entity(&doc, p).unwrap().pipe_ends().unwrap();
        assert_eq!(start1, start0);
        assert_eq!((end1.x, end1.y), (end0.x, end0.y));
        let plan = ((end0.x - start0.x).powi(2) + (end0.y - start0.y).powi(2)).sqrt();
        assert_eq!(end1.z.to_bits(), (start0.z + 0.02 * plan).to_bits());
        assert_eq!(bits_of(&doc, s1), s1_bits);
        assert_eq!(bits_of(&doc, s2), s2_bits);

        // The same edit again writes nothing, and the pipe's own slope
        // (a fall of 0.01: it drops one foot over the plan) returns the
        // record to its first bits.
        let edited = bits_of(&doc, p);
        set_pipe_slope(&mut doc, p, PipeSlope::Rise(0.02)).unwrap();
        assert_eq!(bits_of(&doc, p), edited);
        set_pipe_slope(&mut doc, p, PipeSlope::Fall(0.01)).unwrap();
        assert_eq!(bits_of(&doc, p), p_bits);

        // A fall lowers the end by the same rule.
        set_pipe_slope(&mut doc, p, PipeSlope::Fall(0.02)).unwrap();
        let (_, end2) = arch_entity(&doc, p).unwrap().pipe_ends().unwrap();
        assert_eq!(end2.z.to_bits(), (start0.z - 0.02 * plan).to_bits());
        set_pipe_slope(&mut doc, p, PipeSlope::Fall(0.01)).unwrap();

        // The written record re-opens as itself: the edit applies to the
        // re-opened record and, applied again, writes nothing.
        let path = std::env::temp_dir().join(format!("civil-pipe-slope-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let p = Handle::new(p.value());
        set_pipe_slope(&mut back, p, PipeSlope::Rise(0.02)).unwrap();
        let edited = bits_of(&back, p);
        set_pipe_slope(&mut back, p, PipeSlope::Rise(0.02)).unwrap();
        assert_eq!(bits_of(&back, p), edited);

        // Refusals: a non-finite slope, a vertical pipe (no plan length
        // for the slope to act over), a handle that is no pipe, and a
        // record that is not laid out as a pipe.
        assert!(set_pipe_slope(&mut doc, p, PipeSlope::Rise(f64::NAN)).is_err());
        let pv = add_pipe(&mut doc, n, v(5.0, 5.0, 0.0), v(5.0, 5.0, -9.0)).unwrap();
        assert!(set_pipe_slope(&mut doc, pv, PipeSlope::Rise(0.02)).is_err());
        assert!(set_pipe_slope(&mut doc, s1, PipeSlope::Rise(0.02)).is_err());
        rebody(&mut doc, pv, vec![false; 512], texts(PIPE_STRINGS));
        assert!(set_pipe_slope(&mut doc, pv, PipeSlope::Rise(0.02)).is_err());
    }

    /// The part size update writer: a same-family size swap re-points the
    /// definition, names the family in the description text and keeps the
    /// inverts (both end Zs by half the inner-diameter change, exactly),
    /// the same size again writes nothing, a swap back returns the
    /// record's first form, and every refusal fires before any record is
    /// written.
    #[test]
    fn pipe_part_size_swaps_in_place() {
        let v = Vector3::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let n = add_pipe_network(&mut doc, "NW-SIZE", None).unwrap();
        let p = add_pipe_of_size(&mut doc, n, "18 inch Concrete Pipe", v(0.0, 0.0, -2.0), v(100.0, 0.0, -3.0)).unwrap();
        let snapshot = |doc: &CadDocument, h: Handle| {
            let a = arch_entity(doc, h).unwrap();
            let (data, start, end) = a.main_stream().unwrap();
            (
                (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect::<Vec<bool>>(),
                a.typed_handles(),
                a.decode().strings,
            )
        };
        let (bits0, refs0, texts0) = snapshot(&doc, p);
        let (start0, end0) = arch_entity(&doc, p).unwrap().pipe_ends().unwrap();
        let dia_of = |doc: &CadDocument, def: u64| definition_inner_diameter(doc, Handle::new(def)).unwrap();

        // The same-family swap: the definition's is the size's (inner
        // diameter 12, the size name in its catalog field), the
        // description names the family, and both end Zs are lowered by
        // exactly 0.25 feet — half the 18 to 12 inch change — so the
        // inverts stand.
        set_pipe_part_size(&mut doc, p, "12 inch Concrete Pipe").unwrap();
        let (bits1, refs1, texts1) = snapshot(&doc, p);
        assert_ne!(refs1[4], refs0[4]);
        assert_eq!(dia_of(&doc, refs0[4].0), 18.0);
        assert_eq!(dia_of(&doc, refs1[4].0), 12.0);
        let def_strings = object(&doc, Handle::new(refs1[4].0)).unwrap().decode().strings;
        assert_eq!(definition_text(&def_strings, "PrtSN"), Some("12 inch Concrete Pipe"));
        assert_eq!(texts1[2], "Concrete Pipe");
        assert_eq!((bits0.len(), refs1.len(), texts0.len()), (bits1.len(), refs1.len(), texts1.len()));
        let (start1, end1) = arch_entity(&doc, p).unwrap().pipe_ends().unwrap();
        assert_eq!((start1.x.to_bits(), start1.y.to_bits()), (start0.x.to_bits(), start0.y.to_bits()));
        assert_eq!(start1.z.to_bits(), (start0.z - 0.25).to_bits());
        assert_eq!((end1.x.to_bits(), end1.y.to_bits()), (end0.x.to_bits(), end0.y.to_bits()));
        assert_eq!(end1.z.to_bits(), (end0.z - 0.25).to_bits());

        // The same size again writes nothing.
        let edited = snapshot(&doc, p);
        set_pipe_part_size(&mut doc, p, "12 inch Concrete Pipe").unwrap();
        assert_eq!(snapshot(&doc, p), edited);

        // A swap back returns the record's first form bit for bit.
        set_pipe_part_size(&mut doc, p, "18 inch Concrete Pipe").unwrap();
        let back_snap = snapshot(&doc, p);
        assert_eq!(back_snap, (bits0, refs0, texts0));

        // The written record re-opens as itself: after a file roundtrip
        // the same swap applies and, applied again, writes nothing.
        let path = std::env::temp_dir().join(format!("civil-pipe-size-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let p = Handle::new(p.value());
        set_pipe_part_size(&mut back, p, "12 inch Concrete Pipe").unwrap();
        let edited = snapshot(&back, p);
        set_pipe_part_size(&mut back, p, "12 inch Concrete Pipe").unwrap();
        assert_eq!(snapshot(&back, p), edited);

        // Refusals: a size of no such name, a size of another family
        // (the catalog part name differs), a handle that is no pipe, and
        // a record that is not laid out as a pipe.
        assert!(set_pipe_part_size(&mut doc, p, "13 inch Concrete Pipe").is_err());
        assert!(set_pipe_part_size(&mut doc, p, "12 inch Corrugated Metal Pipe").is_err());
        assert!(set_pipe_part_size(&mut doc, p, "x").is_err());
        let s = add_structure(&mut doc, n, v(0.0, 0.0, 0.0), 0.0).unwrap();
        assert!(set_pipe_part_size(&mut doc, s, "12 inch Concrete Pipe").is_err());
        rebody(&mut doc, p, vec![false; 512], texts(PIPE_STRINGS));
        assert!(set_pipe_part_size(&mut doc, p, "12 inch Concrete Pipe").is_err());
    }

    /// The captured application records (the PARTSVAL_CAP_DIR ladder: the
    /// base and the seven edited stages on a scratch copy of Pipe
    /// Networks-3B) decode and re-encode bit for bit — every structure
    /// and pipe record of every stage — and the writer's one-edit rim
    /// update equals the application's own edited record in every bit but
    /// the record's RimToSumpHeight word (the application rewrites it on
    /// its own edit; its slot is not pinned for this writer) and the
    /// reference the application re-allocates on its save. The captured
    /// values the readers report equal the application's typed
    /// read-backs. Skipped without the captures.
    #[test]
    fn captured_application_records_qualify_and_the_rim_edit_equals_the_application_s() {
        let Some(dir) = std::env::var_os("PARTSVAL_CAP_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let open = |name: &str| {
            DwgReader::from_file(dir.join(name))
                .unwrap()
                .read()
                .unwrap()
        };
        let part = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x)
                        if x.common.handle.value() == handle =>
                    {
                        match &x.data {
                            ExtendedEntityData::Arch(a) => Some(a.clone()),
                            _ => None,
                        }
                    }
                    _ => None,
                })
                .unwrap()
        };
        // (1) Every structure and pipe record of every stage walks by its
        // own layout and re-encodes bit for bit.
        for name in [
            "pn3b_base.dwg",
            "pn3b_stage1_rim.dwg",
            "pn3b_stage2_pipestart.dwg",
            "pn3b_stage3_sump.dwg",
            "pn3b_stage4_loc.dwg",
            "pn3b_stage5_pipeend.dwg",
            "pn3b_stage6_rim2.dwg",
            "pn3b_stage7_rim3.dwg",
            "pn3b_stage8_rot.dwg",
        ] {
            let doc = open(name);
            let mut parts = 0;
            for e in doc.entities() {
                let EntityType::Extended(x) = e else {
                    continue;
                };
                let ExtendedEntityData::Arch(a) = &x.data else {
                    continue;
                };
                let structure = match a.dxf_name.as_str() {
                    "AECC_STRUCTURE" => true,
                    "AECC_PIPE" => false,
                    _ => continue,
                };
                parts += 1;
                let (data, start, end) = a
                    .main_stream()
                    .unwrap_or_else(|| panic!("{name} does not read"));
                if structure {
                    crate::classes::civil::structure_slots(&data, start, end)
                        .unwrap_or_else(|| panic!("{name} structure does not walk"));
                } else {
                    crate::classes::civil::pipe_slots(&data, start, end)
                        .unwrap_or_else(|| panic!("{name} pipe does not walk"));
                }
                let mut copy = doc.clone();
                let h = x.common.handle;
                let record: Vec<bool> = (start..end)
                    .map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1)
                    .collect();
                write_part_bits(&mut copy, h, &record).unwrap();
                let back = part(&copy, h.value());
                let (bdata, bstart, bend) = back.main_stream().unwrap();
                assert_eq!(
                    bend - bstart,
                    end - start,
                    "{name} {} re-encode length",
                    a.dxf_name
                );
                assert!(
                    (0..end - start)
                        .all(|i| (bdata[(bstart + i) / 8] >> (7 - (bstart + i) % 8)) & 1
                            == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1),
                    "{name} {} does not re-encode bit for bit",
                    a.dxf_name
                );
            }
            assert!(parts >= 23, "{name} holds fewer parts than the network's");
        }

        // (2) The captured values the readers report equal the
        // application's typed read-backs.
        let rim = |doc: &CadDocument, want: f64| {
            let a = part(doc, 0xEEC);
            let (data, start, end) = a.main_stream().unwrap();
            let slots = crate::classes::civil::structure_slots(data, start, end).unwrap();
            let at = crate::classes::civil::bd_at_span(data, slots.insertion[2]).unwrap();
            assert!((at - want).abs() < 1e-9, "rim {at} != {want}");
        };
        let base = open("pn3b_base.dwg");
        rim(&base, 651.8943877619387);
        let s7 = open("pn3b_stage7_rim3.dwg");
        rim(&s7, 652.5610544286053);
        let s8 = open("pn3b_stage8_rot.dwg");
        let a8 = part(&s8, 0xEEC);
        assert!((a8.network_part_rotation().unwrap() - 0.7).abs() < 1e-12);
        let s2 = open("pn3b_stage2_pipestart.dwg");
        let a2 = part(&s2, 0xEEE);
        let (data, start, end) = a2.main_stream().unwrap();
        let slots = crate::classes::civil::pipe_slots(&data, start, end).unwrap();
        let start_z = crate::classes::civil::bd_at_span(data, slots.start[2]).unwrap();
        let end_z = crate::classes::civil::bd_at_span(data, slots.end[2]).unwrap();
        assert_eq!((start_z, end_z), (647.4360544286053, 643.8116513831129));

        // (3) The one-edit rim update equals the application's own edited
        // record: stage6's structure with the rim set to the
        // application's stage7 value differs from stage7's record in the
        // record's RimToSumpHeight word (the application rewrites it; the
        // slot its head layout keeps is not pinned for this writer) —
        // every other bit stands, and only the reference the application
        // re-allocates on its save differs.
        let s6 = open("pn3b_stage6_rim2.dwg");
        let a6 = part(&s6, 0xEEC);
        let (data, start, end) = a6.main_stream().unwrap();
        let slots = crate::classes::civil::structure_slots(data, start, end).unwrap();
        let x = crate::classes::civil::bd_at_span(data, slots.insertion[0]).unwrap();
        let y = crate::classes::civil::bd_at_span(data, slots.insertion[1]).unwrap();
        let mut doc = s6;
        let h = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) if x.common.handle.value() == 0xEEC => {
                    Some(x.common.handle)
                }
                _ => None,
            })
            .unwrap();
        set_structure_values(
            &mut doc,
            h,
            &StructureValuesUpdate {
                insertion: Some(Vector3::new(x, y, 652.5610544286053)),
                rotation: None,
            },
        )
        .unwrap();
        let got = part(&doc, 0xEEC);
        let want = part(&open("pn3b_stage7_rim3.dwg"), 0xEEC);
        let (gdata, gstart, gend) = got.main_stream().unwrap();
        let (wdata, wstart, wend) = want.main_stream().unwrap();
        assert_eq!(gend - gstart, end - start, "the edited record's length");
        assert_eq!(
            wend - wstart,
            end - start,
            "the application's record's length"
        );
        let differing: Vec<usize> = (0..end - start)
            .filter(|i| {
                (gdata[(gstart + i) / 8] >> (7 - (gstart + i) % 8)) & 1
                    != (wdata[(wstart + i) / 8] >> (7 - (wstart + i) % 8)) & 1
            })
            .collect();
        // The one differing run lies before the insertion point — the
        // record's RimToSumpHeight word, the application's rewrite.
        assert!(
            !differing.is_empty() && differing.first().unwrap() + 66 < slots.insertion[2].0 - start,
            "differing bits outside the RimToSumpHeight word: {:?}",
            differing
        );
        assert!(
            differing
                .iter()
                .zip(differing.iter().skip(1))
                .all(|(a, b)| b - a < 70),
            "the differing bits are not one run: {:?}",
            differing
        );
        let got_refs = got.typed_handles();
        let want_refs = want.typed_handles();
        assert_eq!(got_refs.len(), want_refs.len(), "the reference count");
        let drifts = got_refs
            .iter()
            .zip(want_refs.iter())
            .filter(|(a, b)| a != b)
            .count();
        assert_eq!(
            drifts, 1,
            "only the application's re-allocated reference differs: {:?} vs {:?}",
            got_refs, want_refs
        );
        assert_eq!(got.decode().strings, want.decode().strings, "the texts");
    }

    /// The structure part size update writer: a same-family size swap
    /// re-points the definition, names the family in the second carrier
    /// text and carries the record's own bits (the record's cached place
    /// outline is the application's recompute, not this writer's word),
    /// the same size again writes nothing, a swap back returns the
    /// record's first form bit for bit, and every refusal fires before
    /// any record is written.
    #[test]
    fn structure_part_size_swaps_in_place() {
        let v = Vector3::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let n = add_pipe_network(&mut doc, "NW-STRUCT-SIZE", None).unwrap();
        let s = super::super::network_structure_sizes::add_structure_of_size(
            &mut doc,
            n,
            "Concrete Rectangular Headwall",
            &[("SHBW", 44.0), ("SBSH", 37.0)],
            v(10.0, 20.0, 5.0),
            0.3,
        )
        .unwrap();
        let snapshot = |doc: &CadDocument, h: Handle| {
            let a = arch_entity(doc, h).unwrap();
            let (data, start, end) = a.main_stream().unwrap();
            (
                (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect::<Vec<bool>>(),
                a.typed_handles(),
                a.decode().strings,
            )
        };
        let fields_of = |doc: &CadDocument, def: u64| {
            let o = object(doc, Handle::new(def)).unwrap();
            let (data, start, end) = o.main_stream().unwrap();
            let strings = o.decode().strings;
            let fields = crate::classes::civil::network::number_field_slots(data, start, end, &strings);
            (fields, definition_text(&strings, "PrtSN").map(str::to_string), definition_text(&strings, "PrtNm").map(str::to_string))
        };
        let (bits0, refs0, texts0) = snapshot(&doc, s);
        assert_eq!(texts0[2], "Concrete Rectangular Headwall");
        let (fields0, _, prtnm0) = fields_of(&doc, refs0[4].0);
        assert_eq!(prtnm0.as_deref(), Some("AeccStructRectHeadwall_Imperial"));

        // The same-family swap: the record's own bits stand (the cached
        // place outline included), only the definition reference moves,
        // and the size's definition is the size's (the swapped fields and
        // the size name in its catalog field).
        set_structure_part_size(&mut doc, s, "Concrete Rectangular Headwall", &[("SHBW", 56.0), ("SBSH", 37.0)]).unwrap();
        let (bits1, refs1, texts1) = snapshot(&doc, s);
        assert_eq!(bits1, bits0, "the record's own bits are carried");
        assert_eq!(refs1.len(), refs0.len(), "the reference count");
        assert_eq!(
            refs1.iter().zip(refs0.iter()).filter(|(a, b)| a != b).count(),
            1,
            "only the part definition's reference differs: {refs0:?} vs {refs1:?}"
        );
        assert_ne!(refs1[4], refs0[4]);
        assert_eq!(texts1, texts0, "the texts stand");
        let (fields1, prtsn1, prtnm1) = fields_of(&doc, refs1[4].0);
        assert_eq!(prtnm1, prtnm0, "the family stands");
        assert_eq!(prtsn1.as_deref(), Some("56 x 6 x 37 inch Concrete Rectangular Headwall"));
        let value = |fields: &[(String, String, String, (usize, usize), f64)], code: &str| {
            fields.iter().find(|f| f.0 == code).map(|f| f.4).unwrap_or(f64::NAN)
        };
        assert_eq!(value(&fields1, "SHBW"), 56.0);
        assert_eq!(value(&fields1, "SBSL"), 56.0);
        assert_eq!(value(&fields1, "LenA2"), 56.0);
        assert_eq!(value(&fields1, "SBSH"), 37.0);
        assert_eq!(value(&fields1, "SBSW"), 6.0);
        assert_eq!(value(&fields1, "SHBTh"), 6.0);
        assert_eq!(value(&fields0, "SHBW"), 44.0);
        assert_eq!(value(&fields0, "SBSL"), 44.0);
        assert_eq!(value(&fields0, "LenA2"), 44.0);
        assert_eq!(value(&fields0, "SBSH"), 37.0);

        // The same size again writes nothing.
        let edited = snapshot(&doc, s);
        set_structure_part_size(&mut doc, s, "Concrete Rectangular Headwall", &[("SHBW", 56.0), ("SBSH", 37.0)]).unwrap();
        assert_eq!(snapshot(&doc, s), edited);

        // A swap back returns the record's first form bit for bit: the
        // size's definition is the one the record started with.
        set_structure_part_size(&mut doc, s, "Concrete Rectangular Headwall", &[("SHBW", 44.0), ("SBSH", 37.0)]).unwrap();
        assert_eq!(snapshot(&doc, s), (bits0, refs0.clone(), texts0));
        let (_, prtsn_back, _) = fields_of(&doc, refs0[4].0);
        assert_eq!(prtsn_back.as_deref(), Some("44 x 6 x 37 inch Concrete Rectangular Headwall"));

        // The written record re-opens as itself: after a file roundtrip
        // the same swap applies and, applied again, writes nothing.
        let path = std::env::temp_dir().join(format!("civil-structure-size-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let s = Handle::new(s.value());
        set_structure_part_size(&mut back, s, "Concrete Rectangular Headwall", &[("SHBW", 56.0), ("SBSH", 37.0)]).unwrap();
        let edited = snapshot(&back, s);
        set_structure_part_size(&mut back, s, "Concrete Rectangular Headwall", &[("SHBW", 56.0), ("SBSH", 37.0)]).unwrap();
        assert_eq!(snapshot(&back, s), edited);

        // Refusals: a family of another kind than the structure's part
        // definition names, a field that is not one of the family's, a
        // value the catalog does not list, a family with no structure
        // record, a handle that is no structure, and a record that is not
        // laid out as a structure.
        assert!(matches!(
            set_structure_part_size(&mut doc, s, "Concentric Cylindrical Structure", &[("SID", 48.0)]),
            Err(_)
        ));
        assert!(matches!(
            set_structure_part_size(&mut doc, s, "Concrete Rectangular Headwall", &[("SID", 48.0)]),
            Err(_)
        ));
        assert!(matches!(
            set_structure_part_size(&mut doc, s, "Concrete Rectangular Headwall", &[("SHBW", 45.0)]),
            Err(_)
        ));
        assert!(matches!(
            set_structure_part_size(&mut doc, s, "Null Structure", &[("SBSH", 37.0)]),
            Err(_)
        ));
        assert!(matches!(
            set_structure_part_size(&mut doc, n, "Concrete Rectangular Headwall", &[("SHBW", 56.0)]),
            Err(_)
        ));
        rebody(&mut doc, s, vec![false; 512], texts(STRUCTURE_STRINGS));
        assert!(matches!(
            set_structure_part_size(&mut doc, s, "Concrete Rectangular Headwall", &[("SHBW", 56.0)]),
            Err(_)
        ));
    }

    /// The captured application records (the STRUCTSWAP_CAP_DIR ladder:
    /// the base and the application's own same-family size swap on a
    /// scratch copy of Pipe Networks-3) decode and re-encode bit for bit,
    /// and the writer's one-edit size update equals the application's own
    /// edited record in every bit the application's edit carried — the
    /// record's definition reference, its second carrier text and the
    /// cached place outline the application recomputes for the new size
    /// excepted — with the ensured definition's catalog fields equal to
    /// the application's. Skipped without the captures.
    #[test]
    fn captured_structure_size_swap_equals_the_writers() {
        let Some(dir) = std::env::var_os("STRUCTSWAP_CAP_DIR").map(std::path::PathBuf::from) else {
            return;
        };
        let open = |name: &str| {
            DwgReader::from_file(dir.join(name))
                .unwrap()
                .read()
                .unwrap()
        };
        let part = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                        ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_STRUCTURE" => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        // Every structure record of both stages walks by its own layout
        // and re-encodes bit for bit.
        for name in ["st1.bak", "st1.dwg"] {
            let doc = open(name);
            let a = part(&doc, 0x1007);
            let (data, start, end) = a.main_stream().unwrap();
            crate::classes::civil::structure_slots(data, start, end).unwrap();
            let mut copy = doc.clone();
            let record: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
            write_part_bits(&mut copy, Handle::new(0x1007), &record).unwrap();
            let back = part(&copy, 0x1007);
            let (bdata, bstart, bend) = back.main_stream().unwrap();
            assert_eq!(bend - bstart, end - start, "{name} re-encode length");
            assert!(
                (0..end - start).all(|i| (bdata[(bstart + i) / 8] >> (7 - (bstart + i) % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1),
                "{name} does not re-encode bit for bit"
            );
        }
        let base = open("st1.bak");
        let mut doc = base;
        let a = part(&doc, 0x1007);
        let (data, start, end) = a.main_stream().unwrap();
        let base_bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
        set_structure_part_size(&mut doc, Handle::new(0x1007), "Concrete Rectangular Headwall", &[("SHBW", 56.0), ("SBSH", 37.0)]).unwrap();
        let got = part(&doc, 0x1007);
        let want = part(&open("st1.dwg"), 0x1007);
        let (gdata, gstart, gend) = got.main_stream().unwrap();
        let (wdata, wstart, wend) = want.main_stream().unwrap();
        assert_eq!(gend - gstart, end - start, "the edited record's length");
        assert_eq!(wend - wstart, end - start, "the application's record's length");
        // The bits the application's own edit rewrote: its recomputed
        // place outline. The writer's record may differ from the
        // application's only inside that span — every bit the
        // application's edit carried, this writer carries.
        let rewritten: Vec<usize> = (0..end - start)
            .filter(|i| {
                (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1 != (wdata[(wstart + i) / 8] >> (7 - (wstart + i) % 8)) & 1
            })
            .collect();
        let (first, last) = (rewritten.first().copied().unwrap_or(0), rewritten.last().copied().unwrap_or(0));
        let differing: Vec<usize> = (0..end - start)
            .filter(|i| {
                (gdata[(gstart + i) / 8] >> (7 - (gstart + i) % 8)) & 1 != (wdata[(wstart + i) / 8] >> (7 - (wstart + i) % 8)) & 1
            })
            .collect();
        assert!(
            differing.iter().all(|i| *i >= first && *i <= last),
            "differing bits outside the application's rewritten span ({first}..{last}): {differing:?}"
        );
        // The record's references: only the part definition's differs,
        // and the second carrier text is the family's name in both.
        let got_refs = got.typed_handles();
        let want_refs = want.typed_handles();
        assert_eq!(got_refs.len(), want_refs.len(), "the reference count");
        assert_eq!(
            got_refs.iter().zip(want_refs.iter()).filter(|(a, b)| a != b).count(),
            1,
            "only the part definition's reference differs: {got_refs:?} vs {want_refs:?}"
        );
        assert_eq!(got.decode().strings[2], want.decode().strings[2], "the family text");
        assert_eq!(got.decode().strings.len(), want.decode().strings.len(), "the text count");
        // The writer's record starts from the base record's own bits: the
        // application carried them but the rewritten span.
        let got_bits: Vec<bool> = (gstart..gend).map(|p| gdata[p / 8] >> (7 - p % 8) & 1 == 1).collect();
        let carried = (0..end - start)
            .filter(|i| !rewritten.contains(i))
            .all(|i| got_bits[i] == base_bits[i]);
        assert!(carried, "the record's carried bits are the base record's");
        // The ensured definition's catalog fields are the application
        // definition's, value for value and text for text (the fields'
        // record order is each construction's own; the writer does not
        // claim it).
        let fields = |doc: &CadDocument, def: u64| {
            let o = object(doc, Handle::new(def)).unwrap();
            let (data, start, end) = o.main_stream().unwrap();
            let strings = o.decode().strings;
            let mut fields = crate::classes::civil::network::number_field_slots(data, start, end, &strings)
                .into_iter()
                .map(|(code, context, unit, _, value)| (code, context, unit, value.to_bits()))
                .collect::<Vec<_>>();
            fields.sort_by(|a, b| a.0.cmp(&b.0));
            (fields,
                definition_text(&strings, "PrtNm").map(str::to_string),
                definition_text(&strings, "PrtSN").map(str::to_string),
                definition_text(&strings, "PrtD").map(str::to_string))
        };
        let want_def = want_refs[4].0;
        assert!(object(&doc, Handle::new(want_def)).is_none(), "the application's definition is not this drawing's");
        let mine = fields(&doc, got_refs[4].0);
        let theirs = fields(&open("st1.dwg"), want_def);
        assert_eq!(mine.0, theirs.0, "the definition's number fields");
        assert_eq!(mine.1, theirs.1, "the part name");
        assert_eq!(mine.2, theirs.2, "the size name");
        assert_eq!(mine.3, theirs.3, "the part description");
    }
}
