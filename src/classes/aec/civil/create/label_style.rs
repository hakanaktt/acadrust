//! Label styles written as copies of a drawing's label style with chosen
//! settings (see `label_style.rs` for the fields).

use super::labels::{default_label_style, ensure_label_styles, KEY_LABELS, POINT_LABELS};
use super::templates::run;
use super::tree::file_time;
use super::support::*;
use crate::classes::aec::civil::{LabelArrowComponent, LabelBlockComponent, LabelIteratorComponent, LabelLineComponent, LabelStyleSettings, LabelTextComponent, LabelTickComponent};
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::types::Handle;
use crate::CadDocument;

/// Text ids this crate gives the label styles it adds (the first one,
/// then one more than the highest in the collection).
const FIRST_LABEL_STYLE_ID: u32 = 0x8004_0001;
/// Text ids this crate gives the text, line, tick and direction arrow
/// components it adds to a style.
const FIRST_COMPONENT_ID: u32 = 0x8005_0001;
/// Ids the label style editor gives the block components it adds (one
/// more for each: LC06).
const FIRST_BLOCK_ID: u32 = 0xA71;

/// A label style: its settings and text components.
#[derive(Debug, Clone, PartialEq)]
pub struct LabelStyle {
    pub settings: LabelStyleSettings,
    pub components: Vec<LabelTextComponent>,
    /// The line, block, tick and direction arrow components, in order: a
    /// copy writes the values of those it keeps, leaves out those removed
    /// and adds those with id 0 after the others.
    pub lines: Vec<LabelLineComponent>,
    pub blocks: Vec<LabelBlockComponent>,
    pub ticks: Vec<LabelTickComponent>,
    pub arrows: Vec<LabelArrowComponent>,
    /// The text iterators: a copy writes the values of those it keeps
    /// and leaves out those removed (none can be added).
    pub iterators: Vec<LabelIteratorComponent>,
}

impl LabelStyle {
    /// A line component to add (id 0) named `name`, with the values the
    /// label style editor gives a new one (LC04): from the labelled
    /// object's location, 1/12 long at angle 0, the defaults' color,
    /// lineweight and linetype.
    pub fn new_line_component(&self, name: &str) -> Option<LabelLineComponent> {
        crate::classes::aec::civil::label_style::LabelFields::new_component(true)?.line_component(0, Some(name.to_string()), &[0; 9])
    }

    /// A block component to add (id 0) with the values the label style
    /// editor gives a new one (LC05): height 1/120, at the insertion
    /// point, no block (set `block` to a block record).
    pub fn new_block_component(&self) -> Option<LabelBlockComponent> {
        crate::classes::aec::civil::label_style::LabelFields::new_component(false)?.block_component(0, None, &[0; 10])
    }

    /// A tick component to add (id 0) named `name`, with the values the
    /// label style editor gives a new one (TA000): the default tick, 1/120
    /// high, aligned with the labelled object.
    pub fn new_tick_component(&self, name: &str) -> Option<LabelTickComponent> {
        crate::classes::aec::civil::label_style::LabelFields::new_mark(true)?.tick_component(0, Some(name.to_string()), &[0; 10])
    }

    /// A direction arrow component to add (id 0) named `name`, with the
    /// values the label style editor gives a new one (TA000): at least
    /// 1/40 long, arrowhead 1/120.
    pub fn new_arrow_component(&self, name: &str) -> Option<LabelArrowComponent> {
        crate::classes::aec::civil::label_style::LabelFields::new_mark(false)?.arrow_component(0, Some(name.to_string()))
    }

    /// A text component to add to the style (id 0) named `name`, with the
    /// values the label style editor gives a new one (LC01): "Label Text"
    /// at the labelled object's location, middle center attachment, the
    /// defaults' height and colors; the border is the first component's,
    /// hidden. `None` for a style without text components.
    pub fn new_text_component(&self, name: &str) -> Option<LabelTextComponent> {
        let first = self.components.first()?;
        Some(LabelTextComponent {
            id: 0,
            name: Some(name.to_string()),
            contents: "Label Text".into(),
            height: None,
            visible: true,
            anchor_component: 0,
            anchor_name: None,
            anchor_point: -4,
            attachment: 4,
            x_offset: 0.0,
            y_offset: 0.0,
            angle: 0.0,
            max_width: 0.0,
            text_color: None,
            text_lineweight: None,
            border: crate::classes::aec::civil::LabelBorder { visible: false, border_type: 0, background_mask: false, ..first.border.clone() },
        })
    }
}

/// The label style `style` (`AECC_LABEL_COLLECTOR_STYLE`) with its text
/// components (`AECC_LABEL_TEXT_STYLE`, in order; components of other
/// kinds are not listed); `None` when it or a text component cannot be
/// read.
pub fn label_style(doc: &CadDocument, style: Handle) -> Option<LabelStyle> {
    let o = object(doc, style)?;
    let comps = o.label_style_components();
    let components = comps.iter().filter(|h| is_text(doc, **h)).map(|h| object(doc, Handle::new(*h))?.label_text_component()).collect::<Option<Vec<_>>>()?;
    let of = |dxf: &str| comps.iter().filter_map(|h| object(doc, Handle::new(*h))).filter(|c| c.dxf_name == dxf).cloned().collect::<Vec<_>>();
    // Line and block components of layouts this crate does not read are
    // left out (and copied as they are).
    let lines = of("AECC_LABEL_RADIAL_LINE_STYLE").iter().filter_map(|c| c.label_line_component()).collect();
    let blocks = of("AECC_LABEL_BLOCK_STYLE").iter().filter_map(|c| c.label_block_component()).collect();
    let ticks = of("AECC_LABEL_TICK_STYLE").iter().filter_map(|c| c.label_tick_component()).collect();
    let arrows = of("AECC_LABEL_VECTOR_ARROW_STYLE").iter().filter_map(|c| c.label_arrow_component()).collect();
    let iterators = comps.iter().filter_map(|h| object(doc, Handle::new(*h))?.label_iterator_component()).collect();
    Some(LabelStyle { settings: o.label_style_settings()?, components, lines, blocks, ticks, arrows, iterators })
}

fn is_text(doc: &CadDocument, component: u64) -> bool {
    object(doc, Handle::new(component)).is_some_and(|o| o.dxf_name == "AECC_LABEL_TEXT_STYLE")
}

/// The label styles a label style collection node (`collection`, the
/// handle one of the label node's collection children carries) holds, by
/// name in the collection's own stored order — the record's order, never
/// a search's. A style listed twice (the collection's default is also
/// named) is listed once; an entry with no readable record carries the
/// empty name.
#[cfg_attr(not(test), expect(dead_code, reason = "not exported from `civil::create` yet; its tests call it"))]
pub fn label_styles_in_collection(doc: &CadDocument, collection: Handle) -> Vec<(String, Handle)> {
    super::site::collection_styles(doc, collection)
}

/// The label style `name` in a label style collection, the collection's
/// first entry of that name in its stored order (case-insensitive, the
/// collection node's own comparison). A drawing holds label styles of one
/// name per label root — the tutorial drawing carries three named
/// "Bearing over Distance" (the parcel root's line, the general and the
/// alignment root's) with different components and property ids — so a
/// record-name search over the document's records picks one of them by
/// process, a hash map's order reaching the output (the #1110 rule);
/// addressing the style through its collection's order is the
/// deterministic route. `None` when the collection holds no style of the
/// name.
#[cfg_attr(not(test), expect(dead_code, reason = "not exported from `civil::create` yet; its tests call it"))]
pub fn label_style_named(doc: &CadDocument, collection: Handle, name: &str) -> Option<Handle> {
    label_styles_in_collection(doc, collection)
        .into_iter()
        .find(|(n, _)| n.eq_ignore_ascii_case(name))
        .map(|(_, h)| h)
}

fn kind(k: u8) -> DwgReferenceType {
    match k {
        2 => DwgReferenceType::SoftOwnership,
        3 => DwgReferenceType::HardOwnership,
        4 => DwgReferenceType::SoftPointer,
        _ => DwgReferenceType::HardPointer,
    }
}

fn text_id(id: u32) -> bool {
    id & 0x8000_0000 != 0
}

/// The id and the bits between the children list and the class data of
/// a style record without children.
fn head(doc: &CadDocument, h: Handle, class: usize) -> Option<(u32, String)> {
    let (data, start, _) = fields_of(object(doc, h)?)?;
    let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, class);
    let id = b.bit_long()? as u32;
    (b.bit_long()? == 0).then_some(())?;
    Some((id, (b.pos..class).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()))
}

/// Adds a label style `name` to the collection of the label style
/// `source`: a copy of it and its components with the settings and text
/// components `edit` gives (it gets the source's, read with
/// [`label_style`]); components of other kinds (lines, arrows, ...) are
/// copied as they are. A text component keeps its id; one `edit` drops is
/// removed, one it adds with id 0 (see [`LabelStyle::new_text_component`])
/// is a new named component after the others, as the label style editor
/// adds them (LC01 to LC03). Each setting `None` takes the label style
/// defaults' value.
pub fn add_label_style(doc: &mut CadDocument, source: Handle, name: &str, edit: impl FnOnce(&mut LabelStyle)) -> Result<Handle, DxfError> {
    copy_label_style(doc, source, name, false, edit)
}

/// [`add_label_style`]; `band_copy` for a copy a band style's duplicate
/// uses, which Civil 3D marks (see `BAND_COPY`).
pub(super) fn copy_label_style(doc: &mut CadDocument, source: Handle, name: &str, band_copy: bool, edit: impl FnOnce(&mut LabelStyle)) -> Result<Handle, DxfError> {
    if name.trim().is_empty() {
        return Err(invalid("a label style needs a name"));
    }
    let src = object(doc, source).ok_or_else(|| invalid("source label style not found"))?;
    let (mut fields, own, _) = src.label_fields(true).ok_or_else(|| invalid("not a label style this crate reads"))?;
    let collection = src.owner;
    let mut style = label_style(doc, source).ok_or_else(|| invalid("label style components cannot be read"))?;
    let source_ids: Vec<u32> = style.components.iter().map(|c| c.id).collect();
    edit(&mut style);
    let mut seen = Vec::new();
    for c in &style.components {
        if c.id != 0 && (!source_ids.contains(&c.id) || seen.contains(&c.id)) {
            return Err(invalid("a label style component id is not one of the source's, or repeats"));
        }
        if c.id == 0 && c.name.as_deref().is_none_or(|n| n.trim().is_empty()) {
            return Err(invalid("a new label style component needs a name"));
        }
        seen.push(c.id);
    }
    let mut removed: Vec<u32> = source_ids
        .iter()
        .copied()
        .filter(|id| !seen.contains(id))
        .collect();
    let source_style =
        label_style(doc, source).ok_or_else(|| invalid("label style components cannot be read"))?;
    // The ids of the line, block, tick and arrow components: the source's
    // and those `edit` leaves.
    let others = |s: &LabelStyle| -> [Vec<u32>; 5] {
        [s.lines.iter().map(|l| l.id).collect(), s.blocks.iter().map(|b| b.id).collect(), s.ticks.iter().map(|t| t.id).collect(), s.arrows.iter().map(|a| a.id).collect(), s.iterators.iter().map(|i| i.text.id).collect()]
    };
    let (source_others, edited) = (others(&source_style), others(&style));
    let kept = |ids: &[u32], of: &[u32]| ids.iter().filter(|i| **i != 0).all(|i| of.contains(i)) && (1..ids.len()).all(|n| ids[n] == 0 || !ids[..n].contains(&ids[n]));
    if !edited.iter().zip(&source_others).all(|(ids, of)| kept(ids, of)) {
        return Err(invalid("a label style line, block, tick, arrow or iterator component id is not one of the source's, or repeats"));
    }
    if style.iterators.iter().any(|i| i.text.id == 0) {
        return Err(invalid("text iterators cannot be added"));
    }
    let unnamed = |n: &Option<String>| n.as_deref().is_none_or(|n| n.trim().is_empty());
    if style.lines.iter().any(|l| l.id == 0 && unnamed(&l.name)) || style.ticks.iter().any(|t| t.id == 0 && unnamed(&t.name)) || style.arrows.iter().any(|a| a.id == 0 && unnamed(&a.name)) {
        return Err(invalid("a new line, tick or arrow component needs a name"));
    }
    for (ids, of) in edited.iter().zip(&source_others) {
        removed.extend(of.iter().copied().filter(|id| !ids.contains(id)));
    }
    if style.components.iter().any(|c| removed.contains(&c.anchor_component)) {
        return Err(invalid("a label style component is anchored to a removed one"));
    }
    let node = read_node(doc, collection).ok_or_else(|| invalid("label style collection cannot be read"))?;
    if node.names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err(invalid("a label style of that name exists"));
    }
    let id = node.children.iter().map(|c| c.0 as u32).filter(|k| *k & 0xFFFF_0000 == FIRST_LABEL_STYLE_ID & 0xFFFF_0000).max().map_or(FIRST_LABEL_STYLE_ID, |k| k + 1);
    let (data, start, end) = src.main_stream().ok_or_else(|| invalid("label style record cannot be read"))?;
    let class = crate::classes::aec::civil::style::class_layout(data, start, end).ok_or_else(|| invalid("label style record cannot be read"))?.0;
    let (src_id, rest) = head(doc, source, class).ok_or_else(|| invalid("label style with child styles cannot be copied"))?;
    let typed = src.typed_handles();
    let strings = src.decode().strings;
    let reactors = src.reactors.clone();
    let comps = src.label_style_components();
    // The written components: the source's (but the removed ones), then
    // the added text, line and block ones; each with the record it copies
    // (a text component of the style for an added line or block), its
    // values and, for an added one, its new id.
    let mut by_id: Vec<LabelTextComponent> = style.components.iter().filter(|c| c.id != 0).cloned().collect();
    let mut plan: Vec<(Handle, Option<Edit>, Option<u32>)> = Vec::new();

    let mut source_text = source_ids.iter();
    let mut skeleton = None;
    for c in &comps {
        if is_text(doc, *c) {
            let id = *source_text.next().ok_or_else(|| invalid("label style components changed"))?;
            skeleton.get_or_insert(Handle::new(*c));
            if let Some(i) = by_id.iter().position(|e| e.id == id) {
                plan.push((Handle::new(*c), Some(Edit::Text(by_id.remove(i))), None));
            }
        } else {
            let dxf = object(doc, Handle::new(*c)).map(|o| o.dxf_name.clone()).unwrap_or_default();
            let id = head_id(doc, Handle::new(*c));
            let edit = match dxf.as_str() {
                "AECC_LABEL_RADIAL_LINE_STYLE" => style.lines.iter().find(|l| Some(l.id) == id).cloned().map(Edit::Line),
                "AECC_LABEL_BLOCK_STYLE" => style.blocks.iter().find(|b| Some(b.id) == id).cloned().map(Edit::Block),
                "AECC_LABEL_TICK_STYLE" => style.ticks.iter().find(|t| Some(t.id) == id).cloned().map(Edit::Tick),
                "AECC_LABEL_VECTOR_ARROW_STYLE" => style.arrows.iter().find(|a| Some(a.id) == id).cloned().map(Edit::Arrow),
                d if d.starts_with("AECC_LABEL_TEXT_ITERATOR") => style.iterators.iter().find(|i| Some(i.text.id) == id).cloned().map(Edit::Iterator),
                _ => None,
            };
            let kind = if dxf.starts_with("AECC_LABEL_TEXT_ITERATOR") { "AECC_LABEL_TEXT_ITERATOR" } else { dxf.as_str() };
            let slot = ["AECC_LABEL_RADIAL_LINE_STYLE", "AECC_LABEL_BLOCK_STYLE", "AECC_LABEL_TICK_STYLE", "AECC_LABEL_VECTOR_ARROW_STYLE", "AECC_LABEL_TEXT_ITERATOR"].iter().position(|d| *d == kind);
            let gone = edit.is_none() && slot.is_some_and(|k| id.is_some_and(|id| source_others[k].contains(&id)));
            if !gone {
                plan.push((Handle::new(*c), edit, None));
            }
        }
    }
    let mut next_id = comps.iter().filter_map(|c| head_id(doc, Handle::new(*c))).filter(|k| *k & 0xFFFF_0000 == FIRST_COMPONENT_ID & 0xFFFF_0000).max().map_or(FIRST_COMPONENT_ID, |k| k + 1);
    for c in style.components.iter().filter(|c| c.id == 0) {
        let source = skeleton.ok_or_else(|| invalid("a label style without text components takes no new one"))?;
        plan.push((source, Some(Edit::Text(c.clone())), Some(next_id)));
        next_id += 1;
    }
    let named = style.lines.iter().filter(|l| l.id == 0).cloned().map(Edit::Line).chain(style.ticks.iter().filter(|t| t.id == 0).cloned().map(Edit::Tick)).chain(style.arrows.iter().filter(|a| a.id == 0).cloned().map(Edit::Arrow));
    for e in named {
        let source = skeleton.ok_or_else(|| invalid("a label style without text components takes no new line, tick or arrow"))?;
        plan.push((source, Some(e), Some(next_id)));
        next_id += 1;
    }
    let first_block = comps.iter().filter(|c| object(doc, Handle::new(**c)).is_some_and(|o| o.dxf_name == "AECC_LABEL_BLOCK_STYLE")).filter_map(|c| head_id(doc, Handle::new(*c))).filter(|k| !text_id(*k)).max().map_or(FIRST_BLOCK_ID, |k| k.max(FIRST_BLOCK_ID - 1) + 1);
    for (b, next_block) in style.blocks.iter().filter(|b| b.id == 0).zip(first_block..) {
        let source = skeleton.ok_or_else(|| invalid("a label style without text components takes no new block"))?;
        plan.push((source, Some(Edit::Block(b.clone())), Some(next_block)));
    }

    let handle = doc.allocate_handle();
    let new_comps: Vec<Handle> = plan.iter().map(|_| doc.allocate_handle()).collect();
    fields.set_entries(new_comps.len());
    if band_copy {
        fields.set_band_copy();
    }
    let base = crate::classes::aec::civil::label_style::BASE_REFS;
    let mut values: Vec<u64> = typed[own..own + base].iter().map(|r| r.0).collect();
    fields.set_settings(&style.settings, &mut values);
    let mut refs: Vec<Ref> = typed[..own].iter().map(|r| Ref(kind(r.1), r.0)).collect();
    refs.extend(typed[own..own + base].iter().zip(&values).map(|(r, v)| Ref(kind(r.1), *v)));
    // Three lists of the components and a closing null reference.
    for k in [DwgReferenceType::HardPointer, DwgReferenceType::HardOwnership, DwgReferenceType::SoftPointer] {
        refs.extend(new_comps.iter().map(|h| Ref(k, h.value())));
    }
    refs.push(Ref(DwgReferenceType::HardPointer, 0));
    let own_texts = if text_id(src_id) { 2 } else { 1 };
    let mut texts = vec![name.to_string(), String::new()];
    texts.extend(strings.get(own_texts..).unwrap_or_default().iter().cloned());
    put_object(doc, "AECC_LABEL_COLLECTOR_STYLE", handle, collection, reactors, |w| {
        w.write_bit_long(id as i32);
        w.write_bit_long(0);
        bits(w, &rest);
        fields.write(w);
    }, Body { refs, strings: texts })?;
    for ((source, comp, id), new) in plan.iter().zip(&new_comps) {
        copy_component(doc, *source, *new, handle, comp.as_ref(), *id)?;
    }
    add_node_child(doc, collection, id as i32, handle, name)?;
    Ok(handle)
}

/// Writes the edited settings and component values of `edit` over the
/// label style `style` in place — the application's typed Properties
/// edits (captured on Civil 3D 2027, 2026-12-12: the parcel line label
/// style's visible flag, one mask bit, with the style record's stamps,
/// name, texts and component references all carried). The style keeps
/// its component set: every component of the source, in its order,
/// values only — a component added, removed or reordered is the copy
/// writer's [`add_label_style`]. A component whose values changed is
/// rewritten with its own head, owner and texts; a component RENAME is
/// refused on the measured id block (the session counter, not derivable
/// from the file). The style record is rewritten with the settings.
/// Nothing is written when `edit` changes nothing, and a failure
/// restores everything already written.
pub fn set_label_style(doc: &mut CadDocument, style: Handle, edit: impl FnOnce(&mut LabelStyle)) -> Result<(), DxfError> {
    let bad = || invalid("not a label style this crate reads");
    let src = object(doc, style).ok_or_else(bad)?;
    if src.label_fields(true).is_none() {
        return Err(bad());
    }
    let source = label_style(doc, style).ok_or_else(|| invalid("label style components cannot be read"))?;
    let mut edited = source.clone();
    edit(&mut edited);
    let ids = |s: &LabelStyle| [
        s.components.iter().map(|c| c.id).collect::<Vec<_>>(),
        s.lines.iter().map(|l| l.id).collect::<Vec<_>>(),
        s.blocks.iter().map(|b| b.id).collect::<Vec<_>>(),
        s.ticks.iter().map(|t| t.id).collect::<Vec<_>>(),
        s.arrows.iter().map(|a| a.id).collect::<Vec<_>>(),
        s.iterators.iter().map(|i| i.text.id).collect::<Vec<_>>(),
    ];
    if ids(&edited) != ids(&source) {
        return Err(invalid("a label style's components are added, removed or reordered: copy the style (add_label_style) to change its component set"));
    }
    // A component rename is refused on the measured id: the
    // application's typed Name edit converts a property-id text component
    // to a named form whose head takes a FRESH text id from the
    // application's id block — session state ahead of the file (captured
    // CV_NAME, Civil 3D 2027: the capture took 0x80001c56 while the
    // file-derivable next id is 0x80001bc6; no key between them exists in
    // the drawing's trees), the same session counter the new-style
    // writer's keys named. What lifts the refusal: a capture of a rename
    // in a session freshly opened on the drawing, or the id block's
    // live state.
    for (e, s) in edited.components.iter().zip(&source.components) {
        if e.name != s.name {
            return Err(invalid("a kept label style component keeps its name (the record's text); a rename needs the id block's session counter, not derivable from the file; copy the style to rename it"));
        }
        if e.anchor_point < -4 || e.anchor_point > 251 {
            return Err(invalid("a text component's anchor point must lie in -4..=251 (the record's stored byte)"));
        }
    }
    for (e, s) in edited.lines.iter().zip(&source.lines) {
        if e.name != s.name {
            return Err(invalid("a kept label line component keeps its name (the record's text); copy the style to rename it"));
        }
    }
    for (e, s) in edited.ticks.iter().zip(&source.ticks) {
        if e.name != s.name {
            return Err(invalid("a kept label tick component keeps its name (the record's text); copy the style to rename it"));
        }
    }
    for (e, s) in edited.arrows.iter().zip(&source.arrows) {
        if e.name != s.name {
            return Err(invalid("a kept label arrow component keeps its name (the record's text); copy the style to rename it"));
        }
    }
    if [edited.settings.text_style, edited.settings.layer, edited.settings.leader.arrowhead_block, edited.settings.leader.linetype, edited.settings.dragged.linetype].contains(&Some(0)) {
        return Err(invalid("a handle of 0 reads back as the label style defaults' value: leave it None"));
    }
    if edited == source {
        return Ok(());
    }
    // A rewritten component keeps its owner: the child record's owner
    // slot is the collector's own handle (the application's stages carry
    // it; the collector's owner would be the label collection).
    let owner = style.value();
    let comps = src.label_style_components();
    let mut writes: Vec<(Handle, Edit)> = Vec::new();
    for h in comps.iter() {
        let comp = Handle::new(*h);
        let o = object(doc, comp).ok_or_else(bad)?;
        let Some(id) = head_id(doc, comp) else { return Err(bad()) };
        let found = match o.dxf_name.as_str() {
            "AECC_LABEL_TEXT_STYLE" => edited.components.iter().find(|c| c.id == id).map(|c| Edit::Text(c.clone())),
            "AECC_LABEL_RADIAL_LINE_STYLE" => edited.lines.iter().find(|l| l.id == id).map(|l| Edit::Line(l.clone())),
            "AECC_LABEL_BLOCK_STYLE" => edited.blocks.iter().find(|b| b.id == id).map(|b| Edit::Block(b.clone())),
            "AECC_LABEL_TICK_STYLE" => edited.ticks.iter().find(|t| t.id == id).map(|t| Edit::Tick(t.clone())),
            "AECC_LABEL_VECTOR_ARROW_STYLE" => edited.arrows.iter().find(|a| a.id == id).map(|a| Edit::Arrow(a.clone())),
            d if d.starts_with("AECC_LABEL_TEXT_ITERATOR") => edited.iterators.iter().find(|i| i.text.id == id).map(|i| Edit::Iterator(i.clone())),
            _ => None,
        };
        let unchanged = match (&found, o.dxf_name.as_str()) {
            (Some(Edit::Text(c)), _) => source.components.iter().any(|s| s == c),
            (Some(Edit::Line(l)), _) => source.lines.iter().any(|s| s == l),
            (Some(Edit::Block(b)), _) => source.blocks.iter().any(|s| s == b),
            (Some(Edit::Tick(t)), _) => source.ticks.iter().any(|s| s == t),
            (Some(Edit::Arrow(a)), _) => source.arrows.iter().any(|s| s == a),
            (Some(Edit::Iterator(i)), _) => source.iterators.iter().any(|s| s == i),
            _ => true,
        };
        if let (false, Some(e)) = (unchanged, found) {
            writes.push((comp, e));
        }
    }
    let collector = edited.settings != source.settings;
    if writes.is_empty() && !collector {
        return Ok(());
    }
    let mut done: Vec<(Handle, Vec<bool>, Body)> = Vec::new();
    for (h, e) in &writes {
        let (bits, body) = snapshot_record(doc, *h)?;
        if let Err(e) = rewrite_component(doc, *h, e, owner) {
            restore_records(doc, &done)?;
            return Err(e);
        }
        done.push((*h, bits, body));
    }
    if collector {
        let (bits, body) = snapshot_record(doc, style)?;
        if let Err(e) = write_collector_settings(doc, style, &edited.settings) {
            restore_records(doc, &done)?;
            return Err(e);
        }
        done.push((style, bits, body));
    }
    Ok(())
}

/// Removes the label style `style` out of its collection — the
/// application's typed `LabelStyleCollection.Remove` (captured on Civil 3D
/// 2027, 2026-12-13: the parcel line, parcel curve and point label styles
/// no label uses, each on a fresh scratch copy of the tutorial corpus's
/// Labels-Parcels.dwg, saved by the application; see the lane's
/// CAPTURE.md). The collection's record is rewritten without the style's
/// entry — its key, its soft ownership and its name string go, every other
/// entry, reference and text carried — and the style's record and the
/// component records it owns go.
///
/// Refused while an entity refers to the style or to a record it owns: the
/// application refuses the same way, its `Remove` throwing
/// `InvalidOperationException: Style is in use and cannot be deleted.`
/// (captured 2026-12-13 on a point label style a COGO point uses — the
/// drawing stays unmodified). A record of any other class than the root
/// settings node that refers to them is refused too (no capture of what
/// the application does with such a reference). The root settings node's
/// references are not use: the application removes the style while they
/// stand and the save leaves them nulled (captured in every stage: its
/// soft pointer to the removed style's text component record reads 0 in
/// the stage). Also refused for the collection's default-style pointer's
/// target: no capture of the application re-pointing it.
pub fn remove_label_style(doc: &mut CadDocument, style: Handle) -> Result<(), DxfError> {
    let bad = || invalid("not a label style this crate reads");
    if object(doc, style).and_then(|o| o.label_fields(true)).is_none() {
        return Err(bad());
    }
    let owner = object(doc, style).map(|o| o.owner).ok_or_else(bad)?;
    let node = read_node(doc, owner).ok_or_else(|| invalid("the style's collection record cannot be read"))?;
    if !node.children.iter().any(|c| c.1 == style.value()) {
        return Err(invalid("the style is not listed in its collection record"));
    }
    // The default-style pointer is one of the references after the
    // children's owners (captured: the application keeps it untouched
    // when it removes another style).
    if node.refs.iter().skip(node.children.len()).any(|r| r.1 == style.value()) {
        return Err(invalid("the style is the collection's default-style pointer's target: removing it needs a capture of the application re-pointing the pointer"));
    }
    let mut owned: Vec<Handle> = doc.objects.iter().filter_map(|(h, o)| matches!(o, crate::objects::ObjectType::Civil(a) if a.owner == style).then_some(*h)).collect();
    owned.sort();
    let gone = |v: u64| v == style.value() || owned.iter().any(|o| o.value() == v);
    let in_use = |h: &Handle| *h == style || *h == owner || owned.contains(h);
    // Entity users first (a refusal writes nothing), then the records:
    // the root settings node's references are nulled, any other record's
    // reference is a refusal (no capture of the application's way with
    // it). In handle order, so nothing depends on the map's order (the
    // #1110 rule).
    for e in doc.entities() {
        if let crate::entities::EntityType::Extended(x) = e {
            if let crate::entities::ExtendedEntityData::Civil(a) = &x.data {
                if in_use(&x.common.handle) {
                    continue;
                }
                if a.typed_handles().iter().any(|r| gone(r.0)) {
                    return Err(invalid(&format!("the label style is in use ({} at {:x} refers to it); remove its users first", a.dxf_name, x.common.handle.value())));
                }
            }
        }
    }
    let mut handles: Vec<Handle> = doc.objects.keys().copied().collect();
    handles.sort();
    let mut nulled: Vec<Handle> = Vec::new();
    for h in &handles {
        if in_use(h) {
            continue;
        }
        let Some(crate::objects::ObjectType::Civil(a)) = doc.objects.get(h) else { continue };
        if !a.typed_handles().iter().any(|r| gone(r.0)) {
            continue;
        }
        if a.dxf_name != "AECC_ROOT_SETTINGS_NODE" {
            return Err(invalid(&format!("the label style is referred to by record {} at {:x}; removing the style needs a capture of what the application does with that reference", a.dxf_name, h.value())));
        }
        nulled.push(*h);
    }
    // The settings nodes first (their rewrites are restorable), then the
    // collection, then the records that go. Nothing past the collection's
    // rewrite can fail, so an error leaves everything as it was read.
    let mut done: Vec<(Handle, Vec<bool>, Body)> = Vec::new();
    for h in &nulled {
        let snapshot = match snapshot_record(doc, *h) {
            Ok(s) => s,
            Err(e) => {
                restore_records(doc, &done)?;
                return Err(e);
            }
        };
        let mut write = || -> Result<(), DxfError> {
            let o = object(doc, *h).ok_or_else(|| invalid("settings record lost"))?.clone();
            let (data, start, end) = fields_of(&o).ok_or_else(|| invalid("settings record body cannot be read"))?;
            let run: String = (start..end).map(|p| if data[p / 8] >> (7 - p % 8) & 1 == 1 { '1' } else { '0' }).collect();
            let kind = |k: u8| match k {
                2 => DwgReferenceType::SoftOwnership,
                3 => DwgReferenceType::HardOwnership,
                4 => DwgReferenceType::SoftPointer,
                _ => DwgReferenceType::HardPointer,
            };
            let refs: Vec<Ref> = o.typed_handles().iter().map(|(v, k)| Ref(kind(*k), if gone(*v) { 0 } else { *v })).collect();
            let strings = o.decode().strings;
            rewrite_object(doc, *h, |w| bits(w, &run), Body { refs, strings })
        };
        if let Err(e) = write() {
            restore_records(doc, &done)?;
            return Err(e);
        }
        done.push((*h, snapshot.0, snapshot.1));
    }
    if let Err(e) = remove_node_child(doc, owner, style) {
        restore_records(doc, &done)?;
        return Err(e);
    }
    for h in &owned {
        doc.objects.remove(h);
    }
    doc.objects.remove(&style);
    Ok(())
}

/// A record's carried form: its field bits, references and texts.
fn snapshot_record(doc: &CadDocument, h: Handle) -> Result<(Vec<bool>, Body), DxfError> {
    let o = object(doc, h).ok_or_else(|| invalid("label style record lost"))?;
    let (data, start, end) = o.main_stream().ok_or_else(|| invalid("label style record cannot be read"))?;
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let refs = refs_of(o).ok_or_else(|| invalid("label style references cannot be read"))?;
    Ok((bits, Body { refs, strings: o.decode().strings }))
}

/// Writes back the records `done` carries (their bits, references and
/// texts as they were read).
fn restore_records(doc: &mut CadDocument, done: &[(Handle, Vec<bool>, Body)]) -> Result<(), DxfError> {
    for (h, bits, body) in done {
        let bits = bits.clone();
        let refs = body.refs.clone();
        let strings = body.strings.clone();
        rewrite_object(doc, *h, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    }
    Ok(())
}

/// Rewrites the collector `style`'s class data with `settings`; its head,
/// entries, component references, texts and stamps carried.
fn write_collector_settings(doc: &mut CadDocument, style: Handle, settings: &LabelStyleSettings) -> Result<(), DxfError> {
    let bad = || invalid("not a label style this crate reads");
    let src = object(doc, style).ok_or_else(bad)?;
    let (mut fields, own, _) = src.label_fields(true).ok_or_else(bad)?;
    let (data, start, end) = src.main_stream().ok_or_else(bad)?;
    let class = crate::classes::aec::civil::style::class_layout(data, start, end).ok_or_else(bad)?.0;
    let (src_id, rest) = head(doc, style, class).ok_or_else(|| invalid("a label style with child styles cannot be edited in place"))?;
    let typed = src.typed_handles();
    let mut values: Vec<u64> = typed[own..own + crate::classes::aec::civil::label_style::BASE_REFS].iter().map(|r| r.0).collect();
    fields.set_settings(settings, &mut values);
    let mut refs: Vec<Ref> = typed[..own].iter().map(|r| Ref(kind(r.1), r.0)).collect();
    refs.extend(typed[own..own + crate::classes::aec::civil::label_style::BASE_REFS].iter().zip(&values).map(|(r, v)| Ref(kind(r.1), *v)));
    refs.extend(typed[own + crate::classes::aec::civil::label_style::BASE_REFS..].iter().map(|r| Ref(kind(r.1), r.0)));
    let strings = src.decode().strings;
    rewrite_object(doc, style, |w| {
        w.write_bit_long(src_id as i32);
        w.write_bit_long(0);
        bits(w, &rest);
        fields.write(w);
    }, Body { refs, strings })
}

/// The values a component is written with.
enum Edit {    Text(LabelTextComponent),
    Line(LabelLineComponent),
    Block(LabelBlockComponent),
    Tick(LabelTickComponent),
    Arrow(LabelArrowComponent),
    Iterator(LabelIteratorComponent),
}

/// The id of a label style component record.
fn head_id(doc: &CadDocument, h: Handle) -> Option<u32> {
    let (data, start, end) = fields_of(object(doc, h)?)?;
    Some(crate::classes::aec::civil::bits::Bits::new(data, start, end).bit_long()? as u32)
}

/// Writes a copy of the component `source` as `handle`, owned by
/// `style`: a text component with the values of `c`, a component of
/// another kind as it is; with `new_id` a new text, line or block
/// component under that id (`source` a text component of the style).
fn copy_component(doc: &mut CadDocument, source: Handle, handle: Handle, style: Handle, edit: Option<&Edit>, new_id: Option<u32>) -> Result<(), DxfError> {
    if let (Some(id), Some(Edit::Line(_) | Edit::Block(_) | Edit::Tick(_) | Edit::Arrow(_))) = (new_id, edit) {
        return new_component(doc, source, handle, style, edit, id);
    }
    let (dxf, fields, body) = component_write(doc, source, edit, new_id, style.value())?;
    put_object(doc, &dxf, handle, style, Vec::new(), fields, body)
}

/// Rewrites the component `handle` in place with the values of `edit`,
/// its owner, texts and head carried.
fn rewrite_component(doc: &mut CadDocument, handle: Handle, edit: &Edit, owner: u64) -> Result<(), DxfError> {
    let (_, fields, body) = component_write(doc, handle, Some(edit), None, owner)?;
    rewrite_object(doc, handle, fields, body)
}

/// The record body of a copy or a rewrite of the component `source`
/// with the values of `edit` (under `new_id` when given): its head bits,
/// its class data with the edited values, its references with `owner` in
/// the owner slot, and its texts.
fn component_write(doc: &CadDocument, source: Handle, edit: Option<&Edit>, new_id: Option<u32>, owner: u64) -> Result<(String, impl FnOnce(&mut crate::io::dwg::dwg_stream_writers::DwgMergedWriter), Body), DxfError> {
    let c = match edit {
        Some(Edit::Text(c)) => Some(c),
        Some(Edit::Iterator(i)) => Some(&i.text),
        _ => None,
    };
    let src = object(doc, source).ok_or_else(|| invalid("label style component not found"))?;
    let dxf = src.dxf_name.clone();
    let (data, start, end) = src.main_stream().ok_or_else(|| invalid("label style component cannot be read"))?;
    let (class, own, text_keys) = crate::classes::aec::civil::style::class_layout(data, start, end).ok_or_else(|| invalid("label style component cannot be read"))?;
    let (source_id, rest) = head(doc, source, class).ok_or_else(|| invalid("label style component cannot be read"))?;
    let id = new_id.unwrap_or(source_id);
    let class_bits: String = (class..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect();
    let typed = src.typed_handles();
    let strings = src.decode().strings;
    let mut values: Vec<u64> = typed[own..].iter().map(|r| r.0).collect();
    let fields = match c {
        Some(c) => {
            let mut fields = src.label_fields(false).ok_or_else(|| invalid("not a label text component this crate reads"))?.0;
            if new_id.is_some() {
                fields.set_new_text_component(c);
            }
            fields.set_text_component(c, &mut values);
            if let Some(Edit::Iterator(LabelIteratorComponent { spiral_contents: Some(t), .. })) = edit {
                fields.set_spiral_contents(t);
            }
            Some(fields)
        }
        None => match edit {
            Some(Edit::Line(l)) => {
                let mut fields = src.label_component_fields(true).ok_or_else(|| invalid("not a label line component this crate reads"))?.0;
                fields.set_line_component(l, &mut values);
                Some(fields)
            }
            Some(Edit::Block(b)) => {
                let mut fields = src.label_component_fields(false).ok_or_else(|| invalid("not a label block component this crate reads"))?.0;
                fields.set_block_component(b, &mut values);
                Some(fields)
            }
            Some(Edit::Tick(t)) => {
                let mut fields = src.label_mark_fields(true).ok_or_else(|| invalid("not a label tick component this crate reads"))?.0;
                fields.set_tick_component(t, &mut values);
                Some(fields)
            }
            Some(Edit::Arrow(a)) => {
                let mut fields = src.label_mark_fields(false).ok_or_else(|| invalid("not a label arrow component this crate reads"))?.0;
                fields.set_arrow_component(a);
                Some(fields)
            }
            _ => None,
        },
    };
    if let Some(slot) = values.get_mut(crate::classes::aec::civil::label_style::REF_OWNER) {
        *slot = owner;
    }
    let mut refs: Vec<Ref> = typed[..own].iter().map(|r| Ref(kind(r.1), r.0)).collect();
    refs.extend(typed[own..].iter().zip(&values).map(|(r, v)| Ref(kind(r.1), *v)));
    let texts = match c {
        Some(c) => {
            let own_texts = if text_id(source_id) { 2 } else { 1 };
            let mut texts: Vec<String> = if text_id(id) { vec![c.name.clone().unwrap_or_default(), String::new()] } else { vec![String::new()] };
            texts.extend(strings.iter().skip(own_texts).take(text_keys).cloned());
            if text_id(c.anchor_component) {
                texts.push(c.anchor_name.clone().ok_or_else(|| invalid("an anchor component under a text id needs its name"))?);
            }
            texts
        }
        None => strings,
    };
    Ok((dxf, move |w: &mut crate::io::dwg::dwg_stream_writers::DwgMergedWriter| {
        w.write_bit_long(id as i32);
        w.write_bit_long(0);
        bits(w, &rest);
        match &fields {
            Some(f) => f.write(w),
            None => bits(w, &class_bits),
        }
    }, Body { refs, strings: texts }))
}

/// Writes a new line, block, tick or arrow component (`edit`) as
/// `handle`, owned by `style`, under `id`, as the label style editor adds
/// them (LC04 to LC06, TA000): the head of the style's text component
/// `skeleton`, the class data of a new component with the values of
/// `edit`, the references of the skeleton's base (none but its border
/// linetype: no owner, layer or block), a name under its text id and
/// empty users.
fn new_component(doc: &mut CadDocument, skeleton: Handle, handle: Handle, style: Handle, edit: Option<&Edit>, id: u32) -> Result<(), DxfError> {
    let bad = || invalid("label style component cannot be read");
    let src = object(doc, skeleton).ok_or_else(bad)?;
    let (data, start, end) = src.main_stream().ok_or_else(bad)?;
    let class = crate::classes::aec::civil::style::class_layout(data, start, end).ok_or_else(bad)?.0;
    let rest = head(doc, skeleton, class).ok_or_else(bad)?.1;
    let border = src.typed_handles().get(crate::classes::aec::civil::label_style::BASE_REFS - 3).map_or(0, |r| r.0);
    let line = matches!(edit, Some(Edit::Line(_)));
    let fields = match edit {
        Some(Edit::Tick(_)) => crate::classes::aec::civil::label_style::LabelFields::new_mark(true),
        Some(Edit::Arrow(_)) => crate::classes::aec::civil::label_style::LabelFields::new_mark(false),
        _ => crate::classes::aec::civil::label_style::LabelFields::new_component(line),
    };
    let mut fields = fields.ok_or_else(bad)?;
    let mut values = vec![0; if line { 9 } else { 10 }];
    values[crate::classes::aec::civil::label_style::BASE_REFS - 3] = border;
    let (dxf, texts) = match edit {
        Some(Edit::Line(l)) => {
            fields.set_line_component(l, &mut values);
            ("AECC_LABEL_RADIAL_LINE_STYLE", vec![l.name.clone().unwrap_or_default(), String::new(), String::new(), String::new(), String::new()])
        }
        Some(Edit::Block(b)) => {
            fields.set_block_component(b, &mut values);
            ("AECC_LABEL_BLOCK_STYLE", vec![String::new(); 3])
        }
        Some(Edit::Tick(t)) => {
            fields.set_tick_component(t, &mut values);
            ("AECC_LABEL_TICK_STYLE", vec![t.name.clone().unwrap_or_default(), String::new(), String::new(), String::new()])
        }
        Some(Edit::Arrow(a)) => {
            fields.set_arrow_component(a);
            ("AECC_LABEL_VECTOR_ARROW_STYLE", vec![a.name.clone().unwrap_or_default(), String::new(), String::new(), String::new()])
        }
        _ => return Err(bad()),
    };
    let mut refs = vec![Ref(DwgReferenceType::SoftPointer, values[0])];
    refs.extend(values[1..].iter().map(|v| Ref(DwgReferenceType::HardPointer, *v)));
    put_object(doc, dxf, handle, style, Vec::new(), |w| {
        w.write_bit_long(id as i32);
        w.write_bit_long(0);
        bits(w, &rest);
        fields.write(w);
    }, Body { refs, strings: texts })
}

/// [`add_label_style`] from the drawing's default point label style
/// (written with the default label styles when the drawing lacks them).
pub fn add_point_label_style(doc: &mut CadDocument, name: &str, edit: impl FnOnce(&mut LabelStyle)) -> Result<Handle, DxfError> {
    ensure_label_styles(doc)?;
    let source = default_label_style(doc, POINT_LABELS).ok_or_else(|| invalid("drawing has no default point label style"))?;
    add_label_style(doc, Handle::new(source), name, edit)
}


/// The label kinds [`add_new_label_style`] creates without a source
/// style.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NewLabelKind {
    /// A parcel segment line label style.
    ParcelLine,
    /// A parcel segment curve label style.
    ParcelCurve,
    /// A parcel area label style.
    ParcelArea,
    /// A COGO point label style.
    Point,
    /// An alignment major station label style.
    AlignmentMajorStation,
    /// A general note label style.
    GeneralNote,
    /// A general line label style.
    GeneralLine,
    /// A general curve label style.
    GeneralCurve,
    /// A general link label style.
    GeneralLink,
    /// A general marker label style.
    GeneralMarker,
    /// A general shape label style.
    GeneralShape,
    /// An alignment line label style.
    AlignmentLine,
    /// An alignment curve label style.
    AlignmentCurve,
    /// An alignment geometry point label style.
    AlignmentGeometryPoint,
    /// An alignment minor station label style.
    AlignmentMinorStation,
    /// An alignment point of intersection label style.
    AlignmentPointOfIntersection,
    /// An alignment spiral label style.
    AlignmentSpiral,
    /// An alignment station equation label style.
    AlignmentStationEquation,
    /// An alignment station offset label style.
    AlignmentStationOffset,
    /// An alignment design speed label style.
    AlignmentDesignSpeed,
    /// An alignment cant critical point label style.
    AlignmentCantCriticalPoint,
    /// An alignment superelevation critical point label style.
    AlignmentSuperelevationCriticalPoint,
    /// An alignment tangent intersection label style.
    AlignmentTangentIntersection,
    /// An alignment vertical geometry point label style.
    AlignmentVerticalGeometryPoint,
    /// A catchment area label style.
    CatchmentArea,
    /// A catchment flow segment label style.
    CatchmentFlowSegment,
    /// An intersection location label style.
    IntersectionLocation,
    /// A match line left label style.
    MatchLineLeft,
    /// A match line right label style.
    MatchLineRight,
    /// A pressure or gravity pipe plan profile label style.
    PipePlanProfile,
    /// A pressure or gravity pipe cross profile label style.
    PipeCrossProfile,
    /// A pressure or gravity pipe cross section label style.
    PipeCrossSection,
    /// A profile line label style.
    ProfileLine,
    /// A profile curve label style.
    ProfileCurve,
    /// A profile grade break label style.
    ProfileGradeBreak,
    /// A profile grade break label style over the profile's data
    /// bands (the application's `GradeBreadLabelStyles`, which is
    /// read from the same collection as
    /// [`NewLabelKind::ProfileGradeBreak`]'s).
    ProfileGradeBread,
    /// A profile horizontal geometry point label style.
    ProfileHorizontalGeometryPoint,
    /// A profile major station label style.
    ProfileMajorStation,
    /// A profile minor station label style.
    ProfileMinorStation,
    /// A profile view station elevation label style.
    ProfileViewStationElevation,
    /// A profile view depth label style.
    ProfileViewDepth,
    /// A profile view projection label style.
    ProjectionProfileView,
    /// A section view projection label style.
    ProjectionSectionView,
    /// A sample line label style.
    SampleLine,
    /// A section segment label style.
    SectionSegment,
    /// A section grade break label style.
    SectionGradeBreak,
    /// A section major offset label style.
    SectionMajorOffset,
    /// A section minor offset label style.
    SectionMinorOffset,
    /// A section corridor point label style.
    SectionCorridorPoint,
    /// A section view offset elevation label style.
    SectionViewOffsetElevation,
    /// A section view grade label style.
    SectionViewGrade,
    /// A pipe structure label style.
    Structure,
    /// A surface contour label style.
    SurfaceContour,
    /// A surface slope label style.
    SurfaceSlope,
    /// A surface spot elevation label style.
    SurfaceSpotElevation,
    /// A surface watershed label style.
    SurfaceWatershed,
    /// A survey line label style.
    SurveyLine,
    /// A survey curve label style.
    SurveyCurve,
    /// A survey figure label style.
    SurveyFigure,
    /// A view frame label style.
    ViewFrame,
}

/// The two date keys of a new style's and its components' key blocks;
/// their FILETIME values are written as the time of writing.
const DATE_CREATED: i32 = 0x1600_101F;
const DATE_MODIFIED: i32 = 0x1600_101E;

/// One default text component of the application's new-style record of a
/// label kind: its id and name, its key-block bits around the two date
/// keys, and its class data (the application's record of the kind the
/// typed label style collections `Add` writes, captured 2026-12-12; the
/// metric form — the application scales the default component geometry
/// with the drawing's units, other unit systems set the values).
pub(super) struct NewComponent {
    pub(super) id: u32,
    /// The component's name, empty when its id carries no name text.
    pub(super) name: &'static str,
    /// Which record the component is (its dxf: the reader reads it
    /// back as a text, arrow, line or iterator component).
    pub(super) kind: CompKind,
    /// The component's string list: its name slot (the component's own
    /// name when the edit gives none), empty texts, and the record's
    /// constants (an anchor's name, the collection defaults).
    pub(super) texts: &'static [CompText],
    pub(super) head: &'static [(usize, &'static str)],
    pub(super) class: (usize, &'static str),
    /// The record's class data in the drawing's unitless form
    /// (`InsUnits` 0 — the application scales the default component
    /// geometry with the drawing's units; captured for the point kind
    /// and the alignment major-station component, whose records carry
    /// scaled constants or shorter property lists; the other kinds'
    /// captured records are identical in both forms). The tuple is the
    /// class data's end bit offset in the alternate and its hex.
    pub(super) unitless: Option<(usize, &'static str)>,
    /// The CREATED style's component class in the drawing's unitless
    /// form when it differs from `unitless` (the alignment
    /// major-station's created record keeps the metric structure with
    /// scaled constants where its collection default's is the shorter
    /// captured form; captured in D). The created records of the other
    /// kinds scale like their collection defaults.
    pub(super) created_unitless: Option<(usize, &'static str)>,
}

/// The application's new-style record of a label kind: the label root
/// and collection keys under the label node (style tree key 3), the id
/// the application gives the first style of the kind (it continues
/// sequentially, shared by all kinds), the labelled class' name (the
/// style's third key text), the style's key-block runs around the two
/// date keys, its class data, and its default text components.
pub(super) struct NewTemplate {
    /// The keys from the label node down to the kind's collection (its
    /// root's key first; the General collections hang directly under
    /// the label node and carry no root key).
    pub(super) chain: &'static [i32],
    pub(super) first_id: u32,
    pub(super) class_text: &'static str,
    /// The style's string list: its name, empty texts, the labelled
    /// class' name, and the record's constants.
    pub(super) texts: &'static [StyleText],
    pub(super) head: &'static [(usize, &'static str)],
    pub(super) class: (usize, &'static str),
    /// The style's class data in the drawing's unitless form (see
    /// `NewComponent::unitless`).
    pub(super) unitless: Option<(usize, &'static str)>,
    pub(super) components: &'static [NewComponent],
}

/// What a new-style component record is: a text component, a direction
/// arrow (a mark), a radial line, or a text iterator (plain or over
/// curves and spirals).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum CompKind {
    Text,
    Arrow,
    Line,
    Iterator,
    CurveIterator,
}

/// A slot of a new-style component's string list: the component's name,
/// an empty text, or a constant of the record (an anchor's name, the
/// collection defaults).
pub(super) enum CompText {
    Name,
    Empty,
    Text(&'static str),
}

/// A slot of a new style's string list: the style's name, an empty
/// text, the labelled class' name, or a constant of the record.
pub(super) enum StyleText {
    Name,
    Empty,
    ClassText,
    Text(&'static str),
}

const PARCELLINE_C0: NewComponent = NewComponent { id: 0x1000b02b, name: "", kind: CompKind::Text, texts: &[CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (1077, "a63fffffc00e0800d0749692002c80022a40a947d3f355e3a49a41fc3e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f93c4c003c005b0031003600380030003100370039003800280032003500390033007c0032003800300033007c00320038003100370029005d003e000000a41d0550"), unitless: Some((1077, "a63fffffc00e0800d0749692002c80022a40a94088888888888b09fc044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f93c4c003c005b0031003600380030003100370039003800280032003500390033007c0032003800300033007c00320038003100370029005d003e000000a41d0550")) , created_unitless: None };
const PARCELLINE_C1: NewComponent = NewComponent { id: 0xcd7, name: "", kind: CompKind::Arrow, texts: &[CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (708, "a63fffffc00e0800d0749692002c80022a406947d3f355e3a49bc1fc3e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a91f9010f37d3e365dba08fe3e9f9aaf1d24da0fea"), unitless: Some((708, "a63fffffc00e0800d0749692002c80022a40694088888888888c89fc044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a91f90126a666666666664fe044444444444604fea")) , created_unitless: None };
const PARCELLINE_C2: NewComponent = NewComponent { id: 0x8000040d, name: "Bearing", kind: CompKind::Text, texts: &[CompText::Name, CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (1861, "a63fffffc00e0800d0749692002c80022a406947d3f355e3a49a41fc3e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f99e3c005b0033003300350037003900300030003900280032003100340035007c0032003400370030007c0032003300390031007c0032003400330033007c0032003500340039007c0032003400350030007c0032003600300039007c0032003600350037007c0032003700300036007c0032003700380035007c0032003700300038007c0032003800300033007c00320038003100370029005d003e000000a41d0550"), unitless: Some((1861, "a63fffffc00e0800d0749692002c80022a40694088888888888b09fc044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f99e3c005b0033003300350037003900300030003900280032003100340035007c0032003400370030007c0032003300390031007c0032003400330033007c0032003500340039007c0032003400350030007c0032003600300039007c0032003600350037007c0032003700300036007c0032003700380035007c0032003700300037007c0032003800300033007c00320038003100370029005d003e000000a41d0550")) , created_unitless: None };
const PARCELLINE_C3: NewComponent = NewComponent { id: 0xc43, name: "", kind: CompKind::Text, texts: &[CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (1461, "a63fffffc00e0800d0749692002c80022a406947d3f355e3a49a45fc3e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f96c3c005b0033003300350039003500330039003300280032003000390038007c0032003300380038007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e000000a4050550"), unitless: Some((1461, "a63fffffc00e0800d0749692002c80022a40694088888888888b0dfc044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f96c3c005b0033003300350039003500330039003300280032003000390037007c0032003300380038007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e000000a4050550")) , created_unitless: None };
const PARCELLINE: NewTemplate = NewTemplate { chain: &[2, 251704371], first_id: 0x80001406, class_text: "AeccDbLotLine", texts: &[StyleText::Name, StyleText::Empty, StyleText::Empty, StyleText::Empty, StyleText::ClassText], head: &[(79, "a0a04080002020200008"), (34, "068400010"), (29, "480d5550")], class: (893, "a60ced0003ce0800d0749692002c80022a4069543e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aaa54400000060001fffffffe822094003fffffc02a202825000ffffff00a8812094003fffffc02a206825000ffffff00a8822090"), unitless: Some((893, "a60ced0003ce0800d0749692002c80022a406954044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aaa54400000060001fffffffe822094003fffffc02a202825000ffffff00a8812094003fffffc02a206825000ffffff00a8822090")), components: &[PARCELLINE_C0, PARCELLINE_C1, PARCELLINE_C2, PARCELLINE_C3] };
const PARCELCURVE_C0: NewComponent = NewComponent { id: 0x1000b02b, name: "", kind: CompKind::Text, texts: &[CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (1077, "a63fffffc00e0800d0749692002c80022a40a947d3f355e3a49a41fc3e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f93c43003c005b0031003600380030003500380038003900280032003500390033007c0032003800300033007c00320038003100370029005d003e000000a41d0550"), unitless: Some((1077, "a63fffffc00e0800d0749692002c80022a40a94088888888888b09fc044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f93c43003c005b0031003600380030003500380038003900280032003500390033007c0032003800300033007c00320038003100370029005d003e000000a41d0550")) , created_unitless: None };
const PARCELCURVE_C1: NewComponent = NewComponent { id: 0x800007e0, name: "Distance and Radius", kind: CompKind::Text, texts: &[CompText::Name, CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (2405, "a63fffffc00e0800d0749692002c80022a406947d3f355e3a49a45fc3e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9e24c003d003c005b0033003300350039003500330039003300280032003000390038007c0032003300380038007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e002c00200052003d003c005b0033003300350038003300310030003700280032003000390038007c0032003300380038007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e000000a40505d0"), unitless: Some((2405, "a63fffffc00e0800d0749692002c80022a40694088888888888b0dfc044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9e24c003d003c005b0033003300350039003500330039003300280032003000390037007c0032003300380038007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e002c00200052003d003c005b0033003300350038003300310030003700280032003000390037007c0032003300380038007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e000000a40505d0")) , created_unitless: None };
const PARCELCURVE: NewTemplate = NewTemplate { chain: &[2, 251704372], first_id: 0x80001407, class_text: "AeccDbLotLine", texts: &[StyleText::Name, StyleText::Empty, StyleText::Empty, StyleText::Empty, StyleText::ClassText], head: &[(79, "a0a04080002020200008"), (34, "068400010"), (29, "480d5550")], class: (745, "a60d2d0003ce0800d0749692002c80022a4069543e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aaa54400000060001fffffffe812094003fffffc02a202825000ffffff00a8812050"), unitless: Some((745, "a60d2d0003ce0800d0749692002c80022a406954044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aaa54400000060001fffffffe812094003fffffc02a202825000ffffff00a8812050")), components: &[PARCELCURVE_C0, PARCELCURVE_C1] };
const PARCELAREA_C0: NewComponent = NewComponent { id: 0xc45, name: "", kind: CompKind::Text, texts: &[CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (1861, "a63fffffc00e0800d0749692002c80022a4069543e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9a63c005b003100360037003700370036003200350039002800320034003400390029005d003e000d005c005000410072006500610020003a0020003c005b0033003300350038003700320030003300280032003100390034007c0032003300380037007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e000000a4110550"), unitless: Some((1861, "a63fffffc00e0800d0749692002c80022a406954044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9a63c005b003100360037003700370036003200350039002800320034003400390029005d003e000d005c005000410072006500610020003a0020003c005b0033003300350038003700320030003300280032003100390033007c0032003300380037007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e000000a4110550")) , created_unitless: None };
const PARCELAREA: NewTemplate = NewTemplate { chain: &[2, 251704370], first_id: 0x80001408, class_text: "AeccDbFace", texts: &[StyleText::Name, StyleText::Empty, StyleText::Empty, StyleText::Empty, StyleText::ClassText], head: &[(79, "a0a04080002020200008"), (34, "068400010"), (29, "480d5550")], class: (671, "a60cad0003ce0800d0749692002c80022a4069543e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aa854400000060001fffffffe80a094003fffffc02a20280c"), unitless: Some((671, "a60cad0003ce0800d0749692002c80022a406954044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aa854400000060001fffffffe80a094003fffffc02a20280c")), components: &[PARCELAREA_C0] };
const POINT_C0: NewComponent = NewComponent { id: 0x1005001, name: "", kind: CompKind::Text, texts: &[CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (949, "a63fffffc00e0800d074969002500002012c40022a4069543e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9303c005b0031003600370039003700360039003700280032003800300033007c00320038003100370029005d003e000000a4190450"), unitless: Some((949, "a63fffffc00e0800d074969002500002012c40022a406954044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9303c005b0031003600370039003700360039003700280032003800300033007c00320038003100370029005d003e000000a4190450")) , created_unitless: None };
const POINT_C1: NewComponent = NewComponent { id: 0x2005002, name: "", kind: CompKind::Text, texts: &[CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (1461, "a63fffffc00e0800d0749692026c40022a40687d3f355e3a49a41fd43e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f96c3c005b0033003300350037003400390031003400280032003000390038007c0032003300380038007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e000000a40d0450"), unitless: Some((1461, "a63fffffc00e0800d0749692026c40022a4068088888888888b09fd4044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f96c3c005b0033003300350037003400390031003400280032003000390037007c0032003300380038007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003800300033007c00320038003100370029005d003e000000a40d0450")) , created_unitless: None };
const POINT_C2: NewComponent = NewComponent { id: 0x8000034f, name: "Point Description", kind: CompKind::Text, texts: &[CompText::Name, CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (861, "a63fffffc00e0800d07496900250000202ac40022a4069543e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9263c005b00360037003100320039003300340038002800320034003400390029005d003e000000a90450"), unitless: Some((861, "a63fffffc00e0800d07496900250000202ac40022a406954044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9263c005b00360037003100320039003300340038002800320034003400390029005d003e000000a90450")) , created_unitless: None };
const POINT: NewTemplate = NewTemplate { chain: &[275, 268481548], first_id: 0x80001409, class_text: "AeccDbCogoPoint", texts: &[StyleText::Name, StyleText::Empty, StyleText::Empty, StyleText::Empty, StyleText::ClassText], head: &[(79, "a0a04080002020200008"), (34, "068400010"), (29, "480d5550")], class: (819, "a6032d00040e0800d0749692002c80022a4069543e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aa854400000060001fffffffe81a094003fffffc02a202825000ffffff00a8812094003fffffc02a20681c"), unitless: Some((819, "a6032d00040e0800d0749692002c80022a406954044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aa854400000060001fffffffe81a094003fffffc02a202825000ffffff00a8812094003fffffc02a20681c")), components: &[POINT_C0, POINT_C1, POINT_C2] };
const ALIGNMENTMAJORSTATION_C0: NewComponent = NewComponent { id: 0xc4c, name: "", kind: CompKind::Text, texts: &[CompText::Empty, CompText::Empty, CompText::Empty], head: &[(79, "a0804080002020200008"), (0, ""), (29, "480d5550")], class: (1941, "a63fffffc00e0800d0749692082c40022a406947d3f355e3a49a41fc3e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9a83c005b0033003300360030003700370031003200280032003000390038007c0032003400370034007c0032003300380037007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003600370034007c0032003600380039007c0032003700300036007c0032003700320031007c0032003700300037007c0032003800300033007c00320038003100370029005d003e000000a41d0550"), unitless: Some((1381, "a63fffffc00e0800d0749692082c40022a40694088888888888b09fc044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9623c005b0033003300360030003700370031003200280032003000380031007c0032003300380035007c0032003600300039007c0032003600350037007c0032003700320031007c0032003800300033007c00320038003100370029005d003e000000a41d0550")) , created_unitless: Some((1941, "a63fffffc00e0800d0749692082c40022a40694088888888888b09fc044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40a93f9a83c005b0033003300360030003700370031003200280032003000390037007c0032003400370034007c0032003300380037007c0032003400330033007c0032003500390033007c0032003600300039007c0032003600350037007c0032003600370034007c0032003600380039007c0032003700300036007c0032003700320031007c0032003700300037007c0032003800300033007c00320038003100370029005d003e000000a41d0550")) };
const ALIGNMENTMAJORSTATION: NewTemplate = NewTemplate { chain: &[37, 251704321], first_id: 0x8000140a, class_text: "AeccDbAlignment", texts: &[StyleText::Name, StyleText::Empty, StyleText::Empty, StyleText::Empty, StyleText::ClassText], head: &[(79, "a0a04080002020200008"), (34, "068400010"), (29, "480d5550")], class: (671, "a6006d0003ce0800d0749692002c80022a4069543e9f9aaf1d24d20fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aa854400000060001fffffffe80a094003fffffc02a20280c"), unitless: Some((671, "a6006d0003ce0800d0749692002c80022a406954044444444444584fc28000000c0003fffffffe00000030000ffffffffa00000030000ffffffff40aa854400000060001fffffffe80a094003fffffc02a20280c")), components: &[ALIGNMENTMAJORSTATION_C0] };

/// This module's five kinds' templates (the other 55 are
/// [`super::label_style_more_kinds::MORE_TEMPLATES`]: every kind's
/// collection takes part in the shared id block's scan).
const FIVE_TEMPLATES: [&NewTemplate; 5] = [&PARCELLINE, &PARCELCURVE, &PARCELAREA, &POINT, &ALIGNMENTMAJORSTATION];


/// Writes a label style `name` of `kind` without a source style: the
/// application's new-style record of the kind (the record its typed
/// collections `LabelStyleCollection.Add(name)` write, captured from
/// Civil 3D 2027 — the labelempty round's stages A/B/D for the parcel,
/// point and alignment major-station kinds, the labelempty2 round's
/// drawing E2 for the other 55 kinds the typed label-style tree
/// offers; see the lanes' CAPTURE.md) with the settings and text
/// components `edit` gives. A label root or collection of the kind's
/// chain the drawing lacks is created first, with the collection's
/// default style, exactly as the application writes them around a
/// first style of a kind ([`ensure_label_style_collection`]; a drawing
/// the crate builds from nothing holds none beyond the point,
/// sample-line and profile ones).
///
/// The defaults are the application's metric forms: the application
/// scales the default component geometry with the drawing's units and
/// writes label property codes that follow its state (the captured
/// `Bearing` contents differ between the tutorial corpus and a fresh
/// drawing), so other forms set the values through `edit`.
///
/// The style's id is the next key of the shared block the application
/// numbers all kinds' created styles in (captured: the adds line,
/// curve, area, point, alignment major in that order took
/// 0x80001406..0a in three independent drawings — one counter over
/// the kinds' collections, not one per collection): the largest key at
/// or above 0x80001406 in any kind's collection, plus one, or
/// 0x80001406 itself. The application has also been captured starting
/// the block higher (a long-lived session continues its own counter
/// over a free block — the labelempty2 RUNLOG); the keys a file
/// carries cannot tell, so the writer keeps the file-derivable rule.
///
/// `edit` keeps the kind's default component set: adding, removing or
/// reordering a component of a new style, adding a block or tick
/// component, and editing the kind's default direction arrows, line
/// components or text iterators are refused (no record of the
/// application doing them to a new style is on record; the capture
/// that decides each is named in the module's style). Everything is
/// qualified before the first write; a write that fails anyway
/// propagates its error. [`label_style`] reads the style back with the
/// written values.
pub fn add_new_label_style(doc: &mut CadDocument, kind: NewLabelKind, name: &str, edit: impl FnOnce(&mut LabelStyle)) -> Result<Handle, DxfError> {
    if name.trim().is_empty() {
        return Err(invalid("a label style needs a name"));
    }
    let t = match kind {
        NewLabelKind::ParcelLine => &PARCELLINE,
        NewLabelKind::ParcelCurve => &PARCELCURVE,
        NewLabelKind::ParcelArea => &PARCELAREA,
        NewLabelKind::Point => &POINT,
        NewLabelKind::AlignmentMajorStation => &ALIGNMENTMAJORSTATION,
        NewLabelKind::GeneralNote => &super::label_style_more_kinds::GEN_NOTE,
        NewLabelKind::GeneralLine => &super::label_style_more_kinds::GEN_LINE,
        NewLabelKind::GeneralCurve => &super::label_style_more_kinds::GEN_CURVE,
        NewLabelKind::GeneralLink => &super::label_style_more_kinds::GEN_LINK,
        NewLabelKind::GeneralMarker => &super::label_style_more_kinds::GEN_MARKER,
        NewLabelKind::GeneralShape => &super::label_style_more_kinds::GEN_SHAPE,
        NewLabelKind::AlignmentLine => &super::label_style_more_kinds::ALN_LINE,
        NewLabelKind::AlignmentCurve => &super::label_style_more_kinds::ALN_CURVE,
        NewLabelKind::AlignmentGeometryPoint => &super::label_style_more_kinds::ALN_GEOMPT,
        NewLabelKind::AlignmentMinorStation => &super::label_style_more_kinds::ALN_MINORST,
        NewLabelKind::AlignmentPointOfIntersection => &super::label_style_more_kinds::ALN_POI,
        NewLabelKind::AlignmentSpiral => &super::label_style_more_kinds::ALN_SPIRAL,
        NewLabelKind::AlignmentStationEquation => &super::label_style_more_kinds::ALN_STAEQ,
        NewLabelKind::AlignmentStationOffset => &super::label_style_more_kinds::ALN_STAOFF,
        NewLabelKind::AlignmentDesignSpeed => &super::label_style_more_kinds::ALN_DESIGNSPD,
        NewLabelKind::AlignmentCantCriticalPoint => &super::label_style_more_kinds::ALN_CANTCRIT,
        NewLabelKind::AlignmentSuperelevationCriticalPoint => &super::label_style_more_kinds::ALN_SUPERCRIT,
        NewLabelKind::AlignmentTangentIntersection => &super::label_style_more_kinds::ALN_TANINT,
        NewLabelKind::AlignmentVerticalGeometryPoint => &super::label_style_more_kinds::ALN_VERTGEOMPT,
        NewLabelKind::CatchmentArea => &super::label_style_more_kinds::CAT_AREA,
        NewLabelKind::CatchmentFlowSegment => &super::label_style_more_kinds::CAT_FLOWSEG,
        NewLabelKind::IntersectionLocation => &super::label_style_more_kinds::INT_LOCATION,
        NewLabelKind::MatchLineLeft => &super::label_style_more_kinds::ML_LEFT,
        NewLabelKind::MatchLineRight => &super::label_style_more_kinds::ML_RIGHT,
        NewLabelKind::PipePlanProfile => &super::label_style_more_kinds::PIPE_PLANPROF,
        NewLabelKind::PipeCrossProfile => &super::label_style_more_kinds::PIPE_CROSSPROF,
        NewLabelKind::PipeCrossSection => &super::label_style_more_kinds::PIPE_CROSSSEC,
        NewLabelKind::ProfileLine => &super::label_style_more_kinds::PRF_LINE,
        NewLabelKind::ProfileCurve => &super::label_style_more_kinds::PRF_CURVE,
        NewLabelKind::ProfileGradeBreak => &super::label_style_more_kinds::PRF_GRADEBREAK,
        NewLabelKind::ProfileGradeBread => &super::label_style_more_kinds::PRF_GRADEBREAD,
        NewLabelKind::ProfileHorizontalGeometryPoint => &super::label_style_more_kinds::PRF_HORGEOMPT,
        NewLabelKind::ProfileMajorStation => &super::label_style_more_kinds::PRF_MAJORST,
        NewLabelKind::ProfileMinorStation => &super::label_style_more_kinds::PRF_MINORST,
        NewLabelKind::ProfileViewStationElevation => &super::label_style_more_kinds::PV_STAELEV,
        NewLabelKind::ProfileViewDepth => &super::label_style_more_kinds::PV_DEPTH,
        NewLabelKind::ProjectionProfileView => &super::label_style_more_kinds::PROJ_PRFVIEW,
        NewLabelKind::ProjectionSectionView => &super::label_style_more_kinds::PROJ_SECVIEW,
        NewLabelKind::SampleLine => &super::label_style_more_kinds::SL_STYLE,
        NewLabelKind::SectionSegment => &super::label_style_more_kinds::SEC_SEGMENT,
        NewLabelKind::SectionGradeBreak => &super::label_style_more_kinds::SEC_GRADEBREAK,
        NewLabelKind::SectionMajorOffset => &super::label_style_more_kinds::SEC_MAJOROFF,
        NewLabelKind::SectionMinorOffset => &super::label_style_more_kinds::SEC_MINOROFF,
        NewLabelKind::SectionCorridorPoint => &super::label_style_more_kinds::SEC_CORRIDORPT,
        NewLabelKind::SectionViewOffsetElevation => &super::label_style_more_kinds::SV_OFFELEV,
        NewLabelKind::SectionViewGrade => &super::label_style_more_kinds::SV_GRADE,
        NewLabelKind::Structure => &super::label_style_more_kinds::ST_STYLE,
        NewLabelKind::SurfaceContour => &super::label_style_more_kinds::SURF_CONTOUR,
        NewLabelKind::SurfaceSlope => &super::label_style_more_kinds::SURF_SLOPE,
        NewLabelKind::SurfaceSpotElevation => &super::label_style_more_kinds::SURF_SPOTELEV,
        NewLabelKind::SurfaceWatershed => &super::label_style_more_kinds::SURF_WATERSHED,
        NewLabelKind::SurveyLine => &super::label_style_more_kinds::SRV_LINE,
        NewLabelKind::SurveyCurve => &super::label_style_more_kinds::SRV_CURVE,
        NewLabelKind::SurveyFigure => &super::label_style_more_kinds::SRV_FIGURE,
        NewLabelKind::ViewFrame => &super::label_style_more_kinds::VF_STYLE,
    };
    ensure_label_styles(doc)?;
    let created = ensure_label_style_collection(doc, t)?;
    let styles = root_node(doc, super::tree::KEY_STYLES).ok_or_else(|| invalid("drawing has no style tree"))?;
    let labels = read_node(doc, styles).and_then(|n| n.children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1))).ok_or_else(|| invalid("drawing has no label node"))?;
    // The kind's collection under the label node (the ensure above has
    // created the missing chain).
    let mut level = labels;
    for &k in t.chain.iter() {
        level = read_node(doc, level).and_then(|n| n.children.iter().find(|c| c.0 == k).map(|c| Handle::new(c.1))).ok_or_else(|| invalid("drawing has no label style collection of the kind"))?;
    }
    let collection = level;
    let node = read_node(doc, collection).ok_or_else(|| invalid("label style collection cannot be read"))?;
    if node.names.iter().any(|n| n.eq_ignore_ascii_case(name)) {
        return Err(invalid("a label style of that name exists"));
    }
    // The application numbers the styles of all kinds in one sequence:
    // one shared counter over every kind's collection from the block's
    // first id up (captured: the adds line, curve, area, point,
    // alignment major in that order took 0x80001406..0a in three
    // independent drawings, and stage D's materialized default styles
    // continued the sequence). The next id is that largest taken key
    // plus one, or the block's first id when the block is free — a test
    // on the allocation alone pins the counter-example cases.
    let taken = FIVE_TEMPLATES.into_iter().chain(super::label_style_more_kinds::MORE_TEMPLATES)
        .flat_map(|t| collection_keys(doc, t.chain));
    let id = next_shared_id(taken, PARCELLINE.first_id);
    if node.children.iter().any(|c| c.0 as u32 == id) {
        return Err(invalid("a label style of that id already exists in the collection"));
    }
    let by_block = doc.line_types.get("ByBlock").map(|l| l.handle.value()).ok_or_else(|| invalid("drawing lacks the ByBlock linetype"))?;
    let base = |style: u64| -> Vec<u64> {
        let mut v = vec![0; crate::classes::aec::civil::label_style::BASE_REFS];
        v[2] = style;
        v[crate::classes::aec::civil::label_style::BASE_REFS - 3] = by_block;
        v
    };
    // The unitless form of the kind's records (the application scales
    // the default component geometry with the drawing's units; the
    // point, parcel and alignment major-station records carry the
    // scaled constants — captured both ways, Meters, Feet and
    // unitless; the other kinds' records carry none).
    let unitless = doc.header.insertion_units == 0;
    let (slen, style_class) = t.unitless.filter(|_| unitless).map_or((t.class.0, t.class.1), |(l, h)| (l, h));
    let style_fields = crate::classes::aec::civil::label_style::LabelFields::read(&bytes(style_class), 0, slen, true).ok_or_else(|| invalid("the kind's new-style record cannot be read"))?;
    let settings = style_fields.settings(&base(0));
    let (defaults, arrows, lines, iterators) = template_components(t, unitless, false, &base)?;
    let mut style = LabelStyle {
        settings,
        components: defaults.clone(),
        lines: lines.clone(),
        blocks: Vec::new(),
        ticks: Vec::new(),
        arrows: arrows.clone(),
        iterators: iterators.clone(),
    };
    edit(&mut style);
    if style.components.len() != defaults.len() || style.components.iter().zip(&defaults).any(|(c, d)| c.id != d.id) {
        return Err(invalid("a new-style component set is the kind's default: adding, removing or reordering one needs a capture of the application doing it"));
    }
    if style.arrows != arrows {
        return Err(invalid("a new-style direction arrow is the kind's default: editing one needs a capture of the application doing it"));
    }
    if style.lines != lines {
        return Err(invalid("a new-style line component is the kind's default: editing or adding one needs a capture of the application doing it"));
    }
    if style.iterators != iterators {
        return Err(invalid("a new-style text iterator is the kind's default: editing or adding one needs a capture of the application doing it"));
    }
    for (i, d) in defaults.iter().enumerate() {
        let edited = &style.components[i];
        if edited.name.as_deref().is_some_and(|n| n.trim().is_empty()) {
            return Err(invalid("a new-style component needs a name"));
        }
        if edited.anchor_component != d.anchor_component {
            return Err(invalid("a new-style component keeps its anchor: re-anchoring one needs a capture of the application doing it"));
        }
    }
    if !style.blocks.is_empty() || !style.ticks.is_empty() {
        return Err(invalid("a new-style record carries no block or tick components: adding one needs a capture of the application doing it"));
    }
    // Qualified: write the style, then its components, then list it in
    // the collection.
    let style_strings: Vec<String> = t.texts.iter().map(|s| match s {
        StyleText::Name => name.to_string(),
        StyleText::Empty => String::new(),
        StyleText::ClassText => t.class_text.to_string(),
        StyleText::Text(s) => s.to_string(),
    }).collect();
    let handle = write_style_records(doc, t, collection, id as i32, style_strings, &style, &defaults, unitless, false, by_block)?;
    add_node_child(doc, collection, id as i32, handle, name)?;
    // The collection's default-style soft pointer: around a collection
    // this add created, the application points it at the default style
    // while that stays the collection's first child and at null once a
    // style sorts before it (captured in B and D: the parcel area
    // collection's is null, the line and curve collections' name their
    // defaults); a collection the drawing already carried keeps its
    // pointer (captured in D: the point collection of the blank
    // drawing).
    let node = read_node(doc, collection).ok_or_else(|| invalid("label style collection cannot be read"))?;
    if created && node.children.first().is_some_and(|c| c.0 != 0x1e) && node.refs.first().is_some_and(|r| r.0 == DwgReferenceType::SoftPointer && r.1 != 0) {
        let o = object(doc, collection).ok_or_else(|| invalid("label style collection cannot be read"))?;
        let (dxf, owner, reactors) = (o.dxf_name.clone(), o.owner, o.reactors.clone());
        let strings: Vec<String> = [node.own.clone(), node.names.clone(), node.texts.clone()].concat();
        // the record's stream is the children's owners, then the node's
        // own references (`read_node` keeps the latter without the
        // former) — the default-style soft pointer is `node.refs[0]`
        let mut refs: Vec<Ref> = node.children.iter().map(|c| soft_owner(c.1)).collect();
        refs.extend(node.refs.iter().cloned());
        refs[node.children.len()] = Ref(DwgReferenceType::SoftPointer, 0);
        put_object(doc, &dxf, collection, owner, reactors, |w| {
            w.write_bit_long(node.key);
            w.write_bit_long(node.children.len() as i32);
            for c in &node.children {
                w.write_bit_long(c.0);
            }
            bits(w, &node.bits);
        }, Body { refs, strings })?;
    }
    Ok(handle)
}

/// A label style's components by kind: text components, direction
/// arrows, line components and text iterators.
type StyleComponents = (Vec<LabelTextComponent>, Vec<LabelArrowComponent>, Vec<LabelLineComponent>, Vec<LabelIteratorComponent>);

/// The kind's default components from its template (the style's text
/// components, its direction arrows, line components and text
/// iterators), as `add_new_label_style` offers them to `edit`.
fn template_components(t: &NewTemplate, unitless: bool, for_default: bool, base: &dyn Fn(u64) -> Vec<u64>) -> Result<StyleComponents, DxfError> {
    let mut defaults = Vec::new();
    let mut arrows = Vec::new();
    let mut lines = Vec::new();
    let mut iterators = Vec::new();
    for c in t.components {
        let named = text_id(c.id).then(|| c.name.to_string());
        let alt = if for_default { c.unitless } else { c.created_unitless.or(c.unitless) };
        let (clen, cclass) = alt.filter(|_| unitless).unwrap_or((c.class.0, c.class.1));
        match c.kind {
            CompKind::Arrow => {
                let fields = crate::classes::aec::civil::label_style::LabelFields::read_mark(&bytes(cclass), 0, clen, false).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                arrows.push(fields.arrow_component(c.id, named).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?);
            }
            CompKind::Line => {
                let fields = crate::classes::aec::civil::label_style::LabelFields::read_component(&bytes(cclass), 0, clen, true).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                lines.push(fields.line_component(c.id, named, &base(0)).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?);
            }
            CompKind::Iterator | CompKind::CurveIterator => {
                let fields = crate::classes::aec::civil::label_style::LabelFields::read_iterator(&bytes(cclass), 0, clen, c.kind == CompKind::CurveIterator).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                let (iterates, spiral) = fields.iterator().ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                let text = fields.text_component(c.id, named, &base(0), None).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                iterators.push(LabelIteratorComponent { text, iterates, spiral_contents: spiral.map(|s| s.to_string()) });
            }
            CompKind::Text => {
                let fields = crate::classes::aec::civil::label_style::LabelFields::read(&bytes(cclass), 0, clen, false).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                defaults.push(fields.text_component(c.id, named, &base(0), None).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?);
            }
        }
    }
    Ok((defaults, arrows, lines, iterators))
}

/// Writes the style record `id` with `strings` under `collection` and
/// its component records (the template's, the text ones carrying
/// `style.components`' values), as [`add_new_label_style`] does; the
/// collection's listing is the caller's [`add_node_child`].
#[expect(clippy::too_many_arguments, reason = "the shared body of the two label-style writers, which pass the template, the record's fields and their flags through")]
fn write_style_records(doc: &mut CadDocument, t: &NewTemplate, collection: Handle, id: i32, strings: Vec<String>, style: &LabelStyle, defaults: &[LabelTextComponent], unitless: bool, for_default: bool, by_block: u64) -> Result<Handle, DxfError> {
    let base = |style: u64| -> Vec<u64> {
        let mut v = vec![0; crate::classes::aec::civil::label_style::BASE_REFS];
        v[2] = style;
        v[crate::classes::aec::civil::label_style::BASE_REFS - 3] = by_block;
        v
    };
    let (slen, style_class) = t.unitless.filter(|_| unitless).map_or((t.class.0, t.class.1), |(l, h)| (l, h));
    let style_fields = crate::classes::aec::civil::label_style::LabelFields::read(&bytes(style_class), 0, slen, true).ok_or_else(|| invalid("the kind's new-style record cannot be read"))?;
    let handle = doc.allocate_handle();
    let new_comps: Vec<Handle> = t.components.iter().map(|_| doc.allocate_handle()).collect();
    let now = file_time().to_le_bytes();
    let mut refs: Vec<Ref> = vec![Ref(DwgReferenceType::SoftPointer, 0)];
    refs.extend([0, 0, 0, 0, 0, by_block, 0, 0].into_iter().map(|v| Ref(DwgReferenceType::HardPointer, v)));
    // Three lists of the components: hard pointers, hard ownerships,
    // soft pointers.
    for k in [DwgReferenceType::HardPointer, DwgReferenceType::HardOwnership, DwgReferenceType::SoftPointer] {
        refs.extend(new_comps.iter().map(|h| Ref(k, h.value())));
    }
    refs.push(Ref(DwgReferenceType::HardPointer, 0));
    let mut fields = style_fields.clone();
    let mut values = base(0);
    fields.set_settings(&style.settings, &mut values);
    put_object(doc, "AECC_LABEL_COLLECTOR_STYLE", handle, collection, Vec::new(), |w| {
        w.write_bit_long(id);
        w.write_bit_long(0);
        w.write_bit_long(0);
        write_head(w, t.head, &now);
        fields.write(w);
    }, Body { refs, strings })?;
    for (c, h) in t.components.iter().zip(&new_comps) {
        let mut values = base(handle.value());
        let alt = if for_default { c.unitless } else { c.created_unitless.or(c.unitless) };
        let (clen, cclass) = alt.filter(|_| unitless).unwrap_or((c.class.0, c.class.1));
        let (fields, named) = match c.kind {
            CompKind::Arrow => {
                // the direction arrow is refused any edit, so its record is
                // the kind's template bits as they are.
                let fields = crate::classes::aec::civil::label_style::LabelFields::read_mark(&bytes(cclass), 0, clen, false).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                (fields, None)
            }
            CompKind::Line => {
                let fields = crate::classes::aec::civil::label_style::LabelFields::read_component(&bytes(cclass), 0, clen, true).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                (fields, text_id(c.id).then(|| c.name.to_string()))
            }
            CompKind::Iterator | CompKind::CurveIterator => {
                let fields = crate::classes::aec::civil::label_style::LabelFields::read_iterator(&bytes(cclass), 0, clen, c.kind == CompKind::CurveIterator).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                (fields, text_id(c.id).then(|| c.name.to_string()))
            }
            CompKind::Text => {
                let mut fields = crate::classes::aec::civil::label_style::LabelFields::read(&bytes(cclass), 0, clen, false).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?;
                let edited = &style.components[defaults.iter().position(|d| d.id == c.id).ok_or_else(|| invalid("the kind's new-style component record cannot be read"))?];
                fields.set_text_component(edited, &mut values);
                (fields, text_id(c.id).then(|| edited.name.clone().unwrap_or_default()))
            }
        };
        let cid = c.id;
        let head = c.head;
        let name_value = match c.kind {
            CompKind::Text => named.clone().unwrap_or_default(),
            _ => c.name.to_string(),
        };
        let strings: Vec<String> = c.texts.iter().map(|s| match s {
            CompText::Name => name_value.clone(),
            CompText::Empty => String::new(),
            CompText::Text(s) => s.to_string(),
        }).collect();
        let mut refs: Vec<Ref> = vec![Ref(DwgReferenceType::SoftPointer, 0)];
        refs.extend(values[1..].iter().map(|v| Ref(DwgReferenceType::HardPointer, *v)));
        let dxf = match c.kind {
            CompKind::Arrow => "AECC_LABEL_VECTOR_ARROW_STYLE",
            CompKind::Line => "AECC_LABEL_RADIAL_LINE_STYLE",
            CompKind::Iterator => "AECC_LABEL_TEXT_ITERATOR_STYLE",
            CompKind::CurveIterator => "AECC_LABEL_TEXT_ITERATOR_CURVE_OR_SPIRAL_STYLE",
            CompKind::Text => "AECC_LABEL_TEXT_STYLE",
        };
        put_object(doc, dxf, *h, handle, Vec::new(), |w| {
            w.write_bit_long(cid as i32);
            w.write_bit_long(0);
            w.write_bit_long(0);
            write_head(w, head, &now);
            fields.write(w);
        }, Body { refs, strings })?;
    }
    Ok(handle)
}

/// Creates the kind's missing label style collection with its default
/// style, exactly as the application writes them around a first style
/// of a kind: the records are captured from Civil 3D 2027 opening a
/// drawing the crate wrote and saving it after `Add(name)` of the parcel
/// and alignment major-station kinds (the labelempty round's stage D,
/// unitless) and with the units set to Feet (labelempty2's stage F) —
/// every label root and collection of the kind's chain is the
/// application's node record ([`super::labels::write_label_node`], the
/// same bits for every label root and collection of a drawing, apart
/// from the key, the children and the units' class window), and the
/// collection's default style is the kind's own new-style record at the
/// default-style id without its name slot, its components as they are.
/// The application has been captured materializing a whole group's
/// collections — and, on opening, a drawing's whole label tree; this
/// creates the requested kind's chain only, and a collection the
/// drawing holds is left as it is.
/// Ensures the kind's collection chain exists under the label node and
/// names whether this call CREATED the kind's collection (the caller
/// nulls the collection's default-style soft pointer only then — the
/// application nulls it around a collection it creates itself and
/// leaves a drawing's own collection untouched, captured in D: the
/// point collection of the blank drawing keeps its pointer).
fn ensure_label_style_collection(doc: &mut CadDocument, t: &NewTemplate) -> Result<bool, DxfError> {
    ensure_label_styles(doc)?;
    let styles = root_node(doc, super::tree::KEY_STYLES).ok_or_else(|| invalid("drawing has no style tree"))?;
    let labels = read_node(doc, styles).and_then(|n| n.children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1))).ok_or_else(|| invalid("drawing has no label node"))?;
    let unitless = doc.header.insertion_units == 0;
    let by_block = doc.line_types.get("ByBlock").map(|l| l.handle.value()).ok_or_else(|| invalid("drawing lacks the ByBlock linetype"))?;
    let mut level = labels;
    for (i, &k) in t.chain.iter().enumerate() {
        let next = read_node(doc, level).and_then(|n| n.children.iter().find(|c| c.0 == k).map(|c| Handle::new(c.1)));
        let Some(existing) = next else {
            let mut parent = level;
            for &missing in &t.chain[i..t.chain.len() - 1] {
                let node = super::labels::write_label_node(doc, missing, parent, unitless, by_block)?;
                add_node_child(doc, parent, missing, node, "")?;
                parent = node;
            }
            // the collection: its default style first (the collection
            // record names it in its default-style soft pointer), then
            // the collection's own record, then the two listings
            let collection = doc.allocate_handle();
            let default = write_default_style(doc, t, collection, unitless, by_block)?;
            super::labels::write_label_node_record(doc, collection, t.chain[t.chain.len() - 1], parent, default.value(), unitless, by_block)?;
            add_node_child(doc, parent, t.chain[t.chain.len() - 1], collection, "")?;
            add_node_child(doc, collection, 0x1e, default, "")?;
            return Ok(true);
        };
        level = existing;
    }
    Ok(false)
}

/// Writes the collection's default style (the application's "Standard"
/// record, id 0x1e): the kind's own new-style record without its name
/// slot, its components as they are. The caller lists it in the
/// collection ([`add_node_child`] under the default-style key) once the
/// collection's own record exists — the record names the default in its
/// default-style soft pointer, so it is written first.
fn write_default_style(doc: &mut CadDocument, t: &NewTemplate, collection: Handle, unitless: bool, by_block: u64) -> Result<Handle, DxfError> {
    let base = |style: u64| -> Vec<u64> {
        let mut v = vec![0; crate::classes::aec::civil::label_style::BASE_REFS];
        v[2] = style;
        v[crate::classes::aec::civil::label_style::BASE_REFS - 3] = by_block;
        v
    };
    let (slen, style_class) = t.unitless.filter(|_| unitless).map_or((t.class.0, t.class.1), |(l, h)| (l, h));
    let style_fields = crate::classes::aec::civil::label_style::LabelFields::read(&bytes(style_class), 0, slen, true).ok_or_else(|| invalid("the kind's new-style record cannot be read"))?;
    let settings = style_fields.settings(&base(0));
    let (defaults, arrows, lines, iterators) = template_components(t, unitless, true, &base)?;
    let style = LabelStyle {
        settings,
        components: defaults.clone(),
        lines,
        blocks: Vec::new(),
        ticks: Vec::new(),
        arrows,
        iterators,
    };
    let strings: Vec<String> = t.texts.iter().filter(|s| !matches!(s, StyleText::Name)).map(|s| match s {
        StyleText::Empty => String::new(),
        StyleText::ClassText => t.class_text.to_string(),
        StyleText::Text(s) => s.to_string(),
        StyleText::Name => String::new(),
    }).collect();
    let handle = write_style_records(doc, t, collection, 0x1e, strings, &style, &defaults, unitless, true, by_block)?;
    Ok(handle)
}

/// The bytes of a recorded constant's hex digits (the last padded).
#[expect(clippy::string_slice, reason = "callers pass the constant ASCII hex tables")]
fn bytes(hex: &str) -> Vec<u8> {
    let hex = if hex.len() % 2 == 1 { format!("{hex}0") } else { hex.to_string() };
    (0..hex.len()).step_by(2).map(|i| u8::from_str_radix(&hex[i..i + 2], 16).unwrap_or(0)).collect()
}

/// The next style id of the shared block: the largest taken key at or
/// above the block's first id plus one, or the first id itself when no
/// key of the block is taken (`0x80001406` free, a style below it in a
/// collection ignored — the id 30 default styles).
fn next_shared_id(taken: impl Iterator<Item = u32>, first: u32) -> u32 {
    taken.filter(|&key| key >= first).max().map_or(first, |key| key + 1)
}

/// The style keys of the collection `chain` names under the label node
/// (its child `chain.0`, that child's child `chain.1`), empty when the
/// drawing does not carry it.
fn collection_keys(doc: &CadDocument, chain: &'static [i32]) -> Vec<u32> {
    let Some(styles) = root_node(doc, super::tree::KEY_STYLES) else { return Vec::new() };
    let Some(labels) = read_node(doc, styles).and_then(|n| n.children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1))) else { return Vec::new() };
    let mut level = labels;
    for &k in chain {
        let Some(next) = read_node(doc, level).and_then(|n| n.children.iter().find(|c| c.0 == k).map(|c| Handle::new(c.1))) else { return Vec::new() };
        level = next;
    }
    read_node(doc, level).map(|n| n.children.iter().map(|c| c.0 as u32).collect()).unwrap_or_default()
}

/// The key-block runs of a new-style record around its two date keys.
fn write_head(w: &mut crate::io::dwg::dwg_stream_writers::DwgMergedWriter, runs: &[(usize, &'static str)], now: &[u8; 8]) {
    run(w, runs[0].0, runs[0].1);
    w.write_bit_long(DATE_CREATED);
    w.write_bytes(now);
    run(w, runs[1].0, runs[1].1);
    w.write_bit_long(DATE_MODIFIED);
    w.write_bytes(now);
    run(w, runs[2].0, runs[2].1);
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::{Color, Vector3};
    use crate::{DwgReader, DwgWriter};


    /// The captured application removes (Civil 3D 2027, 2026-12-13: the
    /// parcel line label style "Overall Distance and Bearing", the parcel
    /// curve label style "Curve tag" and the point label style
    /// "Elevation Only" — one style no label uses per kind — each on a
    /// fresh scratch copy of the tutorial corpus's Labels-Parcels.dwg,
    /// saved by the application; the paired control LC3_R0 is the same
    /// drawing re-saved untouched; see the lane's CAPTURE.md). The
    /// writer's remove of the same style on the control takes exactly the
    /// application's records away, rewrites exactly the collection's
    /// record — its entry, soft ownership and name string gone, every
    /// other entry, reference and text carried, bit for bit the
    /// application's collection record — touches no other record, and the
    /// written file re-opens with the style gone and the others listed.
    /// No capture byte ships in the tree: the test returns without
    /// `LABELCD3_CAP_DIR`.
    #[test]
    fn label_style_the_captured_removes_are_bit_for_bit() {
        use crate::classes::aec::civil::create::support::{fields_of, object, read_node, root_node};
        use super::super::tree::KEY_STYLES;
        let Some(dir) = std::env::var_os("LABELCD3_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        // The kind's collection through its tree chain; the style of the
        // name among its entries (the collection's stored order, not a
        // record search — three label roots carry styles of the same
        // name).
        let style_in = |doc: &CadDocument, chain: &[i32], name: &str| {
            let styles = root_node(doc, KEY_STYLES).expect("the drawing has a style tree");
            let mut level = read_node(doc, styles)
                .and_then(|n| n.children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1)))
                .expect("the style tree has a label node");
            for &k in chain {
                level = read_node(doc, level)
                    .and_then(|n| n.children.iter().find(|c| c.0 == k).map(|c| Handle::new(c.1)))
                    .unwrap_or_else(|| panic!("the label tree lacks the node of key {k}"));
            }
            label_style_named(doc, level, name).expect("the collection lists the style")
        };
        // The record's carried form: its body's field bits, its
        // references and texts (the captured-edit test's comparison; the
        // handle section's byte encoding is this crate's own form, as in
        // every civil writer here — the application's acceptance of the
        // form is recorded by the app-side legs of the label CRUD lanes).
        type CarriedRecord = (Vec<bool>, Vec<(u64, u8)>, Vec<String>, Option<Vec<u8>>);
        let record = |doc: &CadDocument, h: Handle| -> Option<CarriedRecord> {
            let o = object(doc, h)?;
            let (data, fs, fe) = fields_of(o)?;
            let bits: Vec<bool> = (fs..fe).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
            Some((bits, o.typed_handles(), o.decode().strings, o.raw_dwg_data.clone()))
        };
        let handles = |doc: &CadDocument| {
            let mut v: Vec<u64> = doc.objects.keys().map(|h| h.value()).collect();
            v.sort();
            v
        };
        for (stage, chain, name) in [
            ("LC3_A1", &[2, 251704371][..], "Overall Distance and Bearing"),
            ("LC3_A2", &[2, 251704372][..], "Curve tag"),
            ("LC3_A3", &[275, 268481548][..], "Elevation Only"),
        ] {
            let control = open("LC3_R0");
            let app = open(stage);
            let h = style_in(&control, chain, name);
            let owner = object(&control, h).expect("the style's record").owner;
            let mut doc = control.clone();
            remove_label_style(&mut doc, h).unwrap();
            // The same records gone, the collection record bit for bit
            // the application's, no other record touched.
            assert_eq!(handles(&doc), handles(&app), "{stage}: the records taken");
            let (my_bits, my_refs, my_strings, _) = record(&doc, owner).expect("the collection record");
            let (app_bits, app_refs, app_strings, _) = record(&app, owner).expect("the application's collection record");
            assert_eq!(my_bits, app_bits, "{stage}: the collection record's bits");
            assert_eq!(my_refs, app_refs, "{stage}: the collection record's references");
            assert_eq!(my_strings, app_strings, "{stage}: the collection record's texts");
            let same = |x: &CadDocument, y: &CadDocument, k: &Handle| match (record(x, *k), record(y, *k)) {
                (Some(p), Some(q)) => (p.0, p.1, p.2) == (q.0, q.1, q.2),
                // A record the body parser does not take (or a non-civil
                // object): its carried form.
                _ => x.objects.get(k) == y.objects.get(k),
            };
            let mut keys: Vec<Handle> = doc.objects.keys().copied().collect();
            keys.sort();
            for k in &keys {
                assert!(same(&doc, &app, k) || same(&doc, &control, k), "{stage}: record {:x} changed beyond the remove", k.value());
            }
            // The written file re-opens with the style gone and the
            // others listed.
            let path = std::env::temp_dir().join(format!("labelcd3-remove-{stage}-{}.dwg", std::process::id()));
            DwgWriter::write_to_file(&path, &doc).unwrap();
            let back = DwgReader::from_file(&path).unwrap().read().unwrap();
            std::fs::remove_file(&path).unwrap();
            assert_eq!(handles(&back), handles(&app), "{stage}: the round trip");
            let listed: Vec<String> = {
                let styles = root_node(&back, KEY_STYLES).unwrap();
                let mut level = styles;
                level = read_node(&back, level).and_then(|n| n.children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1))).unwrap();
                for &k in chain {
                    level = read_node(&back, level).and_then(|n| n.children.iter().find(|c| c.0 == k).map(|c| Handle::new(c.1))).unwrap();
                }
                label_styles_in_collection(&back, level).into_iter().map(|(n, _)| n).collect()
            };
            assert!(!listed.iter().any(|n| n == name), "{stage}: the name is gone");
            let app_listed: Vec<String> = {
                let styles = root_node(&app, KEY_STYLES).unwrap();
                let mut level = styles;
                level = read_node(&app, level).and_then(|n| n.children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1))).unwrap();
                for &k in chain {
                    level = read_node(&app, level).and_then(|n| n.children.iter().find(|c| c.0 == k).map(|c| Handle::new(c.1))).unwrap();
                }
                label_styles_in_collection(&app, level).into_iter().map(|(n, _)| n).collect()
            };
            assert_eq!(listed, app_listed, "{stage}: the remaining list");
        }
    }

    /// A label style a label uses is refused (the application's Remove
    /// throws the same refusal), the refused style stays listed, and the
    /// drawing is unchanged; an unused style of the same collection goes.
    #[test]
    fn label_style_in_use_is_refused() {
        use crate::types::Vector3;
        let mut doc = CadDocument::new();
        doc.version = crate::types::DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        let point = crate::classes::aec::civil::add_cogo_point(&mut doc, Some(1), Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let used = add_new_label_style(&mut doc, NewLabelKind::Point, "ZZU Used Point Label Style", |_| {}).unwrap();
        let spare = add_new_label_style(&mut doc, NewLabelKind::Point, "ZZU Spare Point Label Style", |_| {}).unwrap();
        crate::classes::aec::civil::set_cogo_point_label_style(&mut doc, point, used).unwrap();
        assert!(remove_label_style(&mut doc, used).is_err());
        assert!(label_style(&doc, used).is_some(), "the refused style stays");
        assert!(matches!(remove_label_style(&mut doc, spare), Ok(())));
        assert!(label_style(&doc, spare).is_none(), "the unused style goes");
        assert!(label_style(&doc, used).is_some(), "the refusal left everything as it was");
    }

    /// The acceptance leg of the collection-creation ensure (Civil 3D
    /// 2027, 2026-12-13: the crate-made empty drawing LC3_E0.dwg — one new
    /// label style of each of the first five kinds — opened in the
    /// application, its styles read back through the typed API, saved as a
    /// copy LC3_E1.dwg by the application's `SaveAs`; see the lane's
    /// CAPTURE.md). Both drawings read with the crate's typed API list the
    /// same styles per kind's collection — name, handle and component
    /// count — and every style reads. The application's save re-keys the
    /// created styles' listing keys to its own id block (here
    /// 0x80001406..0a -> 0x800036bd..c1, the session counter the
    /// component-rename refusal names — state ahead of the file, not
    /// derivable), so the collections' stored child order is the
    /// re-keyed hash buckets' (the curve collection's flips) — recorded,
    /// not patched: the writer keeps the file-derivable keys. The save
    /// also fills the area collection's default-style soft pointer (from
    /// null to the created style's handle). No drawing ships in the tree:
    /// the test returns without `LABELCD3_ACCEPT_DIR`.
    #[test]
    fn label_style_the_acceptance_drawing_reads_back() {
        use crate::classes::aec::civil::create::support::{read_node, root_node};
        use super::super::tree::KEY_STYLES;
        let Some(dir) = std::env::var_os("LABELCD3_ACCEPT_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        let lists = |doc: &CadDocument| {
            let styles = root_node(doc, KEY_STYLES).expect("the drawing has a style tree");
            let labels = read_node(doc, styles)
                .and_then(|n| n.children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1)))
                .expect("the style tree has a label node");
            const KIND_CHAINS: [(&[i32], NewLabelKind); 5] = [ (&[2, 251704371], NewLabelKind::ParcelLine), (&[2, 251704372], NewLabelKind::ParcelCurve), (&[2, 251704370], NewLabelKind::ParcelArea), (&[275, 268481548], NewLabelKind::Point), (&[37, 251704321], NewLabelKind::AlignmentMajorStation) ];
            KIND_CHAINS
                .iter()
                .map(|(chain, kind)| {
                    let mut level = labels;
                    for &k in *chain {
                        level = read_node(doc, level)
                            .and_then(|n| n.children.iter().find(|c| c.0 == k).map(|c| Handle::new(c.1)))
                            .unwrap_or_else(|| panic!("{kind:?}: the label tree lacks the node of key {k:x}"));
                    }
                    let listed: Vec<(String, u64, usize)> = label_styles_in_collection(doc, level)
                        .into_iter()
                        .map(|(name, h)| (name, h.value(), label_style(doc, h).map(|s| s.components.len()).unwrap_or(usize::MAX)))
                        .collect();
                    for (_, _, comps) in &listed {
                        assert_ne!(*comps, usize::MAX, "{kind:?}: a listed style does not read");
                    }
                    (kind, listed)
                })
                .collect::<Vec<_>>()
        };
        // Sorted: the stored order is the listing keys' hash buckets, and
        // the application re-keys them on save (the doc comment's gap).
        // The kind's name stands in for the reference (Debug output).
        /// The listed styles: name, handle and component count.
        type Listed = Vec<(String, u64, usize)>;
        let flat = |v: Vec<(&NewLabelKind, Listed)>| -> Vec<(String, Listed)> {
            v.into_iter().map(|(k, mut l)| (format!("{k:?}"), { l.sort(); l })).collect()
        };
        let emit = flat(lists(&open("LC3_E0.dwg")));
        let saved = flat(lists(&open("LC3_E1.dwg")));
        assert_eq!(emit, saved, "the application-saved copy reads differently (the gap, exact)");
    }

    /// A blank name is refused; a missing kind collection is not (the
    /// ensure creates it — see the zero-drawing test).
    #[test]
    fn a_new_label_style_needs_a_name() {
        let mut doc = CadDocument::new();
        ensure_civil(&mut doc).unwrap();
        crate::classes::aec::civil::add_cogo_point(&mut doc, Some(1), Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        add_new_label_style(&mut doc, NewLabelKind::ParcelLine, " ", |_| {}).unwrap_err();
    }

    /// The kinds of [`add_new_label_style`] in the captured E2 order:
    /// the 55 kinds beyond the first five (the capture's adds ran in
    /// this order and numbered their styles 0x800018f2.. sequentially).
    const KIND_KINDS: [NewLabelKind; 55] = [
        NewLabelKind::GeneralLine, NewLabelKind::GeneralCurve, NewLabelKind::GeneralLink, NewLabelKind::GeneralMarker, NewLabelKind::GeneralNote, NewLabelKind::GeneralShape,
        NewLabelKind::AlignmentLine, NewLabelKind::AlignmentCurve, NewLabelKind::AlignmentGeometryPoint, NewLabelKind::AlignmentMinorStation, NewLabelKind::AlignmentPointOfIntersection, NewLabelKind::AlignmentSpiral, NewLabelKind::AlignmentStationEquation, NewLabelKind::AlignmentStationOffset, NewLabelKind::AlignmentDesignSpeed, NewLabelKind::AlignmentCantCriticalPoint, NewLabelKind::AlignmentSuperelevationCriticalPoint, NewLabelKind::AlignmentTangentIntersection, NewLabelKind::AlignmentVerticalGeometryPoint,
        NewLabelKind::CatchmentArea, NewLabelKind::CatchmentFlowSegment, NewLabelKind::IntersectionLocation, NewLabelKind::MatchLineLeft, NewLabelKind::MatchLineRight,
        NewLabelKind::PipePlanProfile, NewLabelKind::PipeCrossProfile, NewLabelKind::PipeCrossSection,
        NewLabelKind::ProfileLine, NewLabelKind::ProfileCurve, NewLabelKind::ProfileGradeBreak, NewLabelKind::ProfileGradeBread, NewLabelKind::ProfileHorizontalGeometryPoint, NewLabelKind::ProfileMajorStation, NewLabelKind::ProfileMinorStation,
        NewLabelKind::ProfileViewStationElevation, NewLabelKind::ProfileViewDepth, NewLabelKind::ProjectionProfileView, NewLabelKind::ProjectionSectionView, NewLabelKind::SampleLine,
        NewLabelKind::SectionSegment, NewLabelKind::SectionGradeBreak, NewLabelKind::SectionMajorOffset, NewLabelKind::SectionMinorOffset, NewLabelKind::SectionCorridorPoint,
        NewLabelKind::SectionViewOffsetElevation, NewLabelKind::SectionViewGrade, NewLabelKind::Structure,
        NewLabelKind::SurfaceContour, NewLabelKind::SurfaceSlope, NewLabelKind::SurfaceSpotElevation, NewLabelKind::SurfaceWatershed,
        NewLabelKind::SurveyLine, NewLabelKind::SurveyCurve, NewLabelKind::SurveyFigure, NewLabelKind::ViewFrame,
    ];

    /// Every kind the from-nothing writer offers is refused by name on
    /// a drawing whose tree carries none of the kinds' collections
    /// (always on: CI covers the whole kind set this way).
    /// Every kind of [`NewLabelKind`] is created from a zero drawing
    /// (`CadDocument::new()` with the civil defaults): the missing
    /// label root and collection of the kind come with the collection's
    /// default style ([`ensure_label_style_collection`]), the add
    /// writes the style, and the drawing — saved and re-opened — lists
    /// every style in its collection and reads each one back.
    #[test]
    fn every_kind_of_new_label_style_is_created_from_a_zero_drawing() {
        let mut doc = CadDocument::new();
        doc.version = crate::types::DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        crate::classes::aec::civil::add_cogo_point(&mut doc, Some(1), Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let mut written = Vec::new();
        for (i, kind) in [NewLabelKind::ParcelLine, NewLabelKind::ParcelCurve, NewLabelKind::ParcelArea, NewLabelKind::Point, NewLabelKind::AlignmentMajorStation].into_iter().chain(KIND_KINDS).enumerate() {
            let name = format!("ZZEM {} {i}", kind_name(kind));
            let h = add_new_label_style(&mut doc, kind, &name, |_| {}).unwrap_or_else(|e| panic!("{kind:?}: {e}"));
            assert!(label_style(&doc, h).is_some(), "{kind:?}: does not read");
            written.push((h, name));
        }
        assert!(duplicate_tree_keys(&doc).is_empty(), "the written tree holds a duplicate key");
        let dir = std::env::temp_dir();
        std::fs::create_dir_all(&dir).expect("temp dir");
        let path = dir.join(format!("labelcrud-zero-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        match std::fs::remove_file(&path) {
            Ok(()) => (),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => (),
            Err(e) => panic!("roundtrip file removed: {e}"),
        }
        assert!(duplicate_tree_keys(&back).is_empty(), "the re-opened tree holds a duplicate key");
        for (h, name) in &written {
            label_style(&back, *h).unwrap_or_else(|| panic!("{name}: the written style does not read back"));
            let owner = object(&back, *h).unwrap().owner;
            let strings = object(&back, owner).unwrap().decode().strings;
            assert!(strings.iter().any(|s| s.contains(name.as_str())), "{name}: the re-opened collection does not list the style");
        }
    }

    /// The `Debug` name of a kind without the enum's path (a test-only
    /// label, no session data).
    fn kind_name(kind: NewLabelKind) -> String {
        format!("{kind:?}").rsplit("::").next().unwrap_or("").trim().to_string()
    }

    // ---- the capture proof (ACADRUST_LABELEMPTY_CAPTURES_DIR, the
    // labelempty lane's drawing set: A_before/A_after, B_before/B_after,
    // D_before/D_after; no captured byte ships in the tree).


    /// The key-block runs of a record around its two date keys (dates
    /// cut out): read from the record's head the way the writer writes
    /// it (two list counts, `BL 0`, `B 1`, `RC n`, n keys; the two
    /// `0x1600...` keys carry the FILETIMEs).
    fn head_runs(data: &[u8], start: usize, class: usize) -> Vec<(usize, String)> {
        let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, class);
        let _version = b.bit_short().unwrap();
        let _id = b.bit_long().unwrap();
        let _list0 = b.bit_long().unwrap();
        let _list1 = b.bit_long().unwrap();
        let after = b.pos;
        let _zero = b.bit_long().unwrap();
        let _flag = b.bit().unwrap();
        let count = b.bits_value(8).unwrap();
        let mut cuts = vec![after];
        for _ in 0..count {
            let before = b.pos;
            let (k, _) = crate::classes::aec::civil::alignment::read_key(&mut b).unwrap();
            if k >> 24 == 0x16 {
                cuts.push(before);
                cuts.push(b.pos);
            }
        }
        cuts.push(class);
        (0..cuts.len()).step_by(2).map(|i| {
            let (a, b2) = (cuts[i], cuts[i + 1]);
            (b2 - a, (a..b2).map(|p| if data[p / 8] >> (7 - p % 8) & 1 == 1 { '1' } else { '0' }).collect())
        }).collect()
    }

    /// The key-block runs with the dates cut out, the class data, and
    /// the strings with the two user names blanked: everything a
    /// from-nothing write must reproduce.
    fn new_style_parts(doc: &CadDocument, h: Handle, style: bool) -> (usize, Vec<String>, String, Vec<String>) {
        let o = object(doc, h).unwrap_or_else(|| panic!("no record at {h:?}"));
        let (data, start, end) = o.main_stream().unwrap();
        let (class, _, _) = crate::classes::aec::civil::style::class_layout(data, start, end).unwrap();
        let runs = head_runs(data, start, class);
        let strings = o.decode().strings;
        let mut masked = strings.clone();
        // the two user-name texts: the style carries them between its
        // own texts and the labelled class' name, a component after its
        // own texts.
        let users = if style { 2..masked.len().saturating_sub(1) } else { masked.len().saturating_sub(2)..masked.len() };
        for slot in masked[users].iter_mut() {
            *slot = String::new();
        }
        let class_hex: String = (class..end).map(|i| if data[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect();
        (runs.iter().map(|r| r.0).sum::<usize>(), runs.iter().map(|r| r.1.clone()).collect(), class_hex, masked)
    }


    /// A written style's key (the id the record's head carries).
    fn style_key(doc: &CadDocument, h: Handle) -> u32 {
        let o = object(doc, h).unwrap();
        let (data, start, _) = o.main_stream().unwrap();
        let mut b = crate::classes::aec::civil::bits::Bits::new(data, start, data.len() * 8);
        let _version = b.bit_short().unwrap();
        b.bit_long().unwrap() as u32
    }

    /// Every child key of every label tree node with its count: the
    /// duplicate-key check.
    fn duplicate_tree_keys(doc: &CadDocument) -> Vec<u32> {
        let styles = root_node(doc, crate::classes::aec::civil::create::tree::KEY_STYLES).unwrap();
        let mut seen = Vec::new();
        let mut duplicates = Vec::new();
        let mut stack = vec![styles];
        while let Some(h) = stack.pop() {
            if let Some(node) = read_node(doc, h) {
                for (k, ch) in &node.children {
                    stack.push(Handle::new(*ch));
                    if *k > 0 {
                        continue;
                    }
                    let key = *k as u32;
                    if seen.contains(&key) {
                        duplicates.push(key);
                    }
                    seen.push(key);
                }
            }
        }
        duplicates
    }

    /// The allocation alone: the shared counter over taken keys — the
    /// five kinds added in turn take the block's ids in order (line 06,
    /// curve 07, area 08, point 09, alignment major 0a, the captured
    /// order), a style below the block (a collection's id-30 default)
    /// does not move it, a free block starts at the first id, and a gap
    /// in the block is filled by the next id after the largest taken.
    #[test]
    fn the_shared_block_allocation() {
        let first = PARCELLINE.first_id;
        let none: [u32; 0] = [];
        assert_eq!(next_shared_id(none.into_iter(), first), 0x8000_1406);
        assert_eq!(next_shared_id([30u32, 0x1e].into_iter(), first), 0x8000_1406, "defaults below the block");
        assert_eq!(next_shared_id([0x8000_1406u32].into_iter(), first), 0x8000_1407, "the counter-example: the first id taken");
        assert_eq!(next_shared_id([0x8000_1406u32, 30].into_iter(), first), 0x8000_1407);
        // the five kinds in turn: 06..0a
        let mut taken = Vec::new();
        for expected in [0x8000_1406u32, 0x8000_1407, 0x8000_1408, 0x8000_1409, 0x8000_140a] {
            let id = next_shared_id(taken.iter().copied(), first);
            assert_eq!(id, expected);
            taken.push(id);
        }
        // a hole in the block: the next id sits after the largest taken
        assert_eq!(next_shared_id([0x8000_1406u32, 0x8000_1408].into_iter(), first), 0x8000_1409);
    }

    /// An empty collection node `key` under a root `root_key` of the
    /// label node (test scaffold for the kinds a code-built drawing's
    /// tree does not carry).
    fn empty_collection(doc: &mut CadDocument, labels: Handle, root_key: u32, key: u32) -> Handle {
        let existing = read_node(doc, labels).unwrap().children.iter().find(|c| c.0 == root_key as i32).map(|c| Handle::new(c.1));
        let collection = doc.allocate_handle();
        // an empty collection node: its key, no children
        put_object(doc, "AECC_TREE_NODE", collection, labels, Vec::new(), |w| {
            w.write_bit_long(key as i32);
            w.write_bit_long(0);
            w.write_bit_long(0);
            bits(w, "010");
        }, Body { refs: Vec::new(), strings: vec![String::new()] }).unwrap();
        let root = existing.unwrap_or_else(|| {
            let root = doc.allocate_handle();
            // the kind's root node with the collection as its one child
            put_object(doc, "AECC_TREE_NODE", root, labels, Vec::new(), |w| {
                w.write_bit_long(root_key as i32);
                w.write_bit_long(1);
                w.write_bit_long(key as i32);
                w.write_bit_long(0);
                bits(w, "010");
            }, Body { refs: vec![soft_owner(collection.value())], strings: vec![String::new()] }).unwrap();
            add_node_child(doc, labels, root_key as i32, root, "").unwrap();
            root
        });
        if existing.is_some() {
            add_node_child(doc, root, key as i32, collection, "").unwrap();
        }
        collection
    }

    /// Two styles of one kind with a style of another kind in between
    /// take distinct keys of the shared block, and the five kinds added
    /// in turn take the block's ids in the captured order — in a drawing
    /// built in code, no capture needed (CI runs this).
    #[test]
    fn a_second_style_takes_the_next_key_of_the_shared_block() {
        let mut doc = CadDocument::new();
        doc.version = crate::types::DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        crate::classes::aec::civil::add_cogo_point(&mut doc, Some(1), Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        // the kinds a code-built tree lacks: their empty collections
        let styles = root_node(&doc, crate::classes::aec::civil::create::tree::KEY_STYLES).unwrap();
        let labels = read_node(&doc, styles).unwrap().children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1)).unwrap();
        empty_collection(&mut doc, labels, 0x2, 0xf00b433);
        empty_collection(&mut doc, labels, 0x2, 0xf00b434);
        empty_collection(&mut doc, labels, 0x2, 0xf00b432);
        empty_collection(&mut doc, labels, 0x25, 0xf00b401);
        // the five kinds in turn: the captured order 06..0a
        let mut keys = Vec::new();
        for (kind, name) in CAPTURE_KINDS {
            let h = add_new_label_style(&mut doc, kind, &format!("{name} A"), |_| {}).unwrap();
            let k = style_key(&doc, h);
            keys.push(k);
        }
        assert_eq!(keys, [0x8000_1406u32, 0x8000_1407, 0x8000_1408, 0x8000_1409, 0x8000_140a], "the five kinds in turn");
        // two of one kind with another kind in between: distinct keys
        let line = add_new_label_style(&mut doc, NewLabelKind::ParcelLine, "ZZEM Line B", |_| {}).unwrap();
        let curve = add_new_label_style(&mut doc, NewLabelKind::ParcelCurve, "ZZEM Curve B", |_| {}).unwrap();
        let line2 = add_new_label_style(&mut doc, NewLabelKind::ParcelLine, "ZZEM Line C", |_| {}).unwrap();
        let (k1, kc, k2) = (style_key(&doc, line), style_key(&doc, curve), style_key(&doc, line2));
        assert_eq!((k1, kc, k2), (0x8000_140b, 0x8000_140c, 0x8000_140d));
        assert!(k1 != k2);
        assert!(duplicate_tree_keys(&doc).is_empty());
        // through a save and reopen: the keys stand, no duplicates
        let path = std::env::temp_dir().join(format!("shared_block_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).expect("roundtrip file removed");
        assert!(duplicate_tree_keys(&back).is_empty());
        assert_eq!((style_key(&back, line), style_key(&back, curve), style_key(&back, line2)), (k1, kc, k2));
        for (h, part) in [(line, "Line B"), (curve, "Curve B"), (line2, "Line C")] {
            let owner = object(&back, h).unwrap().owner;
            let strings = object(&back, owner).unwrap().decode().strings;
            assert!(strings.iter().any(|s| s.contains(part)), "{part}: the collection does not list the style (has {strings:?})");
            assert!(label_style(&back, h).is_some(), "{part}: the style does not read");
        }
    }

    /// A second style of one kind takes the next key of the shared
    /// block, also after a style of another kind took one in between —
    /// in the captured drawing (the application's own records around
    /// the adds).
    #[test]
    fn a_second_style_takes_the_next_key_in_the_captured_drawing() {
        let Some(dir) = std::env::var_os("ACADRUST_LABELEMPTY_CAPTURES_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut doc = DwgReader::from_file(dir.join("B_before.dwg")).unwrap().read().unwrap();
        let line = add_new_label_style(&mut doc, NewLabelKind::ParcelLine, "ZZEM Line One", |_| {}).unwrap();
        let curve = add_new_label_style(&mut doc, NewLabelKind::ParcelCurve, "ZZEM Curve One", |_| {}).unwrap();
        let line2 = add_new_label_style(&mut doc, NewLabelKind::ParcelLine, "ZZEM Line Two", |_| {}).unwrap();
        let (k1, kc, k2) = (style_key(&doc, line), style_key(&doc, curve), style_key(&doc, line2));
        assert_eq!((k1, kc, k2), (0x8000_1406, 0x8000_1407, 0x8000_1408), "the shared block's order");
        assert!(k1 != k2, "two styles of one kind share no key");
        assert!(duplicate_tree_keys(&doc).is_empty(), "the tree holds a duplicate key");
        let path = dir.join("shared_block_roundtrip.dwg");
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).expect("roundtrip file removed");
        assert!(duplicate_tree_keys(&back).is_empty(), "the re-opened tree holds a duplicate key");
        assert_eq!((style_key(&back, line), style_key(&back, curve), style_key(&back, line2)), (k1, kc, k2));
        // the re-opened collections list the styles under their keys'
        // names, and each style's records read
        for (h, part) in [(line, "Line One"), (curve, "Curve One"), (line2, "Line Two")] {
            let owner = object(&back, h).unwrap().owner;
            let parent = object(&back, owner).unwrap();
            let strings = parent.decode().strings;
            assert!(strings.iter().any(|s| s.contains(part)), "{part}: the collection does not list the style (has {strings:?})");
            assert!(label_style(&back, h).is_some(), "{part}: the style does not read");
        }
    }

    /// The captured kinds: the new style's name and the component names
    /// under it (the 15 created records of the three stages).
    const CAPTURE_KINDS: [(NewLabelKind, &str); 5] = [
        (NewLabelKind::ParcelLine, "ZZEM Line From Nothing"),
        (NewLabelKind::ParcelCurve, "ZZEM Curve From Nothing"),
        (NewLabelKind::ParcelArea, "ZZEM Area From Nothing"),
        (NewLabelKind::Point, "ZZEM Point From Nothing"),
        (NewLabelKind::AlignmentMajorStation, "ZZEM AlignMajor From Nothing"),
    ];

    /// A node record's tail with its two date keys blanked (they are
    /// the times of writing).
    fn node_tail_without_dates(bits: &str) -> String {
        let b: Vec<char> = bits.chars().collect();
        let mut out = String::new();
        for (i, c) in b.iter().enumerate() {
            out.push(if (115..179).contains(&i) || (255..319).contains(&i) { 'x' } else { *c });
        }
        out
    }

    /// The label node of a drawing.
    fn labels_node(doc: &CadDocument) -> Handle {
        let styles = root_node(doc, crate::classes::aec::civil::create::tree::KEY_STYLES).unwrap();
        read_node(doc, styles).unwrap().children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1)).unwrap()
    }

    /// The collection-creation records reproduce bit for bit
    /// (ACADRUST_LABELEMPTY_CAPTURES_DIR, stage D): replaying the five
    /// adds into D_before creates the missing parcel and alignment
    /// label roots, collections, default styles and default components
    /// the application wrote around the same adds in D_after. Compared
    /// per record: the nodes by key, children keys, key-block runs and
    /// class data (the two date keys are the times of writing and the
    /// children's handles the drawing's own), the styles and components
    /// by [`new_style_parts`], and the string lists with the session
    /// texts blanked.
    #[test]
    fn the_collection_creation_records_reproduce_bit_for_bit() {
        let Some(dir) = std::env::var_os("ACADRUST_LABELEMPTY_CAPTURES_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut doc = DwgReader::from_file(dir.join("D_before.dwg")).unwrap().read().unwrap();
        let after = DwgReader::from_file(dir.join("D_after.dwg")).unwrap().read().unwrap();
        for (kind, name) in CAPTURE_KINDS {
            add_new_label_style(&mut doc, kind, name, |_| {}).unwrap();
        }
        assert!(duplicate_tree_keys(&doc).is_empty(), "the written tree holds a duplicate key");
        for t in FIVE_TEMPLATES {
            let mut w = labels_node(&doc);
            let mut c = labels_node(&after);
            for &k in t.chain {
                w = read_node(&doc, w).unwrap().children.iter().find(|ch| ch.0 == k).map(|ch| Handle::new(ch.1)).unwrap_or_else(|| panic!("{}: the written chain lacks {k}", t.class_text));
                c = read_node(&after, c).unwrap().children.iter().find(|ch| ch.0 == k).map(|ch| Handle::new(ch.1)).unwrap_or_else(|| panic!("{}: the captured chain lacks {k}", t.class_text));
                let wn = read_node(&doc, w).unwrap();
                let cn = read_node(&after, c).unwrap();
                assert_eq!(wn.key, cn.key, "{}: node {k} key", t.class_text);
                // the application has been captured materializing a
                // whole group's collections around the first style of a
                // kind (its alignment root holds all fifteen), the
                // writer creates the requested kind's chain: every
                // written child key is a captured one
                assert!(wn.children.len() <= cn.children.len(), "{}: node {k} children", t.class_text);
                for wc in wn.children.iter() {
                    assert!(cn.children.iter().any(|cc| cc.0 == wc.0), "{}: node {k} child key {}", t.class_text, wc.0);
                }
                assert_eq!(node_tail_without_dates(&wn.bits), node_tail_without_dates(&cn.bits), "{}: node {k} tail", t.class_text);
                // a collection's default-style soft pointer names its 0x1e
                // child (a root names none — its children are collections):
                // the written pointer is compared at the captured default
                let def = |d: &CadDocument, h: Handle| { let n = read_node(d, h)?; n.children.iter().find(|c| c.0 == 0x1e).map(|c| Handle::new(c.1)) };
                let (wv, cv) = (def(&doc, w).map(|h| h.value()), def(&after, c).map(|h| h.value()));
                let mapped: Vec<(DwgReferenceType, u64)> = wn.refs.iter().map(|r| match (wv, cv) {
                    (Some(a), Some(b)) if r.1 == a => (r.0, b),
                    _ => (r.0, r.1),
                }).collect();
                // The named structural gap: the application materializes a
                // whole group's collections around the first style of an
                // alignment kind, and those collections keep their
                // default-style soft pointer where the single-collection
                // add nulls it (captured in D: the alignment collection's
                // names its default, the parcel collections' are null).
                // That pointer slot is the one record difference the gap
                // explains; every other reference must be equal.
                let equal = mapped.len() == cn.refs.len() && mapped.iter().zip(cn.refs.iter()).all(|(a, b)| a.0 == b.0 && a.1 == b.1);
                let gap_pointer = mapped.len() == cn.refs.len()
                    && mapped.first().is_some_and(|r| r.0 == DwgReferenceType::SoftPointer && r.1 == 0)
                    && cn.refs.first().is_some_and(|r| r.0 == DwgReferenceType::SoftPointer && Some(r.1) == cv)
                    && mapped.iter().zip(cn.refs.iter()).all(|(a, b)| a.0 == b.0 || (a.0 == DwgReferenceType::SoftPointer && b.0 == DwgReferenceType::SoftPointer))
                    && mapped.iter().skip(1).zip(cn.refs.iter().skip(1)).all(|(a, b)| a.1 == b.1);
                assert!(equal || gap_pointer, "{}: node {k} refs", t.class_text);
                assert_eq!(wn.own, cn.own, "{}: node {k} own strings", t.class_text);                assert_eq!(wn.names, cn.names, "{}: node {k} child names", t.class_text);
                let (w2, c2) = session_masked(&wn.texts, &cn.texts);
                assert_eq!(w2, c2, "{}: node {k} texts", t.class_text);
            }
            // the collection's default style and its components
            let wd = read_node(&doc, w).unwrap().children.iter().find(|ch| ch.0 == 0x1e).map(|ch| Handle::new(ch.1)).unwrap();
            let cd = read_node(&after, c).unwrap().children.iter().find(|ch| ch.0 == 0x1e).map(|ch| Handle::new(ch.1)).unwrap();
            let (wid, wruns, wclass, wstrings) = new_style_parts(&doc, wd, true);
            let (cid, cruns, cclass, cstrings) = new_style_parts(&after, cd, true);
            assert_eq!((wid, wruns, wclass), (cid, cruns, cclass), "{}: default style", t.class_text);
            let (w2, c2) = session_masked(&wstrings, &cstrings);
            assert_eq!(w2, c2, "{}: default style texts", t.class_text);
            let wcomps = object(&doc, wd).unwrap().label_style_components();
            let ccomps = object(&after, cd).unwrap().label_style_components();
            assert_eq!(wcomps.len(), ccomps.len(), "{}: default component count", t.class_text);
            for (wc, cc) in wcomps.iter().zip(ccomps.iter()) {
                assert_eq!(new_style_parts(&doc, Handle::new(*wc), false), new_style_parts(&after, Handle::new(*cc), false), "{}: default component", t.class_text);
            }
        }
    }

    /// The collection-creation records reproduce bit for bit in a
    /// unit-carrying drawing too (ACADRUST_LABELKINDS_CAPTURES_DIR,
    /// stage F: a crate-written drawing saved by the application with
    /// `InsUnits` Feet — its parcel label roots, collections, default
    /// styles and default components are the ensure's records alone,
    /// no adds). The ensure runs directly, without an add.
    #[test]
    fn the_feet_collection_records_reproduce_bit_for_bit() {
        let Some(dir) = std::env::var_os("ACADRUST_LABELKINDS_CAPTURES_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut doc = DwgReader::from_file(dir.join("F_before.dwg")).unwrap().read().unwrap();
        let after = DwgReader::from_file(dir.join("F_after.dwg")).unwrap().read().unwrap();
        doc.header.insertion_units = 2; // Feet: the capture's edit
        for t in [FIVE_TEMPLATES[0], FIVE_TEMPLATES[1], FIVE_TEMPLATES[2]] {
            ensure_label_style_collection(&mut doc, t).unwrap();
        }
        assert!(duplicate_tree_keys(&doc).is_empty(), "the written tree holds a duplicate key");
        for t in [FIVE_TEMPLATES[0], FIVE_TEMPLATES[1], FIVE_TEMPLATES[2]] {
            let mut w = labels_node(&doc);
            let mut c = labels_node(&after);
            for &k in t.chain {
                w = read_node(&doc, w).unwrap().children.iter().find(|ch| ch.0 == k).map(|ch| Handle::new(ch.1)).unwrap_or_else(|| panic!("{}: the written chain lacks {k}", t.class_text));
                c = read_node(&after, c).unwrap().children.iter().find(|ch| ch.0 == k).map(|ch| Handle::new(ch.1)).unwrap_or_else(|| panic!("{}: the captured chain lacks {k}", t.class_text));
                let wn = read_node(&doc, w).unwrap();
                let cn = read_node(&after, c).unwrap();
                assert_eq!(wn.key, cn.key, "{}: node {k} key", t.class_text);
                assert_eq!(wn.children.len(), cn.children.len(), "{}: node {k} children", t.class_text);
                assert_eq!(node_tail_without_dates(&wn.bits), node_tail_without_dates(&cn.bits), "{}: node {k} tail", t.class_text);
                // a collection's default-style soft pointer names its 0x1e
                // child (a root names none — its children are collections):
                // the written pointer is compared at the captured default
                let def = |d: &CadDocument, h: Handle| { let n = read_node(d, h)?; n.children.iter().find(|c| c.0 == 0x1e).map(|c| Handle::new(c.1)) };
                let (wdd, cdd) = (def(&doc, w), def(&after, c));
                let mapped: Vec<(DwgReferenceType, u64)> = wn.refs.iter().map(|r| match (wdd, cdd) {
                    (Some(a), Some(b)) if r.1 == a.value() => (r.0, b.value()),
                    _ => (r.0, r.1),
                }).collect();
                assert!(mapped.iter().zip(cn.refs.iter()).all(|(a, b)| a.0 == b.0 && a.1 == b.1) && mapped.len() == cn.refs.len(), "{}: node {k} refs", t.class_text);
                let (w2, c2) = session_masked(&wn.texts, &cn.texts);
                assert_eq!(w2, c2, "{}: node {k} texts", t.class_text);
            }
            let wd = read_node(&doc, w).unwrap().children.iter().find(|ch| ch.0 == 0x1e).map(|ch| Handle::new(ch.1)).unwrap();
            let cd = read_node(&after, c).unwrap().children.iter().find(|ch| ch.0 == 0x1e).map(|ch| Handle::new(ch.1)).unwrap();
            assert_eq!(new_style_parts(&doc, wd, true).1, new_style_parts(&after, cd, true).1, "{}: default style runs", t.class_text);
            assert_eq!(new_style_parts(&doc, wd, true).2, new_style_parts(&after, cd, true).2, "{}: default style class", t.class_text);
            let (w2, c2) = session_masked(&new_style_parts(&doc, wd, true).3, &new_style_parts(&after, cd, true).3);
            assert_eq!(w2, c2, "{}: default style texts", t.class_text);
            let wcomps = object(&doc, wd).unwrap().label_style_components();
            let ccomps = object(&after, cd).unwrap().label_style_components();
            assert_eq!(wcomps.len(), ccomps.len(), "{}: default component count", t.class_text);
            for (wc, cc) in wcomps.iter().zip(ccomps.iter()) {
                assert_eq!(new_style_parts(&doc, Handle::new(*wc), false), new_style_parts(&after, Handle::new(*cc), false), "{}: default component", t.class_text);
            }
        }
    }

    /// The captured created styles' records reproduce bit for bit from
    /// the kind's template and the typed values the reader reports of the
    /// captured records (the settings and components `edit` gives). B is
    /// the template's own stage: no edits. A and D differ in the typed
    /// values the application derives from its state (label property
    /// codes of the contents, unit-scaled geometry), passed as edits.
    /// Stage D's drawing holds none of the four non-point kinds'
    /// collections: its adds create them (see
    /// [`the_collection_creation_records_reproduce_bit_for_bit`]). D is
    /// unitless (`InsUnits` 0): the kinds' unitless records, which the
    /// writer selects by the drawing's own units, are asserted bit for
    /// bit like the others.
    #[test]
    fn the_capture_new_style_records_reproduce_bit_for_bit() {
        let Some(dir) = std::env::var_os("ACADRUST_LABELEMPTY_CAPTURES_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        for (stage, edits) in [("B", false), ("A", true), ("D", false)] {
            let mut doc = DwgReader::from_file(dir.join(format!("{stage}_before.dwg"))).unwrap().read().unwrap();
            let after = DwgReader::from_file(dir.join(format!("{stage}_after.dwg"))).unwrap().read().unwrap();
            for (kind, name) in CAPTURE_KINDS {
                // the captured style's handle and typed values
                let captured = find_by_name(&after, name).unwrap();
                let typed = label_style(&after, captured).unwrap();
                let h = add_new_label_style(&mut doc, kind, name, |s| {
                    if edits {
                        *s = typed.clone();
                    }
                })
                .unwrap();
                let (wid, wruns, wclass, wstrings) = new_style_parts(&doc, h, true);
                let (cid, cruns, cclass, cstrings) = new_style_parts(&after, captured, true);
                assert_eq!(wruns, cruns, "{stage} {name}: key block");
                assert_eq!(wclass, cclass, "{stage} {name}: class data");
                assert_eq!(wstrings, cstrings, "{stage} {name}: texts");
                assert_eq!(wid, cid, "{stage} {name}: style id");
                // the components: same ids in order, records equal
                let written: Vec<u64> = object(&doc, h).unwrap().label_style_components();
                let captured_comps: Vec<u64> = object(&after, captured).unwrap().label_style_components();
                assert_eq!(written.len(), captured_comps.len(), "{stage} {name}: component count");
                for (w, c) in written.iter().zip(&captured_comps) {
                    assert_eq!(new_style_parts(&doc, Handle::new(*w), false), new_style_parts(&after, Handle::new(*c), false), "{stage} {name}: component");
                }
                // read back with the written values: through a save and
                // reopen, the reader's own path over the file
                let file = format!("{stage}_roundtrip_{}.dwg", name.replace(' ', "_"));
                let path = dir.join(file);
                DwgWriter::write_to_file(&path, &doc).unwrap();
                let back_doc = DwgReader::from_file(&path).unwrap().read().unwrap();
                std::fs::remove_file(&path).expect("roundtrip file removed");
                let back = label_style(&back_doc, h).unwrap_or_else(|| panic!("{stage} {name}: the written style does not read back"));
                assert_eq!(back, typed, "{stage} {name}: reads back");
            }
        }
    }

    /// The E2 capture's keys in the add order (the names the adds were
    /// captured under are "ZZ2 <key> From Nothing").
    const KIND_KEYS: [&str; 55] = ["GEN_LINE", "GEN_CURVE", "GEN_LINK", "GEN_MARKER", "GEN_NOTE", "GEN_SHAPE", "ALN_LINE", "ALN_CURVE", "ALN_GEOMPT", "ALN_MINORST", "ALN_POI", "ALN_SPIRAL", "ALN_STAEQ", "ALN_STAOFF", "ALN_DESIGNSPD", "ALN_CANTCRIT", "ALN_SUPERCRIT", "ALN_TANINT", "ALN_VERTGEOMPT", "CAT_AREA", "CAT_FLOWSEG", "INT_LOCATION", "ML_LEFT", "ML_RIGHT", "PIPE_PLANPROF", "PIPE_CROSSPROF", "PIPE_CROSSSEC", "PRF_LINE", "PRF_CURVE", "PRF_GRADEBREAK", "PRF_GRADEBREAD", "PRF_HORGEOMPT", "PRF_MAJORST", "PRF_MINORST", "PV_STAELEV", "PV_DEPTH", "PROJ_PRFVIEW", "PROJ_SECVIEW", "SL_STYLE", "SEC_SEGMENT", "SEC_GRADEBREAK", "SEC_MAJOROFF", "SEC_MINOROFF", "SEC_CORRIDORPT", "SV_OFFELEV", "SV_GRADE", "ST_STYLE", "SURF_CONTOUR", "SURF_SLOPE", "SURF_SPOTELEV", "SURF_WATERSHED", "SRV_LINE", "SRV_CURVE", "SRV_FIGURE", "VF_STYLE"];

    /// The two string lists positionally: slots that agree stay; slots
    /// that differ with one side empty are the application's session
    /// texts (its user name, which the writer leaves empty) — both
    /// blanked; slots that differ holding two non-empty texts stay as
    /// they are (those must agree, and the assert fails on them).
    fn session_masked(w: &[String], c: &[String]) -> (Vec<String>, Vec<String>) {
        let mut w2 = w.to_vec();
        let mut c2 = c.to_vec();
        assert_eq!(w2.len(), c2.len(), "string list lengths");
        for i in 0..w2.len() {
            if w2[i] != c2[i] && (w2[i].is_empty() || c2[i].is_empty()) {
                w2[i] = String::new();
                c2[i] = String::new();
            }
        }
        (w2, c2)
    }

    /// The 55 further kinds' captured created records reproduce from
    /// the kind's template and the typed values the reader reports of
    /// the captured records (ACADRUST_LABELKINDS_CAPTURES_DIR, the
    /// labelempty2 drawing set E2_before/E2_after; no captured byte
    /// ships in the tree). The key window is the drawing-state part:
    /// the capture's session numbered its styles from a higher block
    /// start (the RUNLOG's session-counter finding), the writer takes
    /// the file-derivable first free key of the block, so the style
    /// keys are compared as one constant offset and every other bit of
    /// the records must agree.
    #[test]
    fn the_further_kind_captures_reproduce_their_records() {
        let Some(dir) = std::env::var_os("ACADRUST_LABELKINDS_CAPTURES_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut doc = DwgReader::from_file(dir.join("E2_before.dwg")).unwrap().read().unwrap();
        let after = DwgReader::from_file(dir.join("E2_after.dwg")).unwrap().read().unwrap();
        let mut written = Vec::new();
        for (kind, key) in KIND_KINDS.into_iter().zip(KIND_KEYS) {
            let name = format!("ZZ2 {key} From Nothing");
            let h = add_new_label_style(&mut doc, kind, &name, |_| {}).unwrap();
            written.push((h, name));
        }
        assert!(duplicate_tree_keys(&doc).is_empty(), "the written tree holds a duplicate key");
        let (first_written, first_captured) = (style_key(&doc, written[0].0), style_key(&after, find_by_name(&after, &written[0].1).unwrap()));
        let delta = first_captured - first_written;
        assert_eq!(first_written, 0x8000_1406, "the first free key of the block");
        for (h, name) in &written {
            let captured = find_by_name(&after, name).unwrap();
            let typed = label_style(&after, captured).unwrap();
            let (wlen, wruns, wclass, wstrings) = new_style_parts(&doc, *h, true);
            let (clen, cruns, cclass, cstrings) = new_style_parts(&after, captured, true);
            assert_eq!(wlen, clen, "{name}: key block length");
            assert_eq!(wruns, cruns, "{name}: key block");
            assert_eq!(wclass, cclass, "{name}: class data");
            let (w2, c2) = session_masked(&wstrings, &cstrings);
            assert_eq!(w2, c2, "{name}: texts");
            assert_eq!(style_key(&doc, *h) as u64, style_key(&after, captured) as u64 - delta as u64, "{name}: style key offset by the session block start");
            // the components: same ids in order, records equal
            let written_comps: Vec<u64> = object(&doc, *h).unwrap().label_style_components();
            let captured_comps: Vec<u64> = object(&after, captured).unwrap().label_style_components();
            assert_eq!(written_comps.len(), captured_comps.len(), "{name}: component count");
            for (w, c) in written_comps.iter().zip(&captured_comps) {
                let (wl, wrn, wcl, wst) = new_style_parts(&doc, Handle::new(*w), false);
                let (cln, crn, ccl, cst) = new_style_parts(&after, Handle::new(*c), false);
                assert_eq!((wl, wrn, wcl), (cln, crn, ccl), "{name}: component");
                let (w2, c2) = session_masked(&wst, &cst);
                assert_eq!(w2, c2, "{name}: component texts");
                assert_eq!(style_key(&doc, Handle::new(*w)), style_key(&after, Handle::new(*c)), "{name}: component id");
            }
            // read back with the written values: through a save and
            // reopen, the reader's own path over the file
            let path = dir.join(format!("e2_roundtrip_{}.dwg", name.replace(' ', "_")));
            DwgWriter::write_to_file(&path, &doc).unwrap();
            let back_doc = DwgReader::from_file(&path).unwrap().read().unwrap();
            std::fs::remove_file(&path).expect("roundtrip file removed");
            let back = label_style(&back_doc, *h).unwrap_or_else(|| panic!("{name}: the written style does not read back"));
            assert_eq!(back, typed, "{name}: reads back");
        }
    }

    /// A drawing whose units are Feet writes the same records as a
    /// metric one: the point and general-note kinds' captured Feet
    /// records (ACADRUST_LABELKINDS_CAPTURES_DIR, F_before/F_after —
    /// the application's `InsUnits` set to Feet in the same
    /// transaction as the adds) equal the templates' class data bit
    /// for bit; the style keys compare as the session's constant
    /// offset (GAP 2).
    #[test]
    fn the_feet_captures_equal_the_metric_templates() {
        let Some(dir) = std::env::var_os("ACADRUST_LABELKINDS_CAPTURES_DIR") else { return };
        let dir = std::path::PathBuf::from(dir);
        let mut doc = DwgReader::from_file(dir.join("F_before.dwg")).unwrap().read().unwrap();
        let after = DwgReader::from_file(dir.join("F_after.dwg")).unwrap().read().unwrap();
        doc.header.insertion_units = 2; // Feet: the edit the capture made before its adds
        let mut written = Vec::new();
        for (kind, name) in [(NewLabelKind::Point, "ZZ3 Point From Nothing"), (NewLabelKind::GeneralNote, "ZZ3 GenNote From Nothing")] {
            let h = add_new_label_style(&mut doc, kind, name, |_| {}).unwrap();
            written.push((h, name));
        }
        let (first_written, first_captured) = (style_key(&doc, written[0].0), style_key(&after, find_by_name(&after, written[0].1).unwrap()));
        let delta = (first_captured as u64) - (first_written as u64);
        for (h, name) in &written {
            let captured = find_by_name(&after, name).unwrap();
            let typed = label_style(&after, captured).unwrap();
            let (_, wruns, wclass, wstrings) = new_style_parts(&doc, *h, true);
            let (_, cruns, cclass, cstrings) = new_style_parts(&after, captured, true);
            assert_eq!(wruns, cruns, "{name}: key block");
            assert_eq!(wclass, cclass, "{name}: class data");
            let (w2, c2) = session_masked(&wstrings, &cstrings);
            assert_eq!(w2, c2, "{name}: texts");
            assert_eq!(style_key(&doc, *h) as u64 + delta, style_key(&after, captured) as u64, "{name}: style key offset");
            let written_comps: Vec<u64> = object(&doc, *h).unwrap().label_style_components();
            let captured_comps: Vec<u64> = object(&after, captured).unwrap().label_style_components();
            assert_eq!(written_comps.len(), captured_comps.len(), "{name}: component count");
            for (w, c) in written_comps.iter().zip(&captured_comps) {
                assert_eq!(new_style_parts(&doc, Handle::new(*w), false), new_style_parts(&after, Handle::new(*c), false), "{name}: component");
            }
            let path = dir.join(format!("f_roundtrip_{}.dwg", name.replace(' ', "_")));
            DwgWriter::write_to_file(&path, &doc).unwrap();
            let back_doc = DwgReader::from_file(&path).unwrap().read().unwrap();
            std::fs::remove_file(&path).expect("roundtrip file removed");
            let back = label_style(&back_doc, *h).unwrap_or_else(|| panic!("{name}: the written style does not read back"));
            assert_eq!(back, typed, "{name}: reads back");
        }
    }

    /// The label style whose name contains `name` (the tree walk of the
    /// probe).
    fn find_by_name(doc: &CadDocument, name: &str) -> Option<Handle> {
        let styles = root_node(doc, crate::classes::aec::civil::create::tree::KEY_STYLES)?;
        let mut stack = vec![styles];
        while let Some(h) = stack.pop() {
            if let Some(node) = read_node(doc, h) {
                let mut names = node.names.iter();
                for (k, ch) in &node.children {
                    stack.push(Handle::new(*ch));
                    if *k < 0 && names.next().is_some_and(|n| n.contains(name)) {
                        return Some(Handle::new(*ch));
                    }
                }
            }
        }
        None
    }

    /// A copy of the default point label style reads back with the
    /// settings and component values it was written with.
    #[test]
    fn point_label_style_reads_back_as_written() {
        let mut doc = CadDocument::new();
        crate::classes::aec::civil::add_cogo_point(&mut doc, None, Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let h = add_point_label_style(&mut doc, "LS1", |s| {
            s.settings.orientation = Some(2);
            s.settings.leader.color = Some(Color::from_index(1));
            s.settings.dragged.max_text_width = Some(0.5);
            s.components[0].height = Some(0.25);
            s.components[0].contents = "N <[16797697(2803|2817)]>".into();
            s.components[1].x_offset = 0.1;
            s.components[1].text_color = Some(Color::ByBlock);
        })
        .unwrap();
        let back = label_style(&doc, h).unwrap();
        assert_eq!(back.settings.orientation, Some(2));
        assert_eq!(back.settings.leader.color, Some(Color::from_index(1)));
        assert_eq!(back.settings.dragged.max_text_width, Some(0.5));
        assert_eq!(back.settings.insert, None);
        assert_eq!(back.components.len(), 3);
        assert_eq!((back.components[0].height, back.components[0].contents.as_str()), (Some(0.25), "N <[16797697(2803|2817)]>"));
        assert_eq!((back.components[1].x_offset, back.components[1].text_color), (0.1, Some(Color::ByBlock)));
        add_point_label_style(&mut doc, "ls1", |_| {}).unwrap_err();
    }

    /// A copy without the last text component and with two new ones lists
    /// the kept component and the new ones (ids from 0x80050001) in order.
    #[test]
    fn components_are_removed_and_added() {
        let mut doc = CadDocument::new();
        crate::classes::aec::civil::add_cogo_point(&mut doc, None, Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let h = add_point_label_style(&mut doc, "LS2", |s| {
            let last = s.components.pop().unwrap();
            let mut a = s.new_text_component("A1").unwrap();
            a.contents = "Extra".into();
            let b = s.new_text_component("A2").unwrap();
            s.components.extend([a, b]);
            assert_ne!(last.id, 0);
        })
        .unwrap();
        let back = label_style(&doc, h).unwrap();
        let ids: Vec<u32> = back.components.iter().map(|c| c.id).collect();
        assert_eq!(ids.len(), 4);
        assert_eq!(&ids[2..], &[0x8005_0001, 0x8005_0002]);
        assert_eq!((back.components[2].name.as_deref(), back.components[2].contents.as_str(), back.components[2].anchor_point), (Some("A1"), "Extra", -4));
        let fields = object(&doc, h).unwrap().label_fields(true).unwrap().0;
        assert_eq!(fields.entry_count(), 4);
        add_point_label_style(&mut doc, "LS3", |s| s.components.push(s.new_text_component("").unwrap())).unwrap_err();
    }

    /// Line and block components are added after the others (lines under
    /// text ids with their names, blocks numbered from 0xA71) and can be
    /// removed again in a copy.
    #[test]
    fn line_and_block_components_are_added_and_removed() {
        let mut doc = CadDocument::new();
        crate::classes::aec::civil::add_cogo_point(&mut doc, None, Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let h = add_point_label_style(&mut doc, "LB1", |s| {
            let mut l = s.new_line_component("L1").unwrap();
            l.angle = 0.5;
            let mut b = s.new_block_component().unwrap();
            b.height = 0.05;
            s.lines.push(l);
            s.blocks.extend([b.clone(), b]);
        })
        .unwrap();
        let back = label_style(&doc, h).unwrap();
        assert_eq!((back.lines.len(), back.lines[0].id, back.lines[0].name.as_deref(), back.lines[0].angle), (1, 0x8005_0001, Some("L1"), 0.5));
        assert_eq!(back.blocks.iter().map(|b| (b.id, b.height)).collect::<Vec<_>>(), vec![(0xA71, 0.05), (0xA72, 0.05)]);
        add_point_label_style(&mut doc, "LB2", |s| s.lines.push(s.new_line_component(" ").unwrap())).unwrap_err();
        let h2 = add_label_style(&mut doc, h, "LB3", |s| {
            s.lines.clear();
            s.blocks.remove(0);
        })
        .unwrap();
        let back = label_style(&doc, h2).unwrap();
        assert_eq!((back.lines.len(), back.blocks.iter().map(|b| b.id).collect::<Vec<_>>()), (0, vec![0xA72]));
        assert_eq!(object(&doc, h2).unwrap().label_fields(true).unwrap().0.entry_count(), 4);
    }

    /// Tick and direction arrow components are added under text ids with
    /// their names, read back with the written values and removed again
    /// in a copy.
    #[test]
    fn tick_and_arrow_components_are_added_and_removed() {
        let mut doc = CadDocument::new();
        crate::classes::aec::civil::add_cogo_point(&mut doc, None, Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let h = add_point_label_style(&mut doc, "TA1", |s| {
            let mut t = s.new_tick_component("T1").unwrap();
            (t.rotation, t.height, t.align_with_object, t.block) = (0.3, 0.03, false, 0x15);
            let mut a = s.new_arrow_component("A1").unwrap();
            (a.length, a.fixed_length, a.rotation, a.x_offset) = (0.06, true, 0.2, 0.01);
            s.ticks.push(t);
            s.arrows.push(a);
        })
        .unwrap();
        let back = label_style(&doc, h).unwrap();
        let t = &back.ticks[0];
        assert_eq!((t.id, t.name.as_deref(), t.rotation, t.height, t.align_with_object, t.block), (0x8005_0001, Some("T1"), 0.3, 0.03, false, 0x15));
        let a = &back.arrows[0];
        assert_eq!((a.id, a.name.as_deref(), a.length, a.fixed_length, a.rotation, a.x_offset, a.arrowhead_size), (0x8005_0002, Some("A1"), 0.06, true, 0.2, 0.01, 1.0 / 120.0));
        add_point_label_style(&mut doc, "TA2", |s| s.arrows.push(s.new_arrow_component("").unwrap())).unwrap_err();
        let h2 = add_label_style(&mut doc, h, "TA3", |s| s.ticks.clear()).unwrap();
        let back = label_style(&doc, h2).unwrap();
        assert_eq!((back.ticks.len(), back.arrows.len()), (0, 1));
    }

    /// A text iterator's text settings and kind read; a copy writes its
    /// edited values, leaves it out when removed and refuses a new one.
    #[test]
    fn text_iterators_are_edited_and_removed() {
        let mut doc = CadDocument::new();
        crate::classes::aec::civil::add_cogo_point(&mut doc, None, Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let basic = Handle::new(super::super::default_styles::ensure_intersection_label_style(&mut doc).unwrap());
        let source = label_style(&doc, basic).unwrap();
        assert_eq!((source.iterators.len(), source.iterators[0].iterates, source.iterators[0].spiral_contents.is_none()), (1, 0x1907_A000, true));
        let h = add_label_style(&mut doc, basic, "IT1", |s| {
            s.iterators[0].text.contents = "Road".into();
            s.iterators[0].text.height = Some(0.02);
        })
        .unwrap();
        let back = label_style(&doc, h).unwrap();
        assert_eq!((back.iterators[0].text.id, back.iterators[0].text.contents.as_str(), back.iterators[0].text.height), (source.iterators[0].text.id, "Road", Some(0.02)));
        let h2 = add_label_style(&mut doc, h, "IT2", |s| s.iterators.clear()).unwrap();
        assert!(label_style(&doc, h2).unwrap().iterators.is_empty());
        add_label_style(&mut doc, h, "IT3", |s| {
            let mut i = s.iterators[0].clone();
            i.text.id = 0;
            s.iterators.push(i);
        }).unwrap_err();
    }

    /// The edit in place reads back: the settings and the component
    /// values, with the style's name, component set and texts standing;
    /// a zero-change edit writes nothing; a changed component set, a
    /// rename, an anchor point off the record's byte and a null handle
    /// are refused.
    #[test]
    fn label_style_edits_in_place() {
        let mut doc = CadDocument::new();
        let p = crate::classes::aec::civil::add_cogo_point(&mut doc, None, Vector3::new(1.0, 2.0, 3.0), None, None, None).unwrap();
        let h = add_point_label_style(&mut doc, "LS1", |_| {}).unwrap();
        set_label_style(&mut doc, h, |s| {
            s.settings.orientation = Some(2);
            s.settings.leader.color = Some(Color::from_index(2));
            s.components[0].height = Some(0.3);
            s.components[0].contents = "X <[16797697(2803|2817)]>".into();
            s.components[1].text_color = Some(Color::ByBlock);
            s.components[1].anchor_point = 6;
        })
        .unwrap();
        let back = label_style(&doc, h).unwrap();
        assert_eq!((back.settings.orientation, back.settings.leader.color), (Some(2), Some(Color::from_index(2))));
        assert_eq!((back.components[0].height, back.components[0].contents.as_str()), (Some(0.3), "X <[16797697(2803|2817)]>"));
        assert_eq!((back.components[1].text_color, back.components[1].anchor_point), (Some(Color::ByBlock), 6));
        assert_eq!(back.components.len(), 3);
        // A zero-change edit writes nothing.
        set_label_style(&mut doc, h, |_| {}).unwrap();
        assert_eq!(label_style(&doc, h).unwrap(), back);
        // Refusals: the component set, a rename (its fresh text id is the
        // id block's session counter, not derivable from the file), the
        // record's byte, a null handle.
        set_label_style(&mut doc, h, |s| s.components.push(s.new_text_component("N1").unwrap())).unwrap_err();
        set_label_style(&mut doc, h, |s| {
            s.components.pop();
        })
        .unwrap_err();
        set_label_style(&mut doc, h, |s| s.components[0].name = Some("Other".into())).unwrap_err();
        set_label_style(&mut doc, h, |s| s.components[0].anchor_point = 300).unwrap_err();
        set_label_style(&mut doc, h, |s| s.settings.layer = Some(0)).unwrap_err();
        set_label_style(&mut doc, p, |_| {}).unwrap_err();
    }

    /// The captured application edit (Civil 3D 2027, 2026-12-12: the
    /// parcel line label style "Overall Distance and Bearing"'s visible
    /// flag, `Properties.Label.Visibility.Value = false`, on a scratch
    /// copy of the tutorial corpus's Labels-Parcels.dwg, saved by the
    /// application; see the lane's CAPTURE.md). The writer's in-place
    /// edit of the same style equals the application's edited record: the
    /// same single changed bit run with the same value, every other bit,
    /// reference and text carried, and the written file re-opens with the
    /// edited value. No capture byte ships in the tree: the tests return
    /// without `LABELSTYLE_CAP_DIR`.
    #[test]
    fn label_style_the_captured_edit_is_bit_for_bit() {
        use crate::classes::aec::civil::create::support::{fields_of, object, refs_of};
        use crate::io::dwg::DwgReader;
        let Some(dir) = std::env::var_os("LABELSTYLE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        let find = |doc: &CadDocument| {
            doc.objects
                .iter()
                .find_map(|(h, o)| match o {
                    crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE" && a.decode().strings.first().map(String::as_str) == Some("Overall Distance and Bearing") => Some(*h),
                    _ => None,
                })
                .expect("the capture holds the parcel line label style")
        };
        let record = |doc: &CadDocument, h: Handle| {
            let o = object(doc, h).unwrap();
            let (data, ..) = o.main_stream().unwrap();
            let (_, fs, fe) = fields_of(o).unwrap();
            let bits: Vec<bool> = (fs..fe).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
            let refs: Vec<(u8, u64)> = refs_of(o).unwrap().iter().map(|r| (r.0 as u8, r.1)).collect();
            (bits, refs, o.decode().strings)
        };
        let base = open("BASE");
        let hb = find(&base);
        let before = record(&base, hb);
        let mut doc = open("BASE");
        let h = find(&doc);
        set_label_style(&mut doc, h, |s| s.settings.visible = Some(false)).unwrap();
        let app = open("LBL");
        let ha = find(&app);
        let ours = record(&doc, h);
        let theirs = record(&app, ha);
        assert_eq!(ours.1, theirs.1, "references");
        assert_eq!(ours.2, theirs.2, "texts");
        // The writer changes exactly the application's bits, with the
        // same values.
        let runs = |a: &[bool], b: &[bool]| {
            let mut r: Vec<(usize, usize)> = Vec::new();
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                if x != y {
                    match r.last_mut() {
                        Some((_, e)) if *e == i => *e = i + 1,
                        _ => r.push((i, i + 1)),
                    }
                }
            }
            r
        };
        let ours_only = runs(&before.0, &ours.0);
        let app_only = runs(&before.0, &theirs.0);
        assert_eq!(ours_only, app_only, "the writer changes exactly the application's bits");
        for (a, b) in ours_only.iter().zip(app_only.iter()) {
            for (i, j) in (a.0..a.1).zip(b.0..b.1) {
                assert_eq!(ours.0[i], theirs.0[j], "run {a:?} bit {i}");
            }
        }
        // The written file re-opens with the edited value.
        let path = std::env::temp_dir().join(format!("labelstyle-roundtrip-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        assert_eq!(label_style(&back, h).unwrap().settings.visible, Some(false));
    }

    /// The captured application component-value edits (Civil 3D 2027,
    /// 2026-12-12: five one-setting edits of the parcel line label style
    /// "Bearing over Distance"'s first text component — its contents, its
    /// height, its x offset, its color and its visibility — each on a
    /// fresh scratch copy of the tutorial corpus's Labels-Parcels.dwg
    /// (CV_BASE the untouched re-save), saved by the application; see the
    /// lane's CAPTURE.md). For the height, offset, color and visibility
    /// edits the writer's rewritten component record equals the
    /// application's edited record where the edit lives: the same changed
    /// bit runs with the same values, every other bit, reference and text
    /// carried, and the written file re-opens with the edited value. The
    /// contents edit is not claimed bit for bit: the application
    /// re-allocates the component's property id when it saves (its stage
    /// carries a fresh id), so the writer's composition is proven by its
    /// own read-back and file round trip, and the application's acceptance
    /// of a crate-written composition is recorded in the lane. No capture
    /// byte ships in the tree: the tests return without
    /// `LABELSTYLE_CAP_DIR`.
    #[test]
    fn label_style_the_captured_component_edits_are_bit_for_bit() {
        use crate::classes::aec::civil::LabelStyle;
        let Some(dir) = std::env::var_os("LABELSTYLE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        // The parcel LINE label style "Bearing over Distance": the parcel
        // label root's line collection names it (the drawing also holds a
        // general and an alignment label style of the same name — the
        // collection's entry, not a record-name search, tells them apart).
        let find = |doc: &CadDocument| {
            crate::classes::aec::civil::parcel_style_choices(doc, "AeccCreateParcelFromObjects")
                .line_label_styles
                .iter()
                .find(|(n, _)| n == "Bearing over Distance")
                .map(|(_, h)| *h)
                .expect("the capture holds the parcel line label style")
        };
        // The edited component's own record: the child whose head id is
        // the component's id.
        let child = |doc: &CadDocument, style: Handle, id: u32| {
            let src = object(doc, style).unwrap();
            src.label_style_components()
                .into_iter()
                .map(Handle::new)
                .find(|&c| head_id(doc, c) == Some(id))
                .expect("the style lists the component's record")
        };
        let record = |doc: &CadDocument, h: Handle| {
            let o = object(doc, h).unwrap();
            let (data, _start, _end) = o.main_stream().unwrap();
            let (_, fs, fe) = fields_of(o).unwrap();
            let bits: Vec<bool> = (fs..fe).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
            let refs: Vec<(u8, u64)> = refs_of(o).unwrap().iter().map(|r| (r.0 as u8, r.1)).collect();
            (bits, refs, o.decode().strings)
        };
        let runs = |a: &[bool], b: &[bool]| {
            let mut r: Vec<(usize, usize)> = Vec::new();
            for (i, (x, y)) in a.iter().zip(b.iter()).enumerate() {
                if x != y {
                    match r.last_mut() {
                        Some((_, e)) if *e == i => *e = i + 1,
                        _ => r.push((i, i + 1)),
                    }
                }
            }
            r
        };
        let height = 0.005;
        let offset = 0.001;
        let color = Color::from_index(30);
        let stages: [(&str, bool); 5] = [
            ("CV_CONTENTS", false),
            ("CV_HEIGHT", true),
            ("CV_XOFFSET", true),
            ("CV_COLOR", true),
            ("CV_VIS", true),
        ];
        let base = open("CV_BASE");
        let hb = find(&base);
        let target_id = label_style(&base, hb).unwrap().components[0].id;
        let cb = child(&base, hb, target_id);
        let before = record(&base, cb);
        for (stage, bit_for_bit) in stages {
            let mut doc = open("CV_BASE");
            let h = find(&doc);
            set_label_style(&mut doc, h, |s: &mut LabelStyle| match stage {
                "CV_CONTENTS" => s.components[0].contents = "ZZ <[Parcel Line Number]>".into(),
                "CV_HEIGHT" => s.components[0].height = Some(height),
                "CV_XOFFSET" => s.components[0].x_offset = offset,
                "CV_COLOR" => s.components[0].text_color = Some(color),
                _ => s.components[0].visible = false,
            })
            .unwrap();
            let ours = record(&doc, cb);
            // The edit reads back and nothing beside it changed.
            let read = label_style(&doc, h).unwrap().components[0].clone();
            match stage {
                "CV_CONTENTS" => assert_eq!(read.contents, "ZZ <[Parcel Line Number]>"),
                "CV_HEIGHT" => assert_eq!(read.height, Some(height)),
                "CV_XOFFSET" => assert_eq!(read.x_offset, offset),
                "CV_COLOR" => assert_eq!(read.text_color, Some(color)),
                _ => assert!(!read.visible),
            }
            if !bit_for_bit {
                continue;
            }
            let stage_doc = open(stage);
            let ca = child(&stage_doc, find(&stage_doc), target_id);
            let app = record(&stage_doc, ca);
            assert_eq!(ours.1, app.1, "{stage}: references");
            assert_eq!(ours.2, app.2, "{stage}: texts");
            let app_runs = runs(&before.0, &app.0);
            let our_runs = runs(&before.0, &ours.0);
            assert_eq!(our_runs, app_runs, "{stage}: the writer changes exactly the application's bits");
            for (a, b) in our_runs.iter().zip(app_runs.iter()) {
                for (i, j) in (a.0..a.1).zip(b.0..b.1) {
                    assert_eq!(ours.0[i], app.0[j], "{stage}: run {a:?} bit {i}");
                }
            }
            // The written file re-opens with the edited value.
            let path = std::env::temp_dir().join(format!("labelstyle-cv-{stage}-{}.dwg", std::process::id()));
            DwgWriter::write_to_file(&path, &doc).unwrap();
            let back = DwgReader::from_file(&path).unwrap().read().unwrap();
            std::fs::remove_file(&path).unwrap();
            let reread = label_style(&back, h).unwrap().components[0].clone();
            match stage {
                "CV_HEIGHT" => assert_eq!(reread.height, Some(height)),
                "CV_XOFFSET" => assert_eq!(reread.x_offset, offset),
                "CV_COLOR" => assert_eq!(reread.text_color, Some(color)),
                _ => assert!(!reread.visible),
            }
        }
    }

    /// The collection's styles read in the collection's own order and a
    /// name resolves to its first entry — never a search over the
    /// document's records, whose map order would pick among same-named
    /// styles by process.
    #[test]
    fn a_collection_names_its_styles_in_stored_order() {
        use crate::classes::aec::civil::create::support::object;
        let mut doc = CadDocument::new();
        ensure_civil(&mut doc).unwrap();
        let s1 = add_new_label_style(&mut doc, NewLabelKind::Point, "S1", |_| {}).unwrap();
        let s2 = add_new_label_style(&mut doc, NewLabelKind::Point, "S2", |_| {}).unwrap();
        let collection = object(&doc, s1).unwrap().owner;
        let listed = label_styles_in_collection(&doc, collection);
        let at = |h: Handle| listed.iter().position(|e| e.1 == h).expect("the style is listed");
        assert!(at(s1) < at(s2), "the collection lists the styles in its stored order");
        assert_eq!(listed.iter().filter(|e| e.1 == s1).count(), 1, "a style is listed once");
        assert_eq!(label_style_named(&doc, collection, "S1"), Some(s1));
        assert_eq!(label_style_named(&doc, collection, "s2"), Some(s2));
        assert_eq!(label_style_named(&doc, collection, "ZZ"), None);
    }

    /// Every collector's component order is its record's, not the
    /// process's: repeated parses agree, the parcel line collection's
    /// "Bearing over Distance" keeps its order across the application-saved
    /// stages (and the application's own saved copy of the crate-written
    /// drawing), and the drawing's three same-named collectors (the parcel
    /// root's line, the general and the alignment root's) keep distinct
    /// orders — a name search over the records would conflate them by
    /// process, so the collection's stored order is the route. Runs under
    /// `LABELSTYLE_CAP_DIR` (no capture byte ships in the tree).
    #[test]
    fn label_style_orders_are_the_records_not_the_process() {
        use crate::classes::aec::civil::create::support::{object, read_node, root_node};
        let Some(dir) = std::env::var_os("LABELSTYLE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(format!("{name}.dwg"))).unwrap().read().unwrap();
        let sig = |doc: &CadDocument, h: Handle| -> Vec<(u32, Option<String>, String)> {
            label_style(doc, h).unwrap().components.iter().map(|c| (c.id, c.name.clone(), c.contents.clone())).collect()
        };
        let collectors = |doc: &CadDocument| -> Vec<(u64, Handle)> {
            let mut v: Vec<(u64, Handle)> = doc
                .objects
                .iter()
                .filter_map(|(h, o)| match o {
                    crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE" => Some((h.value(), *h)),
                    _ => None,
                })
                .collect();
            v.sort_by_key(|e| e.0);
            v
        };
        // The parcel label root's line collection: the styles tree's label
        // node, its parcel root's second collection (area, line, curve).
        let line_collection = |doc: &CadDocument| -> Option<Handle> {
            let styles = root_node(doc, crate::classes::aec::civil::create::tree::KEY_STYLES)?;
            let labels = read_node(doc, styles)?.children.iter().find(|c| c.0 == KEY_LABELS).map(|c| Handle::new(c.1))?;
            let parcel = read_node(doc, labels)?.children.iter().find(|c| c.0 == crate::classes::aec::civil::create::default_styles::KEY_PARCEL_STYLES).map(|c| Handle::new(c.1))?;
            read_node(doc, parcel)?.children.iter().filter(|c| c.1 != 0).nth(1).map(|c| Handle::new(c.1))
        };
        let named = |doc: &CadDocument| {
            let collection = line_collection(doc).expect("the parcel label root's line collection");
            label_style_named(doc, collection, "Bearing over Distance").expect("the collection names the style")
        };
        // (a) Repeated parses agree, for every collector that reads.
        let doc = open("CV_BASE");
        let again = open("CV_BASE");
        for (hv, h) in collectors(&doc) {
            if let (Some(a), Some(b)) = (label_style(&doc, h), label_style(&again, h)) {
                let eq = a.components.iter().map(|c| (c.id, c.name.clone(), c.contents.clone())).eq(b.components.iter().map(|c| (c.id, c.name.clone(), c.contents.clone())));
                assert!(eq, "collector {hv:#x}: the component order changed between parses");
            }
        }
        // (b) The line collection's style: one handle, its component order
        // stands across the application's saved stages and its own copy
        // (the ids and names in position; the contents stage's re-worded
        // text is its own edit).
        let base_order = {
            let d = open("CV_BASE");
            sig(&d, named(&d)).iter().map(|e| (e.0, e.1.clone())).collect::<Vec<_>>()
        };
        assert_eq!(base_order.len(), 3);
        for stage in ["CV_CONTENTS", "CV_HEIGHT", "CV_XOFFSET", "CV_COLOR", "CV_VIS", "crate_labelstyle_app"] {
            let d = open(stage);
            let order = sig(&d, named(&d)).iter().map(|e| (e.0, e.1.clone())).collect::<Vec<_>>();
            assert_eq!(order, base_order, "{stage}: the line style's component order");
        }
        // (c) The three same-named collectors keep distinct orders.
        let mut same_name: Vec<Vec<(u32, Option<String>, String)>> = Vec::new();
        for (_, h) in collectors(&doc) {
            let o = object(&doc, h).unwrap();
            if o.decode().strings.first().map(String::as_str) == Some("Bearing over Distance") {
                same_name.push(sig(&doc, h));
            }
        }
        assert_eq!(same_name.len(), 3, "the drawing holds three same-named collectors");
        assert_ne!(same_name[0], same_name[1], "the same-named collectors' orders are distinct records");
        assert_ne!(same_name[1], same_name[2], "the same-named collectors' orders are distinct records");
    }
}
