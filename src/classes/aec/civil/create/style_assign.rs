//! The style of an alignment or a profile changed in place.
//!
//! Both records name their style at a fixed place among their references,
//! where the writers put it and the rewriting edits read it: the fifth
//! reference of an alignment, and the one before the alignment of a
//! profile. Nothing else of the record depends on the style (an object
//! added in a style differs from one added in the default by that
//! reference alone), so the edit is the reference.

use super::network::aec_entity;
use super::style_choice::{chosen, CivilStyleKind};
use super::support::*;
use super::surface_style::refer_to;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

const ALIGNMENT: (&str, usize, &str) = ("AECC_ALIGNMENT", 4, "AECC_ALIGNMENT_STYLE");
const PROFILE: (&str, usize, &str) = ("AECC_PROFILE", 11, "AECC_PROFILE_STYLE");

fn style_of(doc: &CadDocument, h: Handle, (class, at, style): (&str, usize, &str)) -> Option<Handle> {
    let a = aec_entity(doc, h).filter(|a| a.dxf_name == class)?;
    let held = Handle::new(a.typed_handles().get(at)?.0);
    object(doc, held).filter(|o| o.dxf_name == style).map(|_| held)
}

/// The style of an alignment; `None` for anything else.
pub fn alignment_style(doc: &CadDocument, alignment: Handle) -> Option<Handle> {
    style_of(doc, alignment, ALIGNMENT)
}

/// The style of a profile; `None` for anything else.
pub fn profile_style(doc: &CadDocument, profile: Handle) -> Option<Handle> {
    style_of(doc, profile, PROFILE)
}

/// Gives `alignment` the alignment style `style` of the drawing. Its
/// geometry, stations, labels, profiles, name and layer stay.
pub fn set_alignment_style(doc: &mut CadDocument, alignment: Handle, style: Handle) -> Result<(), DxfError> {
    let style = chosen(doc, CivilStyleKind::Alignment, style)?;
    object(doc, Handle::new(style)).filter(|o| o.dxf_name == ALIGNMENT.2).ok_or_else(|| invalid("not an alignment style"))?;
    alignment_style(doc, alignment).ok_or_else(|| invalid("not an alignment with a style this crate reads"))?;
    refer_to(doc, alignment, ALIGNMENT.1, style)
}

/// Gives `profile` the profile style `style` of the drawing. Its geometry,
/// labels, name and layer stay.
pub fn set_profile_style(doc: &mut CadDocument, profile: Handle, style: Handle) -> Result<(), DxfError> {
    let style = chosen(doc, CivilStyleKind::Profile, style)?;
    object(doc, Handle::new(style)).filter(|o| o.dxf_name == PROFILE.2).ok_or_else(|| invalid("not a profile style"))?;
    profile_style(doc, profile).ok_or_else(|| invalid("not a profile with a style this crate reads"))?;
    refer_to(doc, profile, PROFILE.1, style)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::create::{add_alignment, add_alignment_with_style, add_offset_alignment, add_profile, add_profile_with_style, civil_styles, duplicate_style, AlignmentKind};
    use crate::types::{DxfVersion, Vector2};

    fn back(doc: &CadDocument) -> CadDocument {
        let bytes = crate::io::dwg::DwgWriter::write_to_vec(doc).unwrap();
        crate::io::dwg::DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap()
    }

    /// A record's bits, texts and references.
    fn record(doc: &CadDocument, h: Handle) -> (Vec<bool>, Vec<String>, Vec<(u64, u8)>) {
        let a = aec_entity(doc, h).unwrap();
        let (data, start, end) = a.main_stream().unwrap();
        ((start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect(), a.decode().strings, a.typed_handles())
    }

    #[test]
    fn an_alignment_and_a_profile_take_another_style_and_keep_the_rest() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let line = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)];
        let grade = [Vector2::new(0.0, 10.0), Vector2::new(100.0, 12.0)];
        let al = add_alignment(&mut doc, "A", &line, None).unwrap();
        let side = add_offset_alignment(&mut doc, al, "A left", -5.0, None, None).unwrap();
        let pr = add_profile(&mut doc, al, "P", &grade, &[], None).unwrap();
        let (first, plain) = (alignment_style(&doc, al).unwrap(), profile_style(&doc, pr).unwrap());
        assert_eq!(alignment_style(&doc, side), Some(first));
        let second = duplicate_style(&mut doc, first, "Red", "me", 1.8e9).unwrap();
        let steep = duplicate_style(&mut doc, plain, "Steep", "me", 1.8e9).unwrap();

        assert!(civil_styles(&doc, CivilStyleKind::Alignment).contains(&("Red".into(), second)));
        assert!(civil_styles(&doc, CivilStyleKind::Profile).contains(&("Steep".into(), steep)));

        let mut wanted = [record(&doc, al), record(&doc, side), record(&doc, pr)];
        wanted[0].2[4].0 = second.value();
        wanted[1].2[4].0 = second.value();
        wanted[2].2[11].0 = steep.value();
        for h in [al, side] {
            set_alignment_style(&mut doc, h, second).unwrap();
        }
        set_profile_style(&mut doc, pr, steep).unwrap();
        // What a new object is written with, the edited one now has too.
        let like = add_alignment_with_style(&mut doc, "B", &line, &[], AlignmentKind::Centerline, second, None).unwrap();
        let like_profile = add_profile_with_style(&mut doc, like, "Q", &grade, &[], steep, None).unwrap();
        assert_eq!((alignment_style(&doc, like), profile_style(&doc, like_profile)), (Some(second), Some(steep)));

        let doc = back(&doc);
        assert_eq!((alignment_style(&doc, al), alignment_style(&doc, side), profile_style(&doc, pr)), (Some(second), Some(second), Some(steep)));
        assert_eq!([record(&doc, al), record(&doc, side), record(&doc, pr)], wanted);
    }

    #[test]
    fn a_wrong_object_or_style_is_refused() {
        let mut doc = CadDocument::new();
        let line = [Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)];
        let al = add_alignment(&mut doc, "A", &line, None).unwrap();
        let pr = add_profile(&mut doc, al, "P", &[Vector2::new(0.0, 1.0), Vector2::new(100.0, 2.0)], &[], None).unwrap();
        let (a, p) = (alignment_style(&doc, al).unwrap(), profile_style(&doc, pr).unwrap());
        set_alignment_style(&mut doc, al, p).unwrap_err();
        set_alignment_style(&mut doc, pr, a).unwrap_err();
        set_profile_style(&mut doc, pr, a).unwrap_err();
        set_profile_style(&mut doc, al, p).unwrap_err();
        set_alignment_style(&mut doc, al, Handle::new(0)).unwrap_err();
        assert_eq!((alignment_style(&doc, al), profile_style(&doc, pr)), (Some(a), Some(p)));
        assert_eq!((alignment_style(&doc, pr), profile_style(&doc, al)), (None, None));
    }
}
