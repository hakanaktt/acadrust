//! The drawing's root grading group (`AECC_GRADING_GROUP`, the root tree
//! node's child key 259): the tree the application lists the named grading
//! groups of a drawing under.
//!
//! ```text
//! BS 0x04BE, BL 259 (the key), BL n, n x BL (the members' name tags,
//! each 0x80000000 | tag), BL 0, 139 constant bits
//! handles: n x member (soft ownership), soft pointer 0
//! strings: "" (the root's own name) + the members' names
//! ```
//!
//! The 139 bits after the terminator are the same in every tree-form
//! record of the samples — 14 records in 14 drawings, with 0, 1 and 2
//! members — and parse as no coded field; they are the class tail.
//!
//! A named grading group is the same class with the head `BL
//! 0x80000000 | name tag`. The settings body a freshly created group
//! stores decomposes (the 2026-11-29 named-group harvest: the capture's
//! `NAMEDGROUP-CAPTURE-01` record, 203 main bits, against the short-layout
//! tutorial records): after the head, everything is create-form constants
//! —
//!
//! ```text
//! BS 0x04BE, BL 0x80000000 | name tag, BL 0, BL 0,
//! BL 0x20 (byte form), BL 0x80 (four-byte form),
//! 23 zero bits, BL 0, one 0 bit, the 77-bit class tail (203 bits)
//! handles: the parcel (soft pointer; null when the group has no
//!   gradings), then the member gradings (soft pointers)
//! strings: [name, ""]
//! ```
//!
//! The 77-bit tail ends every observed `AECC_GRADING_GROUP` record (the
//! tree form's 139 bits carry it as their own tail). The other
//! short-layout tutorial record stores the fourth word as a byte-form
//! `BL 0x60` with a longer zero run — the same 137 bits after the two
//! `BL 0`s, split differently — which stays outside the create form this
//! module writes. The long layout (two constant words then a run that
//! changes when the application recomputes the group) is per-record
//! save-state and is not written.
//!
//! No writer of this crate produces a member grading with verified
//! references (see `add_grading_minimal`), so [`add_grading_group_named`]
//! writes the empty-membership group — the state the application's own
//! create-empty flow stores (Grading-6.dwg's `Grading Group 1`).
//!
//! Adopted in the reference application end to end (2026-11-29, Civil 3D
//! 2027): the written records open without a message, audit 0 null-or-
//! erased references, and both records load as first-class managed
//! `AeccDbGradingGroup`s (`IsAProxy=False`, the group's name readable
//! through the API verbatim). One application save keeps the head name
//! tag's flag bit, the texts, the null parcel slot and the tree's member
//! triple, renumbers the name tag (1 → 11014 in the leg; the tree's
//! member entry and the group head keep agreeing) and normalizes the
//! create-form body — the byte-form word becomes 0x40, the `BL 0x80`
//! word and its terminator are folded into a longer zero run, giving the
//! application's 195-bit empty-group resave form (the reader's
//! adopted-form fixture).

use super::super::bits::Bits;
use super::support::*;
use crate::classes::civil::GradingGroupRecord;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Key of the root tree node's grading group child; also the key the
/// record itself stores.
const KEY_GRADING_GROUPS: i32 = 259;

/// The tree form's class tail: 139 bits, the same in every tree-form
/// record of the samples.
const TREE_TAIL: &str = "0101000000000000000000000000000000000000000000000000000000010010001000000001101011011101011011110111111001111101001110011101010101000111111";

/// The named group's constant run after the `BL 0x80` word: 23 zero bits,
/// a `BL 0` terminator, one 0 bit and the 77-bit class tail (103 bits).
const GROUP_TAIL: &str = "0000000000000000000000010010001000000001101011011101011011110111111001111101001110011101010101000111111";

/// Writes the drawing's root grading group: the tree the application's
/// grading groups hang from, as the samples store it for a drawing
/// without named groups (key 259 under the root tree node, no members,
/// one null terminator, one empty name). Refuses when the drawing has
/// one. Returns the record's handle.
///
/// Writing a named group would need its settings body (see the module
/// notes) and member gradings, which no writer of this crate produces.
pub fn add_grading_group_tree(doc: &mut CadDocument) -> Result<Handle, DxfError> {
    if root_node(doc, KEY_GRADING_GROUPS).is_some() {
        return Err(invalid("the drawing already has a grading group tree"));
    }
    let root = ensure_civil(doc)?;
    let handle = doc.allocate_handle();
    put_object(
        doc,
        "AECC_GRADING_GROUP",
        handle,
        root,
        Vec::new(),
        |w| {
            w.write_bit_long(KEY_GRADING_GROUPS);
            w.write_bit_long(0);
            w.write_bit_long(0);
            bits(w, TREE_TAIL);
        },
        Body { refs: vec![soft_pointer(0)], strings: vec![String::new()] },
    )?;
    set_root_entry(doc, KEY_GRADING_GROUPS, handle)?;
    Ok(handle)
}

/// A tree-form record's members: `(name tag, member handle)` pairs in
/// stored order, and the members' names.
pub(super) struct TreeMembers {
    pub members: Vec<(u32, u64)>,
    pub names: Vec<String>,
}

/// A tree-form record's members as `(name tag, handle)`, in stored order,
/// with the member names.
fn tree_members(doc: &CadDocument, tree: Handle) -> Option<TreeMembers> {
    let o = object(doc, tree)?;
    let (data, start, end) = fields_of(o)?;
    let mut b = Bits::new(data, start, end);
    (b.bit_long()? == KEY_GRADING_GROUPS).then_some(())?;
    let n = usize::try_from(b.bit_long()?).ok()?;
    let mut tags = Vec::new();
    for _ in 0..n {
        let tag = b.bit_long()? as u32;
        (tag & 0x8000_0000 != 0).then_some(())?;
        tags.push(tag & 0x7FFF_FFFF);
    }
    (b.bit_long()? == 0).then_some(())?;
    let typed = o.typed_handles();
    // The members, then the null: a reference past them is no record of
    // this form, and rewriting it would drop that reference.
    (typed.len() == n + 1 && typed.last()? == &(0, 4)).then_some(())?;
    let members: Vec<(u32, u64)> = tags.into_iter().zip(typed[..n].iter().map(|t| t.0)).collect();
    let record = o.grading_group()?;
    let GradingGroupRecord::Tree(tree) = record else { return None };
    (tree.members == members.iter().map(|m| m.1).collect::<Vec<_>>()).then_some(())?;
    Some(TreeMembers { members, names: tree.names })
}

/// The name tags the drawing's grading-group records already use: the
/// tree's member tags and every named group's head tag.
fn used_name_tags(doc: &CadDocument) -> Vec<u32> {
    let mut used = Vec::new();
    for o in doc.objects.values() {
        let crate::objects::ObjectType::Arch(a) = o else { continue };
        if a.dxf_name != "AECC_GRADING_GROUP" {
            continue;
        }
        let Some((data, start, end)) = fields_of(a) else { continue };
        let mut b = Bits::new(data, start, end);
        let Some(head) = b.bit_long() else { continue };
        if head == KEY_GRADING_GROUPS {
            let Some(n) = b.bit_long() else { continue };
            for _ in 0..n {
                match b.bit_long() {
                    Some(t) if t < 0 => used.push(t as u32 & 0x7FFF_FFFF),
                    _ => break,
                }
            }
        } else if head < 0 {
            used.push(head as u32 & 0x7FFF_FFFF);
        }
    }
    used
}

/// Writes a named grading group: an `AECC_GRADING_GROUP` record of the
/// [`GradingGroup`](crate::classes::civil::GradingGroup) form with the
/// given name, and lists it in the drawing's root group tree (adding the
/// tree when the drawing has none). Returns the record's handle.
///
/// The body is the application's own fresh-creation form: after the head
/// name tag (chosen unused — the tree's member entry and the group head
/// carry the same tag) the record is the create-form constants
/// verbatim, the texts are `[name, ""]` and the handle stream is one
/// null soft pointer (the parcel slot — the group has no gradings; no
/// writer of this crate produces a member grading with verified
/// references, see `add_grading_minimal`).
pub fn add_grading_group_named(doc: &mut CadDocument, name: &str) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("the grading group needs a name"));
    }
    ensure_civil(doc)?;
    let tree = match root_node(doc, KEY_GRADING_GROUPS) {
        Some(handle) => handle,
        None => add_grading_group_tree(doc)?,
    };
    let (mut members, mut names) = {
        let t = tree_members(doc, tree).ok_or_else(|| invalid("the grading group tree record cannot be read"))?;
        (t.members, t.names)
    };
    // A fresh tag: the smallest positive one no record of the drawing uses.
    let used = used_name_tags(doc);
    let tag = (1u32..).find(|t| !used.contains(t)).ok_or_else(|| invalid("no free grading group name tag"))?;
    let handle = doc.allocate_handle();
    let tag_bits = (0x8000_0000u32 | tag) as i32;
    put_object(doc, "AECC_GRADING_GROUP", handle, tree, Vec::new(), |w| {
        w.write_bit_long(tag_bits);
        w.write_bit_long(0);
        w.write_bit_long(0);
        w.write_bit_long(0x20);
        // 0x80 in the four-byte form the fresh-creation record stores
        // (write_bit_long would pick the byte form for 128).
        w.write_2bits(0);
        w.write_raw_long(0x80);
        bits(w, GROUP_TAIL);
    }, Body { refs: vec![soft_pointer(0)], strings: vec![name.to_string(), String::new()] })?;
    members.push((tag, handle.value()));
    names.push(name.to_string());
    // Members are stored in the order of their tags.
    let mut order: Vec<usize> = (0..members.len()).collect();
    order.sort_by_key(|i| members[*i].0);
    let members: Vec<(u32, u64)> = order.iter().map(|i| members[*i]).collect();
    let names: Vec<String> = order.iter().map(|i| names[*i].clone()).collect();
    let mut refs: Vec<Ref> = members.iter().map(|m| soft_owner(m.1)).collect();
    refs.push(soft_pointer(0));
    let mut strings = vec![String::new()];
    strings.extend(names);
    // The tree record keeps its owner, reactors and extension dictionary.
    rewrite_object(doc, tree, |w| {
        w.write_bit_long(KEY_GRADING_GROUPS);
        w.write_bit_long(members.len() as i32);
        for m in &members {
            w.write_bit_long((0x8000_0000u32 | m.0) as i32);
        }
        w.write_bit_long(0);
        bits(w, TREE_TAIL);
    }, Body { refs, strings })?;
    Ok(handle)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::GradingGroupRecord;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    fn bl(value: u32) -> String {
        let mut bits = String::from("00");
        for b in value.to_le_bytes() {
            bits.push_str(&format!("{b:08b}"));
        }
        bits
    }

    /// The record's main stream as the application writes it: version
    /// word, key, member count, terminator, class tail.
    fn expected_bits() -> String {
        let mut bits = String::from("00");
        for b in 0x04BEu16.to_le_bytes() {
            bits.push_str(&format!("{b:08b}"));
        }
        bits.push_str(&bl(259));
        bits.push_str("10");
        bits.push_str("10");
        bits.push_str(TREE_TAIL);
        bits
    }

    fn tree(doc: &CadDocument) -> Option<crate::classes::arch::ArchObject> {
        doc.objects.iter().find_map(|(_, o)| match o {
            crate::objects::ObjectType::Arch(a) if a.dxf_name == "AECC_GRADING_GROUP" => Some(a.clone()),
            _ => None,
        })
    }

    #[test]
    fn writes_the_empty_root_group() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let made = add_grading_group_tree(&mut doc).unwrap();
        assert!(add_grading_group_tree(&mut doc).is_err());
        let record = tree(&doc).unwrap();
        assert_eq!(record.handle, made);
        assert_eq!(record.cpp_class_name, "AeccDbGradingGroup");
        // Owned by the root tree node, listed under key 259.
        let root = crate::classes::civil::create::support::root(&doc).unwrap();
        assert_eq!(record.owner, root);
        let entries = crate::classes::civil::create::support::root_entries(&doc).unwrap();
        assert!(entries.contains(&(259, made)));
        // The handle stream: one null soft pointer; the text stream: the
        // root's empty name.
        assert_eq!(record.typed_handles(), [(0u64, 4u8)]);
        assert_eq!(record.decode().strings, [String::new()]);
    }

    #[test]
    fn the_written_tree_round_trips_and_decodes() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let made = add_grading_group_tree(&mut doc).unwrap();
        let path = std::env::temp_dir().join(format!("civil-grading-tree-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        // The class table entry, as the application's own files carry it.
        let class = back.classes.get_by_name("AECC_GRADING_GROUP").unwrap();
        assert_eq!(class.cpp_class_name, "AeccDbGradingGroup");
        assert_eq!(class.application_name, "AeccLand130");
        assert_eq!(class.proxy_flags, crate::classes::ProxyFlags(0x81));
        assert_eq!(class.is_an_entity, false);
        // Decode equality on every typed field.
        let record = tree(&back).unwrap();
        assert_eq!(record.handle, made);
        assert_eq!(record.owner, tree(&doc).unwrap().owner);
        assert_eq!(record.grading_group(), Some(GradingGroupRecord::Tree(Default::default())));
        // The saved bits are the application's own form: version word,
        // key 259, no members, terminator, class tail — 195 bits, the
        // length of the samples' empty records.
        let (data, start, end) = record.main_stream().unwrap();
        let bits: String = (start..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect();
        assert_eq!(bits, expected_bits());
        assert_eq!(end - start, 195);
        // The root still lists it under key 259, after its other keys of
        // the same hash bucket (259 % 8 = 3).
        let root = crate::classes::civil::create::support::root(&back).unwrap();
        let entries = crate::classes::civil::create::support::root_entries(&back).unwrap();
        assert_eq!(entries.iter().find(|e| e.0 == 259).map(|e| e.1), Some(made));
        assert!(root != crate::types::Handle::NULL);
        let buckets: Vec<i32> = entries.iter().map(|e| e.0 % 8).collect();
        let mut sorted = buckets.clone();
        sorted.sort_unstable();
        assert_eq!(buckets, sorted);
    }

    /// BL in its one-byte form (`01` + the byte).
    fn bl_byte(value: u8) -> String {
        format!("01{value:08b}")
    }

    /// The named group's main stream as the application's fresh-creation
    /// record stores it: version word, head tag, the constants, the tail.
    fn expected_group_bits(tag: u32) -> String {
        let mut bits = String::from("00");
        for b in 0x04BEu16.to_le_bytes() {
            bits.push_str(&format!("{b:08b}"));
        }
        bits.push_str(&bl((0x8000_0000u32 | tag) as u32));
        bits.push_str("10");
        bits.push_str("10");
        bits.push_str(&bl_byte(0x20));
        bits.push_str("00");
        for b in 0x80u32.to_le_bytes() {
            bits.push_str(&format!("{b:08b}"));
        }
        bits.push_str(super::GROUP_TAIL);
        bits
    }

    /// The tree record with one member: version word, key 259, member
    /// count, the member's tag, terminator, class tail.
    fn expected_tree_bits(tag: u32) -> String {
        let mut bits = String::from("00");
        for b in 0x04BEu16.to_le_bytes() {
            bits.push_str(&format!("{b:08b}"));
        }
        bits.push_str(&bl(259));
        bits.push_str(&bl_byte(1));
        bits.push_str(&bl((0x8000_0000u32 | tag) as u32));
        bits.push_str("10");
        bits.push_str(TREE_TAIL);
        bits
    }

    fn main_bits(record: &crate::classes::arch::ArchObject) -> String {
        let (data, start, end) = record.main_stream().unwrap();
        (start..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()
    }

    fn arch(doc: &CadDocument, handle: crate::types::Handle) -> crate::classes::arch::ArchObject {
        match doc.objects.get(&handle) {
            Some(crate::objects::ObjectType::Arch(a)) => a.clone(),
            _ => panic!("not a civil object"),
        }
    }

    #[test]
    fn writes_a_named_group_and_lists_it_in_the_tree() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let first = add_grading_group_named(&mut doc, "PARITY-GGW-01").unwrap();
        assert!(add_grading_group_named(&mut doc, "").is_err());
        let second = add_grading_group_named(&mut doc, "PARITY-GGW-02").unwrap();
        let tree = crate::classes::civil::create::support::root_node(&doc, 259).unwrap();
        // The tree lists both groups under their name tags.
        let record = arch(&doc, tree);
        assert_eq!(
            record.grading_group(),
            Some(GradingGroupRecord::Tree(crate::classes::civil::GradingGroupTree {
                names: vec!["PARITY-GGW-01".into(), "PARITY-GGW-02".into()],
                members: vec![first.value(), second.value()],
            }))
        );
        // Each named group decodes with its name, its tag, no parcel and
        // no references; both are owned by the tree.
        let mut tags = Vec::new();
        for (handle, name) in [(first, "PARITY-GGW-01"), (second, "PARITY-GGW-02")] {
            let a = arch(&doc, handle);
            assert_eq!(a.owner, tree);
            let Some(GradingGroupRecord::Group(group)) = a.grading_group() else { panic!("not a group") };
            assert_eq!(group.name, name);
            assert_eq!(group.creator, None);
            assert_eq!(group.parcel, None);
            assert!(group.references.is_empty());
            tags.push(group.name_tag);
        }
        // The tags are the smallest unused ones, and distinct.
        assert_eq!(tags, vec![1, 2]);
        // The tree's member entries carry the same tags.
        let members = super::tree_members(&doc, tree).unwrap().members;
        assert_eq!(members.iter().map(|m| m.0).collect::<Vec<_>>(), tags);
    }

    /// A written named group round-trips, and its saved bits — and the
    /// tree's — are the application's own fresh-creation records bit for
    /// bit (the named-group capture's 0x1e55 group and 0xc04 tree forms).
    #[test]
    fn the_written_named_group_round_trips_in_the_capture_form() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let made = add_grading_group_named(&mut doc, "PARITY-GGW-01").unwrap();
        let path = std::env::temp_dir().join(format!("civil-grading-named-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        // The class table entry, as the application's own files carry it.
        let class = back.classes.get_by_name("AECC_GRADING_GROUP").unwrap();
        assert_eq!(class.cpp_class_name, "AeccDbGradingGroup");
        assert_eq!(class.application_name, "AeccLand130");
        // The group record: 203 main bits, the capture's fresh-creation
        // form.
        let record = arch(&back, made);
        assert_eq!(record.cpp_class_name, "AeccDbGradingGroup");
        let Some(GradingGroupRecord::Group(group)) = record.grading_group() else { panic!("not a group") };
        assert_eq!(group.name, "PARITY-GGW-01");
        assert_eq!(group.name_tag, 1);
        assert_eq!(main_bits(&record), expected_group_bits(1));
        assert_eq!(main_bits(&record).len(), 203);
        // The references: one null soft pointer (the parcel slot); the
        // texts: name, empty.
        assert_eq!(record.typed_handles(), [(0u64, 4u8)]);
        assert_eq!(record.decode().strings, ["PARITY-GGW-01".to_string(), String::new()]);
        // The tree record carries the member triple: 237 main bits.
        let tree = super::super::support::root_node(&back, 259).unwrap();
        let tree_record = arch(&back, tree);
        assert_eq!(main_bits(&tree_record), expected_tree_bits(1));
        assert_eq!(main_bits(&tree_record).len(), 237);
        assert_eq!(tree_record.typed_handles(), [(made.value(), 2u8), (0u64, 4u8)]);
    }
}
