//! Assemblies and subassemblies built from subassembly packages.

use super::profile::new_identifier;
use super::site::default_style_of;
use super::support::*;
use super::label_group_edit::same_record_bits;
use crate::classes::ToolsetEntity;
use crate::classes::aec::civil::bits::Bits;
use crate::entities::{EntityCommon, EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter;
use crate::types::{Handle, Vector3};
use crate::CadDocument;
use crate::classes::aec::civil::pkt::{enum_default, number_default, PktDirection, PktLayout, PktPackage, PktSide, PktValue};

use super::default_styles::{ensure_assembly_styles, KEY_ASSEMBLY_STYLES, KEY_CODE_SET_STYLES};
/// Root key of the name templates.
const KEY_NAME_TEMPLATES: i32 = 0x8C;

/// The run between an assembly's location and its identifier.
const ASSEMBLY_LOCATION_TAIL: &str = "011010100110101001";
/// The two attachment records that open every node of an assembly's
/// group block (`BS 80, BS 80, BS 0, B 1, BL 240, 5 bits 00100` each; the
/// same in every node of the samples).
const NODE_HEAD: &str = "010101000001010100000000000000000000001011111000000100010101000001010100000000000000000000001011111000000100";
/// The run after the group block, ending with the version word.
const ASSEMBLY_TAIL: &str = "101010101000000010001011111000000100";

pub(super) fn run(w: &mut DwgMergedWriter, len: usize, hex: &str) {
    let mut left = len;
    for c in hex.chars() {
        let v = c.to_digit(16).unwrap_or(0);
        for i in (0..4).rev() {
            if left == 0 {
                return;
            }
            w.write_bit(v >> i & 1 == 1);
            left -= 1;
        }
    }
}

fn point3(w: &mut DwgMergedWriter, p: Vector3) {
    for v in [p.x, p.y, p.z] {
        w.write_bit_double(v);
    }
}

/// A subassembly in an assembly's group: itself, the subassembly it is
/// attached to (0 for the baseline) and the index of that subassembly's
/// point it hangs from.
#[derive(Clone, Copy, PartialEq, Debug)]
struct Node {
    subassembly: u64,
    parent: u64,
    point: u32,
}

/// What a written assembly holds.
struct Assembly {
    /// The header's seventh word (`0x40000353` in a new assembly; the
    /// application writes other values, kept as read).
    word: i32,
    location: Vector3,
    id: [u8; 16],
    style: u64,
    code_set: u64,
    /// Each group starts with a subassembly at the baseline; the others
    /// hang from earlier subassemblies of the group, in the order added.
    groups: Vec<Vec<Node>>,
}

/// The assembly record (`AECC_ASSEMBLY`, an entity in model space):
///
/// ```text
/// BL 80, 0, 80, 80, 0, BL 0x10025F04, BL word (0x40000353 new), 4 bits 0010, RC 0
/// (no keys), 120 zero bits, 3BD location, 18 bits, 16-byte identifier,
/// BL 0, BL 0, BL n groups, n x {BL k nodes, k x node}, BL 0, 36 bits
/// ending with the version word
/// node: NODE_HEAD, BL index of the parent's point it hangs from (0 at the
///   baseline), BL 0, BL 0
/// references: soft 0, hard owner 0, the assembly style (hard), per node
///   in group order {subassembly, the subassembly it hangs from or 0}
///   (soft), the code set style (hard)
/// texts: "AeccImpAssembly", "", name, "", "", "", per group {"Group -
///   (i)", "", then "", "" per node}
/// ```
fn write_assembly(doc: &mut CadDocument, common: EntityCommon, name: &str, a: &Assembly) -> Result<Handle, DxfError> {
    let mut refs = vec![soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0), hard_pointer(a.style)];
    for n in a.groups.iter().flatten() {
        refs.extend([soft_pointer(n.subassembly), soft_pointer(n.parent)]);
    }
    refs.push(hard_pointer(a.code_set));
    let mut strings: Vec<String> = ["AeccImpAssembly", "", name, "", "", ""].iter().map(|s| s.to_string()).collect();
    for (i, g) in a.groups.iter().enumerate() {
        strings.extend([format!("Group - ({})", i + 1), String::new()]);
        strings.extend(std::iter::repeat(String::new()).take(2 * g.len()));
    }
    put_entity(
        doc,
        "AECC_ASSEMBLY",
        common,
        |w| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04, a.word] {
                w.write_bit_long(v);
            }
            bits(w, "0010");
            w.write_byte(0);
            bits(w, &"0".repeat(120));
            point3(w, a.location);
            bits(w, ASSEMBLY_LOCATION_TAIL);
            w.write_bytes(&a.id);
            w.write_bit_long(0);
            w.write_bit_long(0);
            w.write_bit_long(a.groups.len() as i32);
            for g in &a.groups {
                w.write_bit_long(g.len() as i32);
                for n in g {
                    bits(w, NODE_HEAD);
                    w.write_bit_long(n.point as i32);
                    w.write_bit_long(0);
                    w.write_bit_long(0);
                }
            }
            w.write_bit_long(0);
            bits(w, ASSEMBLY_TAIL);
        },
        Body { refs, strings },
    )
}

fn main_bits(doc: &CadDocument, handle: Handle) -> Option<Vec<u8>> {
    match doc.get_entity(handle)? {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) => a.main_stream().map(|(d, s, e)| (s..e).map(|i| d[i / 8] >> (7 - i % 8) & 1).collect()),
            _ => None,
        },
        _ => None,
    }
}

/// An assembly this crate writes: what it holds, when writing it from
/// that gives back its record.
fn read_assembly(doc: &mut CadDocument, handle: Handle) -> Result<(EntityCommon, String, Assembly), DxfError> {
    let refused = || invalid("the assembly is not one this crate writes");
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else { return Err(invalid("assembly not found")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(refused()) };
    if a.dxf_name != "AECC_ASSEMBLY" {
        return Err(refused());
    }
    let common = x.common.clone();
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut b = Bits::new(data, start, end);
    let mut word = 0;
    for _ in 0..7 {
        word = b.bit_long().ok_or_else(refused)?;
    }
    b.skip(4 + 8 + 120).ok_or_else(refused)?;
    let mut p = [0.0; 3];
    for v in &mut p {
        *v = b.bit_double().ok_or_else(refused)?;
    }
    b.skip(ASSEMBLY_LOCATION_TAIL.len()).ok_or_else(refused)?;
    let mut id = [0u8; 16];
    for v in &mut id {
        *v = b.bits_value(8).ok_or_else(refused)?;
    }
    let refs = a.typed_handles();
    let name = a.decode().strings.get(2).cloned().ok_or_else(refused)?;
    (refs.len() >= 4 && refs.len() % 2 == 0).then_some(()).ok_or_else(refused)?;
    // Group block: BL 0, BL 0, BL groups, per group BL k and k nodes.
    let mut pairs = refs[3..refs.len() - 1].chunks(2);
    let mut groups = Vec::new();
    let mut node = |b: &mut Bits<'_>| -> Option<Node> {
        b.skip(NODE_HEAD.len())?;
        let point = u32::try_from(b.bit_long()?).ok()?;
        b.bit_long()?;
        b.bit_long()?;
        let pair = pairs.next()?;
        Some(Node { subassembly: pair[0].0, parent: pair[1].0, point })
    };
    (b.bit_long() == Some(0) && b.bit_long() == Some(0)).then_some(()).ok_or_else(refused)?;
    for _ in 0..b.bit_long().ok_or_else(refused)? {
        let k = b.bit_long().ok_or_else(refused)?;
        groups.push((0..k).map(|_| node(&mut b)).collect::<Option<Vec<_>>>().ok_or_else(refused)?);
    }
    let asm = Assembly { word, location: Vector3::new(p[0], p[1], p[2]), id, style: refs[2].0, code_set: refs[refs.len() - 1].0, groups };
    let original = doc.get_entity(handle).cloned();
    let before = main_bits(doc, handle);
    write_assembly(doc, common.clone(), &name, &asm)?;
    if main_bits(doc, handle) != before {
        if let (Some(o), Some(slot)) = (original, doc.get_entity_mut(handle)) {
            *slot = o;
        }
        return Err(refused());
    }
    Ok((common, name, asm))
}

pub(super) fn entity_common(doc: &mut CadDocument, layer: Option<&str>) -> Result<EntityCommon, DxfError> {
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    Ok(EntityCommon { handle: doc.allocate_handle(), owner_handle: doc.header.model_space_block_handle, layer: layer.into(), layer_handle: Some(layer_handle), ..EntityCommon::default() })
}

/// Adds an empty assembly named `name` at `location` on `layer` (layer
/// "0" when `None`), with the drawing's default assembly style and code
/// set style; a drawing without them gets the application's defaults.
pub fn add_assembly(doc: &mut CadDocument, name: &str, location: Vector3, layer: Option<&str>) -> Result<Handle, DxfError> {
    empty_assembly(doc, name, location, None, layer)
}

/// [`add_assembly`] in the assembly style `style`, one of the drawing's
/// assembly styles (see [`civil_style_named`]).
///
/// [`civil_style_named`]: super::civil_style_named
pub fn add_assembly_with_style(doc: &mut CadDocument, name: &str, location: Vector3, style: Handle, layer: Option<&str>) -> Result<Handle, DxfError> {
    let style = super::style_choice::chosen(doc, super::CivilStyleKind::Assembly, style)?;
    empty_assembly(doc, name, location, Some(style), layer)
}

fn empty_assembly(doc: &mut CadDocument, name: &str, location: Vector3, style: Option<u64>, layer: Option<&str>) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("an assembly needs a name"));
    }
    if !(location.x.is_finite() && location.y.is_finite() && location.z.is_finite()) {
        return Err(invalid("an assembly needs a finite location"));
    }
    ensure_assembly_styles(doc)?;
    let style = match style { Some(s) => s, None => default_style_of(doc, KEY_ASSEMBLY_STYLES).ok_or_else(|| invalid("drawing has no assembly styles"))? };
    let code_set = default_style_of(doc, KEY_CODE_SET_STYLES).ok_or_else(|| invalid("drawing has no code set styles"))?;
    let common = entity_common(doc, layer)?;
    let id = new_identifier(common.handle.value());
    write_assembly(doc, common, name, &Assembly { word: 0x4000_0353, location, id, style, code_set, groups: Vec::new() })
}

/// Name template id of an assembly's groups.
const GROUP_TEMPLATE: (i32, &str) = (0x0E80, "Group - (<[67112990(2449)]>)");

/// Adds the name template `(id, text)` to the name templates root (root
/// key 0x8C), writing the root when the drawing lacks it. A root lists its
/// nodes (`AECC_NAME_TEMPLATES_NODE`), one per kind of named object:
///
/// ```text
/// root: BL 0x8C, BL n, n x BL id, BL 0, BL 32, 3 bits 001
///       references: n x node (soft owner), soft 0; texts: ""
/// node: BL id, BL 0, BL 0, BL 32, 3 bits 001, BL 1, BL next counter,
///       BL 1, BL 1
///       references: soft 0; texts: "", the template
/// ```
///
/// A new node's counter is 2 (the first name is made with it).
pub(super) fn ensure_name_template(doc: &mut CadDocument, template: (i32, &str)) -> Result<(), DxfError> {
    ensure_name_template_from(doc, template, 2).map(|_| ())
}

/// The node of name template `id` and its next counter.
fn name_node(doc: &CadDocument, id: i32) -> Option<(Handle, i32)> {
    let head = root_node(doc, KEY_NAME_TEMPLATES)?;
    object(doc, head)?.typed_handles().iter().filter(|r| r.0 != 0).find_map(|r| {
        let (d, s, e) = object(doc, Handle::new(r.0)).and_then(fields_of)?;
        let mut b = Bits::new(d, s, e);
        (b.bit_long()? == id).then_some(())?;
        for want in [0, 0, 32] {
            (b.bit_long()? == want).then_some(())?;
        }
        (b.bits_value(3)? == 0b001 && b.bit_long()? == 1).then_some(())?;
        Some((Handle::new(r.0), b.bit_long()?))
    })
}

/// Takes `count` names of template `(id, text)` (adding the template with
/// counter 1 when the drawing lacks it): returns the first counter value
/// and writes the node with the counter after the last.
pub(super) fn take_names(doc: &mut CadDocument, template: (i32, &str), count: i32) -> Result<i32, DxfError> {
    ensure_name_template_from(doc, template, 1)?;
    let (node, next) = name_node(doc, template.0).ok_or_else(|| invalid("a name template node is not one this crate reads"))?;
    let owner = object(doc, node).map(|o| o.owner).ok_or_else(|| invalid("name template node not found"))?;
    write_name_node(doc, node, owner, template, next + count)?;
    Ok(next)
}

/// The surfaces' name template (`Surface<[Next Counter(CP)]>`).
pub const SURFACE_NAMES: (i32, &str) = (147, "Surface<[67112990(2449)]>");

/// The next counter of name template `id`, `None` when the drawing has
/// no node for it.
pub fn name_counter(doc: &CadDocument, id: i32) -> Option<i32> {
    name_node(doc, id).map(|n| n.1)
}

/// Sets the next counter of name template `(id, text)`, adding the
/// template when the drawing lacks it.
pub fn set_name_counter(doc: &mut CadDocument, template: (i32, &str), next: i32) -> Result<(), DxfError> {
    ensure_name_template_from(doc, template, next)?;
    let (node, _) = name_node(doc, template.0).ok_or_else(|| invalid("a name template node is not one this crate reads"))?;
    let o = object(doc, node).ok_or_else(|| invalid("name template node not found"))?;
    // The drawing's own template text stays.
    let text = o.decode().strings.get(1).cloned().unwrap_or_else(|| template.1.to_string());
    let owner = o.owner;
    write_name_node(doc, node, owner, (template.0, &text), next)
}

fn write_name_node(doc: &mut CadDocument, node: Handle, owner: Handle, template: (i32, &str), next: i32) -> Result<(), DxfError> {
    put_object(
        doc,
        "AECC_NAME_TEMPLATES_NODE",
        node,
        owner,
        Vec::new(),
        |w| {
            for v in [template.0, 0, 0, 32] {
                w.write_bit_long(v);
            }
            bits(w, "001");
            for v in [1, next, 1, 1] {
                w.write_bit_long(v);
            }
        },
        Body { refs: vec![soft_pointer(0)], strings: vec![String::new(), template.1.to_string()] },
    )
}

/// [`ensure_name_template`] with the counter `next` for a new node.
fn ensure_name_template_from(doc: &mut CadDocument, template: (i32, &str), next: i32) -> Result<(), DxfError> {
    let head = root_node(doc, KEY_NAME_TEMPLATES);
    let mut nodes: Vec<(i32, Handle)> = Vec::new();
    if let Some(head) = head {
        for r in object(doc, head).map(|o| o.typed_handles()).unwrap_or_default() {
            if r.0 == 0 {
                continue;
            }
            let id = object(doc, Handle::new(r.0)).and_then(fields_of).and_then(|(d, s, e)| Bits::new(d, s, e).bit_long()).ok_or_else(|| invalid("a name template node is not one this crate reads"))?;
            nodes.push((id, Handle::new(r.0)));
        }
        if nodes.iter().any(|n| n.0 == template.0) {
            return Ok(());
        }
    }
    let root = root(doc).ok_or_else(|| invalid("drawing has no civil root"))?;
    let head_handle = head.unwrap_or_else(|| doc.allocate_handle());
    let node = doc.allocate_handle();
    write_name_node(doc, node, head_handle, template, next)?;
    nodes.push((template.0, node));
    put_object(
        doc,
        "AECC_NAME_TEMPLATES_ROOT",
        head_handle,
        root,
        Vec::new(),
        |w| {
            w.write_bit_long(KEY_NAME_TEMPLATES);
            bl_byte(w, nodes.len() as u8);
            for n in &nodes {
                w.write_bit_long(n.0);
            }
            bits(w, "100100100000001");
        },
        Body { refs: nodes.iter().map(|n| soft_owner(n.1.value())).chain([soft_pointer(0)]).collect(), strings: vec![String::new()] },
    )?;
    if head.is_none() {
        set_root_entry(doc, KEY_NAME_TEMPLATES, head_handle)?;
    }
    Ok(())
}

/// Where a package subassembly's package lies, as the host stores it:
/// `library` the library list (a JSON array of paths, a leading folder
/// typically written as an environment variable), `path` the package's
/// resolved path. Both are stored as given.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PktSource {
    pub library: String,
    pub path: String,
}

/// The class keys of a package subassembly (type 4, no value): the four
/// W-K01 to W-K05 carry; a stock subassembly (SA1) lacks 0x0404D01D.
const SUBASSEMBLY_KEYS: [i32; 4] = [0x0404_D01E, 0x0404_D020, 0x0404_D01D, 0x0404_D01F];
/// The run between the record's scale and its point list (the same in
/// W-K01 to W-K05 and in the stock SA1).
const SUBASSEMBLY_HEAD_TAIL: (usize, &str) = (62, "085415000002f810");
/// The run after the parameter set, to the end of the body (the same in
/// W-K01 to W-K05 and in the stock SA1).
const SUBASSEMBLY_TAIL: (usize, &str) = (341, "aaaaaaaa0000012023fffffffea40c0000000000000000000000000000000000000000000012206a45f020");
/// Parameter item types: integer, double.
const ITEM_INTEGER: i32 = 0x1012;
const ITEM_DOUBLE: i32 = 0x1013;

/// MD5 (RFC 1321) of `data`: the host names a package subassembly's
/// script by the MD5 of its package file.
fn md5(data: &[u8]) -> [u8; 16] {
    const S: [u32; 64] = [7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 7, 12, 17, 22, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 5, 9, 14, 20, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 4, 11, 16, 23, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21, 6, 10, 15, 21];
    let k: Vec<u32> = (0..64).map(|i| ((i as f64 + 1.0).sin().abs() * 4_294_967_296.0) as u32).collect();
    let mut h = [0x6745_2301u32, 0xEFCD_AB89, 0x98BA_DCFE, 0x1032_5476];
    let mut msg = data.to_vec();
    msg.push(0x80);
    while msg.len() % 64 != 56 {
        msg.push(0);
    }
    msg.extend_from_slice(&((data.len() as u64).wrapping_mul(8)).to_le_bytes());
    for chunk in msg.chunks(64) {
        let m: Vec<u32> = chunk.chunks(4).map(|c| u32::from_le_bytes([c[0], c[1], c[2], c[3]])).collect();
        let [mut a, mut b, mut c, mut d] = h;
        for i in 0..64 {
            let (f, g) = match i / 16 {
                0 => ((b & c) | (!b & d), i),
                1 => ((d & b) | (!d & c), (5 * i + 1) % 16),
                2 => (b ^ c ^ d, (3 * i + 5) % 16),
                _ => (c ^ (b | !d), (7 * i) % 16),
            };
            let t = d;
            d = c;
            c = b;
            b = b.wrapping_add(a.wrapping_add(f).wrapping_add(k[i]).wrapping_add(m[g]).rotate_left(S[i]));
            a = t;
        }
        for (x, y) in h.iter_mut().zip([a, b, c, d]) {
            *x = x.wrapping_add(y);
        }
    }
    let mut out = [0u8; 16];
    for (i, v) in h.iter().enumerate() {
        out[i * 4..i * 4 + 4].copy_from_slice(&v.to_le_bytes());
    }
    out
}

/// One parameter of a subassembly record: its item type, the type's
/// field, value, choices, declaration index and texts.
struct Item {
    name: String,
    display: String,
    kind: i32,
    field: i32,
    integer: i32,
    double: f64,
    choices: Vec<(String, String, i32)>,
    index: i32,
}

/// The input parameters of `pkg` as the record lists them: integers, then
/// doubles, each by name; indices count the inputs in declaration order
/// (targets and a Side of None left out).
fn items(pkg: &PktPackage, side: PktSide, values: &[(String, PktValue)]) -> Result<Vec<Item>, DxfError> {
    let mut out = Vec::new();
    let inputs = pkg.parameters.iter().filter(|p| p.direction == PktDirection::In && !p.is_target());
    for (index, p) in inputs.enumerate() {
        let given = values.iter().find(|v| v.0.eq_ignore_ascii_case(&p.name)).map(|v| &v.1);
        let display = p.display_name().to_string();
        let item = |kind, field, integer, double, choices| Item { name: p.name.clone(), display: display.clone(), kind, field, integer, double, choices, index: index as i32 };
        match p.type_name.as_str() {
            "asw:EnumType" => {
                let d = p.default.as_deref().and_then(enum_default).ok_or_else(|| invalid("a package enumeration without its default"))?;
                if p.name == "Side" && d.0 == -1 {
                    continue;
                }
                let group = d.2.ok_or_else(|| invalid("a package enumeration without its group"))?;
                let choices: Vec<(String, String, i32)> = if group == "Side" {
                    vec![("Left".into(), "Left".into(), 1), ("Right".into(), "Right".into(), 0)]
                } else {
                    pkg.enum_groups.iter().find(|g| g.name == group).ok_or_else(|| invalid("a package enumeration names no group"))?.items.clone()
                };
                let key = if p.name == "Side" {
                    if side == PktSide::Left {
                        1
                    } else {
                        0
                    }
                } else {
                    match given {
                        Some(PktValue::Integer(k)) => *k,
                        None => d.0,
                        _ => return Err(invalid("an enumeration takes an integer key")),
                    }
                };
                if !choices.iter().any(|c| c.2 == key) {
                    return Err(invalid("the key is not one of the enumeration's"));
                }
                out.push(item(ITEM_INTEGER, 0, key, 0.0, choices));
            }
            t @ ("x:Double" | "asw:Grade" | "asw:Slope") => {
                let field = match t {
                    "asw:Grade" => 9,
                    "asw:Slope" => 10,
                    _ => 16,
                };
                let v = match given {
                    Some(PktValue::Double(x)) => *x,
                    None => number_default(p.default.as_deref().unwrap_or("")).parse().map_err(|_not_a_number| invalid("a package number without its default"))?,
                    _ => return Err(invalid("a number parameter takes a double")),
                };
                out.push(item(ITEM_DOUBLE, field, 0, v, Vec::new()));
            }
            _ => return Err(invalid("a package parameter type the record writer does not know")),
        }
    }
    // ponytail: names compared by bytes; the samples' names sort alike
    // case-blind; check a mixed-case pair against the host if one appears.
    out.sort_by(|a, b| a.kind.cmp(&b.kind).then(a.name.cmp(&b.name)));
    Ok(out)
}

/// The record of a package subassembly (`AECC_SUBASSEMBLY`, an entity in
/// model space):
///
/// ```text
/// BL 80, 0, 80, 80, 0, BL 0x10025F04, 010101, RC 4 keys (0x0404D01E,
/// 0x0404D020, 0x0404D01D, 0x0404D01F), BL 0 (one-byte form), 121 zero bits,
/// 3BD origin, 9 BD rotation (identity), BD 1, 62 bits,
/// BL n points, n x {BL code count, B 1, B 0, BL 0, BD offset, BD elevation},
/// BL n links, n x {BL code count, B 1, B 0, BL n, n x RL point},
/// BL n shapes, n x {BL code count, B 1, B 0, BL n, n x RL link, BL 0},
/// parameter set: BL 0, BL 0, 011010, BL n integers {BL 0x1012, BL 0,
///   BL value, B 0, B 1, BL n, n x BL choice key, BL index}, BL n doubles
///   {BL 0x1013, BL 16 | 9 grade | 10 slope, BD value, B 0, B 0, BL
///   index}, BL 0 texts,
/// 341 bits
/// references: soft 0, hard owner 0, the assembly (soft), subassembly
///   style (hard), the subassembly (soft), code set style (hard)
/// texts: "AeccImpSubassembly", "", "", library list, "{"docs_permanent_id":
///   ""}", version, the package file's MD5 (upper-case hex), name, "",
///   path, "Subassembly.<package name>", 5 x "", the point, link and
///   shape codes, per parameter {name, display name, "", ""} and its
///   choices {name, display name}, ""
/// ```
fn subassembly_record(w: &mut DwgMergedWriter, origin: Vector3, layout: &PktLayout, items: &[Item]) {
    for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
        w.write_bit_long(v);
    }
    bits(w, "010101");
    w.write_byte(SUBASSEMBLY_KEYS.len() as u8);
    for k in SUBASSEMBLY_KEYS {
        w.write_bit_long(k);
    }
    // the closing BL 0 in its one-byte form, as the host writes it
    bits(w, "0100000000");
    bits(w, &"0".repeat(121));
    point3(w, origin);
    for v in [1.0, 0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 1.0] {
        w.write_bit_double(v);
    }
    run(w, SUBASSEMBLY_HEAD_TAIL.0, SUBASSEMBLY_HEAD_TAIL.1);
    let head = |w: &mut DwgMergedWriter, codes: usize| {
        w.write_bit_long(codes as i32);
        w.write_bit(true);
        w.write_bit(false);
    };
    w.write_bit_long(layout.points.len() as i32);
    for p in &layout.points {
        head(w, p.codes.len());
        w.write_bit_long(0);
        w.write_bit_double(p.offset);
        w.write_bit_double(p.elevation);
    }
    w.write_bit_long(layout.links.len() as i32);
    for l in &layout.links {
        head(w, l.codes.len());
        w.write_bit_long(l.points.len() as i32);
        for i in &l.points {
            w.write_raw_long(*i as i32);
        }
    }
    w.write_bit_long(layout.shapes.len() as i32);
    for s in &layout.shapes {
        head(w, s.codes.len());
        w.write_bit_long(s.links.len() as i32);
        for i in &s.links {
            w.write_raw_long(*i as i32);
        }
        w.write_bit_long(0);
    }
    w.write_bit_long(0);
    w.write_bit_long(0);
    bits(w, "011010");
    for kind in [ITEM_INTEGER, ITEM_DOUBLE] {
        let these: Vec<&Item> = items.iter().filter(|i| i.kind == kind).collect();
        w.write_bit_long(these.len() as i32);
        for i in these {
            w.write_bit_long(i.kind);
            w.write_bit_long(i.field);
            if kind == ITEM_INTEGER {
                w.write_bit_long(i.integer);
            } else {
                w.write_bit_double(i.double);
            }
            w.write_bit(false);
            w.write_bit(!i.choices.is_empty());
            if !i.choices.is_empty() {
                w.write_bit_long(i.choices.len() as i32);
                for c in &i.choices {
                    w.write_bit_long(c.2);
                }
            }
            w.write_bit_long(i.index);
        }
    }
    w.write_bit_long(0);
    run(w, SUBASSEMBLY_TAIL.0, SUBASSEMBLY_TAIL.1);
}

/// One point of a subassembly record's shape, as the record stores it: its
/// code count, the two header bits, the code index (or, at a dynamic
/// script's origin point, a raw word in the index's place) and the
/// offset/elevation its last generated layout gave it.
struct CellsPoint {
    codes: usize,
    first: bool,
    second: bool,
    index: i32,
    word: Option<i32>,
    offset: f64,
    elevation: f64,
}

/// One link of the shape: header as a point's, then the point indices it
/// runs through.
struct CellsLink {
    codes: usize,
    first: bool,
    second: bool,
    points: Vec<u32>,
}

/// One shape area: header, the link indices bounding it and the long that
/// closes it (0 in every record this crate writes).
struct CellsArea {
    codes: usize,
    first: bool,
    second: bool,
    links: Vec<u32>,
    close: i32,
}

/// One parameter of the record's set, as stored: the raw type word (flag
/// bits included), the field after it, the value, the flag bit, the choice
/// keys, the declaration index, the parameter's name and where a string
/// value's text sits in the record's texts.
struct CellsItem {
    type_word: i32,
    kind: i32,
    value: crate::classes::aec::civil::ParameterValue,
    flag: bool,
    choices: Vec<i32>,
    index: i32,
    name: String,
    value_text: Option<usize>,
}

/// Item types of the record's set (the type's flag bits above the low
/// 16 bits are carried in the type word).
const CELLS_INTEGER: i32 = 0x1002;
const CELLS_DOUBLE: i32 = 0x1003;
const CELLS_STRING: i32 = 0x1004;
/// The type bits that are not flags.
const CELLS_TYPE: i32 = 0xFFCF;
/// An item count the record's set can carry.
const CELLS_MAX_ITEMS: i32 = 10_000;

/// A subassembly record read for a cell update: everything it holds, so
/// the writer can write it again with edits — bit for bit when there are
/// none. The header (class keys, origin, scale frame, the runs around
/// them) and the tail (the run after the parameter set) are carried as the
/// record's own bits; the shape, the parameter set, the references and the
/// texts are carried field by field.
struct SubassemblyCells {
    common: EntityCommon,
    header: String,
    points: Vec<CellsPoint>,
    links: Vec<CellsLink>,
    areas: Vec<CellsArea>,
    items: Vec<CellsItem>,
    tail: String,
    refs: Vec<Ref>,
    strings: Vec<String>,
    /// Where the subassembly's name sits in the texts: three before the
    /// script name (a package's version and MD5, a stock script's MD5 or
    /// nothing sit between them).
    name_slot: usize,
    /// Where the point, link and shape codes sit in the texts.
    codes_at: usize,
    code_slots: usize,
    /// Where the 3BD origin starts in `header`.
    origin_at: usize,
}

/// `BL n, n x RL point index`, every index below `limit` (the shape
/// readers' index list).
fn cells_indices(b: &mut Bits<'_>, limit: usize) -> Option<Vec<u32>> {
    let n = b.bit_long()?;
    (1..=64).contains(&n).then_some(())?;
    let mut out = Vec::with_capacity(n as usize);
    for _ in 0..n {
        let index = u32::try_from(b.raw_long()?).ok()?;
        ((index as usize) < limit).then_some(())?;
        out.push(index);
    }
    Some(out)
}

/// Reads `handle`'s subassembly record for a cell update and qualifies it
/// by writing it again unchanged: the rewrite must give back the record's
/// own bits (so nothing the application stores is lost). Refused by name:
/// not a subassembly, a body whose link/area list is a dynamic script's
/// combined one (not rewritten), references that are not a subassembly's
/// six, and one that does not re-encode bit for bit.
fn read_cells(doc: &mut CadDocument, handle: Handle) -> Result<SubassemblyCells, DxfError> {
    let refused = || invalid("the subassembly is not one this crate writes");
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid("subassembly not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(refused());
    };
    if a.dxf_name != "AECC_SUBASSEMBLY" {
        return Err(refused());
    }
    let common = x.common.clone();
    let strings = a.decode().strings;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    // The header through the frame's last run: everything before the point
    // list is the record's own (class keys, origin, scale frame, the runs
    // around them) and no cell edit lives there.
    let list_at = super::super::subassembly::shape_at(data, start, end).ok_or_else(refused)?;
    let bit_run = |from: usize, to: usize| -> String {
        (from..to)
            .map(|i| char::from(b'0' + (data[i / 8] >> (7 - i % 8) & 1)))
            .collect()
    };
    let header = bit_run(start, list_at);
    let origin_at = super::super::subassembly::origin_at(data, start, end).ok_or_else(refused)? - start;
    let mut b = Bits::new(data, list_at, end);
    let count = |b: &mut Bits<'_>| -> Option<usize> {
        let n = b.bit_long()?;
        (0..=100_000).contains(&n).then_some(n as usize)
    };
    let flags = |b: &mut Bits<'_>| -> Option<(usize, bool, bool)> {
        let at = b.pos;
        let codes = b.bit_long()?;
        let first = b.bit()?;
        let second = b.bit()?;
        (0..64)
            .contains(&codes)
            .then_some((codes as usize, first, second))
            .or_else(|| {
                b.pos = at;
                None
            })
    };
    let point_count = count(&mut b).ok_or_else(refused)?;
    let mut points = Vec::with_capacity(point_count.min(1024));
    for p in 0..point_count {
        let (codes, first, second) = flags(&mut b).ok_or_else(refused)?;
        // A dynamic script's origin point carries a raw word where the code
        // index would be; carried verbatim.
        let (index, word) = if p == 0 && !first && !second {
            (0, Some(b.bit_long().ok_or_else(refused)?))
        } else {
            (b.bit_long().ok_or_else(refused)?, None)
        };
        let offset = b.bit_double().ok_or_else(refused)?;
        let elevation = b.bit_double().ok_or_else(refused)?;
        (offset.abs() < 1e4 && elevation.abs() < 1e4)
            .then_some(())
            .ok_or_else(refused)?;
        points.push(CellsPoint {
            codes,
            first,
            second,
            index,
            word,
            offset,
            elevation,
        });
    }
    // The link and area lists as the standard form keeps them. A walk that
    // does not read is a dynamic script's combined link/area list when the
    // crate's own shape reader still reads the record as a shape (it falls
    // back to the mixed list); that form is refused by name, anything else
    // is not this crate's form.
    let lists = (|| {
        let link_count = count(&mut b)?;
        let mut links = Vec::with_capacity(link_count.min(1024));
        for _ in 0..link_count {
            let (codes, first, second) = flags(&mut b)?;
            let pts = cells_indices(&mut b, point_count)?;
            links.push(CellsLink {
                codes,
                first,
                second,
                points: pts,
            });
        }
        let area_count = count(&mut b)?;
        let mut areas = Vec::with_capacity(area_count.min(1024));
        for _ in 0..area_count {
            let (codes, first, second) = flags(&mut b)?;
            let idx = cells_indices(&mut b, link_count)?;
            let close = b.bit_long()?;
            areas.push(CellsArea {
                codes,
                first,
                second,
                links: idx,
                close,
            });
        }
        Some((links, areas))
    })()
    .ok_or_else(|| {
        if super::super::subassembly::find(data, start, end, &strings).is_some() {
            invalid("a dynamic script's combined link/area list is not rewritten")
        } else {
            refused()
        }
    })?;
    let (links, areas) = lists;
    // The parameter set, field by field, texts from the record's own in
    // order: name, display name, description, an empty text, an integer's
    // choices (name, display name each), a string's value text. Its texts
    // start after the shape's codes.
    let mut cursor = points.iter().map(|c| c.codes).sum::<usize>()
        + links.iter().map(|c| c.codes).sum::<usize>()
        + areas.iter().map(|c| c.codes).sum::<usize>();
    let codes_at = super::super::subassembly::codes_at(data, start, end, &strings).ok_or_else(refused)?;
    cursor += codes_at;
    for _ in 0..2 {
        (b.bit_long().ok_or_else(refused)? == 0)
            .then_some(())
            .ok_or_else(refused)?;
    }
    (b.bits_value(6).ok_or_else(refused)? == 0b01_1010)
        .then_some(())
        .ok_or_else(refused)?;
    let mut items = Vec::new();
    for kind in [CELLS_INTEGER, CELLS_DOUBLE, CELLS_STRING] {
        let n = b.bit_long().ok_or_else(refused)?;
        (0..=CELLS_MAX_ITEMS)
            .contains(&n)
            .then_some(())
            .ok_or_else(refused)?;
        for _ in 0..n {
            let type_word = b.bit_long().ok_or_else(refused)?;
            (type_word & CELLS_TYPE == kind)
                .then_some(())
                .ok_or_else(refused)?;
            let field = b.bit_long().ok_or_else(refused)?;
            let value = match kind {
                CELLS_INTEGER => crate::classes::aec::civil::ParameterValue::Integer(
                    b.bit_long().ok_or_else(refused)?,
                ),
                CELLS_DOUBLE => crate::classes::aec::civil::ParameterValue::Double(
                    b.bit_double().ok_or_else(refused)?,
                ),
                _ => crate::classes::aec::civil::ParameterValue::Text(String::new()),
            };
            let flag = b.bit().ok_or_else(refused)?;
            let mut choices = Vec::new();
            if b.bit().ok_or_else(refused)? {
                let n = b.bit_long().ok_or_else(refused)?;
                (0..=CELLS_MAX_ITEMS)
                    .contains(&n)
                    .then_some(())
                    .ok_or_else(refused)?;
                for _ in 0..n {
                    choices.push(b.bit_long().ok_or_else(refused)?);
                }
            }
            let index = b.bit_long().ok_or_else(refused)?;
            let name = strings.get(cursor).ok_or_else(refused)?.clone();
            let value_text = (kind == CELLS_STRING).then(|| cursor + 4 + 2 * choices.len());
            cursor += 4 + 2 * choices.len() + usize::from(kind == CELLS_STRING);
            items.push(CellsItem {
                type_word,
                kind: field,
                value,
                flag,
                choices,
                index,
                name,
                value_text,
            });
        }
    }
    let tail = bit_run(b.pos, end);
    // The record's own references, read back into the writer's forms: a
    // subassembly's six (soft 0, hard owner 0, the assembly, the style,
    // itself, the code set).
    let typed = a.typed_handles();
    if typed.len() != 6
        || typed[0] != (0, 4)
        || typed[1] != (0, 3)
        || typed[4].0 != handle.value()
        || typed[2].1 != 4
        || typed[3].1 != 5
        || typed[5].1 != 5
    {
        return Err(refused());
    }
    let refs = vec![
        soft_pointer(0),
        Ref(DwgReferenceType::HardOwnership, 0),
        soft_pointer(typed[2].0),
        hard_pointer(typed[3].0),
        soft_pointer(typed[4].0),
        hard_pointer(typed[5].0),
    ];
    // The name sits three texts before the script name (a package's
    // version and MD5, a stock script's MD5 or nothing between them); the
    // codes six after the script name (the readers' own rule).
    let name_slot = codes_at.checked_sub(9).ok_or_else(refused)?;
    let code_slots = points.iter().map(|c| c.codes).sum::<usize>()
        + links.iter().map(|c| c.codes).sum::<usize>()
        + areas.iter().map(|c| c.codes).sum::<usize>();
    let cells = SubassemblyCells {
        common,
        header,
        points,
        links,
        areas,
        items,
        tail,
        refs,
        strings,
        name_slot,
        codes_at,
        code_slots,
        origin_at,
    };
    // Qualify: writing the record again unchanged must give back its own
    // bits (the byte check, not a form guess).
    let original = doc.get_entity(handle).cloned();
    let before = main_bits(doc, handle);
    cells_write(doc, &cells)?;
    if main_bits(doc, handle) != before {
        if let (Some(o), Some(slot)) = (original, doc.get_entity_mut(handle)) {
            *slot = o;
        }
        return Err(invalid("the subassembly does not re-encode bit for bit"));
    }
    Ok(cells)
}

/// Writes `cells`' record again (edits applied to its fields before the
/// call): the same form the record was read from.
fn cells_write(doc: &mut CadDocument, cells: &SubassemblyCells) -> Result<(), DxfError> {
    let bit_run = |w: &mut DwgMergedWriter, s: &str| {
        for c in s.chars() {
            w.write_bit(c == '1');
        }
    };
    put_entity(
        doc,
        "AECC_SUBASSEMBLY",
        cells.common.clone(),
        |w| {
            bit_run(w, &cells.header);
            w.write_bit_long(cells.points.len() as i32);
            for p in &cells.points {
                w.write_bit_long(p.codes as i32);
                w.write_bit(p.first);
                w.write_bit(p.second);
                match p.word {
                    Some(word) => w.write_bit_long(word),
                    None => w.write_bit_long(p.index),
                }
                w.write_bit_double(p.offset);
                w.write_bit_double(p.elevation);
            }
            w.write_bit_long(cells.links.len() as i32);
            for l in &cells.links {
                w.write_bit_long(l.codes as i32);
                w.write_bit(l.first);
                w.write_bit(l.second);
                w.write_bit_long(l.points.len() as i32);
                for i in &l.points {
                    w.write_raw_long(*i as i32);
                }
            }
            w.write_bit_long(cells.areas.len() as i32);
            for a in &cells.areas {
                w.write_bit_long(a.codes as i32);
                w.write_bit(a.first);
                w.write_bit(a.second);
                w.write_bit_long(a.links.len() as i32);
                for i in &a.links {
                    w.write_raw_long(*i as i32);
                }
                w.write_bit_long(a.close);
            }
            w.write_bit_long(0);
            w.write_bit_long(0);
            bits(w, "011010");
            for kind in [CELLS_INTEGER, CELLS_DOUBLE, CELLS_STRING] {
                let these: Vec<&CellsItem> = cells
                    .items
                    .iter()
                    .filter(|i| i.type_word & CELLS_TYPE == kind)
                    .collect();
                w.write_bit_long(these.len() as i32);
                for i in these {
                    w.write_bit_long(i.type_word);
                    w.write_bit_long(i.kind);
                    match &i.value {
                        crate::classes::aec::civil::ParameterValue::Integer(v) => w.write_bit_long(*v),
                        crate::classes::aec::civil::ParameterValue::Double(v) => w.write_bit_double(*v),
                        crate::classes::aec::civil::ParameterValue::Text(_) => {}
                    }
                    w.write_bit(i.flag);
                    w.write_bit(!i.choices.is_empty());
                    if !i.choices.is_empty() {
                        w.write_bit_long(i.choices.len() as i32);
                        for c in &i.choices {
                            w.write_bit_long(*c);
                        }
                    }
                    w.write_bit_long(i.index);
                }
            }
            bit_run(w, &cells.tail);
        },
        Body {
            refs: cells.refs.clone(),
            strings: cells.strings.clone(),
        },
    )
    .map(|_| ())
}

/// The editable cells of an existing subassembly: its name, its parameter
/// values and its point/link/shape code names.
#[derive(Default)]
pub struct SubassemblyUpdate {
    /// The subassembly's new name.
    pub name: Option<String>,
    /// Parameter values by name (matching is case-insensitive, the create
    /// writers'): an integer value must be one of the parameter's choice
    /// keys when it has choices, a double must be finite, a text replaces
    /// a string parameter's value.
    pub parameters: Vec<(String, crate::classes::aec::civil::ParameterValue)>,
    /// Code renames: every point, link or shape code named `0` becomes
    /// `1`. The shape's code counts do not change.
    pub codes: Vec<(String, String)>,
}

/// `v` as a BD in bits (`10` 0.0, `01` 1.0, else `00` and the double).
fn bit_double_bits(v: f64) -> String {
    if v == 0.0 && v.is_sign_positive() {
        return "10".into();
    }
    if v == 1.0 {
        return "01".into();
    }
    let mut s = String::from("00");
    for byte in v.to_le_bytes() {
        s.extend((0..8).rev().map(|k| if byte >> k & 1 == 1 { '1' } else { '0' }));
    }
    s
}

/// The BD starting at bit `at` of a bit run (`b'0'`/`b'1'` per bit) and
/// its width in bits.
fn header_bit_double(bits: &[u8], at: usize) -> Option<(f64, usize)> {
    match bits.get(at..at + 2)? {
        b"10" => Some((0.0, 2)),
        b"01" => Some((1.0, 2)),
        b"00" => {
            let raw = bits.get(at + 2..at + 66)?;
            let mut bytes = [0u8; 8];
            for (byte, chunk) in bytes.iter_mut().zip(raw.chunks(8)) {
                *byte = chunk.iter().fold(0, |v, b| v << 1 | u8::from(*b == b'1'));
            }
            Some((f64::from_le_bytes(bytes), 66))
        }
        _ => None,
    }
}

/// Copies `assembly`, with its subassemblies, their sides, hook-ups and
/// parameter values, as a new assembly named `name` at `location`; returns
/// the new assembly. This is the application's own copy of an assembly
/// (its `COPY`, captured on Civil 3D 2026): every record is the source's,
/// with new handles and the references between them (the assembly's
/// subassembly and parent pairs, each subassembly's assembly and itself)
/// pointing at the copies; the subassemblies keep their names, the
/// assembly its identifier and header word, and both their styles, layer
/// and code set. A copy at another location moves the assembly's location
/// and every subassembly's origin by the same distance and carries no
/// stored graphics (the application draws it anew); one at the source's
/// location keeps them. [`set_subassembly_cells`] can then give each copy
/// its own values.
///
/// Refused, with nothing written: an empty name or one another assembly
/// has, a location that is not finite, and an assembly or subassembly
/// this crate does not write back bit for bit.
pub fn copy_assembly(doc: &mut CadDocument, assembly: Handle, name: &str, location: Vector3) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("an assembly needs a name"));
    }
    if !(location.x.is_finite() && location.y.is_finite() && location.z.is_finite()) {
        return Err(invalid("an assembly needs a finite location"));
    }
    let taken = doc.entities().any(|e| match e {
        EntityType::Extended(x) => match &x.data {
            ExtendedEntityData::Civil(a) => a.dxf_name == "AECC_ASSEMBLY" && a.decode().strings.get(2).is_some_and(|n| n.eq_ignore_ascii_case(name)),
            _ => false,
        },
        _ => false,
    });
    if taken {
        return Err(invalid("an assembly of that name exists"));
    }
    let (common, _, source) = read_assembly(doc, assembly)?;
    let delta = location - source.location;
    let moved = delta != Vector3::ZERO;
    // Every subassembly is read (and qualified) before anything is written.
    let mut subs = Vec::new();
    for n in source.groups.iter().flatten() {
        subs.push(read_cells(doc, Handle::new(n.subassembly))?);
    }
    let mut new_common = common;
    new_common.handle = doc.allocate_handle();
    new_common.xdictionary_handle = None;
    new_common.reactors.clear();
    if moved {
        new_common.graphic_data = None;
    }
    let new_assembly = new_common.handle.value();
    let mut map: Vec<(u64, u64)> = Vec::new();
    for cells in &mut subs {
        let old = cells.common.handle.value();
        let new = doc.allocate_handle();
        map.push((old, new.value()));
        cells.common.handle = new;
        cells.common.xdictionary_handle = None;
        cells.common.reactors.clear();
        cells.refs[2] = soft_pointer(new_assembly);
        cells.refs[4] = soft_pointer(new.value());
        if moved {
            cells.common.graphic_data = None;
            let at = cells.origin_at;
            let mut pos = at;
            let mut origin = Vec::new();
            for _ in 0..3 {
                let (v, w) = header_bit_double(cells.header.as_bytes(), pos).ok_or_else(|| invalid("the subassembly's origin cannot be read"))?;
                origin.push(v);
                pos += w;
            }
            let moved_origin = [origin[0] + delta.x, origin[1] + delta.y, origin[2] + delta.z];
            let encoded: String = moved_origin.iter().map(|v| bit_double_bits(*v)).collect();
            cells.header.replace_range(at..pos, &encoded);
        }
    }
    let remap = |h: u64| map.iter().find(|(o, _)| *o == h).map_or(h, |(_, n)| *n);
    let groups = source
        .groups
        .iter()
        .map(|g| g.iter().map(|n| Node { subassembly: remap(n.subassembly), parent: if n.parent == 0 { 0 } else { remap(n.parent) }, point: n.point }).collect())
        .collect();
    for cells in &subs {
        cells_write(doc, cells)?;
    }
    write_assembly(doc, new_common, name, &Assembly { location, groups, ..source })
}

/// Edits the cells of an EXISTING subassembly the way the application's
/// properties grid does: the name, parameter values and code names are
/// written in the record's own form, everything else (handle, layer,
/// style, references, source texts, identifier, the shape its last
/// generation left) is kept. The record must be one this crate writes —
/// it qualifies by re-encoding bit for bit before the edit (see
/// [`read_cells`]); a dynamic script's combined link/area list is not
/// rewritten.
///
/// A parameter edit changes the value the record stores; the stored shape
/// is the one the subassembly's last generation left and is not re-laid
/// (the application re-lays it at its next rebuild, a form a captured edit
/// proves — until then this writer keeps the record's own shape). A name
/// edit writes the name in its slot (three texts before the script name)
/// and, when the record's third text holds the old name (the application's
/// renamed records keep it there too), that text as well.
pub fn set_subassembly_cells(
    doc: &mut CadDocument,
    subassembly: Handle,
    update: &SubassemblyUpdate,
) -> Result<(), DxfError> {
    let mut cells = read_cells(doc, subassembly)?;
    if update.name.is_none() && update.parameters.is_empty() && update.codes.is_empty() {
        return Ok(());
    }
    if let Some(name) = &update.name {
        if name.is_empty() {
            return Err(invalid("a subassembly needs a name"));
        }
        let old = cells
            .strings
            .get(cells.name_slot)
            .ok_or_else(|| invalid("the subassembly's name cannot be read"))?
            .clone();
        cells.strings[cells.name_slot] = name.clone();
        if cells.strings.get(2).map(|s| s == &old).unwrap_or(false) {
            cells.strings[2] = name.clone();
        }
    }
    // Code renames: applied in order over the codes region; a rename must
    // not take a code's name that stays (a merge) or chain through another
    // rename's target.
    if !update.codes.is_empty() {
        let sources: Vec<&str> = update.codes.iter().map(|(o, _)| o.as_str()).collect();
        if sources.iter().any(|o| o.is_empty()) {
            return Err(invalid("a code rename needs the code's name"));
        }
        if update.codes.iter().any(|(_, n)| n.is_empty()) {
            return Err(invalid("a code rename needs the new name"));
        }
        let mut renamed: Vec<String> =
            cells.strings[cells.codes_at..cells.codes_at + cells.code_slots].to_vec();
        for (old, new) in &update.codes {
            if !renamed.iter().any(|s| s == old) {
                return Err(invalid("the code is not one of the subassembly's"));
            }
            if renamed.iter().any(|s| s == new) && !sources.contains(&new.as_str()) {
                return Err(invalid(
                    "a code rename must not take an existing code's name",
                ));
            }
            for s in renamed.iter_mut() {
                if s == old {
                    *s = new.clone();
                }
            }
        }
        cells.strings[cells.codes_at..cells.codes_at + cells.code_slots].clone_from_slice(&renamed);
    }
    let mut seen: Vec<String> = Vec::new();
    for (name, value) in &update.parameters {
        let key = name.to_ascii_lowercase();
        if seen.contains(&key) {
            return Err(invalid("one update per parameter"));
        }
        seen.push(key);
        let item = cells
            .items
            .iter_mut()
            .find(|i| i.name.eq_ignore_ascii_case(name))
            .ok_or_else(|| invalid("the parameter is not one of the subassembly's"))?;
        match (&item.value, value) {
            (
                crate::classes::aec::civil::ParameterValue::Integer(_),
                crate::classes::aec::civil::ParameterValue::Integer(v),
            ) => {
                if !item.choices.is_empty() && !item.choices.contains(v) {
                    return Err(invalid("the key is not one of the parameter's choices"));
                }
                item.value = crate::classes::aec::civil::ParameterValue::Integer(*v);
            }
            (
                crate::classes::aec::civil::ParameterValue::Double(_),
                crate::classes::aec::civil::ParameterValue::Double(v),
            ) => {
                if !v.is_finite() {
                    return Err(invalid("a parameter value needs a finite number"));
                }
                item.value = crate::classes::aec::civil::ParameterValue::Double(*v);
            }
            (
                crate::classes::aec::civil::ParameterValue::Text(_),
                crate::classes::aec::civil::ParameterValue::Text(v),
            ) => {
                let slot = item
                    .value_text
                    .ok_or_else(|| invalid("the parameter's value text cannot be read"))?;
                cells.strings[slot] = v.clone();
            }
            _ => return Err(invalid("the value's type is not the parameter's")),
        }
    }
    cells_write(doc, &cells).map(|_| ())
}

/// Adds a subassembly built from the package `pkt` to `assembly`, as a
/// group of its own attached at the assembly's location, on `layer`
/// (layer "0" when `None`). Its geometry is the package's layout on
/// `side` with `values` (see `pkt::layout`); `source` says where the
/// package lies, which must hold the bytes `pkt::write_pkt` writes for
/// `pkt` (the record keeps their MD5). The subassembly takes the drawing's
/// default subassembly style (written when the drawing has none) and the
/// assembly's code set style. The assembly must be one this crate writes.
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_pkt_subassembly(doc: &mut CadDocument, assembly: Handle, name: &str, source: &PktSource, pkt: &PktPackage, side: PktSide, values: &[(String, PktValue)], layer: Option<&str>) -> Result<Handle, DxfError> {
    place_subassembly(doc, assembly, None, name, source, pkt, side, values, layer)
}

/// Adds a package subassembly attached to `point` (an index into the
/// parent's layout points) of the subassembly `parent` of the same
/// assembly; it joins the parent's group, after its last member, and the
/// host places its layout (on `side`) at that point. Otherwise as
/// [`add_pkt_subassembly`].
#[expect(clippy::too_many_arguments, reason = "public API: grouping the arguments into a struct would break callers")]
pub fn add_pkt_subassembly_on(doc: &mut CadDocument, parent: Handle, point: usize, name: &str, source: &PktSource, pkt: &PktPackage, side: PktSide, values: &[(String, PktValue)], layer: Option<&str>) -> Result<Handle, DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(parent) else { return Err(invalid("parent subassembly not found")) };
    let ExtendedEntityData::Civil(a) = &x.data else { return Err(invalid("not a subassembly")) };
    let assembly = a.subassembly_assembly().filter(|_| a.dxf_name == "AECC_SUBASSEMBLY").ok_or_else(|| invalid("not a subassembly of an assembly"))?;
    a.subassembly_shape().and_then(|s| s.points.get(point).copied()).ok_or_else(|| invalid("the parent has no such point"))?;
    let point = u32::try_from(point).map_err(|_out_of_range| invalid("the parent has no such point"))?;
    place_subassembly(doc, Handle::new(assembly), Some((parent, point)), name, source, pkt, side, values, layer)
}

#[expect(clippy::too_many_arguments, reason = "the shared body of several public functions, which pass their arguments through")]
fn place_subassembly(doc: &mut CadDocument, assembly: Handle, attach: Option<(Handle, u32)>, name: &str, source: &PktSource, pkt: &PktPackage, side: PktSide, values: &[(String, PktValue)], layer: Option<&str>) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("a subassembly needs a name"));
    }
    let layout = crate::classes::aec::civil::pkt::layout(pkt, side, values)?;
    if layout.points.is_empty() {
        return Err(invalid("the package lays out no points"));
    }
    let items = items(pkt, side, values)?;
    let id: String = md5(&crate::classes::aec::civil::pkt::write_pkt(pkt)?).iter().map(|b| format!("{b:02X}")).collect();
    let (asm_common, asm_name, mut asm) = read_assembly(doc, assembly)?;
    let group = match attach {
        Some((parent, ..)) => Some(asm.groups.iter().position(|g| g.iter().any(|n| n.subassembly == parent.value())).ok_or_else(|| invalid("the parent is not in the assembly"))?),
        None => None,
    };
    super::default_styles::ensure_subassembly_styles(doc)?;
    ensure_name_template(doc, GROUP_TEMPLATE)?;
    let style = default_style_of(doc, super::default_styles::KEY_SUBASSEMBLY_STYLES).ok_or_else(|| invalid("drawing has no subassembly styles"))?;
    let common = entity_common(doc, layer)?;
    let handle = common.handle;
    let refs = vec![soft_pointer(0), Ref(DwgReferenceType::HardOwnership, 0), soft_pointer(assembly.value()), hard_pointer(style), soft_pointer(handle.value()), hard_pointer(asm.code_set)];
    let class = format!("Subassembly.{}", pkt.name);
    let mut strings: Vec<String> = ["AeccImpSubassembly", "", "", &source.library, "{\"docs_permanent_id\": \"\"}", &pkt.version, &id, name, "", &source.path, &class, "", "", "", "", ""].iter().map(|s| s.to_string()).collect();
    strings.extend(layout.codes.iter().cloned());
    for i in &items {
        strings.extend([i.name.clone(), i.display.clone(), String::new(), String::new()]);
        for c in &i.choices {
            strings.extend([c.0.clone(), c.1.clone()]);
        }
    }
    strings.push(String::new());
    // An attached subassembly keeps the assembly's location as its origin
    // too (the host stores where it was inserted; the group block places
    // it at its parent's point).
    let origin = asm.location;
    put_entity(doc, "AECC_SUBASSEMBLY", common, |w| subassembly_record(w, origin, &layout, &items), Body { refs, strings })?;
    match (attach, group) {
        (Some((parent, point)), Some(g)) => asm.groups[g].push(Node { subassembly: handle.value(), parent: parent.value(), point }),
        _ => asm.groups.push(vec![Node { subassembly: handle.value(), parent: 0, point: 0 }]),
    }
    write_assembly(doc, asm_common, &asm_name, &asm)?;
    Ok(handle)
}

/// Qualifies the subassembly for the removal: a present arch entity of
/// the subassembly's class whose whole record (references included)
/// re-encodes bit for bit — the erase writers' all-or-nothing bound
/// ("one this crate reads" where the class has no typed reader of its
/// own).
fn qualify_subassembly_removal(doc: &CadDocument, handle: Handle) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid("the subassembly was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not a subassembly"));
    };
    if a.dxf_name != "AECC_SUBASSEMBLY" {
        return Err(invalid("the record is not a subassembly"));
    }
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw0, _) = writer.encode_aec_entity_with_references(&x.common, a, |_| {})?;
    if !same_record_bits(&raw0, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
        return Err(invalid("the subassembly does not re-encode bit for bit"));
    }
    Ok(())
}

/// Removes the subassembly `subassembly` the way the application's own
/// deletion does — the entdel capture's d11subassembly pair
/// (`ENTDEL_d11subassembly_1.dwg` → `ENTDEL_d11subassembly_2.dwg`, the
/// "LaneSuperelevationAOR - Right" subassembly at handle `ABCF`, the
/// first of its class by handle order): the subassembly's record goes
/// and nothing else is removed (the capture's census: `AeccDbSubassembly`
/// 4→3, no other class moves; the object census moves nothing). The
/// records that name it back are repaired in the application's own
/// reference forms: an `AECC_ASSEMBLY` namer's node pairs — the pair
/// that hangs the removed subassembly (the slot and the zero slot
/// beside it) is dropped and the pairs that hung from it keep their
/// slots with the handle zeroed (the capture's assembly:
/// (ABCF, 0), (ABD0, ABCF), (ABD1, 0), (ABD2, ABD1) becomes
/// (ABD0, 0), (ABD1, 0), (ABD2, ABD1)) — and an `AECC_CORRIDOR` namer
/// keeps every slot that named the removed subassembly with its handle
/// zeroed (the capture's corridor: the same reference count, equal
/// strings). A naming record of any other class is refused: no such
/// delete is captured.
///
/// The application's save also carries five differences the writer
/// cannot derive, each named and pinned in the proof test: the
/// assembly's rebuilt record keeps the dropped node's two empty text
/// slots (the application drops them, 1024 → 1003 bytes); the
/// corridor's rebuilt record stays two bytes short of the application's
/// (a payload zone at the first zeroed slot the reader does not map);
/// the class's next subassembly carries a byte zone the application
/// rewrites at the same length; the root settings node's object-side
/// reference repair and two same-length catalog/style stamp zones are
/// object-side repairs the crate does not make. The rebuilt file
/// carries them as the before-file does.
///
/// Refused, by name: a `subassembly` that is not a civil record; a
/// record of another class; the subassembly or a naming record that
/// does not re-encode bit for bit; a naming entity of any class but an
/// assembly or a corridor; a naming assembly whose reference stream is
/// not the head of three, node pairs and one tail the writer repairs,
/// whose head or tail names the subassembly, or whose pair for the
/// subassembly is not the captured hang-on-zero form; a naming
/// assembly that holds no node for the subassembly.
pub fn remove_subassembly(doc: &mut CadDocument, subassembly: Handle) -> Result<(), DxfError> {
    let version = doc.version;
    let erased = subassembly.value();
    qualify_subassembly_removal(doc, subassembly)?;
    // The naming entities, collected first (the scan's borrow ends
    // before anything is repaired), every record qualified before
    // anything is removed or written.
    let mut namers: Vec<(Handle, EntityCommon, ToolsetEntity)> = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if x.common.handle.value() == erased || !a.typed_handles().iter().any(|(h, _)| *h == erased) {
            continue;
        }
        namers.push((x.common.handle, x.common.clone(), a.clone()));
    }
    let mut repairs: Vec<(Handle, ToolsetEntity, Vec<u8>, i64)> = Vec::new();
    for (handle, common, data) in namers {
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw0, _) = writer.encode_aec_entity_with_references(&common, &data, |_| {})?;
        if !same_record_bits(&raw0, data.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
            return Err(invalid(
                "a record that names the subassembly back does not re-encode bit for bit",
            ));
        }
        // The captured assembly form: the reference stream is the head
        // of three (soft zero, owner, style), the node pairs and one
        // tail (the code set). Checked on the stored references before
        // anything is written, so the mutation below cannot fail.
        let assembly = data.dxf_name == "AECC_ASSEMBLY";
        if assembly {
            let refs = data.typed_handles();
            if refs.len() < 6 || (refs.len() - 4) % 2 != 0 {
                return Err(invalid(
                    "the naming assembly's reference stream is not the head of three, node pairs and one tail",
                ));
            }
            let tail = refs.len() - 1;
            if refs[..3].iter().chain(refs[tail..].iter()).any(|(h, _)| *h == erased) {
                return Err(invalid("the naming assembly's head or tail names the subassembly"));
            }
            let mut hung = false;
            let mut i = 3;
            while i + 1 < tail {
                if refs[i].0 == erased && refs[i + 1].0 != 0 {
                    return Err(invalid(
                        "the naming assembly's pair for the subassembly is not the captured hang-on-zero form",
                    ));
                }
                hung |= refs[i].0 == erased || refs[i + 1].0 == erased;
                i += 2;
            }
            if !hung {
                return Err(invalid("the naming assembly holds no node for the subassembly"));
            }
        } else if data.dxf_name != "AECC_CORRIDOR" {
            return Err(invalid("a record of another class names the subassembly back"));
        }
        let mut writer = DwgObjectWriter::new(doc)?;
        let (raw, written) = writer.encode_aec_entity_with_references(&common, &data, |refs| {
            if assembly {
                // The pair that hangs the removed subassembly goes; the
                // pairs that hung from it keep their slots at zero.
                let mut i = 3;
                while i + 1 < refs.len() - 1 {
                    if refs[i].handle.value() == erased {
                        refs.drain(i..i + 2);
                        continue;
                    }
                    if refs[i + 1].handle.value() == erased {
                        refs[i + 1].handle = Handle::new(0);
                    }
                    i += 2;
                }
            } else {
                // The corridor's slots keep their places at zero.
                for r in refs.iter_mut() {
                    if r.handle.value() == erased {
                        r.handle = Handle::new(0);
                    }
                }
            }
        })?;
        repairs.push((handle, data, raw, written));
    }
    // The removal, then the repairs (nothing above wrote or removed
    // anything: every record was qualified first).
    if doc.remove_entity(subassembly).is_none() {
        return Err(invalid("the subassembly was not found"));
    }
    for (handle, mut data, raw, written) in repairs {
        let Some(EntityType::Extended(x)) = doc.get_entity_mut(handle) else {
            continue;
        };
        let ExtendedEntityData::Civil(a) = &mut x.data else {
            continue;
        };
        data.raw_dwg_data = Some(raw);
        data.dwg_handle_bits = written;
        data.dwg_source_version = Some(version);
        *a = data;
    }
    Ok(())
}

/// Qualifies the assembly for the removal: a present arch entity of the
/// assembly's class whose whole record (references included) re-encodes
/// bit for bit — the erase writers' all-or-nothing bound.
fn qualify_assembly_removal(doc: &CadDocument, handle: Handle) -> Result<(), DxfError> {
    let Some(EntityType::Extended(x)) = doc.get_entity(handle) else {
        return Err(invalid("the assembly was not found"));
    };
    let ExtendedEntityData::Civil(a) = &x.data else {
        return Err(invalid("the record is not an assembly"));
    };
    if a.dxf_name != "AECC_ASSEMBLY" {
        return Err(invalid("the record is not an assembly"));
    }
    let mut writer = DwgObjectWriter::new(doc)?;
    let (raw0, _) = writer.encode_aec_entity_with_references(&x.common, a, |_| {})?;
    if !same_record_bits(&raw0, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
        return Err(invalid("the assembly does not re-encode bit for bit"));
    }
    Ok(())
}

/// Removes the assembly `assembly` the way the application's own
/// deletion does — the entdel capture's d11assembly pair
/// (`ENTDEL_d11assembly_1.dwg` → `ENTDEL_d11assembly_2.dwg`, the
/// "Through Road" assembly at handle `164D`): the assembly's record
/// goes AND its members go with it — the application removes the whole
/// family (the capture's census: `AeccDbAssembly` 2→1 and
/// `AeccDbSubassembly` 32→22, the ten members `1BA0`–`1BA9`; the object
/// census moves nothing; no record is added). The members are derived
/// from the assembly's own node pairs — the reference stream is the
/// head of three (soft zero, owner, style), the node pairs
/// ((subassembly, the slot it hangs from or zero)) and one tail (the
/// code set), the pairs' first slots are the members — every member is
/// qualified before anything is removed. Nothing on the entity side is
/// repaired: the family's only other namer, the corridor `14DB` built
/// over the assembly, is gutted by the application (1 233 858 → 985
/// bytes — its baselines and regions were built from the members), a
/// form the crate does not derive and pins in the proof test; a naming
/// entity of any other class is refused.
///
/// The application's save also carries three differences the writer
/// cannot derive, each named and pinned in the proof test: the
/// corridor's gut above; the root settings node `B8` drops the family
/// from its object-side reference stream (9970 → 9730 bytes) — a
/// repair the crate's writer cannot make yet; and the catalog def node
/// `1138` carries a same-length save-time stamp zone the application
/// re-stamps on every save. The rebuilt file carries them as the
/// before-file does.
///
/// Refused, by name: an `assembly` that is not a civil record; a
/// record of another class; the assembly or a member that does not
/// re-encode bit for bit; a member that is not a subassembly; an
/// assembly whose reference stream is not the head of three, node
/// pairs and one tail; a naming entity of any class but a corridor; a
/// family record missing at the removal.
pub fn remove_assembly(doc: &mut CadDocument, assembly: Handle) -> Result<(), DxfError> {
    let erased = assembly.value();
    qualify_assembly_removal(doc, assembly)?;
    // The members, from the assembly's own node pairs (validated before
    // anything is read off them).
    let data = match doc.get_entity(assembly) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.clone(),
            _ => return Err(invalid("the record is not an assembly")),
        },
        _ => return Err(invalid("the assembly was not found")),
    };
    let refs = data.typed_handles();
    if refs.len() < 6 || (refs.len() - 4) % 2 != 0 {
        return Err(invalid(
            "the assembly's reference stream is not the head of three, node pairs and one tail",
        ));
    }
    let tail = refs.len() - 1;
    let mut members: Vec<u64> = Vec::new();
    let mut i = 3;
    while i + 1 < tail {
        let member = refs[i].0;
        if member != 0 && !members.contains(&member) {
            members.push(member);
        }
        i += 2;
    }
    // Every member qualifies before anything is removed, the family's
    // all-or-nothing bound.
    for member in &members {
        qualify_subassembly_removal(doc, Handle::new(*member))?;
    }
    // The naming entities: a naming entity of any class but a corridor
    // is refused (no such repair is captured); a corridor is left as it
    // stands — the application guts it, a form the crate does not
    // derive (pinned in the proof test).
    let mut family = members.clone();
    family.push(erased);
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if family.contains(&x.common.handle.value()) {
            continue;
        }
        if a.typed_handles().iter().any(|(h, _)| family.contains(h)) && a.dxf_name != "AECC_CORRIDOR" {
            return Err(invalid(
                "a record of another class names the assembly or a member back",
            ));
        }
    }
    // The removals (nothing above wrote or removed anything: every
    // record was qualified first).
    for h in family {
        if doc.remove_entity(Handle::new(h)).is_none() {
            return Err(invalid("a record of the assembly's family was not found"));
        }
    }
    Ok(())
}


#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2};
    use super::super::tree::{DEFAULT_STYLE_ID, KEY_STYLES};

    /// A drawing with a style tree and stand-in assembly and code set
    /// style collections with a default style each.
    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        crate::classes::aec::civil::add_alignment(&mut doc, "AL0", &[Vector2::new(0.0, -50.0), Vector2::new(100.0, -50.0)], None).unwrap();
        let styles = root_node(&doc, KEY_STYLES).unwrap();
        for key in [KEY_ASSEMBLY_STYLES, KEY_CODE_SET_STYLES] {
            let [head, style] = [(); 2].map(|_| doc.allocate_handle());
            for (h, owner, k, children) in [(head, styles, key, vec![(DEFAULT_STYLE_ID, style)]), (style, head, DEFAULT_STYLE_ID, vec![])] {
                let refs = children.iter().map(|c| soft_owner(c.1.value())).collect();
                put_object(&mut doc, "AECC_TREE_NODE", h, owner, Vec::new(), |w| {
                    w.write_bit_long(k);
                    w.write_bit_long(children.len() as i32);
                    for c in &children {
                        w.write_bit_long(c.0);
                    }
                    w.write_bit_long(0);
                    bits(w, "010");
                }, Body { refs, strings: vec![String::new()] })
                .unwrap();
            }
            add_node_child(&mut doc, styles, key, head, "").unwrap();
        }
        doc
    }

    #[test]
    fn md5_matches_rfc_1321() {
        let hex = |d: &[u8]| md5(d).iter().map(|b| format!("{b:02x}")).collect::<String>();
        assert_eq!(hex(b""), "d41d8cd98f00b204e9800998ecf8427e");
        assert_eq!(hex(b"abc"), "900150983cd24fb0d6963f7d28e17f72");
        assert_eq!(hex(&[b'a'; 1000]), "cabe45dcc9ae5b66ba86600cca6b8ba8");
    }

    #[test]
    fn assemblies_take_package_subassemblies() {
        let pkg = crate::classes::aec::civil::pkt::tests::lane();
        let source = PktSource { library: "[ \"lane.pkt\" ]".into(), path: "lane.pkt".into() };
        let mut empty = CadDocument::new();
        empty.version = DxfVersion::AC1032;
        // A drawing without the styles gets the defaults, with the link,
        // shape, feature line and marker styles the code set draws with.
        add_assembly(&mut empty, "A", Vector3::new(0.0, 0.0, 0.0), None).unwrap();
        let tree = read_node(&empty, root_node(&empty, KEY_STYLES).unwrap()).unwrap();
        for (key, dxf) in [(KEY_ASSEMBLY_STYLES, "AECC_ASSEMBLY_STYLE"), (KEY_CODE_SET_STYLES, "AECC_ROADWAY_STYLE_SET"), (0x11C, "AECC_ROADWAYLINK_STYLE"), (0x11D, "AECC_ROADWAYSHAPE_STYLE"), (0x11B, "AECC_ROADWAYMARKER_STYLE"), (0x80, "AECC_FEATURELINE_STYLE")] {
            assert!(tree.children.iter().any(|c| c.0 == key), "{key:#x}");
            assert_eq!(object(&empty, Handle::new(default_style_of(&empty, key).unwrap())).unwrap().dxf_name, dxf);
        }
        let code_set = object(&empty, Handle::new(default_style_of(&empty, KEY_CODE_SET_STYLES).unwrap())).unwrap();
        let link = default_style_of(&empty, 0x11C).unwrap();
        assert!(code_set.typed_handles().iter().any(|r| r.0 == link));
        // The default code set lists no codes; uncoded and unlisted codes
        // draw with the default marker, link and shape styles.
        let [marker, shape] = [0x11B, 0x11D].map(|k| default_style_of(&empty, k).unwrap());
        assert!(code_set.code_set().is_empty());
        assert_eq!(code_set.code_set_defaults(), [marker, link, shape, marker, link, shape]);
        let mut doc = drawing();
        let a = add_assembly(&mut doc, "ASM1", Vector3::new(20.0, -60.0, 0.0), None).unwrap();
        let wide = [("Width".to_string(), PktValue::Double(4.0)), ("Depth".to_string(), PktValue::Double(0.25)), ("Slope".to_string(), PktValue::Double(-0.03))];
        add_pkt_subassembly(&mut doc, a, "X", &source, &pkg, PktSide::Right, &[("Width".into(), PktValue::Integer(1))], None).unwrap_err();
        let r = add_pkt_subassembly(&mut doc, a, "LaneR", &source, &pkg, PktSide::Right, &wide, None).unwrap();
        let l = add_pkt_subassembly(&mut doc, a, "LaneL", &source, &pkg, PktSide::Left, &[], None).unwrap();
        assert!(root_node(&doc, KEY_NAME_TEMPLATES).is_some());
        let path = std::env::temp_dir().join(format!("civil-assembly-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let (_, name, asm) = read_assembly(&mut back, a).unwrap();
        let subs: Vec<u64> = asm.groups.iter().flatten().map(|n| n.subassembly).collect();
        assert_eq!((name.as_str(), asm.location, subs), ("ASM1", Vector3::new(20.0, -60.0, 0.0), vec![r.value(), l.value()]));
        let record = |h: Handle| match back.get_entity(h) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => a.clone(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let lane = record(r);
        let strings = lane.decode().strings;
        assert_eq!((strings[3].as_str(), strings[7].as_str(), strings[9].as_str(), strings[10].as_str()), ("[ \"lane.pkt\" ]", "LaneR", "lane.pkt", "Subassembly.Lane"));
        assert_eq!(strings[6].len(), 32);
        assert_eq!(&strings[16..24], ["Crown", "ETW", "ETW_Datum", "Crown_Datum", "Top", "Pave", "Datum", "Pave"]);
        assert_eq!(&strings[24..32], ["Side", "Side", "", "", "Left", "Left", "Right", "Right"]);
        assert_eq!(lane.typed_handles()[2].0, a.value());
        // the stored shape and parameters read back
        let (data, start, end) = lane.main_stream().unwrap();
        let shape = crate::classes::aec::civil::subassembly::find(data, start, end, &strings).unwrap();
        assert_eq!(shape.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(), [(0.0, 0.0), (4.0, -0.12), (4.0, -0.37), (0.0, -0.49)]);
        assert_eq!((shape.links.clone(), shape.areas.clone()), (vec![vec![0, 1], vec![1, 2], vec![2, 3], vec![3, 0]], vec![vec![0, 1, 2, 3]]));
        assert_eq!(shape.link_codes[0], ["Top", "Pave"]);
        let params = crate::classes::aec::civil::subassembly::parameters(data, start, end, &strings).unwrap();
        let v: Vec<(String, crate::classes::aec::civil::ParameterValue, i32)> = params.into_iter().map(|p| (p.name, p.value, p.index)).collect();
        use crate::classes::aec::civil::ParameterValue::{Double, Integer};
        assert_eq!(v, [("Side".into(), Integer(0), 0), ("Depth".into(), Double(0.25), 2), ("Slope".into(), Double(-0.03), 3), ("Width".into(), Double(4.0), 1)]);
    }

    #[test]
    fn an_assembly_is_copied_with_its_subassemblies_under_a_new_name() {
        let pkg = crate::classes::aec::civil::pkt::tests::lane();
        let source = PktSource { library: "[ \"lane.pkt\" ]".into(), path: "lane.pkt".into() };
        let mut doc = drawing();
        let a = add_assembly(&mut doc, "ASM1", Vector3::new(20.0, -60.0, 0.0), None).unwrap();
        let r = add_pkt_subassembly(&mut doc, a, "LaneR", &source, &pkg, PktSide::Right, &[], None).unwrap();
        let out = add_pkt_subassembly_on(&mut doc, r, 1, "LaneR-Out", &source, &pkg, PktSide::Right, &[], None).unwrap();
        let before = doc.entities().count();
        for (name, at) in [("", Vector3::new(0.0, 0.0, 0.0)), ("asm1", Vector3::new(0.0, 0.0, 0.0)), ("B", Vector3::new(f64::NAN, 0.0, 0.0))] {
            copy_assembly(&mut doc, a, name, at).unwrap_err();
        }
        assert_eq!(doc.entities().count(), before);
        let b = copy_assembly(&mut doc, a, "ASM2", Vector3::new(20.0, -160.0, 0.0)).unwrap();
        assert_eq!(doc.entities().count(), before + 3);
        let path = std::env::temp_dir().join(format!("civil-assembly-copy-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let (_, name, copy) = read_assembly(&mut back, b).unwrap();
        let (_, _, first) = read_assembly(&mut back, a).unwrap();
        assert_eq!((name.as_str(), copy.location, copy.id), ("ASM2", Vector3::new(20.0, -160.0, 0.0), first.id));
        let nodes: Vec<Node> = copy.groups.iter().flatten().copied().collect();
        assert_eq!(nodes.len(), 2);
        assert!(nodes.iter().all(|n| n.subassembly != r.value() && n.subassembly != out.value()));
        assert_eq!((nodes[0].parent, nodes[1].parent, nodes[1].point), (0, nodes[0].subassembly, 1));
        for (n, own) in nodes.iter().zip([r, out]) {
            let cells = read_cells(&mut back, Handle::new(n.subassembly)).unwrap();
            let source = read_cells(&mut back, own).unwrap();
            assert_eq!(cells.strings, source.strings);
            assert_eq!(cells.refs[2].1, b.value());
            assert_eq!(cells.refs[4].1, n.subassembly);
            // Moved by the copy's distance; the rest of the record is the source's.
            let at = |c: &SubassemblyCells| {
                let mut p = c.origin_at;
                (0..3).map(|_| { let (v, w) = header_bit_double(c.header.as_bytes(), p).unwrap(); p += w; v }).collect::<Vec<_>>()
            };
            let moved: Vec<f64> = at(&source).iter().zip([0.0, -100.0, 0.0]).map(|(v, d)| v + d).collect();
            assert_eq!(at(&cells), moved);
            assert_eq!(cells.tail, source.tail);
        }
        // Each copy takes its own values.
        let update = SubassemblyUpdate { name: Some("LaneR-2".into()), ..Default::default() };
        set_subassembly_cells(&mut back, Handle::new(nodes[0].subassembly), &update).unwrap();
        let first = read_cells(&mut back, r).unwrap();
        assert_eq!(first.strings.get(first.name_slot).map(String::as_str), Some("LaneR"));
    }

    #[test]
    fn subassemblies_hang_from_points_of_their_group() {
        let pkg = crate::classes::aec::civil::pkt::tests::lane();
        let source = PktSource { library: "[ \"lane.pkt\" ]".into(), path: "lane.pkt".into() };
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let a = add_assembly(&mut doc, "A", Vector3::new(20.0, -60.0, 0.0), None).unwrap();
        let mut chain = Vec::new();
        for side in [PktSide::Right, PktSide::Left] {
            let lane = add_pkt_subassembly(&mut doc, a, "Lane", &source, &pkg, side, &[], None).unwrap();
            let edge = add_pkt_subassembly_on(&mut doc, lane, 1, "Edge", &source, &pkg, side, &[], None).unwrap();
            let outer = add_pkt_subassembly_on(&mut doc, edge, 1, "Outer", &source, &pkg, side, &[], None).unwrap();
            chain.push([lane, edge, outer]);
        }
        let inner = add_pkt_subassembly_on(&mut doc, chain[0][0], 2, "Inner", &source, &pkg, PktSide::Right, &[], None).unwrap();
        assert!(add_pkt_subassembly_on(&mut doc, chain[0][0], 99, "X", &source, &pkg, PktSide::Right, &[], None).is_err(), "no such point");
        assert!(add_pkt_subassembly_on(&mut doc, a, 0, "X", &source, &pkg, PktSide::Right, &[], None).is_err(), "not a subassembly");
        let path = std::env::temp_dir().join(format!("civil-chain-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        // Two groups: each starts at the baseline, the others hang from
        // earlier members in the order added.
        let (_, _, asm) = read_assembly(&mut back, a).unwrap();
        let node = |s: Handle, p: u64, point: u32| Node { subassembly: s.value(), parent: p, point };
        let [r, l] = [chain[0], chain[1]];
        assert_eq!(asm.groups, vec![
            vec![node(r[0], 0, 0), node(r[1], r[0].value(), 1), node(r[2], r[1].value(), 1), node(inner, r[0].value(), 2)],
            vec![node(l[0], 0, 0), node(l[1], l[0].value(), 1), node(l[2], l[1].value(), 1)],
        ]);
        let Some(EntityType::Extended(x)) = back.get_entity(a) else { panic!() };
        let ExtendedEntityData::Civil(record) = &x.data else { panic!() };
        let layout = record.assembly_layout().unwrap();
        let read: Vec<(u64, u64, u32)> = layout.attachments.iter().map(|t| (t.subassembly, t.parent, t.point)).collect();
        let want: Vec<(u64, u64, u32)> = asm.groups.iter().flatten().map(|n| (n.subassembly, n.parent, n.point)).collect();
        assert_eq!(read, want);
        assert_eq!(record.decode().strings.iter().filter(|t| t.starts_with("Group - (")).count(), 2);
    }

    /// A subassembly's record fields (main bits, texts, references) after
    /// `f` ran over a fresh copy of `doc`.
    fn cells_of(doc: &CadDocument, handle: Handle) -> (Vec<u8>, Vec<String>, Vec<(u64, u8)>) {
        match doc.get_entity(handle) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => {
                    let (data, start, end) = a.main_stream().unwrap();
                    let bits: Vec<u8> = (start..end)
                        .step_by(8)
                        .map(|i| {
                            (0..8).fold(0u8, |acc, j| {
                                acc << 1
                                    | if i + j < end {
                                        data[(i + j) / 8] >> (7 - (i + j) % 8) & 1
                                    } else {
                                        0
                                    }
                            })
                        })
                        .collect();
                    (bits, a.decode().strings, a.typed_handles())
                }
                _ => panic!(),
            },
            _ => panic!(),
        }
    }

    #[test]
    fn cells_update_edits_name_parameters_and_codes_in_place() {
        let pkg = crate::classes::aec::civil::pkt::tests::lane();
        let source = PktSource {
            library: "[ \"lane.pkt\" ]".into(),
            path: "lane.pkt".into(),
        };
        let mut doc = drawing();
        let a = add_assembly(&mut doc, "ASM1", Vector3::new(20.0, -60.0, 0.0), None).unwrap();
        let wide = [
            ("Width".to_string(), PktValue::Double(4.0)),
            ("Depth".to_string(), PktValue::Double(0.25)),
            ("Slope".to_string(), PktValue::Double(-0.03)),
        ];
        let r = add_pkt_subassembly(
            &mut doc,
            a,
            "LaneR",
            &source,
            &pkg,
            PktSide::Right,
            &wide,
            None,
        )
        .unwrap();
        // A zero-change update leaves the record as its own (idempotence).
        let before = cells_of(&doc, r);
        set_subassembly_cells(&mut doc, r, &SubassemblyUpdate::default()).unwrap();
        assert_eq!(before, cells_of(&doc, r));
        // Name, one double, one slope-field double, one choice key, and a
        // code rename: each reads back from the rewritten record.
        let update = SubassemblyUpdate {
            name: Some("Outer Lane".into()),
            parameters: vec![
                (
                    "width".into(),
                    Double(4.5),
                ),
                (
                    "Slope".into(),
                    Double(-0.04),
                ),
                (
                    "Side".into(),
                    Integer(1),
                ),
            ],
            codes: vec![("Crown".into(), "Edge_of_Traveway".into())],
        };
        set_subassembly_cells(&mut doc, r, &update).unwrap();
        let (bits, strings, refs) = cells_of(&doc, r);
        assert_eq!(strings[7], "Outer Lane");
        let (data, start, end) = match doc.get_entity(r) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a2) => a2.main_stream().unwrap(),
                _ => panic!(),
            },
            _ => panic!(),
        };
        let params =
            crate::classes::aec::civil::subassembly::parameters(data, start, end, &strings).unwrap();
        let v: Vec<(String, crate::classes::aec::civil::ParameterValue)> =
            params.into_iter().map(|p| (p.name, p.value)).collect();
        use crate::classes::aec::civil::ParameterValue::{Double, Integer};
        assert!(v.contains(&("Width".into(), Double(4.5))));
        assert!(v.contains(&("Slope".into(), Double(-0.04))));
        assert!(v.contains(&("Side".into(), Integer(1))));
        let shape = crate::classes::aec::civil::subassembly::find(data, start, end, &strings).unwrap();
        assert_eq!(shape.point_codes[0], vec!["Edge_of_Traveway".to_string()]);
        assert_eq!(
            shape.points.iter().map(|p| (p.x, p.y)).collect::<Vec<_>>(),
            [(0.0, 0.0), (4.0, -0.12), (4.0, -0.37), (0.0, -0.49)],
            "the stored shape is kept"
        );
        // The identity is the record's own: same handle, references and
        // source texts, and the bits differ only where the edits are.
        assert_eq!(refs, before.2);
        assert_eq!(&strings[..6], &before.1[..6]);
        assert_ne!(bits, before.0);
        // The edited record survives a file roundtrip; a zero-change
        // update over it stays idempotent there too.
        let path = std::env::temp_dir().join(format!("civil-cells-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let mut back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let after = cells_of(&back, r);
        assert_eq!(after.0, bits);
        assert_eq!(after.1, strings);
        assert_eq!(after.2, refs);
        set_subassembly_cells(&mut back, r, &SubassemblyUpdate::default()).unwrap();
        assert_eq!(after, cells_of(&back, r));
    }

    #[test]
    fn cells_update_refuses_out_of_form_inputs_by_name() {
        let pkg = crate::classes::aec::civil::pkt::tests::lane();
        let source = PktSource {
            library: "[ \"lane.pkt\" ]".into(),
            path: "lane.pkt".into(),
        };
        let mut doc = drawing();
        let a = add_assembly(&mut doc, "ASM1", Vector3::new(20.0, -60.0, 0.0), None).unwrap();
        let r = add_pkt_subassembly(
            &mut doc,
            a,
            "LaneR",
            &source,
            &pkg,
            PktSide::Right,
            &[],
            None,
        )
        .unwrap();
        let text = crate::classes::aec::civil::ParameterValue::Text("x".into());
        let err = |doc: &mut CadDocument, update: &SubassemblyUpdate| {
            set_subassembly_cells(doc, r, update)
                .unwrap_err()
                .to_string()
        };
        // Not a subassembly, and nothing by that handle.
        assert!(
            set_subassembly_cells(&mut doc, a, &SubassemblyUpdate::default())
                .unwrap_err()
                .to_string()
                .contains("not one this crate writes")
        );
        assert!(set_subassembly_cells(
            &mut doc,
            Handle::new(0xDEAD),
            &SubassemblyUpdate::default()
        )
        .unwrap_err()
        .to_string()
        .contains("not found"));
        // Names.
        let empty_name = SubassemblyUpdate {
            name: Some(String::new()),
            ..Default::default()
        };
        assert!(err(&mut doc, &empty_name).contains("needs a name"));
        // Parameters: unknown, wrong type, a choice key the parameter's
        // choices do not hold, non-finite, twice the same parameter.
        let unknown = SubassemblyUpdate {
            parameters: vec![(
                "Nope".into(),
                crate::classes::aec::civil::ParameterValue::Double(1.0),
            )],
            ..Default::default()
        };
        assert!(err(&mut doc, &unknown).contains("not one of the subassembly's"));
        let wrong_type = SubassemblyUpdate {
            parameters: vec![("Width".into(), text.clone())],
            ..Default::default()
        };
        assert!(err(&mut doc, &wrong_type).contains("type is not the parameter's"));
        let bad_key = SubassemblyUpdate {
            parameters: vec![(
                "Side".into(),
                crate::classes::aec::civil::ParameterValue::Integer(5),
            )],
            ..Default::default()
        };
        assert!(err(&mut doc, &bad_key).contains("not one of the parameter's choices"));
        let infinite = SubassemblyUpdate {
            parameters: vec![(
                "Width".into(),
                crate::classes::aec::civil::ParameterValue::Double(f64::NAN),
            )],
            ..Default::default()
        };
        assert!(err(&mut doc, &infinite).contains("finite"));
        let twice = SubassemblyUpdate {
            parameters: vec![
                (
                    "Width".into(),
                    crate::classes::aec::civil::ParameterValue::Double(1.0),
                ),
                (
                    "WIDTH".into(),
                    crate::classes::aec::civil::ParameterValue::Double(2.0),
                ),
            ],
            ..Default::default()
        };
        assert!(err(&mut doc, &twice).contains("one update per parameter"));
        // Codes: unknown, empty, a collision with a code that stays.
        let unknown_code = SubassemblyUpdate {
            codes: vec![("Nope".into(), "X".into())],
            ..Default::default()
        };
        assert!(err(&mut doc, &unknown_code).contains("not one of the subassembly's"));
        let empty_code = SubassemblyUpdate {
            codes: vec![("Crown".into(), String::new())],
            ..Default::default()
        };
        assert!(err(&mut doc, &empty_code).contains("needs the new name"));
        let collision = SubassemblyUpdate {
            codes: vec![("Crown".into(), "ETW".into())],
            ..Default::default()
        };
        assert!(err(&mut doc, &collision).contains("must not take an existing code's name"));
        // A refused update leaves the record as its own.
        let kept = cells_of(&doc, r);
        err(&mut doc, &collision);
        err(&mut doc, &twice);
        assert_eq!(cells_of(&doc, r), kept);
        set_subassembly_cells(
            &mut doc,
            r,
            &SubassemblyUpdate {
                name: Some("Kept".into()),
                ..Default::default()
            },
        )
        .unwrap();
        assert_ne!(kept.1, cells_of(&doc, r).1);
    }

    /// The captured application records: a drawing the application wrote
    /// with stock subassemblies. Every AECC_SUBASSEMBLY in it must
    /// re-encode bit for bit through the cell writer, with its texts and
    /// references as its own after the rewrite — except a dynamic script's
    /// combined link/area list, a named refusal (counted). Skipped (in CI
    /// too) without SUBCELLS_STAGE1 (a captured .dwg path).
    #[test]
    fn subcells_captured_records_reencode_bit_for_bit() {
        let Ok(path) = std::env::var("SUBCELLS_STAGE1") else {
            return;
        };
        let mut doc = DwgReader::from_file(std::path::Path::new(&path))
            .unwrap()
            .read()
            .unwrap();
        let handles: Vec<Handle> = doc
            .entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_SUBASSEMBLY" => {
                        Some(x.common.handle)
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        println!("{} subassemblies in the capture", handles.len());
        let mut dynamic = 0;
        for h in handles {
            let before = cells_of(&doc, h);
            match set_subassembly_cells(&mut doc, h, &SubassemblyUpdate::default()) {
                Ok(()) => assert_eq!(cells_of(&doc, h), before, "0x{:X} changed", h.value()),
                Err(e) => {
                    assert!(
                        e.to_string().contains("dynamic script"),
                        "0x{:X}: {e}",
                        h.value()
                    );
                    dynamic += 1;
                }
            }
        }
        if dynamic > 0 {
            println!("{dynamic} dynamic scripts refused by name");
        }
    }

    /// The corpus: every .dwg in the folder SUBCELLS_CORPUS names, swept
    /// like the capture. Skipped without the variable.
    #[test]
    fn subcells_corpus_reencodes_bit_for_bit() {
        let Ok(dir) = std::env::var("SUBCELLS_CORPUS") else {
            return;
        };
        let mut checked = 0usize;
        let mut dynamic = 0usize;
        for entry in std::fs::read_dir(&dir).unwrap() {
            let path = entry.unwrap().path();
            if path.extension().map(|e| e != "dwg").unwrap_or(true) {
                continue;
            }
            let mut doc = match DwgReader::from_file(&path).map(|mut r| r.read()) {
                Ok(Ok(doc)) => doc,
                _ => continue,
            };
            let handles: Vec<Handle> = doc
                .entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_SUBASSEMBLY" => {
                            Some(x.common.handle)
                        }
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            for h in handles {
                checked += 1;
                let before = cells_of(&doc, h);
                match set_subassembly_cells(&mut doc, h, &SubassemblyUpdate::default()) {
                    Ok(()) => assert_eq!(
                        cells_of(&doc, h),
                        before,
                        "{} 0x{:X} changed",
                        path.display(),
                        h.value()
                    ),
                    Err(e) => {
                        assert!(
                            e.to_string().contains("dynamic script"),
                            "{} 0x{:X}: {e}",
                            path.display(),
                            h.value()
                        );
                        dynamic += 1;
                    }
                }
            }
        }
        println!("{checked} subassemblies checked, {dynamic} dynamic scripts refused by name");
        assert!(checked > 0, "the corpus held no subassembly record");
    }

}
