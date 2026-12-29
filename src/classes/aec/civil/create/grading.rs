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
//! 0x80000000 | name tag`. An empty group is written in the short layout
//! the application stores and resaves one in (the tutorial records, and
//! its resave of a group written in the 2026-11-29 create form):
//!
//! ```text
//! BS 0x04BE, BL 0x80000000 | name tag, BL 0, BL 0,
//! 010, BL 0, automatic surface bit, volume base bit,
//! BD spacing, BD angle (195 bits)
//! handles: the site (soft pointer; null for none), then the member
//!   gradings (soft pointers)
//! strings: [name, ""]
//! ```
//!
//! The `BL` after `010` is the number of member gradings: 0 in the short
//! layout, a byte-form word in the long one (seen: 2 in the graded-site
//! capture's group of two, 11 and 32 in larger groups; it grows by one
//! with each grading added). The 2026-11-29 create form counted 1 with no
//! member in its references. The 77-bit tail ending every observed record
//! (the tree form's 139 bits carry it as their own tail) is the two
//! doubles' last bits.
//!
//! A group WITH member gradings stores a different state region: the
//! graded-site capture's fresh group (`Grading Group 1`, two member
//! gradings, no automatic surface — criteria grading to a distance)
//! stores, after the same `BL 0x20` word, a byte-form `BL 0`, a
//! four-byte-form `BL 0` and the raw 16-bit word `0x00 04` (little-endian
//! `0x0400`), then the class tail — 203 bits like the empty form. The
//! region's words are unnamed (one instance; the tutorial resave forms
//! normalize the region to a zero run), and the handle stream differs:
//! the parcel (the site) and then each member grading, all soft pointers.
//!
//! No writer of this crate produces a member grading with verified
//! references (see `add_grading_minimal`), so [`add_grading_group_named`]
//! writes the empty-membership group — the state the application's own
//! create-empty flow stores (Grading-6.dwg's `Grading Group 1`); the
//! with-members form ([`add_grading_group_with_members`]) takes its
//! member gradings as handles.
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
//!
//! # The criteria-set carrier (`AECC_GRADING_CRITERIA_SET`)
//!
//! A drawing whose grading groups carry no criteria set is not inert:
//! the application fabricates its standard criteria sets in memory on
//! open (recorded 2026-11-29: `custom_list_grading_groups` returns
//! `CRITERIASET "Standard Set"` over a written drawing that stores no
//! such record), dates them with the NEW session's open time, and stores
//! that fabricated date when it saves. The 2026-12-01 property sweep
//! named the gap on the #812 adopt artifact (`ggm_adopt.dwg`): a fresh
//! reopen read `DateCreated` 21 s before the read; the application's own
//! save of the same file stores a fixed date; the application-native
//! control stores real history. The written-file side of the carrier is
//! the record itself — [`add_grading_criteria_set`] writes the
//! application's recorded form so the reopen reads the stored record
//! instead of fabricating one. The call is the caller's opt-in: the
//! named-group flow does not emit the records, so existing callers'
//! output does not change until the application-side reopen leg (does
//! the fabrication stop firing?) confirms — the 2026-12-02 review, the
//! leg remaining pending-host.
//!
//! The recorded form below is the application's save of the #812 adopt
//! artifact (the app-saved carrier of the sweep): the wrapper record and
//! the set record, whose main streams are identical bit for bit between
//! that carrier and the application-native control except the head name
//! tags and two 56-bit regions — one per timestamp slot, created and
//! modified (equal in both attested records). The 56-bit region is the
//! date/author carrier: the application writes its save-session time
//! there on save and reads the stored value verbatim on reopen (the
//! sweep's decisive micro-leg). This writer puts THE TIME OF WRITING in
//! the slot — milliseconds since the Unix epoch, big-endian — rather
//! than the recorded form's constant: the recorded value is that one
//! session's save time, personal data the 2026-12-02 review keeps out of
//! the tree, and since the application reads the stored slot verbatim
//! the encoding is this crate's documented protocol value. The author
//! strings the recorded texts carry are that session's creating/updating
//! user; the writer leaves them empty (the application rewrites the
//! carrier's date and the authors on its own saves).

use super::super::bits::Bits;
use super::support::*;
use crate::classes::aec::civil::GradingGroupRecord;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// Key of the root tree node's grading group child; also the key the
/// record itself stores.
const KEY_GRADING_GROUPS: i32 = 259;

/// The tree form's class tail: 139 bits, the same in every tree-form
/// record of the samples.
const TREE_TAIL: &str = "0101000000000000000000000000000000000000000000000000000000010010001000000001101011011101011011110111111001111101001110011101010101000111111";

/// A fresh group's tessellation spacing and angle (10, 3 degrees).
const GROUP_SPACING: f64 = 10.0;
const GROUP_ANGLE: f64 = 0.05235987755982989;

// The with-members state region after the `BL 0x20` word: a byte-form
// `BL 0`, a four-byte-form `BL 0` and the raw 16-bit word `0x00 04`
// (little-endian `0x0400`) — the graded-site capture's fresh
// `Grading Group 1` with two member gradings (one instance; the words
// are unnamed, and the tutorial resave forms normalize the region to a
// zero run).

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
/// stored order, and the members' names (`None` for a member of another
/// form, a group without a name).
pub(super) struct TreeMembers {
    pub members: Vec<(u32, u64)>,
    pub names: Vec<Option<String>>,
}

/// A tree-form record's members as `(name tag, handle)`, in stored order,
/// with the member names.
fn tree_members(doc: &CadDocument, tree: Handle) -> Option<TreeMembers> {
    let o = object(doc, tree)?;
    let (data, start, end) = fields_of(o)?;
    let mut b = Bits::new(data, start, end);
    (b.bit_long()? == KEY_GRADING_GROUPS).then_some(())?;
    let n = usize::try_from(b.bit_long()?).ok()?;
    // The high bit marks a named member.
    let mut tags = Vec::new();
    let mut named = Vec::new();
    for _ in 0..n {
        let tag = b.bit_long()? as u32;
        named.push(tag & 0x8000_0000 != 0);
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
    // A member of another form keeps no name.
    let mut stored = tree.names.into_iter();
    let names = named.iter().map(|n| if *n { stored.next().map(Some) } else { Some(None) }).collect::<Option<_>>()?;
    Some(TreeMembers { members, names })
}

/// The name tags the drawing's grading-group records already use: the
/// tree's member tags and every named group's head tag.
fn used_name_tags(doc: &CadDocument) -> Vec<u32> {
    let mut used = Vec::new();
    #[expect(clippy::iter_over_hash_type, reason = "the list is only searched")]
    for o in doc.objects.values() {
        let crate::objects::ObjectType::Civil(a) = o else { continue };
        if a.dxf_name != "AECC_GRADING_GROUP" {
            continue;
        }
        let Some((data, start, end)) = fields_of(a) else { continue };
        let mut b = Bits::new(data, start, end);
        let Some(head) = b.bit_long() else { continue };
        if head == KEY_GRADING_GROUPS {
            let Some(n) = b.bit_long() else { continue };
            // A member of another form's tag too (its high bit clear).
            for _ in 0..n {
                match b.bit_long() {
                    Some(t) => used.push(t as u32 & 0x7FFF_FFFF),
                    None => break,
                }
            }
        } else if head < 0 {
            used.push(head as u32 & 0x7FFF_FFFF);
        }
    }
    used
}

/// Writes a named grading group: an `AECC_GRADING_GROUP` record of the
/// [`GradingGroup`](crate::classes::aec::civil::GradingGroup) form with the
/// given name, and lists it in the drawing's root group tree (adding the
/// tree when the drawing has none). Returns the record's handle.
///
/// The body is the application's own empty-group form: after the head
/// name tag (chosen unused — the tree's member entry and the group head
/// carry the same tag) the record is the short layout with both surface
/// switches off, the texts are `[name, ""]` and the handle stream is one
/// null soft pointer (the site slot — the group has no gradings; no
/// writer of this crate produces a member grading with verified
/// references, see `add_grading_minimal`). For a group whose member
/// gradings exist, see [`add_grading_group_with_members`].
pub fn add_grading_group_named(doc: &mut CadDocument, name: &str) -> Result<Handle, DxfError> {
    named_group(doc, name, &[], 0)
}

/// Whether `h` is a site record: an `AECC_PARCEL` that names itself and no
/// site it lies in (a parcel is the same class and names its site).
pub(super) fn is_site(doc: &CadDocument, h: Handle) -> bool {
    matches!(
        doc.get_entity(h),
        Some(crate::entities::EntityType::Extended(x)) if matches!(&x.data, crate::entities::ExtendedEntityData::Civil(a) if a.face_name().is_some() && a.parcel_site().is_none())
    )
}

/// Writes a named grading group of the site `site` (an `AECC_PARCEL`
/// site record): [`add_grading_group_named`] with the site in the record's
/// first slot, as the application's own groups keep their site there and
/// list a group under the site it names (a group without one is listed
/// under none).
pub fn add_grading_group_in_site(doc: &mut CadDocument, name: &str, site: Handle) -> Result<Handle, DxfError> {
    if !is_site(doc, site) {
        return Err(invalid("the grading group's site is not a site record"));
    }
    named_group(doc, name, &[], site.value())
}

/// Writes a named grading group listing existing member gradings: the
/// graded-site capture's fresh `Grading Group 1` form — the parcel the
/// gradings grade from and then each member grading, all soft pointers,
/// and the with-members state region (see the module notes). The group
/// joins the drawing's root group tree (added when the drawing has none)
/// under a fresh name tag. Returns the record's handle.
///
/// Each member must be an `AECC_GRADING` entity of the drawing whose
/// record decodes with a parcel, and all members must grade from the same
/// one — the group's parcel slot. (No writer of this crate produces
/// such gradings yet: `add_grading_minimal` writes null references —
/// the members come from adopted or cloned records.) The region's unnamed
/// words come from the capture's single instance; the application
/// recomputes a group's settings on save (the adopt leg normalized the
/// empty form's region), so they are create-form constants, not
/// invariants.
pub fn add_grading_group_with_members(doc: &mut CadDocument, name: &str, members: &[Handle]) -> Result<Handle, DxfError> {
    if members.is_empty() {
        return Err(invalid("a with-members grading group needs its member gradings (an empty one is add_grading_group_named)"));
    }
    let mut member_handles: Vec<u64> = Vec::with_capacity(members.len());
    let mut parcel = None;
    for m in members {
        if *m == Handle::NULL || member_handles.contains(&m.value()) {
            return Err(invalid("the member gradings need distinct non-null handles"));
        }
        let decodes = member_grading(doc, *m);
        let Some(entity) = decodes else {
            return Err(invalid("a member grading is not an AECC_GRADING entity of the drawing whose record decodes"));
        };
        match parcel {
            None => parcel = Some(entity.parcel),
            Some(prev) if prev == entity.parcel => {}
            Some(_) => return Err(invalid("the member gradings do not all grade from the same parcel")),
        }
        member_handles.push(m.value());
    }
    let Some(parcel) = parcel else {
        return Err(invalid("the member gradings carry no parcel (the minimal writer's null-reference records are not a group's members)"));
    };
    named_group(doc, name, &member_handles, parcel)
}

/// The grading entity at `handle`, through the entity index or, for a
/// record a read did not index, the entity list.
fn member_grading(doc: &CadDocument, handle: Handle) -> Option<crate::classes::aec::civil::GradingEntity> {
    let indexed = match doc.get_entity(handle) {
        Some(crate::entities::EntityType::Extended(x)) => match &x.data {
            crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING" => a.grading(),
            _ => return None,
        },
        _ => None,
    };
    indexed.or_else(|| {
        doc.entities().find_map(|e| match e {
            crate::entities::EntityType::Extended(x) if x.common.handle == handle => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_GRADING" => a.grading(),
                _ => None,
            },
            _ => None,
        })
    })
}

/// The shared named-group flow: the tree, a fresh tag, the record (its
/// state region and handle stream by membership) and the tree rewrite.
fn named_group(doc: &mut CadDocument, name: &str, gradings: &[u64], parcel: u64) -> Result<Handle, DxfError> {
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
    // The capture's fresh group: the parcel first, then each member
    // grading, all soft pointers, no terminator.
    let mut refs: Vec<Ref> = vec![soft_pointer(parcel)];
    refs.extend(gradings.iter().map(|g| soft_pointer(*g)));
    put_object(doc, "AECC_GRADING_GROUP", handle, tree, Vec::new(), |w| {
        w.write_bit_long(tag_bits);
        w.write_bit_long(0);
        w.write_bit_long(0);
        // 010, the number of member gradings, both surface switches off,
        // the default tessellation (see `GradingGroupSettings`).
        bits(w, "010");
        w.write_bit_long(gradings.len() as i32);
        bits(w, "00");
        w.write_bit_double(GROUP_SPACING);
        w.write_bit_double(GROUP_ANGLE);
    }, Body { refs, strings: vec![name.to_string(), String::new()] })?;
    members.push((tag, handle.value()));
    names.push(Some(name.to_string()));
    // Members are stored in the order of their tags.
    let mut order: Vec<usize> = (0..members.len()).collect();
    order.sort_by_key(|i| members[*i].0);
    let members: Vec<(u32, u64)> = order.iter().map(|i| members[*i]).collect();
    let names: Vec<Option<String>> = order.iter().map(|i| names[*i].clone()).collect();
    // A named member's tag has the high bit, and its name is kept.
    let tags: Vec<i32> = members.iter().zip(&names).map(|(m, n)| if n.is_some() { 0x8000_0000 | m.0 } else { m.0 } as i32).collect();
    let mut refs: Vec<Ref> = members.iter().map(|m| soft_owner(m.1)).collect();
    refs.push(soft_pointer(0));
    let mut strings = vec![String::new()];
    strings.extend(names.into_iter().flatten());
    // The tree record keeps its owner, reactors and extension dictionary.
    rewrite_object(doc, tree, |w| {
        w.write_bit_long(KEY_GRADING_GROUPS);
        w.write_bit_long(members.len() as i32);
        for t in &tags {
            w.write_bit_long(*t);
        }
        w.write_bit_long(0);
        bits(w, TREE_TAIL);
    }, Body { refs, strings })?;
    // The criteria-set carrier stays the caller's opt-in (see
    // [`add_grading_criteria_set`]): the records go in behind that
    // function alone, so this flow's output does not change until the
    // application-side reopen leg confirms.
    Ok(handle)
}

/// Renames a named grading group: the name in the group's record and in
/// the tree record that lists it (the application's rename from the
/// group's properties).
///
/// The application's rename gives the group a fresh name tag, in its
/// record's head and in its tree entry alike; every other bit of the
/// group record, the tree's member order, the other members' tags and
/// names, a member without a name and the references are carried over.
/// The fresh tag is the smallest positive one no grading-group record
/// uses (as for a new group). The name is taken as given (the
/// application trims it and replaces some characters before it gets
/// here); renaming a group to its own name writes nothing.
///
/// Refused, by name: an empty name; a handle that is not a named grading
/// group record; a group whose tree does not read or does not list it;
/// a name another group of the same tree already has (the comparison is
/// case-sensitive, as the application's); a rewritten pair that does not
/// read back to the name.
pub fn set_grading_group_name(doc: &mut CadDocument, group: Handle, name: &str) -> Result<(), DxfError> {
    if name.is_empty() {
        return Err(invalid("the grading group needs a name"));
    }
    let a = object(doc, group).ok_or_else(|| invalid("not a civil object"))?.clone();
    let Some(GradingGroupRecord::Group(g)) = a.grading_group() else {
        return Err(invalid("not a named grading group record"));
    };
    if g.name == name {
        return Ok(());
    }
    let tree = a.owner;
    let t = tree_members(doc, tree).ok_or_else(|| invalid("the grading group's tree record cannot be read"))?;
    let at = t.members.iter().position(|m| m.1 == group.value()).ok_or_else(|| invalid("the grading group's tree does not list it"))?;
    if t.names.iter().enumerate().any(|(i, n)| i != at && n.as_deref() == Some(name)) {
        return Err(invalid("another grading group already has this name"));
    }
    let used = used_name_tags(doc);
    let tag = (1u32..).find(|t| !used.contains(t)).ok_or_else(|| invalid("no free grading group name tag"))?;
    let tag_bits = (0x8000_0000u32 | tag) as i32;
    let bits_of = |data: &[u8], from: usize, to: usize| -> Vec<bool> { (from..to).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect() };
    // The group record: the fresh head tag, the rest of the body verbatim.
    let kept = {
        let (data, start, end) = fields_of(&a).ok_or_else(|| invalid("the grading group's record does not read"))?;
        let mut b = Bits::new(data, start, end);
        b.bit_long().ok_or_else(|| invalid("the grading group's record does not read"))?;
        bits_of(data, b.pos, end)
    };
    let mut strings = a.decode().strings;
    if strings.is_empty() {
        return Err(invalid("the grading group's record carries no name"));
    }
    strings[0] = name.to_string();
    let refs = refs_of(&a).ok_or_else(|| invalid("the grading group's references do not read"))?;
    // The tree record: its member words with the group's tag swapped,
    // then the bits after them verbatim.
    let o = object(doc, tree).ok_or_else(|| invalid("the grading group's tree record cannot be read"))?.clone();
    let tail = {
        let (data, start, end) = fields_of(&o).ok_or_else(|| invalid("the grading group's tree record cannot be read"))?;
        let mut b = Bits::new(data, start, end);
        for _ in 0..t.members.len() + 3 {
            b.bit_long().ok_or_else(|| invalid("the grading group's tree record cannot be read"))?;
        }
        bits_of(data, b.pos, end)
    };
    let tags: Vec<i32> = t
        .members
        .iter()
        .zip(&t.names)
        .enumerate()
        .map(|(i, (m, n))| match (i == at, n.is_some()) {
            (true, _) => tag_bits,
            (false, true) => (0x8000_0000 | m.0) as i32,
            (false, false) => m.0 as i32,
        })
        .collect();
    let mut tree_strings = vec![String::new()];
    tree_strings.extend(t.names.iter().enumerate().filter_map(|(i, n)| if i == at { Some(name.to_string()) } else { n.clone() }));
    let tree_refs = refs_of(&o).ok_or_else(|| invalid("the grading group's tree references do not read"))?;
    rewrite_object_keeping_handle_tail(doc, group, |w| {
        w.write_bit_long(tag_bits);
        for bit in &kept {
            w.write_bit(*bit);
        }
    }, Body { refs, strings })?;
    rewrite_object_keeping_handle_tail(doc, tree, |w| {
        w.write_bit_long(KEY_GRADING_GROUPS);
        w.write_bit_long(tags.len() as i32);
        for t in &tags {
            w.write_bit_long(*t);
        }
        w.write_bit_long(0);
        for bit in &tail {
            w.write_bit(*bit);
        }
    }, Body { refs: tree_refs, strings: tree_strings })?;
    // The backstop: both records read back to the name.
    let named = matches!(object(doc, group).and_then(|o| o.grading_group()), Some(GradingGroupRecord::Group(w)) if w.name == name && w.description == g.description);
    let listed = tree_members(doc, tree).is_some_and(|t| t.members.get(at) == Some(&(tag, group.value())) && t.names.get(at).and_then(|n| n.as_deref()) == Some(name));
    if named && listed {
        Ok(())
    } else {
        Err(invalid("the renamed grading group does not read back to the name"))
    }
}

// ---- the criteria-set carrier (see the module notes above) ----

/// The wrapper record's opening id word (byte-form `BL`), the same in
/// both attested criteria-set records.
const WRAPPER_ID: u8 = 0x65;

/// The records' constant run between the head and the created-timestamp
/// carrier (109 bits), the same in every attested `AECC_GRADING_CRITERIA_SET`
/// record (the app-saved carrier's set and wrapper, the application-native
/// control's).
const SET_OPEN: &str = "0000100000000100000010000000000000000010000000100000001000000000000000001000000011111000100000000000000010110";

/// The date/author carrier slot's width: 56 bits, per timestamp slot
/// (created, then modified — the same value in the recorded form, whose
/// created and modified stamps agree).
const CARRIER_BITS: u32 = 56;

/// The time of writing in the carrier's slot: milliseconds since the
/// Unix epoch, big-endian in the 56 bits. The application reads the
/// stored slot verbatim on reopen (the sweep's decisive micro-leg), so
/// the encoding is this crate's documented protocol value — not the
/// recorded form's one-session constant, personal data kept out of the
/// written files and the tree (the 2026-12-02 review).
fn write_time_carrier() -> String {
    let ms = web_time::SystemTime::now().duration_since(web_time::UNIX_EPOCH).map(|d| d.as_millis()).unwrap_or(0) & ((1u128 << CARRIER_BITS) - 1);
    format!("{ms:056b}")
}

/// The constant run between the two carrier slots (42 bits).
const SET_BETWEEN: &str = "000000010000011110000100000000000000010110";

/// The constant run after the modified-timestamp slot (37 bits).
const SET_CLOSE: &str = "0000000101001000000011010101010101010";

/// The set record's closing bits after the constant run (the wrapper's
/// are `10`).
const SET_TAIL: &str = "0100000001";

/// The application's standard criteria-set name, the one it fabricates
/// for drawings without one.
pub const STANDARD_CRITERIA_SET: &str = "Standard Set";

/// The drawing's grading criteria-set records (`AECC_GRADING_CRITERIA_SET`).
fn criteria_sets(doc: &CadDocument) -> Vec<crate::classes::ToolsetObject> {
    doc.objects
        .values()
        .filter_map(|o| match o {
            crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_GRADING_CRITERIA_SET" => Some(a.clone()),
            _ => None,
        })
        .collect()
}

/// Writes the drawing's grading criteria set: the two
/// `AECC_GRADING_CRITERIA_SET` records the application's own save of a
/// criteria-set drawing stores — the collection wrapper (a byte-form id
/// word, a count word, the head tag, three empty words) and the set
/// record (the head tag, four empty words), both followed by the
/// recorded constant body with its two date/author carrier slots (see
/// the module notes for the provenance of the recorded form).
///
/// The records' texts carry the set's name, the author strings empty
/// (the application rewrites the carrier's date and the authors on its
/// own saves); the handle stream is the recorded form's: the
/// wrapper soft-owns the set record and keeps one null soft pointer,
/// the set record opens its stream with one null soft pointer (the
/// criteria records the application's own files hard-pointer here are
/// not written — no writer of this crate produces criteria records).
/// Both records are owned up the root tree node the way a partial
/// settings tree is (docs/civil-write.md §1: the application completes
/// the tree; its own files own the records via its collection
/// dictionary). Refuses when the drawing has a criteria set already.
/// Returns the set record's handle (the record the application reads
/// the criteria set through).
///
/// The carrier slots carry the time of writing (milliseconds since the
/// Unix epoch, big-endian — read verbatim on reopen; see the module
/// notes). Without the record the application fabricates the criteria
/// set on open, dating it with the new session's open time and storing
/// that fabricated date on save (the 2026-12-01 property sweep's named
/// writer gap); with the stored record it reads the carrier verbatim.
/// The named-group flow does not call this function: the records are
/// the caller's opt-in until the application-side reopen leg confirms.
pub fn add_grading_criteria_set(doc: &mut CadDocument, name: &str) -> Result<Handle, DxfError> {
    if name.is_empty() {
        return Err(invalid("the criteria set needs a name"));
    }
    if !criteria_sets(doc).is_empty() {
        return Err(invalid("the drawing already has a grading criteria set"));
    }
    let root = ensure_civil(doc)?;
    // The head tag is always 1: the function refuses when the drawing
    // has a criteria set already, so no tag can be in use.
    let tag_bits = (0x8000_0000u32 | 1) as i32;
    let carrier = write_time_carrier();
    let wrapper = doc.allocate_handle();
    let set = doc.allocate_handle();
    put_object(doc, "AECC_GRADING_CRITERIA_SET", wrapper, root, Vec::new(), |w| {
        bl_byte(w, WRAPPER_ID);
        bl_byte(w, 1);
        w.write_bit_long(tag_bits);
        w.write_bit_long(0);
        w.write_bit_long(0);
        w.write_bit_long(0);
        bits(w, SET_OPEN);
        bits(w, &carrier);
        bits(w, SET_BETWEEN);
        bits(w, &carrier);
        bits(w, SET_CLOSE);
        bits(w, "10");
    }, Body {
        refs: vec![soft_owner(set.value()), soft_pointer(0)],
        strings: vec![String::new(), name.to_string(), String::new(), String::new()],
    })?;
    put_object(doc, "AECC_GRADING_CRITERIA_SET", set, wrapper, Vec::new(), |w| {
        w.write_bit_long(tag_bits);
        w.write_bit_long(0);
        w.write_bit_long(0);
        w.write_bit_long(0);
        w.write_bit_long(0);
        bits(w, SET_OPEN);
        bits(w, &carrier);
        bits(w, SET_BETWEEN);
        bits(w, &carrier);
        bits(w, SET_CLOSE);
        bits(w, SET_TAIL);
    }, Body {
        refs: vec![soft_pointer(0)],
        strings: vec![name.to_string(), String::new(), String::new(), String::new()],
    })?;
    Ok(set)
}

// ---- typed values of a grading criteria record ----

/// Values [`set_grading_criteria_values`] gives a grading criteria
/// (`AECC_GRADING_CRITERIA`); `None` keeps the stored value. Slopes are
/// stored as rise over run (2:1 is 0.5), elevations and distances in
/// drawing units.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub struct GradingCriteriaValues {
    pub elevation: Option<f64>,
    pub relative_elevation: Option<f64>,
    pub distance: Option<f64>,
    pub slope: Option<f64>,
    pub cut_slope: Option<f64>,
    pub fill_slope: Option<f64>,
    /// The surface a criteria targeting a surface grades to.
    pub target_surface: Option<Handle>,
}

/// Sets values of a grading criteria record (see
/// [`crate::classes::aec::civil::GradingCriteria`] for its layout) in place:
/// a value is a key of the record, and only its value bits change, so
/// every other bit of the record stays as stored. A slope's copy key
/// (0x3101, 0x3111, 0x3121) that holds the same value follows it, as the
/// application's own save does (one value change flips the slope in both
/// keys); the target surface replaces the reference of key 0x3008.
///
/// Refuses a value the criteria has no key for, or keeps no value of its
/// own for (a key without a value): those keys' words are not mapped.
pub fn set_grading_criteria_values(doc: &mut CadDocument, criteria: Handle, values: &GradingCriteriaValues) -> Result<(), DxfError> {
    use super::super::alignment::{read_key, KeyValue};
    const NO_VALUE: u32 = 0x4000_0000;
    let unread = || invalid("grading criteria record cannot be read");
    let o = object(doc, criteria).filter(|o| o.dxf_name == "AECC_GRADING_CRITERIA").ok_or_else(|| invalid("not a grading criteria record"))?;
    let (data, start, end) = fields_of(o).ok_or_else(unread)?;
    let mut refs = refs_of(o).ok_or_else(unread)?;
    let strings = o.decode().strings;
    // BL id, two id lists, BL 0, B 1, RC count, count x key, tail.
    let mut b = Bits::new(data, start, end);
    b.bit_long().ok_or_else(unread)?;
    let mut ref_at = 0;
    for _ in 0..2 {
        let n = usize::try_from(b.bit_long().ok_or_else(unread)?).ok().filter(|n| *n <= b.remaining() / 2).ok_or_else(unread)?;
        for _ in 0..n {
            b.bit_long().ok_or_else(unread)?;
        }
        ref_at += n;
    }
    (b.bit_long() == Some(0) && b.bit() == Some(true)).then_some(()).ok_or_else(unread)?;
    // Per key: id, value bit range, value, reference index.
    let mut keys = Vec::new();
    for _ in 0..b.bits_value(8).ok_or_else(unread)? {
        let at = b.pos;
        let key = b.bit_long().ok_or_else(unread)? as u32;
        let value_at = b.pos;
        let value = if key & NO_VALUE != 0 {
            KeyValue::None
        } else {
            b.pos = at;
            read_key(&mut b).ok_or_else(unread)?.1
        };
        let takes_reference = matches!((key >> 24) & 0x3F, 0x0F | 0x10 | 0x12);
        keys.push((key & 0xFFFF, value_at..b.pos, value, takes_reference.then_some(ref_at)));
        ref_at += usize::from(takes_reference);
    }
    let mut edits: Vec<(std::ops::Range<usize>, f64)> = Vec::new();
    for (id, name, value) in [
        (0x3002, "elevation", values.elevation),
        (0x3003, "relative elevation", values.relative_elevation),
        (0x3004, "distance", values.distance),
        (0x3122, "slope", values.slope),
        (0x3102, "cut slope", values.cut_slope),
        (0x3112, "fill slope", values.fill_slope),
    ] {
        let Some(value) = value else { continue };
        let refused = || invalid(&format!("the grading criteria keeps no {name} of its own"));
        let (_, range, old) = keys.iter().find(|k| k.0 == id).map(|k| (k.0, k.1.clone(), &k.2)).ok_or_else(refused)?;
        let KeyValue::Double(old) = *old else { return Err(refused()) };
        edits.push((range, value));
        if id & 0xFF0F == 0x3102 {
            if let Some((_, copy, _, _)) = keys.iter().find(|k| k.0 == id - 1 && matches!(k.2, KeyValue::Double(d) if d.to_bits() == old.to_bits())) {
                edits.push((copy.clone(), value));
            }
        }
    }
    if let Some(surface) = values.target_surface {
        let at = keys.iter().find(|k| k.0 == 0x3008).and_then(|k| k.3).ok_or_else(|| invalid("the grading criteria keeps no target surface of its own"))?;
        refs.get_mut(at).ok_or_else(unread)?.1 = surface.value();
    }
    edits.sort_by_key(|e| e.0.start);
    let raw: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    rewrite_object(doc, criteria, |w| {
        let mut at = start;
        for (range, value) in &edits {
            raw[at - start..range.start - start].iter().for_each(|b| w.write_bit(*b));
            w.write_bit_double(*value);
            at = range.end;
        }
        raw[at - start..].iter().for_each(|b| w.write_bit(*b));
    }, Body { refs, strings })
}

/// The enumerated values and locks [`set_grading_criteria_flags`] gives
/// a grading criteria; `None` keeps the stored one. Enumerations as
/// [`crate::classes::aec::civil::GradingCriteria`] stores them (slope format
/// 0 slope, 1 grade; interior corner overlap 0 average slope, 1 hold
/// slope as minimum, 2 as maximum; search order 0 cut first, 1 fill
/// first).
#[derive(Debug, Clone, Default, PartialEq)]
pub struct GradingCriteriaFlags {
    pub slope_format: Option<i32>,
    pub cut_slope_format: Option<i32>,
    pub fill_slope_format: Option<i32>,
    pub interior_corner_overlap: Option<i32>,
    pub search_order: Option<i32>,
    /// Keys (by id, e.g. 0x3102 the cut slope) locked (`true`) or
    /// unlocked.
    pub locks: Vec<(u16, bool)>,
}

/// Sets the enumerated values (key type BL) and the lock bits of a
/// grading criteria record in place, like [`set_grading_criteria_values`]
/// its doubles: only the named keys' bits change. A lock is the key's
/// 0x00400000 bit.
///
/// Refuses a value or lock the criteria has no key for, a value on a key
/// that keeps none of its own (a locked default, 0x40000000), and
/// unlocking such a key: the record would then need the key dropped,
/// whose form is not mapped.
pub fn set_grading_criteria_flags(doc: &mut CadDocument, criteria: Handle, flags: &GradingCriteriaFlags) -> Result<(), DxfError> {
    use super::super::alignment::{read_key, KeyValue};
    const LOCKED: u32 = 0x0040_0000;
    const NO_VALUE: u32 = 0x4000_0000;
    let unread = || invalid("grading criteria record cannot be read");
    let o = object(doc, criteria).filter(|o| o.dxf_name == "AECC_GRADING_CRITERIA").ok_or_else(|| invalid("not a grading criteria record"))?;
    let (data, start, end) = fields_of(o).ok_or_else(unread)?;
    let refs = refs_of(o).ok_or_else(unread)?;
    let strings = o.decode().strings;
    let mut b = Bits::new(data, start, end);
    b.bit_long().ok_or_else(unread)?;
    for _ in 0..2 {
        let n = usize::try_from(b.bit_long().ok_or_else(unread)?).ok().filter(|n| *n <= b.remaining() / 2).ok_or_else(unread)?;
        for _ in 0..n {
            b.bit_long().ok_or_else(unread)?;
        }
    }
    (b.bit_long() == Some(0) && b.bit() == Some(true)).then_some(()).ok_or_else(unread)?;
    // Per key: the whole key, its own bits, its value's bits and value.
    let mut keys = Vec::new();
    for _ in 0..b.bits_value(8).ok_or_else(unread)? {
        let at = b.pos;
        let key = b.bit_long().ok_or_else(unread)? as u32;
        let value_at = b.pos;
        let value = if key & NO_VALUE != 0 {
            KeyValue::None
        } else {
            b.pos = at;
            read_key(&mut b).ok_or_else(unread)?.1
        };
        keys.push((key, at..value_at, value_at..b.pos, value));
    }
    enum Edit {
        Key(u32),
        Long(i32),
    }
    let mut edits: Vec<(std::ops::Range<usize>, Edit)> = Vec::new();
    for (id, name, value) in [
        (0x3120, "slope format", flags.slope_format),
        (0x3100, "cut slope format", flags.cut_slope_format),
        (0x3110, "fill slope format", flags.fill_slope_format),
        (0x3060, "interior corner overlap", flags.interior_corner_overlap),
        (0x3090, "search order", flags.search_order),
    ] {
        let Some(value) = value else { continue };
        let refused = || invalid(&format!("the grading criteria keeps no {name} of its own"));
        let k = keys.iter().find(|k| k.0 & 0xFFFF == id).ok_or_else(refused)?;
        let KeyValue::Long(_) = k.3 else { return Err(refused()) };
        edits.push((k.2.clone(), Edit::Long(value)));
    }
    for (id, lock) in &flags.locks {
        let k = keys.iter().find(|k| k.0 & 0xFFFF == u32::from(*id)).ok_or_else(|| invalid("the grading criteria keeps no key to lock"))?;
        if !lock && k.0 & NO_VALUE != 0 {
            return Err(invalid("a locked default of the grading criteria cannot be unlocked"));
        }
        let key = if *lock { k.0 | LOCKED } else { k.0 & !LOCKED };
        if key != k.0 {
            edits.push((k.1.clone(), Edit::Key(key)));
        }
    }
    edits.sort_by_key(|e| e.0.start);
    let raw: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    rewrite_object(doc, criteria, |w| {
        let mut at = start;
        for (range, edit) in &edits {
            raw[at - start..range.start - start].iter().for_each(|b| w.write_bit(*b));
            match edit {
                Edit::Key(k) => w.write_bit_long(*k as i32),
                Edit::Long(v) => w.write_bit_long(*v),
            }
            at = range.end;
        }
        raw[at - start..].iter().for_each(|b| w.write_bit(*b));
    }, Body { refs, strings })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;
    use std::fmt::Write as _;

    fn bl(value: u32) -> String {
        let mut bits = String::from("00");
        for b in value.to_le_bytes() {
            write!(bits, "{b:08b}").unwrap();
        }
        bits
    }

    /// The record's main stream as the application writes it: version
    /// word, key, member count, terminator, class tail.
    fn expected_bits() -> String {
        let mut bits = String::from("00");
        for b in 0x04BEu16.to_le_bytes() {
            write!(bits, "{b:08b}").unwrap();
        }
        bits.push_str(&bl(259));
        bits.push_str("10");
        bits.push_str("10");
        bits.push_str(TREE_TAIL);
        bits
    }

    fn tree(doc: &CadDocument) -> Option<crate::classes::ToolsetObject> {
        doc.objects.iter().find_map(|(_, o)| match o {
            crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_GRADING_GROUP" => Some(a.clone()),
            _ => None,
        })
    }

    /// A criteria record with a cut slope and its copy, a fill slope, a
    /// target surface key and a locked target, then a tail.
    fn criteria_doc() -> (CadDocument, Handle) {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let root = ensure_civil(&mut doc).unwrap();
        doc.classes.add_or_update(crate::classes::DxfClass::new("AECC_GRADING_CRITERIA", "AeccDbGradingCriteria"));
        let handle = doc.allocate_handle();
        put_object(&mut doc, "AECC_GRADING_CRITERIA", handle, root, Vec::new(), |w| {
            w.write_bit_long(7);
            w.write_bit_long(0);
            w.write_bit_long(0);
            w.write_bit_long(0);
            w.write_bit(true);
            w.write_byte(5);
            w.write_bit_long(0x0203_3102);
            w.write_bit_double(0.25);
            w.write_bit_long(0x0203_3101);
            w.write_bit_double(0.25);
            w.write_bit_long(0x0203_3112);
            w.write_bit_double(0.25);
            w.write_bit_long(0x1003_3008);
            w.write_bit_long(0x0D43_3001);
            w.write_bit_long(0);
            bits(w, "0101");
        }, Body { refs: vec![soft_pointer(0xAB), soft_pointer(0)], strings: vec!["Criteria".into()] })
        .unwrap();
        (doc, handle)
    }

    /// The keys of a criteria record as (id, value), and its last bits.
    fn criteria_keys(doc: &CadDocument, handle: Handle) -> (Vec<(u32, crate::classes::aec::civil::alignment::KeyValue)>, String) {
        let o = object(doc, handle).unwrap();
        let (data, start, end) = fields_of(o).unwrap();
        let mut b = Bits::new(data, start, end);
        for _ in 0..4 {
            b.bit_long().unwrap();
        }
        b.bit().unwrap();
        let keys = (0..b.bits_value(8).unwrap())
            .map(|_| {
                let (key, value) = crate::classes::aec::civil::alignment::read_key(&mut b).unwrap();
                (key & 0xFFFF, value)
            })
            .collect();
        let tail = (b.pos..end).map(|p| if data[p / 8] >> (7 - p % 8) & 1 == 1 { '1' } else { '0' }).collect();
        (keys, tail)
    }

    /// The class tail every `AECC_GRADING_GROUP` form ends in (77 bits).
    const CLASS_TAIL: &str = "10001000000001101011011101011011110111111001111101001110011101010101000111111";

    #[test]
    fn sets_a_criterias_slopes_and_target_surface_in_place() {
        use crate::classes::aec::civil::alignment::KeyValue::{Double, Long, None as Valueless};
        let (mut doc, handle) = criteria_doc();
        let values = GradingCriteriaValues { cut_slope: Some(0.5), target_surface: Some(Handle::new(0xCD)), ..Default::default() };
        set_grading_criteria_values(&mut doc, handle, &values).unwrap();
        // The slope and its copy change, nothing else does.
        let (keys, tail) = criteria_keys(&doc, handle);
        assert_eq!(keys, [(0x3102, Double(0.5)), (0x3101, Double(0.5)), (0x3112, Double(0.25)), (0x3008, Valueless), (0x3001, Long(0))]);
        assert_eq!(tail, "0101");
        let o = object(&doc, handle).unwrap();
        assert_eq!(o.decode().strings, ["Criteria"]);
        // Through a DWG round trip.
        let path = std::env::temp_dir().join(format!("civil-grading-criteria-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let read = object(&back, handle).unwrap().grading_criteria().unwrap();
        assert_eq!(read.cut_slope.value, Some(0.5));
        assert_eq!(read.fill_slope.value, Some(0.25));
        assert_eq!(read.target.value, Some(0));
        assert!(read.target.locked);
        assert_eq!(read.target_surface, Some(0xCD));
    }

    #[test]
    fn refuses_a_value_the_criteria_keeps_no_key_for() {
        let (mut doc, handle) = criteria_doc();
        let before = object(&doc, handle).unwrap().raw_dwg_data.clone();
        let values = GradingCriteriaValues { fill_slope: Some(0.5), distance: Some(10.0), ..Default::default() };
        set_grading_criteria_values(&mut doc, handle, &values).unwrap_err();
        assert_eq!(object(&doc, handle).unwrap().raw_dwg_data, before);
        // A fill slope with no copy key changes alone.
        set_grading_criteria_values(&mut doc, handle, &GradingCriteriaValues { fill_slope: Some(0.5), ..Default::default() }).unwrap();
        let read = object(&doc, handle).unwrap().grading_criteria().unwrap();
        assert_eq!((read.cut_slope.value, read.fill_slope.value), (Some(0.25), Some(0.5)));
    }

    #[test]
    fn writes_the_empty_root_group() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let made = add_grading_group_tree(&mut doc).unwrap();
        add_grading_group_tree(&mut doc).unwrap_err();
        let record = tree(&doc).unwrap();
        assert_eq!(record.handle, made);
        assert_eq!(record.cpp_class_name, "AeccDbGradingGroup");
        // Owned by the root tree node, listed under key 259.
        let root = root(&doc).unwrap();
        assert_eq!(record.owner, root);
        let entries = root_entries(&doc).unwrap();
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
        std::fs::remove_file(&path).unwrap();
        // The class table entry, as the application's own files carry it.
        let class = back.classes.get_by_name("AECC_GRADING_GROUP").unwrap();
        assert_eq!(class.cpp_class_name, "AeccDbGradingGroup");
        assert_eq!(class.application_name, "AeccLand130");
        assert_eq!(class.proxy_flags, crate::classes::ProxyFlags(0x81));
        assert!(!class.is_an_entity);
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
        let root = root(&back).unwrap();
        let entries = root_entries(&back).unwrap();
        assert_eq!(entries.iter().find(|e| e.0 == 259).map(|e| e.1), Some(made));
        assert!(root != Handle::NULL);
        let buckets: Vec<i32> = entries.iter().map(|e| e.0 % 8).collect();
        let mut sorted = buckets.clone();
        sorted.sort_unstable();
        assert_eq!(buckets, sorted);
    }

    /// BL in its one-byte form (`01` + the byte).
    fn bl_byte(value: u8) -> String {
        format!("01{value:08b}")
    }

    /// The named group's main stream as the application's short layout
    /// record stores it: version word, head tag, the constants, the tail.
    fn expected_group_bits(tag: u32) -> String {
        let mut bits = String::from("00");
        for b in 0x04BEu16.to_le_bytes() {
            write!(bits, "{b:08b}").unwrap();
        }
        bits.push_str(&bl(0x8000_0000u32 | tag));
        bits.push_str("10");
        bits.push_str("10");
        bits.push_str("0101000");
        for v in [GROUP_SPACING, GROUP_ANGLE] {
            bits.push_str("00");
            for b in v.to_le_bytes() {
                write!(bits, "{b:08b}").unwrap();
            }
        }
        bits
    }

    /// The tree record with one member: version word, key 259, member
    /// count, the member's tag, terminator, class tail.
    fn expected_tree_bits(tag: u32) -> String {
        let mut bits = String::from("00");
        for b in 0x04BEu16.to_le_bytes() {
            write!(bits, "{b:08b}").unwrap();
        }
        bits.push_str(&bl(259));
        bits.push_str(&bl_byte(1));
        bits.push_str(&bl(0x8000_0000u32 | tag));
        bits.push_str("10");
        bits.push_str(TREE_TAIL);
        bits
    }

    fn main_bits(record: &crate::classes::ToolsetObject) -> String {
        let (data, start, end) = record.main_stream().unwrap();
        (start..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()
    }

    fn arch(doc: &CadDocument, handle: Handle) -> crate::classes::ToolsetObject {
        match doc.objects.get(&handle) {
            Some(crate::objects::ObjectType::Civil(a)) => a.clone(),
            _ => panic!("not a civil object"),
        }
    }

    #[test]
    fn writes_a_named_group_and_lists_it_in_the_tree() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let first = add_grading_group_named(&mut doc, "PARITY-GGW-01").unwrap();
        add_grading_group_named(&mut doc, "").unwrap_err();
        let second = add_grading_group_named(&mut doc, "PARITY-GGW-02").unwrap();
        let tree = root_node(&doc, 259).unwrap();
        // The tree lists both groups under their name tags.
        let record = arch(&doc, tree);
        assert_eq!(
            record.grading_group(),
            Some(GradingGroupRecord::Tree(crate::classes::aec::civil::GradingGroupTree {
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
        let members = tree_members(&doc, tree).unwrap().members;
        assert_eq!(members.iter().map(|m| m.0).collect::<Vec<_>>(), tags);
    }

    /// A tree that also holds a group without a name (its tag's high bit
    /// clear, no name for it in the text stream) reads, and takes a new
    /// group beside it: the other members keep their form, one named with
    /// an empty text too.
    #[test]
    fn a_tree_with_a_group_without_a_name_takes_a_new_group() {
        let mut doc = CadDocument::new();
        let tree = add_grading_group_tree(&mut doc).unwrap();
        let [first, nameless, blank] = [0; 3].map(|_| doc.allocate_handle().value());
        rewrite_object(&mut doc, tree, |w| {
            for v in [KEY_GRADING_GROUPS as u32, 3, 0x8000_0001, 2, 0x8000_0003, 0] {
                w.write_bit_long(v as i32);
            }
            bits(w, TREE_TAIL);
        }, Body {
            refs: vec![soft_owner(first), soft_owner(nameless), soft_owner(blank), soft_pointer(0)],
            strings: vec![String::new(), "First".into(), String::new()],
        }).unwrap();
        let read = |doc: &CadDocument| match object(doc, tree).unwrap().grading_group() {
            Some(GradingGroupRecord::Tree(t)) => (t.names, t.members),
            other => panic!("not a tree: {other:?}"),
        };
        assert_eq!(read(&doc), (vec!["First".into(), String::new()], vec![first, nameless, blank]));

        let added = add_grading_group_named(&mut doc, "Added").unwrap().value();
        assert_eq!(read(&doc), (vec!["First".into(), String::new(), "Added".into()], vec![first, nameless, blank, added]));
        let after = tree_members(&doc, tree).unwrap();
        assert_eq!(after.members, [(1, first), (2, nameless), (3, blank), (4, added)], "a tag in use is not taken again");
        assert_eq!(after.names, [Some("First".into()), None, Some(String::new()), Some("Added".into())]);
    }

    /// A renamed group: its name and a fresh tag in both records, the rest
    /// of them bit for bit, beside a member without a name.
    #[test]
    fn a_renamed_group_keeps_its_record_and_its_place() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let first = add_grading_group_named(&mut doc, "First").unwrap();
        let second = add_grading_group_named(&mut doc, "Second").unwrap();
        let tree = root_node(&doc, 259).unwrap();
        let nameless = doc.allocate_handle().value();
        rewrite_object(&mut doc, tree, |w| {
            for v in [KEY_GRADING_GROUPS as u32, 3, 0x8000_0001, 3, 0x8000_0002, 0] {
                w.write_bit_long(v as i32);
            }
            bits(w, TREE_TAIL);
        }, Body {
            refs: vec![soft_owner(first.value()), soft_owner(nameless), soft_owner(second.value()), soft_pointer(0)],
            strings: vec![String::new(), "First".into(), "Second".into()],
        }).unwrap();
        let (group, listed) = (arch(&doc, first), arch(&doc, tree));

        // Refused, and nothing is written: no name, a name in use, no group.
        set_grading_group_name(&mut doc, first, "").unwrap_err();
        set_grading_group_name(&mut doc, first, "Second").unwrap_err();
        set_grading_group_name(&mut doc, tree, "Tree").unwrap_err();
        set_grading_group_name(&mut doc, first, "First").unwrap();
        assert_eq!((arch(&doc, first), arch(&doc, tree)), (group.clone(), listed));

        // The names are compared as they are spelled.
        set_grading_group_name(&mut doc, first, "SECOND").unwrap();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        for doc in [&doc, &back] {
            let record = arch(doc, first);
            let Some(GradingGroupRecord::Group(g)) = record.grading_group() else { panic!("not a group") };
            assert_eq!((g.name.as_str(), g.name_tag), ("SECOND", 4));
            assert_eq!(main_bits(&record), expected_group_bits(4));
            assert_eq!((record.owner, record.typed_handles()), (group.owner, group.typed_handles()));
            let t = tree_members(doc, tree).unwrap();
            assert_eq!(t.members, [(4, first.value()), (3, nameless), (2, second.value())]);
            assert_eq!(t.names, [Some("SECOND".into()), None, Some("Second".into())]);
        }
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
        std::fs::remove_file(&path).unwrap();
        // The class table entry, as the application's own files carry it.
        let class = back.classes.get_by_name("AECC_GRADING_GROUP").unwrap();
        assert_eq!(class.cpp_class_name, "AeccDbGradingGroup");
        assert_eq!(class.application_name, "AeccLand130");
        // The group record: 195 main bits, the application's short layout.
        let record = arch(&back, made);
        assert_eq!(record.cpp_class_name, "AeccDbGradingGroup");
        let Some(GradingGroupRecord::Group(group)) = record.grading_group() else { panic!("not a group") };
        assert_eq!(group.name, "PARITY-GGW-01");
        assert_eq!(group.name_tag, 1);
        assert_eq!(main_bits(&record), expected_group_bits(1));
        assert_eq!(main_bits(&record).len(), 195);
        // The references: one null soft pointer (the parcel slot); the
        // texts: name, empty.
        assert_eq!(record.typed_handles(), [(0u64, 4u8)]);
        assert_eq!(record.decode().strings, ["PARITY-GGW-01".to_string(), String::new()]);
        // The tree record carries the member triple: 237 main bits.
        let tree = root_node(&back, 259).unwrap();
        let tree_record = arch(&back, tree);
        assert_eq!(main_bits(&tree_record), expected_tree_bits(1));
        assert_eq!(main_bits(&tree_record).len(), 237);
        assert_eq!(tree_record.typed_handles(), [(made.value(), 2u8), (0u64, 4u8)]);
    }
    // ---- the with-members form (the graded-site capture, 2026-12-01) ----

    /// The capture's fresh-create grading head: 137 bits, identical in
    /// both captured records (they differ only in the typed anchor, the
    /// section counter and the run).
    const FRESH_HEAD_BITS: &str = "00010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001010";

    /// Writes a fresh-create grading record with the capture's constants
    /// and the given per-record values (the section counter and run are
    /// app-private; the anchor is typed). Test helper only — the public
    /// minimal writer is `add_grading_minimal`.
    fn fresh_grading(doc: &mut CadDocument, parcel: u64, counter: i16, run: [i16; 3], anchor: [f64; 3]) -> Handle {
        let common = crate::entities::EntityCommon {
            handle: doc.allocate_handle(),
            owner_handle: doc.header.model_space_block_handle,
            layer: "0".into(),
            layer_handle: Some(doc.layers.get("0").map(|l| l.handle).unwrap_or_default()),
            ..crate::entities::EntityCommon::default()
        };
        put_entity(
            doc,
            "AECC_GRADING",
            common,
            |w| {
                for word in [80i16, 256, 0xC76Au16 as i16, 80, 80, 0] {
                    w.write_bit_short(word);
                }
                w.write_bit_long(super::super::super::parcel_segments::SCHEMA as i32);
                for word in [80i16, 0x1540, 0xC1C0u16 as i16] {
                    w.write_bit_short(word);
                }
                bits(w, FRESH_HEAD_BITS);
                w.write_bit_short(0);
                w.write_bit_short(0);
                for v in anchor {
                    w.write_bit_double(v);
                }
                w.write_bit_short(16);
                w.write_bit_short(1);
                for v in anchor {
                    w.write_bit_double(v);
                }
                w.write_bit_short(1);
                w.write_bit_short(1);
                w.write_bit_short(counter);
                w.write_bit_short(0);
                for v in run {
                    w.write_bit_short(v);
                }
                w.write_2bits(0);
                w.write_byte(0x5F);
                w.write_byte(0x02);
                w.write_bit(false);
            },
            Body {
                // The capture's stream: null, the parcel, hard ownership 0,
                // hard pointer 0, the label style, null.
                refs: vec![soft_pointer(0), hard_pointer(parcel), Ref(crate::io::dwg::dwg_reference_type::DwgReferenceType::HardOwnership, 0), hard_pointer(0), hard_pointer(0x63d), soft_pointer(0)],
                strings: vec![String::new(), String::new(), "<[67326721(2449)]> : <[67112990(2449)]>".into()],
            },
        ).unwrap()
    }

    /// The with-members group's main stream: version word, head tag, `BL 0`
    /// twice, byte-form `0x20`, the with-members state region, the tail.
    fn expected_with_members_bits(tag: u32) -> String {
        let mut b = String::from("00");
        for x in 0x04BEu16.to_le_bytes() {
            write!(b, "{x:08b}").unwrap();
        }
        b.push_str(&bl(0x8000_0000u32 | tag));
        b.push_str("10");
        b.push_str("10");
        b.push_str(&bl_byte(0x20));
        b.push_str(&bl_byte(0));
        b.push_str("00");
        for x in [0u8; 4] {
            write!(b, "{x:08b}").unwrap();
        }
        b.push_str("0000000000000100");
        b.push_str(CLASS_TAIL);
        b
    }

    /// The fresh grading's class stream: the constant head, the capture's
    /// head bits, the typed anchor and its copy, the section words, the
    /// per-record counter and run, the terminator.
    fn expected_fresh_bits(anchor: [f64; 3], counter: i16, run: [i16; 3]) -> String {
        let mut b = String::new();
        let bs = |v: i16, b: &mut String| match v {
            0 => b.push_str("10"),
            256 => b.push_str("11"),
            _ if v > 0 && v < 256 => write!(b, "01{v:08b}").unwrap(),
            _ => {
                b.push_str("00");
                for x in v.to_le_bytes() {
                    write!(b, "{x:08b}").unwrap();
                }
            }
        };
        let bd = |v: f64, b: &mut String| {
            b.push_str("00");
            for x in v.to_le_bytes() {
                write!(b, "{x:08b}").unwrap();
            }
        };
        for v in [80i16, 256, 0xC76Au16 as i16, 80, 80, 0] {
            bs(v, &mut b);
        }
        b.push_str("00");
        for x in crate::classes::aec::civil::parcel_segments::SCHEMA.to_le_bytes() {
            write!(b, "{x:08b}").unwrap();
        }
        for v in [80i16, 0x1540, 0xC1C0u16 as i16] {
            bs(v, &mut b);
        }
        b.push_str(FRESH_HEAD_BITS);
        bs(0, &mut b);
        bs(0, &mut b);
        for v in anchor {
            bd(v, &mut b);
        }
        bs(16, &mut b);
        bs(1, &mut b);
        for v in anchor {
            bd(v, &mut b);
        }
        bs(1, &mut b);
        bs(1, &mut b);
        bs(counter, &mut b);
        bs(0, &mut b);
        for v in run {
            bs(v, &mut b);
        }
        b.push_str("0001011111000000100");
        b
    }

    fn grading_bits(data: &crate::classes::ToolsetEntity) -> String {
        let raw = data.raw_dwg_data.as_deref().unwrap();
        let blob: String = raw.iter().map(|x| format!("{x:08b}")).collect();
        let head = expected_fresh_bits([0.0; 3], 0, [0, 0, 0]);
        let at = blob.find(&head[..132 + FRESH_HEAD_BITS.len()]).unwrap();
        blob[at..at + 770].to_string()
    }

    #[test]
    fn the_class_tails_agree() {
        assert!(TREE_TAIL.ends_with(CLASS_TAIL));
    }

    /// The word before the switches is the number of member gradings: a
    /// group of one keeps it when its surfaces change, and the create form
    /// that counted one without a member gets the short layout.
    #[test]
    fn a_groups_member_count_stays_when_its_surfaces_change() {
        use super::super::{add_tin_surface, set_grading_group_surfaces};
        use crate::types::Vector3;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let site = super::super::add_site(&mut doc, "GSite", "grading").unwrap();
        let corners = [Vector3::new(0.0, 0.0, 1.0), Vector3::new(10.0, 0.0, 2.0), Vector3::new(0.0, 10.0, 3.0)];
        let [own, base] = ["Pad", "Ground"].map(|n| add_tin_surface(&mut doc, n, &corners, None).unwrap());
        let grading = fresh_grading(&mut doc, site.value(), 9, [1, 1, 1], [1.0, 2.0, 3.0]);
        let one = add_grading_group_with_members(&mut doc, "One", &[grading]).unwrap();
        let at = 18 + 34 + 4;
        let before = main_bits(&arch(&doc, one));
        assert_eq!(&before[at..at + 15], "010010000000100", "010, one member, both switches off");
        set_grading_group_surfaces(&mut doc, one, Some(own), Some(base)).unwrap();
        let record = arch(&doc, one);
        assert_eq!(&main_bits(&record)[at..at + 15], "010010000000111");
        assert_eq!(record.typed_handles().iter().map(|r| r.0).collect::<Vec<_>>(), [site, grading, own, base].map(|h| h.value()));
        set_grading_group_surfaces(&mut doc, one, None, None).unwrap();
        assert_eq!(main_bits(&arch(&doc, one)), before);

        // The 2026-11-29 create form of an empty group.
        let old = add_grading_group_named(&mut doc, "Old").unwrap();
        let short = main_bits(&arch(&doc, old));
        rewrite_object(&mut doc, old, |w| {
            for v in [0x8000_0002_u32 as i32, 0, 0] {
                w.write_bit_long(v);
            }
            bits(w, "010010000000100");
            w.write_bit_double(GROUP_SPACING);
            w.write_bit_double(GROUP_ANGLE);
        }, Body { refs: vec![soft_pointer(0)], strings: vec!["Old".into(), String::new()] }).unwrap();
        assert_eq!(main_bits(&arch(&doc, old)).len(), 203);
        set_grading_group_surfaces(&mut doc, old, Some(own), None).unwrap();
        let record = arch(&doc, old);
        assert_eq!(&main_bits(&record)[at..at + 7], "0101010");
        set_grading_group_surfaces(&mut doc, old, None, None).unwrap();
        assert_eq!(main_bits(&arch(&doc, old)), short);
    }

    /// A group names its site when it is written, or is given one later.
    #[test]
    fn a_group_names_its_site() {
        use super::super::set_grading_group_site;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let site = super::super::add_site(&mut doc, "Site", "").unwrap();
        let parcel = |doc: &CadDocument, h: Handle| match arch(doc, h).grading_group() {
            Some(GradingGroupRecord::Group(g)) => g.parcel,
            other => panic!("not a group: {other:?}"),
        };
        let made = add_grading_group_in_site(&mut doc, "Made", site).unwrap();
        assert_eq!(parcel(&doc, made), Some(site.value()));
        let bare = add_grading_group_named(&mut doc, "Bare").unwrap();
        assert_eq!(parcel(&doc, bare), None);
        let body = main_bits(&arch(&doc, bare));
        // Only a site record is a site, and a refusal writes nothing.
        set_grading_group_site(&mut doc, bare, made).unwrap_err();
        add_grading_group_in_site(&mut doc, "Other", made).unwrap_err();
        assert_eq!(parcel(&doc, bare), None);
        set_grading_group_site(&mut doc, bare, site).unwrap();
        assert_eq!((parcel(&doc, bare), main_bits(&arch(&doc, bare))), (Some(site.value()), body));
        set_grading_group_site(&mut doc, bare, site).unwrap_err();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        assert_eq!([made, bare].map(|h| parcel(&back, h)), [Some(site.value()); 2]);
    }

    /// A surface made a group's own keeps its triangles, name and place;
    /// its one definition is the group.
    #[test]
    fn a_surface_becomes_a_groups_automatic_surface() {
        use super::super::{add_tin_surface, set_tin_surface_grading_group};
        use crate::classes::aec::civil::TinOperation;
        use crate::entities::{EntityType, ExtendedEntityData};
        use crate::types::Vector3;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let group = add_grading_group_named(&mut doc, "Pad").unwrap();
        let tree = arch(&doc, group).owner;
        let points = [(0.0, 0.0), (10.0, 0.0), (10.0, 10.0), (0.0, 10.0)].map(|(x, y)| Vector3::new(x, y, x));
        let surface = add_tin_surface(&mut doc, "Pad", &points, None).unwrap();
        let read = |doc: &CadDocument| match doc.get_entity(surface) {
            Some(EntityType::Extended(x)) => match &x.data {
                ExtendedEntityData::Civil(a) => (a.surface_name(), a.tin_surface().map(|t| t.triangles.len()), a.tin_definitions().unwrap()),
                _ => panic!("not a civil record"),
            },
            _ => panic!("the surface is gone"),
        };
        let before = read(&doc);
        assert!(before.1.is_some_and(|n| n > 0));
        // The tree of the groups is no group.
        set_tin_surface_grading_group(&mut doc, surface, tree).unwrap_err();
        assert_eq!(read(&doc), before);
        set_tin_surface_grading_group(&mut doc, surface, group).unwrap();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        for doc in [&doc, &back] {
            let (name, triangles, (definitions, auto)) = read(doc);
            assert_eq!((name, triangles, auto), (before.0.clone(), before.1, true));
            assert_eq!(definitions.len(), 1);
            assert_eq!((&definitions[0].operation, &definitions[0].sources), (&TinOperation::GradingGroup, &vec![group.value()]));
        }
    }

    #[test]
    fn writes_a_named_group_with_its_member_gradings() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let site = super::super::add_site(&mut doc, "GSite", "grading").unwrap();
        let g1 = fresh_grading(&mut doc, site.value(), 9, [1, 1, 1], [4233.012378452553, 3646.866181775694, 650.6339697023699]);
        let g2 = fresh_grading(&mut doc, site.value(), 7, [1, 2, 3], [-20724.794727978413, 29050.012791655812, 83.33333333333333]);
        let made = add_grading_group_with_members(&mut doc, "PARITY-GGM-01", &[g1, g2]).unwrap();
        add_grading_group_with_members(&mut doc, "PARITY-GGM-02", &[]).unwrap_err();
        add_grading_group_with_members(&mut doc, "PARITY-GGM-02", &[g1, g1]).unwrap_err();
        // The record decodes with its name, tag, parcel and members; all
        // three references are soft pointers, no terminator — the
        // capture's stream.
        let record = match doc.objects.get(&made) {
            Some(crate::objects::ObjectType::Civil(a)) => a.clone(),
            _ => panic!("not a civil object"),
        };
        assert_eq!(record.cpp_class_name, "AeccDbGradingGroup");
        let Some(GradingGroupRecord::Group(group)) = record.grading_group() else { panic!("not a group") };
        assert_eq!(group.name, "PARITY-GGM-01");
        assert_eq!(group.parcel, Some(site.value()));
        assert_eq!(group.references, [g1.value(), g2.value()]);
        assert_eq!(record.typed_handles(), [(site.value(), 4u8), (g1.value(), 4u8), (g2.value(), 4u8)]);
        assert_eq!(record.decode().strings, ["PARITY-GGM-01".to_string(), String::new()]);
        // The tree lists the group under its tag: 237 bits, one member.
        let tree = root_node(&doc, 259).unwrap();
        let members = tree_members(&doc, tree).unwrap();
        assert_eq!(members.names, [Some("PARITY-GGM-01".into())]);
        // The saved bits are the capture's fresh forms.
        let path = std::env::temp_dir().join(format!("civil-grading-members-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        let record = match back.objects.get(&made) {
            Some(crate::objects::ObjectType::Civil(a)) => a.clone(),
            _ => panic!("not a civil object"),
        };
        let (data, start, end) = record.main_stream().unwrap();
        let bits: String = (start..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect();
        let tag = match record.grading_group() {
            Some(GradingGroupRecord::Group(g)) => g.name_tag,
            _ => panic!("not a group"),
        };
        assert_eq!(bits, expected_with_members_bits(tag));
        assert_eq!(bits.len(), 203);
        let Some(GradingGroupRecord::Group(group)) = record.grading_group() else { panic!("not a group") };
        assert_eq!(group.name, "PARITY-GGM-01");
        assert_eq!(group.parcel, Some(site.value()));
        assert_eq!(group.references, [g1.value(), g2.value()]);
        // The gradings keep the capture's fresh-create streams bit for bit.
        let mut found = 0;
        for e in back.entities() {
            if let crate::entities::EntityType::Extended(x) = e {
                if let crate::entities::ExtendedEntityData::Civil(a) = &x.data {
                    if a.dxf_name == "AECC_GRADING" {
                        found += 1;
                        let bits = grading_bits(a);
                        let (anchor, counter, run) = if found == 1 { ([4233.012378452553, 3646.866181775694, 650.6339697023699], 9, [1, 1, 1]) } else { ([-20724.794727978413, 29050.012791655812, 83.33333333333333], 7, [1, 2, 3]) };
                        assert_eq!(bits, expected_fresh_bits(anchor, counter, run));
                        assert_eq!(bits.len(), 770);
                        assert_eq!(a.grading().unwrap().parcel, site.value());
                    }
                }
            }
        }
        assert_eq!(found, 2);
        // The tree still reads: the group is its one member.
        let tree = root_node(&back, 259).unwrap();
        let members = tree_members(&back, tree).unwrap();
        assert_eq!(members.names, [Some("PARITY-GGM-01".into())]);
        assert_eq!(members.members, [(tag, made.value())]);
    }

    // ---- the criteria-set carrier (see the module notes above) ----

    /// The set record's main stream: version word, head tag, four empty
    /// words, the recorded constant body with its two carrier slots, the
    /// recorded tail. `carrier` is the slot's 56 bits (the time of
    /// writing; the recorded form's two slots agree, and so does ours).
    fn expected_criteria_bits(tag: u32, carrier: &str) -> String {
        let mut b = String::from("00");
        for x in 0x04BEu16.to_le_bytes() {
            write!(b, "{x:08b}").unwrap();
        }
        b.push_str(&bl(0x8000_0000u32 | tag));
        b.push_str("10101010");
        b.push_str(SET_OPEN);
        b.push_str(carrier);
        b.push_str(SET_BETWEEN);
        b.push_str(carrier);
        b.push_str(SET_CLOSE);
        b.push_str(SET_TAIL);
        b
    }

    /// The wrapper record's main stream: version word, the byte-form id
    /// word, a count word, the head tag, three empty words, the recorded
    /// constant body with its two carrier slots, the recorded tail.
    fn expected_criteria_wrapper_bits(tag: u32, carrier: &str) -> String {
        let mut b = String::from("00");
        for x in 0x04BEu16.to_le_bytes() {
            write!(b, "{x:08b}").unwrap();
        }
        b.push_str(&bl_byte(WRAPPER_ID));
        b.push_str(&bl_byte(1));
        b.push_str(&bl(0x8000_0000u32 | tag));
        b.push_str("101010");
        b.push_str(SET_OPEN);
        b.push_str(carrier);
        b.push_str(SET_BETWEEN);
        b.push_str(carrier);
        b.push_str(SET_CLOSE);
        b.push_str("10");
        b
    }

    /// A carrier slot's value as the encoding the writer documents:
    /// milliseconds since the Unix epoch, big-endian in the 56 bits.
    fn carrier_ms(bits: &str) -> u128 {
        u128::from_str_radix(bits, 2).unwrap()
    }

    /// The record's two carrier slots — created, then modified — cut
    /// out from between the constant runs.
    fn carrier_slots(bits: &str) -> (String, String) {
        let from = bits.find(SET_OPEN).unwrap() + SET_OPEN.len();
        let mid = bits.find(SET_BETWEEN).unwrap();
        let second = mid + SET_BETWEEN.len();
        (bits[from..mid].to_string(), bits[second..second + 56].to_string())
    }

    /// The write-time plausibility check: the slot decodes to a recent
    /// moment (an hour's window around the test's own clock).
    fn assert_write_time(bits: &str) {
        let now = std::time::SystemTime::now().duration_since(std::time::UNIX_EPOCH).unwrap().as_millis();
        let ms = carrier_ms(bits);
        assert!((now - ms) < 3_600_000, "carrier {ms} is not the time of writing (~{now})");
    }

    fn criteria_records(doc: &CadDocument) -> Vec<crate::classes::ToolsetObject> {
        let mut records: Vec<_> = doc.objects.values().filter_map(|o| match o {
            crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_GRADING_CRITERIA_SET" => Some(a.clone()),
            _ => None,
        }).collect();
        records.sort_by_key(|a| a.handle);
        records
    }

    #[test]
    fn writes_the_app_recorded_criteria_set_form() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let made = add_grading_criteria_set(&mut doc, "Standard Set").unwrap();
        add_grading_criteria_set(&mut doc, "Other").unwrap_err();
        let records = criteria_records(&doc);
        assert_eq!(records.len(), 2);
        let root = root(&doc).unwrap();
        // The wrapper (lower handle) soft-owns the set record and keeps
        // one null soft pointer; the set record opens its stream with
        // one null soft pointer. The wrapper is owned by the root tree
        // node, the set record by the wrapper.
        let (wrapper, set) = (&records[0], &records[1]);
        assert_eq!(set.handle, made);
        assert_eq!(wrapper.typed_handles(), [(made.value(), 2u8), (0u64, 4u8)]);
        assert_eq!(set.typed_handles(), [(0u64, 4u8)]);
        assert_eq!(wrapper.owner, root);
        assert_eq!(set.owner, wrapper.handle);
        // The texts: the set's name, the author strings empty (the
        // application rewrites them on its own saves).
        assert_eq!(wrapper.decode().strings, [String::new(), "Standard Set".into(), String::new(), String::new()]);
        assert_eq!(set.decode().strings, ["Standard Set".into(), String::new(), String::new(), String::new()]);
        // The saved bits are the application's recorded form (380 and
        // 370 main bits) with the carrier's two slots carrying the time
        // of writing; the tags are the smallest unused ones.
        let (wrapper_bits, set_bits) = (main_bits(wrapper), main_bits(set));
        let (created, modified) = carrier_slots(&set_bits);
        assert_eq!(created, modified);
        assert_write_time(&created);
        let (wrapper_created, wrapper_modified) = carrier_slots(&wrapper_bits);
        assert_eq!(wrapper_created, wrapper_modified);
        assert_write_time(&wrapper_created);
        assert_eq!(wrapper_bits, expected_criteria_wrapper_bits(1, &created));
        assert_eq!(wrapper_bits.len(), 380);
        assert_eq!(set_bits, expected_criteria_bits(1, &created));
        assert_eq!(set_bits.len(), 370);
    }

    /// The named-group flow leaves the criteria-set carrier to the
    /// caller: its output does not change until the application-side
    /// reopen leg confirms; the records go in only behind
    /// [`add_grading_criteria_set`].
    #[test]
    fn the_named_group_flow_leaves_the_criteria_set_to_the_opt_in() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        add_grading_group_named(&mut doc, "PARITY-GGW-01").unwrap();
        // No criteria-set records on the default path.
        assert!(criteria_records(&doc).is_empty());
        // The opt-in adds the two records; the flow's drawing accepts
        // them (the drawing had none).
        add_grading_criteria_set(&mut doc, STANDARD_CRITERIA_SET).unwrap();
        let records = criteria_records(&doc);
        assert_eq!(records.len(), 2);
        // The carrier region is present in both records, and it is the
        // time of writing, not the recorded form's constant.
        for record in &records {
            let (created, modified) = carrier_slots(&main_bits(record));
            assert_eq!(created, modified);
            assert_write_time(&created);
        }
    }

    /// The written carrier round-trips: the write→re-read cycle's
    /// records keep the recorded form — the constant body and the two
    /// write-time carrier slots — bit for bit.
    #[test]
    fn the_written_criteria_set_round_trips_in_the_recorded_form() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let made = add_grading_criteria_set(&mut doc, "Standard Set").unwrap();
        let (created, _) = carrier_slots(&main_bits(&criteria_records(&doc).into_iter().find(|r| r.handle == made).unwrap()));
        let path = std::env::temp_dir().join(format!("civil-grading-csdate-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        // The class table entry, as the application's own files carry it.
        let class = back.classes.get_by_name("AECC_GRADING_CRITERIA_SET").unwrap();
        assert_eq!(class.cpp_class_name, "AeccDbGradingCriteriaSet");
        assert_eq!(class.proxy_flags, crate::classes::ProxyFlags(0x81));
        assert!(!class.is_an_entity);
        let records = criteria_records(&back);
        assert_eq!(records.len(), 2);
        let set = records.iter().find(|r| r.handle == made).unwrap();
        assert_eq!(set.decode().strings[0], "Standard Set");
        assert_eq!(main_bits(set), expected_criteria_bits(1, &created));
    }

    /// The app-saved-vs-written comparison at the carrier offsets: the
    /// constant body (everything outside the two carrier slots) is the
    /// app-saved carrier's bit for bit; our slots carry the time of
    /// writing, the recorded file's carry that session's save time (the
    /// app reads the stored slot verbatim either way). Runs when the
    /// sweep's app-saved carrier is staged.
    #[test]
    fn the_criteria_set_carrier_matches_the_app_saved_record() {
        let Some(path) = std::env::var_os("ACADRUST_CSDATE_SAVED") else { return };
        let saved = DwgReader::from_file(std::path::Path::new(&path)).unwrap().read().unwrap();
        // The app-saved set record: the criteria-set record whose first
        // text is the set's name.
        let saved_set = criteria_records(&saved).into_iter().find(|r| r.decode().strings.first().is_some_and(|s| s == "Standard Set")).expect("the carrier's set record");
        let saved_bits = main_bits(&saved_set);
        let (saved_created, _) = carrier_slots(&saved_bits);
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        add_grading_criteria_set(&mut doc, "Standard Set").unwrap();
        let ours = criteria_records(&doc).pop().unwrap();
        let our_bits = main_bits(&ours);
        let (our_created, _) = carrier_slots(&our_bits);
        assert_write_time(&our_created);
        assert_eq!(saved_created.len(), our_created.len());
        // Everything outside the two slots — the constant body, cut from
        // SET_OPEN on so the version word and the head name tag (the
        // application renumbers it on save) stay out — is identical; the
        // slots themselves carry each write's time.
        let body = |bits: &str, carrier: &str| {
            let at = bits.find(carrier).unwrap();
            let before = &bits[bits.find(SET_OPEN).unwrap()..at];
            let from = at + carrier.len();
            let rest = &bits[from..];
            let second_at = rest.find(carrier).unwrap() + from;
            (before.to_string(), bits[second_at + carrier.len()..].to_string())
        };
        let (saved_head, saved_tail) = body(&saved_bits, &saved_created);
        let (our_head, our_tail) = body(&our_bits, &our_created);
        assert_eq!(saved_head, our_head);
        assert_eq!(saved_tail, our_tail);
    }
}
