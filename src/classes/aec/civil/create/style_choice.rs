//! A style chosen from the drawing's own styles for an object a writer
//! adds, instead of the drawing's default.

use super::default_styles::{KEY_ASSEMBLY_STYLES, KEY_CORRIDOR_STYLES};
use super::support::*;
use super::tree::{KEY_ALIGNMENT_STYLES, KEY_PROFILE_STYLES, KEY_STYLES};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// A kind of object whose writer takes a style of the drawing.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CivilStyleKind {
    Alignment,
    Profile,
    Assembly,
    Corridor,
}

impl CivilStyleKind {
    /// The style tree's collection of this kind's styles.
    fn key(self) -> i32 {
        match self {
            Self::Alignment => KEY_ALIGNMENT_STYLES,
            Self::Profile => KEY_PROFILE_STYLES,
            Self::Assembly => KEY_ASSEMBLY_STYLES,
            Self::Corridor => KEY_CORRIDOR_STYLES,
        }
    }
}

/// The style named `name` (any case) among the drawing's styles of
/// `kind`; `None` when the drawing has none of that name.
pub fn civil_style_named(doc: &CadDocument, kind: CivilStyleKind, name: &str) -> Option<Handle> {
    super::site::named_style(doc, kind.key(), name).map(Handle::new)
}

/// The drawing's styles of `kind` with their names, as their collection
/// lists them. The collection also holds nodes of its own; those are left
/// out.
pub fn civil_styles(doc: &CadDocument, kind: CivilStyleKind) -> Vec<(String, Handle)> {
    let head = root_node(doc, KEY_STYLES).and_then(|tree| read_node(doc, tree)).and_then(|tree| tree.children.iter().find(|c| c.0 == kind.key()).map(|c| c.1));
    let mut styles = head.map(|h| super::site::collection_styles(doc, Handle::new(h))).unwrap_or_default();
    styles.retain(|s| object(doc, s.1).is_some_and(|o| o.dxf_name.ends_with("_STYLE")));
    styles
}

/// `style` when it is one of the drawing's styles of `kind`, else an
/// error: a writer never falls back to the default for a style it was
/// given.
pub(super) fn chosen(doc: &CadDocument, kind: CivilStyleKind, style: Handle) -> Result<u64, DxfError> {
    let collection = root_node(doc, KEY_STYLES)
        .and_then(|tree| read_node(doc, tree))
        .and_then(|tree| tree.children.iter().find(|c| c.0 == kind.key()).map(|c| c.1))
        .and_then(|head| read_node(doc, Handle::new(head)));
    collection
        .filter(|c| style.value() != 0 && c.children.iter().any(|child| child.1 == style.value()))
        .map(|_| style.value())
        .ok_or_else(|| invalid("the style is not one of the drawing's styles of that kind"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::{add_alignment, add_alignment_with_style, add_profile, add_profile_with_style, AlignmentKind};
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::types::Vector2;

    fn refers_to(doc: &CadDocument, object: Handle, style: u64) -> bool {
        let Some(EntityType::Extended(x)) = doc.get_entity(object) else { return false };
        let ExtendedEntityData::Civil(a) = &x.data else { return false };
        a.typed_handles().iter().any(|r| r.0 == style)
    }

    #[test]
    fn a_given_style_is_written_and_must_be_of_its_kind() {
        let mut doc = CadDocument::new();
        ensure_civil(&mut doc).unwrap();
        let line = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)];
        let first = add_alignment(&mut doc, "A", &line, None).unwrap();
        add_profile(&mut doc, first, "P", &[Vector2::new(0.0, 10.0), Vector2::new(100.0, 12.0)], &[], None).unwrap();
        let alignment_style = super::super::alignment::default_style(&doc).unwrap();
        let profile_style = super::super::site::default_style_of(&doc, KEY_PROFILE_STYLES).unwrap();

        let al = add_alignment_with_style(&mut doc, "B", &line, &[], AlignmentKind::Centerline, Handle::new(alignment_style), None).unwrap();
        assert!(refers_to(&doc, al, alignment_style));
        let pr = add_profile_with_style(&mut doc, al, "Q", &[Vector2::new(0.0, 10.0), Vector2::new(100.0, 11.0)], &[], Handle::new(profile_style), None).unwrap();
        assert!(refers_to(&doc, pr, profile_style));

        // A style of another kind, or no style, is refused before anything is written.
        let count = doc.entity_count();
        add_alignment_with_style(&mut doc, "C", &line, &[], AlignmentKind::Centerline, Handle::new(profile_style), None).unwrap_err();
        add_profile_with_style(&mut doc, al, "R", &[Vector2::new(0.0, 1.0), Vector2::new(100.0, 2.0)], &[], Handle::new(0), None).unwrap_err();
        assert_eq!(doc.entity_count(), count);

        assert_eq!(civil_style_named(&doc, CivilStyleKind::Alignment, "no such style"), None);
    }
}
