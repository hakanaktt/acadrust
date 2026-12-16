//! The profile view band and section view label groups' update and delete
//! writers — the application's edits of an EXISTING group of six classes
//! (a profile view's data, vertical geometry, horizontal geometry,
//! superelevation, sectional data and pipe network band's label group is
//! `AECC_PROFILEDATABAND_LABELGROUP`,
//! `AECC_VERTICALGEOMETRYBAND_LABELGROUP`,
//! `AECC_HORIZONTALGEOMETRYBAND_LABELGROUP`,
//! `AECC_SUPERELEVATIONBAND_LABELGROUP`,
//! `AECC_SECTIONALDTABAND_LABELGROUP` or
//! `AECC_PIPENETWORKBAND_LABELGROUP`; a section view's data band label
//! group is `AECC_SECTIONDATABAND_LABELGROUP`; a section view's grade
//! label group is `AECC_SECTION_GRADEBREAK_LABEL_GROUP`) in place: a
//! label's override (a text override or a drag) and the group's default
//! dimension anchor option, and the group's removal.
//!
//! The captured application forms (the labelcd1 lane's stages, Civil 3D
//! 2027, one typed edit each on a scratch copy of the tutorial corpus's
//! Profile-2B.dwg and Sections-Data-Band.dwg):
//!
//! * a text override (`SetTextComponentOverride` on the group's first
//!   sub-entity) adds the label's override block — words (0, 0), 2 bits
//!   00, RC 8 × property count, the text property (id 0x2C, set C0 0C)
//!   beside the id 0x2A byte — the same block form the alignment and
//!   vertical-alignment families' captures record (stages P_P3 and
//!   S_S5); the application's save appends the edited label an anchor
//!   pair after its own pointer in the group's reference list, ending in
//!   a freshly allocated object handle — churn outside the typed record
//!   form, so the update writer's proof is at the record, the #1029
//!   precedent;
//! * a drag (a label's position override) adds the label's override
//!   block with the position property (id 2, set 0xCC0, an Offset
//!   value) — the same property form the section offset label group's
//!   capture records — and the save anchors the dragged label with the
//!   null pair, soft 0, hard 0, after its own slot (the bandcatchedit
//!   capture: a dragged pipe network band label, whose record this
//!   writer reproduces bit for bit);
//! * a default dimension anchor option edit
//!   (`DefaultDimensionAnchorOption`, Above → Below) changes the
//!   settings' option word 1 → 2 and nothing else (stage S_S6); the
//!   default dimension anchor VALUE the application sets on a band
//!   group's .NET object does not reach the record (stages P_P2, P_P5
//!   and S_S2 saved records equal to their bases), so the update writer
//!   accepts no anchor value for these classes;
//! * the group's deletion (the group's own `Erase`) removes the group's
//!   record and repairs the one entity that names the group back: the
//!   bandcatchedit capture (a pipe network band group's erase) shows the
//!   owner profile view's class-body reference to the group zeroed (soft
//!   handle → soft 0, the record's body bits otherwise identical); where
//!   nothing names the group back the removal changes no other record
//!   (stages P_P1, S_S1 and S_S3: the file's entity count falls by one
//!   and the view's band table keeps its row). A naming entity that does
//!   not re-encode bit for bit is a named refusal, the update writer's
//!   all-or-nothing rule.
//!
//! All six classes store the shared label-group grammar
//! ([`super::super::labels::LabelGroupRecord`]) and the reference corpus
//! decodes and re-encodes their records bit for bit; the crate builds
//! all six classes' records itself (the bands of a profile view, the
//! section data band and the section grade break), so every kind has a
//! built record to edit and remove in the tests.

use super::support::{hard_pointer, invalid, put_entity, soft_pointer, Body};
use crate::classes::civil::LabelGroupLabel;
use crate::entities::{EntityType, ExtendedEntityData};
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

use super::super::{LabelOverrideProperty, LabelOverrideValue};

/// Which band or section view a group labels — the six recorded
/// band-and-section label group classes this lane changes and deletes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum BandSectionLabelGroupKind {
    /// The profile view's station and elevation data band
    /// (`AECC_PROFILEDATABAND_LABELGROUP`).
    ProfileDataBand,
    /// The profile view's vertical geometry band
    /// (`AECC_VERTICALGEOMETRYBAND_LABELGROUP`).
    VerticalGeometryBand,
    /// The profile view's horizontal geometry band
    /// (`AECC_HORIZONTALGEOMETRYBAND_LABELGROUP`).
    HorizontalGeometryBand,
    /// The profile view's superelevation band
    /// (`AECC_SUPERELEVATIONBAND_LABELGROUP`).
    SuperelevationBand,
    /// The profile view's sectional data band
    /// (`AECC_SECTIONALDTABAND_LABELGROUP`).
    SectionalDataBand,
    /// The profile view's pipe network band
    /// (`AECC_PIPENETWORKBAND_LABELGROUP`).
    PipeNetworkBand,
    /// The section view's data band
    /// (`AECC_SECTIONDATABAND_LABELGROUP`).
    SectionDataBand,
    /// The section view's grade label group
    /// (`AECC_SECTION_GRADEBREAK_LABEL_GROUP`).
    SectionGradeBreak,
}

impl BandSectionLabelGroupKind {
    /// The record's dxf name, per kind.
    pub fn dxf(self) -> &'static str {
        match self {
            Self::ProfileDataBand => "AECC_PROFILEDATABAND_LABELGROUP",
            Self::VerticalGeometryBand => "AECC_VERTICALGEOMETRYBAND_LABELGROUP",
            Self::HorizontalGeometryBand => "AECC_HORIZONTALGEOMETRYBAND_LABELGROUP",
            Self::SuperelevationBand => "AECC_SUPERELEVATIONBAND_LABELGROUP",
            Self::SectionalDataBand => "AECC_SECTIONALDTABAND_LABELGROUP",
            Self::PipeNetworkBand => "AECC_PIPENETWORKBAND_LABELGROUP",
            Self::SectionDataBand => "AECC_SECTIONDATABAND_LABELGROUP",
            Self::SectionGradeBreak => "AECC_SECTION_GRADEBREAK_LABEL_GROUP",
        }
    }

    /// The kind of a record's dxf name, `None` for another class.
    fn of(dxf: &str) -> Option<Self> {
        Some(match dxf {
            "AECC_PROFILEDATABAND_LABELGROUP" => Self::ProfileDataBand,
            "AECC_VERTICALGEOMETRYBAND_LABELGROUP" => Self::VerticalGeometryBand,
            "AECC_HORIZONTALGEOMETRYBAND_LABELGROUP" => Self::HorizontalGeometryBand,
            "AECC_SUPERELEVATIONBAND_LABELGROUP" => Self::SuperelevationBand,
            "AECC_SECTIONALDTABAND_LABELGROUP" => Self::SectionalDataBand,
            "AECC_PIPENETWORKBAND_LABELGROUP" => Self::PipeNetworkBand,
            "AECC_SECTIONDATABAND_LABELGROUP" => Self::SectionDataBand,
            "AECC_SECTION_GRADEBREAK_LABEL_GROUP" => Self::SectionGradeBreak,
            _ => return None,
        })
    }
}

/// A band or section view label group's typed settings edit: `None`
/// members carry the record's own value; `Some` members replace it.
/// The default dimension anchor VALUE is deliberately absent — the
/// application does not persist it into these classes' records (the
/// labelcd1 stages P_P2, P_P5 and S_S2), so a written value would be
/// dead storage, not an edit the application keeps.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct LabelGroupSettingsEdit {
    /// The default dimension anchor option (the settings' second word:
    /// 1 above the labelled point, 2 below it).
    pub anchor_option: Option<u32>,
}

/// A band or section view label group's update: the typed settings edit
/// and, when `Some`, one override list per label in the record's stored
/// order (the application's per-label edits keep the group's label
/// count).
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct BandSectionLabelGroupUpdate {
    /// The settings' typed edit (the default carries every value).
    pub settings: LabelGroupSettingsEdit,
    /// The labels' overrides, in the record's stored order: override →
    /// blocks → properties. `None` carries the record's own overrides.
    pub overrides: Option<Vec<Vec<Vec<LabelOverrideProperty>>>>,
    /// The group's label style: `None` carries the record's own hard
    /// style reference. `Some` restates it — the captured edit: the
    /// group's collector-style reference (slot 3) moves to another
    /// collector style, the style records themselves stay byte-identical
    /// — the svgrade stages' restyle form.
    pub style: Option<Handle>,
}

/// The record's bits re-encode from `record` exactly (the writers'
/// qualification: an edit is written only over a record this crate
/// reproduces bit for bit).
pub(super) fn reencodes(data: &[u8], record: &super::super::labels::LabelGroupRecord, start: usize, end: usize) -> bool {
    let out = record.encoded();
    let nbits = end - start;
    out.len() * 8 >= nbits
        && (0..nbits).all(|i| (out[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1)
}
/// A label's typed overrides as the record's own blocks (the captured
/// block shape: words (0, 0), 2 bits 00, RC 8 × property count).
fn blocks_in(overrides: &[Vec<LabelOverrideProperty>]) -> Vec<crate::classes::civil::LabelOverrideBlock> {    overrides
        .iter()
        .map(|properties| crate::classes::civil::LabelOverrideBlock {
            words: (0, 0),
            bits: 0b00,
            rc: (properties.len() * 8) as u8,
            properties: properties
                .iter()
                .map(|p| crate::classes::civil::LabelProperty {
                    id: p.id,
                    set: p.set,
                    value: match &p.value {
                        LabelOverrideValue::Double(v) => crate::classes::civil::LabelValue::Double(*v),
                        LabelOverrideValue::Byte(v) => crate::classes::civil::LabelValue::Byte(*v),
                        LabelOverrideValue::Point(v) => crate::classes::civil::LabelValue::Offset(*v),
                        LabelOverrideValue::Long(v) => crate::classes::civil::LabelValue::Long(*v),
                        LabelOverrideValue::Text(t) => crate::classes::civil::LabelValue::Text(t.clone()),
                        LabelOverrideValue::None => crate::classes::civil::LabelValue::Ref,
                    },
                })
                .collect(),
        })
        .collect()
}

/// Whether `handle` is a collector style object
/// (`AECC_LABEL_COLLECTOR_STYLE`).
pub(super) fn is_collector(doc: &CadDocument, handle: u64) -> bool {
    matches!(
        doc.objects.get(&Handle::new(handle)),
        Some(crate::objects::ObjectType::Arch(a)) if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE"
    )
}

/// Whether `handle` is a text style object (`AECC_LABEL_TEXT_STYLE`).
pub(super) fn is_text_style(doc: &CadDocument, handle: u64) -> bool {
    matches!(
        doc.objects.get(&Handle::new(handle)),
        Some(crate::objects::ObjectType::Arch(a)) if a.dxf_name == "AECC_LABEL_TEXT_STYLE"
    )
}

/// The first text style a collector style names.
pub(super) fn first_text_style(doc: &CadDocument, collector: u64) -> Option<u64> {
    doc.objects
        .get(&Handle::new(collector))
        .and_then(|o| match o {
            crate::objects::ObjectType::Arch(a) => Some(a),
            _ => None,
        })
        .and_then(|a| a.typed_handles().iter().find(|r| is_text_style(doc, r.0)).map(|r| r.0))
}

/// The band style dxf a profile view band label group's row carries,
/// per the group's class (the template's one style per band kind).
fn band_style_dxf(kind: BandSectionLabelGroupKind) -> Option<&'static str> {
    Some(match kind {
        BandSectionLabelGroupKind::ProfileDataBand => "AECC_PROFILE_VIEW_DATA_BAND_STYLE",
        BandSectionLabelGroupKind::VerticalGeometryBand => "AECC_PROFILE_VIEW_VERTICAL_GEOMETRY_BAND_STYLE",
        BandSectionLabelGroupKind::HorizontalGeometryBand => "AECC_PROFILE_VIEW_HORIZONTAL_GEOMETRY_BAND_STYLE",
        BandSectionLabelGroupKind::SuperelevationBand => "AECC_PROFILE_VIEW_SUPERELEVATION_DIAGRAM_BAND_STYLE",
        BandSectionLabelGroupKind::PipeNetworkBand => "AECC_PROFILE_VIEW_PIPE_NETWORK_BAND_STYLE",
        _ => return None,
    })
}

/// The text-style anchor the application's save hard-points after an
/// edited label's own slot: the first text style of the band's
/// collector style — the collector at the captured template slot
/// (reference 4) of the view's band style of the group's kind (the
/// labelcd1 stage P_P3: the application's overridden
/// `AECC_PROFILEDATABAND_LABELGROUP` record carries the pair
/// `soft 0, hard AECC_LABEL_TEXT_STYLE` after its first label's slot,
/// hard-pointing the data band style's fifth reference, a collector
/// style, whose first text style it names). A label saved without the
/// pair is opened and saved by the application with the whole group
/// erased (the #1249 defect, reproduced on the lane's stage files).
///
/// Refused, by name, when the anchor is not derivable: the group's view
/// is not a record this crate reads, the view carries no band style of
/// the group's kind (or several, where the group's own slot does not
/// name the group), the band style's fifth reference is not a collector
/// style, or the collector names no text style.
fn band_text_anchor(doc: &CadDocument, refs: &[(u64, u8)], kind: BandSectionLabelGroupKind, group: u64) -> Result<u64, DxfError> {
    let view = refs.get(2).map(|r| r.0).filter(|h| *h != 0).ok_or_else(|| {
        invalid("the group's view slot is null; the application's text-style anchor is not derivable")
    })?;
    let Some(EntityType::Extended(x)) = doc.get_entity(Handle::new(view)) else {
        return Err(invalid("the group's view is not a record this crate reads; the application's text-style anchor is not derivable"));
    };
    let ExtendedEntityData::Arch(v) = &x.data else {
        return Err(invalid("the group's view is not a record this crate reads; the application's text-style anchor is not derivable"));
    };
    let want = band_style_dxf(kind).ok_or_else(|| invalid("the group's class carries no captured text-style anchor (the capture that would settle it: an application save of a text-overridden label group of this class)"))?;
    let band_styles: Vec<u64> = v
        .typed_handles()
        .iter()
        .filter(|r| matches!(doc.objects.get(&Handle::new(r.0)), Some(crate::objects::ObjectType::Arch(a)) if a.dxf_name == want))
        .map(|r| r.0)
        .collect();
    // The row this group labels: the view's own slot naming the group
    // where it does, else the one band style of the group's kind.
    let band_style = match band_styles.as_slice() {
        [one] => *one,
        _ => {
            let slot = v.typed_handles().iter().position(|r| r.0 == group && band_style_dxf(kind).is_some());
            match slot {
                Some(_) => return Err(invalid("the view carries several band styles of the group's kind and the group's slot does not name the row's style; the application's text-style anchor is not derivable (capture: an application save of a text-overridden label group of a view with two bands of one kind)")),
                None => return Err(invalid("the view carries no band style of the group's kind; the application's text-style anchor is not derivable")),
            }
        }
    };
    let Some(crate::objects::ObjectType::Arch(style)) = doc.objects.get(&Handle::new(band_style)) else {
        return Err(invalid("the row's band style is not a record this crate reads; the application's text-style anchor is not derivable"));
    };
    let collector = style.typed_handles().get(4).map(|r| r.0).filter(|h| is_collector(doc, *h)).ok_or_else(|| {
        invalid("the band style's captured collector slot (reference 4) is not a collector style; the application's text-style anchor is not derivable (capture: an application save of a text-overridden label group whose band style was not drawn from the template)")
    })?;
    first_text_style(doc, collector).ok_or_else(|| {
        invalid("the band's collector style names no text style this crate reads; the application's text-style anchor is not derivable (capture: an application save of a text-overridden label group whose collector owns no text style)")
    })
}

/// The captured drag form: exactly one property, id 2, set 0xCC0, an
/// Offset value (the bandcatchedit capture: a dragged pipe network band
/// label's save; the same property form the section offset label
/// group's capture records — a drag stores the label's position
/// override, not a text).
fn is_drag(list: &[Vec<LabelOverrideProperty>]) -> bool {
    match list {
        [properties] => matches!(properties.as_slice(), [p]
            if p.id == 2 && p.set == 0x0CC0 && matches!(p.value, LabelOverrideValue::Point(_))),
        _ => false,
    }
}

/// Rewrites an existing band or section view label group (`group`) with
/// `update` — the application's edits of such a group: a label's text
/// override or drag, and the default dimension anchor option. The
/// labels' keys, ids and node heads carry, as do the record's class run,
/// texts, handle, owner and layer, and the reference list carries
/// verbatim (the application's save adds each edited label an anchor
/// pair after its own pair — churn this writer does not claim, the
/// #1029 record-level precedent).
///
/// The record is qualified first: it must be one of the eight band and
/// section label group classes, decode losslessly and re-encode bit for
/// bit. An overrides list must carry exactly one override list per
/// stored label.
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class (the alignment and vertical-alignment label groups
/// have their own writers); a record that is not one this crate reads or
/// does not re-encode bit for bit; an update whose overrides do not
/// match the record's label count; a band label group whose reference
/// list is not the base form (a saved anchor pair already sits after a
/// label's slot); an override that is neither the captured text
/// override nor the captured drag (one property, id 2, set 0xCC0, an
/// Offset value — a drag's anchor pair is the captured null form, soft
/// 0, hard 0, after the dragged label's own slot, the bandcatchedit
/// capture); a drag on one of the two section view classes (their
/// anchor form is not captured); a text override whose class carries no
/// captured text-style anchor or whose anchor is not derivable (see
/// [`band_text_anchor`]).
pub fn set_band_section_label_group(doc: &mut CadDocument, group: Handle, update: &BandSectionLabelGroupUpdate) -> Result<(), DxfError> {
    let (common, mut record, refs, strings, dxf, kind) = {
        let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
            return Err(invalid("the label group was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not a band or section label group"));
        };
        let kind = BandSectionLabelGroupKind::of(a.dxf_name.as_str())
            .ok_or_else(|| invalid("the record is not a band or section label group (the alignment and vertical-alignment label groups have their own writers)"))?;
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the label group's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the label group's record does not re-encode bit for bit"));
        }
        if let Some(overrides) = &update.overrides {
            if overrides.len() != record.labels.len() {
                return Err(invalid(
                    "the update does not match the record's label count — the application's per-label edits keep the count",
                ));
            }
        }
        (x.common.clone(), record, a.typed_handles(), a.decode().strings, kind.dxf(), kind)
    };
    if let Some(option) = update.settings.anchor_option {
        record.settings.words.1 = option;
    }
    if let Some(style) = update.style {
        if !is_collector(doc, style.value()) {
            return Err(invalid(
                "the update's style is not an AECC_LABEL_COLLECTOR_STYLE — only the collector style restyle is one this crate's captures prove",
            ));
        }
    }
    let is_band = kind != BandSectionLabelGroupKind::SectionDataBand && kind != BandSectionLabelGroupKind::SectionGradeBreak;
    let is_gradebreak = kind == BandSectionLabelGroupKind::SectionGradeBreak;
    let labels_count = record.labels.len();
    // The band classes' base reference list: four head references and
    // one slot per label (the captured data band's form) or two slots
    // per label (the pipe network band's: the label's slot and its
    // part's owner slot — the bandcatchedit capture's 4 + 2 x 11). A
    // list of another length already carries saved anchor pairs and is
    // refused by name.
    let slots_per_label = if is_band && update.overrides.is_some() {
        match refs.len().saturating_sub(4) {
            n if n == labels_count => 1usize,
            n if n == 2 * labels_count => 2,
            _ => {
                return Err(invalid(
                    "the record's reference list is not a band label group's base form (a saved anchor pair already sits after a label's slot)",
                ))
            }
        }
    } else if is_gradebreak && update.overrides.is_some() {
        // The section grade-break groups' base form: the head of four,
        // two slots per label and the closing view (the svgrade stages'
        // created 13-ref form) — a list of another length already
        // carries saved anchor pairs and is refused by name.
        if refs.len() != 5 + 2 * labels_count {
            return Err(invalid(
                "the record's reference list is not a section grade-break label group's base form (a saved anchor pair already sits after a label's slots)",
            ));
        }
        2
    } else {
        1
    };
    if let Some(overrides) = &update.overrides {
        record.labels = record
            .labels
            .drain(..)
            .zip(overrides)
            .map(|(mut label, overrides)| {
                label.overrides = vec![crate::classes::civil::LabelOverride { blocks: blocks_in(overrides) }]
                    .into_iter()
                    .filter(|o| !o.blocks.is_empty())
                    .collect();
                LabelGroupLabel { node: label.node, overrides: label.overrides }
            })
            .collect();
    }
    // The reference list carries, with the application's anchor pairs
    // after the edited labels' own slots: a text override's pair ends in
    // the band's text style (the derived anchor), a dragged label's pair
    // is the captured null form; the section view groups' records take
    // no pair (the S_S5 stage). The band classes' base form is the head
    // of four references and one slot per label — a record whose list
    // already carries anchor pairs is refused by name (it is not a form
    // this writer claims; the application's own re-save carries them).
    let mut new_refs: Vec<_> = refs
        .iter()
        .map(|r| if r.1 == 5 { hard_pointer(r.0) } else { soft_pointer(r.0) })
        .collect();
    // The restyle: the group's hard style reference (slot 3) moves to
    // the update's collector style; the captured form changes that slot
    // alone (the svgrade stages' restyle of a section grade-break
    // group).
    if let Some(style) = update.style {
        new_refs[3] = hard_pointer(style.value());
    }
    if is_band {
        if let Some(overrides) = &update.overrides {
            let mut anchored: Vec<(usize, Option<u64>)> = Vec::new();
            for (i, list) in overrides.iter().enumerate() {
                if list.is_empty() {
                    continue;
                }
                if is_drag(list) {
                    // The captured drag pair sits after the dragged
                    // label's own slots (the pipe network band capture,
                    // the two-slots-per-label form: label 5's slots at
                    // 14/15, the null pair at 16/17).
                    if slots_per_label != 2 {
                        return Err(invalid(
                            "the captured drag anchor pair is a two-slots-per-label form (the pipe network band's reference list); a drag on a one-slot band label group's label is not captured (the capture that would settle it: an application save of a dragged label of that class)",
                        ));
                    }
                    anchored.push((6 + 2 * i, None));
                    continue;
                }
                let has_text = list.iter().flatten().any(|p| p.id == 0x2C);
                if !has_text {
                    return Err(invalid(
                        "the update carries an override that is neither the captured text override nor the captured drag (the drag form: one property, id 2, set 0xCC0, an Offset value; the capture that would settle another form: an application save of a band label group's label carrying it)",
                    ));
                }
                if kind != BandSectionLabelGroupKind::ProfileDataBand {
                    return Err(invalid(
                        "the group's class carries no captured text-style anchor (the capture that would settle it: an application save of a text-overridden label group of this class)",
                    ));
                }
                anchored.push((5 + i, Some(band_text_anchor(doc, &refs, kind, group.value())?)));
            }
            for (at, anchor) in anchored.into_iter().rev() {
                new_refs.insert(at, hard_pointer(anchor.unwrap_or(0)));
                new_refs.insert(at, soft_pointer(0));
            }
        }
    } else if let Some(overrides) = &update.overrides {
        // The section view classes' text override is saved without an
        // anchor pair (the S_S5 stage). The svgrade capture adds the
        // drag's pair for the grade-break groups: the null form after
        // the dragged label's own slots, the closing view shifting back
        // (the svgrade P2 stage's dragged 4-label group — the pair at
        // 4 + 2i + 2, the same insertion the two-slots-per-label bands
        // take).
        for (i, list) in overrides.iter().enumerate() {
            if list.is_empty() || !is_drag(list) {
                continue;
            }
            if !is_gradebreak {
                return Err(invalid(
                    "the section view label groups' drag anchor pair is not captured for this class (the capture that would settle it: an application save of a dragged label of one of the other section classes)",
                ));
            }
            new_refs.insert(6 + 2 * i, hard_pointer(0));
            new_refs.insert(6 + 2 * i, soft_pointer(0));
        }
    }
    put_entity(doc, dxf, common, |w| {
        super::super::labels::write_record(w, &record);
    }, Body { refs: new_refs, strings })?;
    Ok(())
}

/// Removes an existing band or section view label group (`group`) from
/// the drawing — the application's deletion of such a group (the group's
/// own `Erase`). The captures (the labelcd1 lane's stages P_P1, S_S1 and
/// S_S3, 2026-12-13) show what that leaves in the file: the group's
/// record disappears and nothing else changes — no other record names
/// the group back (the view's band table keeps its row), so no repair is
/// written and no derived record is removed (a band group has no minor).
///
/// The record is qualified first (all-or-nothing): it must be one of the
/// eight band and section label group classes, decode losslessly and
/// re-encode bit for bit.
///
/// Refused, by name: a `group` that is not a civil record; a record of
/// another class (the alignment and vertical-alignment label groups have
/// their own writers); a record that is not one this crate reads or does
/// not re-encode bit for bit.
/// Whether two full Arch record encodings are equal below their trailing
/// padding: the writer pads the final byte with zeros, the application's
/// save with ones (the L4b capture: raw ends `2B FF`, the writer's
/// re-encode `2B 80`), so the last byte is compared down to its last
/// written bit only.
///
/// Note: because the trailing zero bits of the tail byte are masked off,
/// this also hides a real zero data bit at the very end of a record.
/// That is harmless here, where the comparison only qualifies whether two
/// encodings agree down to the last written bit.
pub(super) fn same_record_bits(a: &[u8], b: &[u8]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let (last_a, last_b) = (a[a.len() - 1], b[b.len() - 1]);
    let tz = last_a.trailing_zeros().min(7);
    let mask: u8 = 0xFFu8 << tz;
    a[..a.len() - 1] == b[..b.len() - 1] && (last_a & mask) == (last_b & mask)
}

pub fn remove_band_section_label_group(doc: &mut CadDocument, group: Handle) -> Result<(), DxfError> {
    {
        let Some(EntityType::Extended(x)) = doc.get_entity(group) else {
            return Err(invalid("the label group was not found"));
        };
        let ExtendedEntityData::Arch(a) = &x.data else {
            return Err(invalid("the record is not a band or section label group"));
        };
        if BandSectionLabelGroupKind::of(a.dxf_name.as_str()).is_none() {
            return Err(invalid("the record is not a band or section label group (the alignment and vertical-alignment label groups have their own writers)"));
        }
        let data = a.raw_dwg_data.clone().unwrap_or_default();
        let Some((record, start, end)) = a.label_group_record_at() else {
            return Err(invalid("the label group's record is not one this crate reads"));
        };
        if !reencodes(&data, &record, start, end) {
            return Err(invalid("the label group's record does not re-encode bit for bit"));
        }
    }
    // The application's deletion repairs the entity that names the group
    // back: its class-body reference to the group is zeroed, kind kept
    // (the bandcatchedit capture: the owner profile view's soft pointer
    // 0x4964 reads soft 0, the record's body bits otherwise identical).
    // Every naming entity qualifies first, all of it before anything is
    // removed: the naming record must decode losslessly and re-encode bit
    // for bit with the reference unmutated (the round-trip rule), and the
    // repaired record is computed before the group is removed.
    struct Repair {
        owner: Handle,
        data: crate::classes::arch::ArchEntityData,
        raw: Vec<u8>,
        handle_bits: i64,
    }
    let namers: Vec<(Handle, usize)> = doc
        .entities()
        .filter_map(|e| match e {
            EntityType::Extended(x) if x.common.handle != group => match &x.data {
                ExtendedEntityData::Arch(a) => {
                    let slots: Vec<usize> = a
                        .typed_handles()
                        .iter()
                        .enumerate()
                        .filter(|(_, (h, _))| *h == group.value())
                        .map(|(i, _)| i)
                        .collect();
                    (!slots.is_empty()).then_some((x.common.handle, slots.len()))
                }
                _ => None,
            },
            _ => None,
        })
        .collect();
    let mut repairs = Vec::new();
    if !namers.is_empty() {
        let mut writer = crate::io::dwg::dwg_stream_writers::object_writer::DwgObjectWriter::new(doc)?;
        for (owner, _) in namers {
            let Some(EntityType::Extended(x)) = doc.get_entity(owner) else {
                return Err(invalid("the label group's naming entity was not found"));
            };
            let ExtendedEntityData::Arch(a) = &x.data else {
                return Err(invalid("the label group's naming entity is not a civil record"));
            };
            let common = &x.common;
            let data = a.clone();
            let (raw0, _) = writer.encode_architecture_entity_with_references(common, &data, |_| {})?;
            if !same_record_bits(&raw0, a.raw_dwg_data.as_deref().unwrap_or(&Vec::new())) {
                return Err(invalid("the label group's naming entity does not re-encode bit for bit"));
            }
            let (raw, handle_bits) =
                writer.encode_architecture_entity_with_references(common, &data, |refs| {
                    for r in refs.iter_mut() {
                        if r.handle == group {
                            r.handle = Handle::NULL;
                        }
                    }
                })?;
            repairs.push(Repair { owner, data, raw, handle_bits });
        }
    }
    if doc.remove_entity(group).is_none() {
        return Err(invalid("the label group was not found"));
    }
    for repair in repairs {
        let Some(EntityType::Extended(x)) = doc.get_entity_mut(repair.owner) else {
            continue;
        };
        let ExtendedEntityData::Arch(a) = &mut x.data else {
            continue;
        };
        *a = repair.data;
        a.raw_dwg_data = Some(repair.raw);
        a.dwg_handle_bits = repair.handle_bits;
        a.dwg_source_version = Some(crate::types::DxfVersion::AC1032);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{
        add_alignment, add_profile, add_profile_view_with_bands, add_sample_line, add_sample_line_group,
        add_section_data_band_label_group, add_section_grade_break_label_group, add_section_view, add_sections,
        add_tin_surface, ensure_civil, BandKeyValue, BandKind, ProfileViewBand, SectionDataBandGroup,
        SectionDataBandLabel, SectionGradeBreakGroup,
    };
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2, Vector3};

    fn drawing() -> CadDocument {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        ensure_civil(&mut doc).unwrap();
        doc
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_band_edit_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn entity(doc: &CadDocument, h: Handle) -> crate::classes::arch::ArchEntityData {
        match doc.get_entity(h) {
            Some(EntityType::Extended(e)) => match &e.data {
                ExtendedEntityData::Arch(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    /// The drawing's label groups of the lane's classes, by handle.
    fn groups_of(doc: &CadDocument) -> Vec<Handle> {
        doc.entities()
            .filter_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) if BandSectionLabelGroupKind::of(a.dxf_name.as_str()).is_some() => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            })
            .collect()
    }

    /// A captured text override on a label (the P_P3/S_S5 form: the
    /// text property beside the id 0x2A byte).
    fn text_override() -> Vec<LabelOverrideProperty> {
        vec![
            LabelOverrideProperty { id: 0x2C, set: 0x0CC0, value: LabelOverrideValue::Text("ZZLC\0".to_owned()) },
            LabelOverrideProperty { id: 0x2A, set: 0x0CC0, value: LabelOverrideValue::Byte(1) },
        ]
    }

    /// A profile view with a data band and a horizontal geometry band:
    /// the two band label group kinds the tutorial corpus carries.
    fn band_stage() -> (CadDocument, Vec<Handle>) {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-B", &[Vector2::new(0.0, 0.0), Vector2::new(2000.0, 0.0)], None).unwrap();
        let prof = add_profile(&mut doc, al, "PF-B", &[Vector2::new(0.0, 600.0), Vector2::new(200.0, 640.0), Vector2::new(2000.0, 636.0)], &[0.0], None).unwrap();
        let mut below = ProfileViewBand::new(BandKind::ProfileData);
        below.profile1 = Some(prof);
        let mut hgeom = ProfileViewBand::new(BandKind::HorizontalGeometry);
        hgeom.profile1 = Some(prof);
        add_profile_view_with_bands(&mut doc, al, "PV-B", Vector2::new(0.0, 0.0), None, &[below, hgeom], None).unwrap();
        let groups = groups_of(&doc);
        assert_eq!(groups.len(), 2, "one label group per band");
        (doc, groups)
    }

    /// A section view with a data band group and a grade-break group:
    /// the two section view group kinds the tutorial corpus carries.
    fn section_stage() -> (CadDocument, Handle, Handle) {
        let mut doc = drawing();
        let al = add_alignment(&mut doc, "AL-S", &[Vector2::new(0.0, 0.0), Vector2::new(100.0, 0.0)], None).unwrap();
        let g = add_sample_line_group(&mut doc, al, "SLG-S", None).unwrap();
        let line = add_sample_line(&mut doc, g, "SL-S", 50.0, 25.0, 15.0, None).unwrap();
        let surface = add_tin_surface(&mut doc, "S-S", &[Vector3::new(-10.0, -40.0, 10.0), Vector3::new(110.0, -40.0, 10.0), Vector3::new(110.0, 40.0, 10.0)], None).unwrap();
        let section = add_sections(&mut doc, g, surface).unwrap().remove(0);
        let view = add_section_view(&mut doc, line, "SV-S", Vector2::new(500.0, 0.0), None).unwrap();
        let band = SectionDataBandGroup {
            labels: vec![SectionDataBandLabel { keys: vec![(0x0101_5013, BandKeyValue::Long(1))], run: 0xA001, ids: vec![0x0101_5013] }],
            words: (69, 1),
            doubles: [0.0, 0.0, 0.0, 0.0],
            stagger: 0,
            range: (7, 0.0, 0.0),
            band: 1,
            guid: [0; 16],
        };
        let band_group = add_section_data_band_label_group(&mut doc, view, None, &band).unwrap();
        let grade = SectionGradeBreakGroup {
            style_key: 0x0F00_B451,
            words: (69, 1),
            doubles: [0.0, 5.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            guid: [0; 16],
            run: vec![0xF4, 0xA8, 0x2A, 0x00, 0x00, 0x05, 0xF0, 0x20],
            run_bits: 61,
        };
        let grade_group = add_section_grade_break_label_group(&mut doc, view, section, surface, None, &grade).unwrap();
        (doc, band_group, grade_group)
    }

    /// A created band group takes the captured edits — the labels'
    /// text override and the anchor option — through a file round trip,
    /// and the created section view groups take them the same way.
    #[test]
    fn created_groups_take_the_captured_edits() {
        let (mut doc, groups) = band_stage();
        let n = entity(&doc, groups[0]).label_group_record_at().unwrap().0.labels.len();
        let mut lists = vec![Vec::new(); n];
        lists[0] = vec![text_override()];
        let u = BandSectionLabelGroupUpdate {
            settings: LabelGroupSettingsEdit { anchor_option: Some(2) },
            overrides: Some(lists),
            style: None,
        };
        set_band_section_label_group(&mut doc, groups[0], &u).unwrap();
        let back = roundtrip(&doc, "band-edits");
        let e = entity(&back, groups[0]);
        let (record, _s, _e) = e.label_group_record_at().unwrap();
        assert_eq!(record.labels.len(), n);
        assert_eq!(record.settings.words.1, 2);
        assert_eq!(record.labels[0].overrides.len(), 1);
        assert_eq!(record.labels[0].overrides[0].blocks[0].properties.len(), 2);
        assert_eq!(record.labels[1].overrides.len(), 0);
        // The second band group stands untouched.
        let other = entity(&back, groups[1]).label_group_record_at().unwrap().0;
        assert_eq!(other.settings.words.1, 1);

        let (mut doc, band_group, grade_group) = section_stage();
        let u = BandSectionLabelGroupUpdate {
            settings: LabelGroupSettingsEdit { anchor_option: Some(2) },
            overrides: Some(vec![vec![text_override()]]),
            style: None,
        };
        set_band_section_label_group(&mut doc, band_group, &u).unwrap();
        let u = BandSectionLabelGroupUpdate { settings: LabelGroupSettingsEdit { anchor_option: Some(2) }, overrides: None, style: None };
        set_band_section_label_group(&mut doc, grade_group, &u).unwrap();
        let back = roundtrip(&doc, "section-edits");
        let band_record = entity(&back, band_group).label_group_record_at().unwrap().0;
        assert_eq!(band_record.settings.words.1, 2);
        assert_eq!(band_record.labels[0].overrides.len(), 1);
        let grade_record = entity(&back, grade_group).label_group_record_at().unwrap().0;
        assert_eq!(grade_record.settings.words.1, 2);
    }

    /// A crate-built pipe network band label group over the class's
    /// captured reference form: four head references and two slots per
    /// label (the bandcatchedit capture's base list).
    fn pipe_band_stage() -> (CadDocument, Handle) {
        use crate::classes::civil::{LabelGroupRecord, LabelGroupSettings, LabelNode};
        use crate::entities::EntityCommon;
        let mut doc = drawing();
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: (0..3)
                .map(|_| LabelGroupLabel {
                    node: LabelNode { keys: vec![(0x0101_5013, crate::classes::civil::KeyValue::Long(1))], head: (0, 1, 0x14000), ids: Vec::new(), nested: Vec::new() },
                    overrides: Vec::new(),
                })
                .collect(),
            settings: LabelGroupSettings {
                keys: vec![(0x0F00_B451, crate::classes::civil::KeyValue::None)],
                words: (69, 1),
                doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
                stagger: 0,
            },
            residual: vec![0; 17],
            residual_bits: 135,
            close: false,
        };
        let common = EntityCommon { handle: Handle::new(0x9001), ..EntityCommon::default() };
        let mut refs = vec![
            super::super::support::soft_pointer(0),
            super::super::support::soft_pointer(0),
            super::super::support::soft_pointer(0x0C49),
            super::super::support::soft_pointer(0),
        ];
        for _ in 0..3 {
            refs.push(super::super::support::soft_pointer(0x3001));
            refs.push(super::super::support::hard_pointer(0x3002));
        }
        let group = super::super::support::put_entity(
            &mut doc,
            "AECC_PIPENETWORKBAND_LABELGROUP",
            common,
            |w| super::super::super::labels::write_record(w, &record),
            super::super::support::Body {
                refs,
                strings: vec!["AeccImpPipeNetworkBandLabeling".to_string(), String::new(), String::new(), String::new()],
            },
        )
        .unwrap();
        (doc, group)
    }

    /// A drag (the captured position-override form) on a pipe network
    /// band label: the record carries the override block and the
    /// reference list gains the captured null anchor pair (soft 0,
    /// hard 0) after the dragged label's own slots; the other labels'
    /// slots keep their places.
    #[test]
    fn a_drag_takes_the_captured_form_and_null_pair() {
        let (mut doc, group) = pipe_band_stage();
        let refs_before = entity(&doc, group).typed_handles();
        let mut lists: Vec<Vec<Vec<LabelOverrideProperty>>> = vec![Vec::new(); 3];
        lists[1] = vec![vec![LabelOverrideProperty { id: 2, set: 0x0CC0, value: LabelOverrideValue::Point([1.5, -2.25, 0.0]) }]];
        let u = BandSectionLabelGroupUpdate { overrides: Some(lists), ..Default::default() };
        set_band_section_label_group(&mut doc, group, &u).unwrap();
        let e = entity(&doc, group);
        let (record, _s, _e) = e.label_group_record_at().unwrap();
        assert_eq!(record.labels.len(), 3);
        assert_eq!(record.labels[1].overrides.len(), 1);
        assert_eq!(record.labels[1].overrides[0].blocks[0].properties.len(), 1);
        assert_eq!(record.labels[1].overrides[0].blocks[0].properties[0].id, 2);
        assert_eq!(record.labels[0].overrides.len(), 0);
        // The captured null pair after the dragged label's own slots
        // (slots at 6/7 for label 1, the pair at 8/9).
        let refs_after = e.typed_handles();
        assert_eq!(refs_after.len(), refs_before.len() + 2);
        assert_eq!((refs_after[6].0, refs_after[6].1), (refs_before[6].0, refs_before[6].1), "the dragged label's own slot pair");
        assert_eq!((refs_after[7].0, refs_after[7].1), (refs_before[7].0, refs_before[7].1));
        assert_eq!((refs_after[8].0, refs_after[8].1), (0, 4), "the null pair's soft 0");
        assert_eq!((refs_after[9].0, refs_after[9].1), (0, 5), "the null pair's hard 0");
        assert_eq!((refs_after[10].0, refs_after[10].1), (refs_before[8].0, refs_before[8].1), "the next label's slot pair");
        // Through a file round trip.
        let back = roundtrip(&doc, "band-drag");
        let (record, _s, _e) = entity(&back, group).label_group_record_at().unwrap();
        assert_eq!(record.labels[1].overrides.len(), 1);
        assert_eq!(record.labels[0].overrides.len(), 0);
    }

    /// Overrides that are neither the captured text override nor the
    /// captured drag are refused by name, so is a drag on one of the
    /// two section view classes (their anchor form is not captured),
    /// and so is a drag on a one-slot-per-label band record (the
    /// captured drag anchor pair is the pipe network band's form).
    #[test]
    fn non_captured_override_forms_are_refused() {
        let (mut doc, groups) = band_stage();
        let n = entity(&doc, groups[0]).label_group_record_at().unwrap().0.labels.len();
        let mut lists: Vec<Vec<Vec<LabelOverrideProperty>>> = vec![Vec::new(); n];
        lists[0] = vec![vec![LabelOverrideProperty { id: 7, set: 0x0CC0, value: LabelOverrideValue::Double(1.0) }]];
        let u = BandSectionLabelGroupUpdate { overrides: Some(lists), ..Default::default() };
        assert!(matches!(set_band_section_label_group(&mut doc, groups[0], &u), Err(_)));
        // A drag on the one-slot data band record.
        let mut lists: Vec<Vec<Vec<LabelOverrideProperty>>> = vec![Vec::new(); n];
        lists[0] = vec![vec![LabelOverrideProperty { id: 2, set: 0x0CC0, value: LabelOverrideValue::Point([1.0, 2.0, 0.0]) }]];
        let u = BandSectionLabelGroupUpdate { overrides: Some(lists), ..Default::default() };
        assert!(matches!(set_band_section_label_group(&mut doc, groups[0], &u), Err(_)));

        let (mut doc, band_group, _grade_group) = section_stage();
        let u = BandSectionLabelGroupUpdate {
            overrides: Some(vec![vec![vec![LabelOverrideProperty { id: 2, set: 0x0CC0, value: LabelOverrideValue::Point([1.0, 2.0, 0.0]) }]]]),
            ..Default::default()
        };
        assert!(matches!(set_band_section_label_group(&mut doc, band_group, &u), Err(_)));
    }

    /// A created group's removal leaves every other record: the record
    /// set loses exactly the group (the captured application form).
    #[test]
    fn a_created_group_is_removed_alone() {
        let (mut doc, groups) = band_stage();
        let before = doc.entities().count();
        remove_band_section_label_group(&mut doc, groups[0]).unwrap();
        assert_eq!(doc.entities().count(), before - 1);
        let back = roundtrip(&doc, "band-remove");
        assert_eq!(groups_of(&back), vec![groups[1]]);

        let (mut doc, band_group, grade_group) = section_stage();
        remove_band_section_label_group(&mut doc, grade_group).unwrap();
        let back = roundtrip(&doc, "section-remove");
        assert_eq!(groups_of(&back), vec![band_group]);
    }

    /// The writers refuse by name: a handle that is not a civil record,
    /// a record of another class (the vertical-alignment groups have
    /// their own writers), an update whose overrides do not match the
    /// record's label count, and a record that does not re-encode bit
    /// for bit.
    #[test]
    fn the_band_section_writers_refuse_by_name() {
        let (mut doc, groups) = band_stage();
        let al = doc
            .entities()
            .find_map(|e| match e {
                EntityType::Extended(x) => match &x.data {
                    ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_ALIGNMENT" => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            })
            .unwrap();
        // Not a civil record, and a record of another class.
        assert!(matches!(set_band_section_label_group(&mut doc, Handle::new(0xDEAD), &BandSectionLabelGroupUpdate::default()), Err(_)));
        assert!(matches!(set_band_section_label_group(&mut doc, al, &BandSectionLabelGroupUpdate::default()), Err(_)));
        assert!(matches!(remove_band_section_label_group(&mut doc, Handle::new(0xDEAD)), Err(_)));
        assert!(matches!(remove_band_section_label_group(&mut doc, al), Err(_)));
        // An override count the record does not hold.
        let u = BandSectionLabelGroupUpdate { overrides: Some(vec![Vec::new(); 5]), ..Default::default() };
        assert!(matches!(set_band_section_label_group(&mut doc, groups[0], &u), Err(_)));
        // A record that does not re-encode bit for bit.
        let (_, start, _) = entity(&doc, groups[0]).label_group_record_at().unwrap();
        let bit = start + 300;
        let mut raw = entity(&doc, groups[0]).raw_dwg_data.clone().unwrap();
        raw[bit / 8] ^= 1 << (7 - bit % 8);
        match doc.get_entity_mut(groups[0]) {
            Some(EntityType::Extended(x)) => match &mut x.data {
                ExtendedEntityData::Arch(a) => a.raw_dwg_data = Some(raw),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
        let u = BandSectionLabelGroupUpdate { settings: LabelGroupSettingsEdit { anchor_option: Some(2) }, overrides: None, style: None };
        assert!(matches!(set_band_section_label_group(&mut doc, groups[0], &u), Err(_)));
        assert!(matches!(remove_band_section_label_group(&mut doc, groups[0]), Err(_)));
    }

    /// The captured application records (the LABELCD1_CAP_DIR stages:
    /// P_P0/P_P1/P_P3 for the profile data band, S_S0/S_S1/S_S3/S_S5/S_S6
    /// for the section data band and the grade-break group) decode and
    /// re-encode bit for bit; the removals reproduce the application's
    /// after-record sets; the text overrides and the anchor option equal
    /// the application's edited records field for field. Skipped without
    /// the captures.
    #[test]
    fn captured_application_records_remove_and_edit_like_the_application() {
        let Some(dir) = std::env::var_os("LABELCD1_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        let handle_of = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == handle => Some(x.common.handle),
                    _ => None,
                })
                .unwrap()
        };
        let group = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                        ExtendedEntityData::Arch(a) => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        let label_groups = |doc: &CadDocument| {
            let mut v: Vec<u64> = doc
                .entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Arch(a) if BandSectionLabelGroupKind::of(a.dxf_name.as_str()).is_some() => Some(x.common.handle.value()),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            v.sort();
            v
        };
        // (1) every stage's edited group decodes and re-encodes bit for
        // bit before the edit (the qualification's real inputs).
        for (name, handle) in [("P_P0.dwg", 0x1DC5), ("S_S0.dwg", 0x1E9F), ("S_S0.dwg", 0x1E9E)] {
            let a = group(&open(name), handle);
            let (record, start, end) = a.label_group_record_at().unwrap_or_else(|| panic!("{name} {handle:#x} does not decode"));
            let data = a.raw_dwg_data.clone().unwrap();
            assert!(
                (0..end - start).all(|i| (record.encoded()[i / 8] >> (7 - i % 8)) & 1 == (data[(start + i) / 8] >> (7 - (start + i) % 8)) & 1),
                "{name} {handle:#x} does not re-encode bit for bit"
            );
        }
        // (2) the removals: the group's record gone, the other records
        // equal — the application's after-record sets.
        for (base, stage, handle) in [("P_P0.dwg", "P_P1.dwg", 0x1DC5u64), ("S_S0.dwg", "S_S1.dwg", 0x1E9F), ("S_S0.dwg", "S_S3.dwg", 0x1E9E)] {
            let mut doc = open(base);
            let h = handle_of(&doc, handle);
            remove_band_section_label_group(&mut doc, h).unwrap();
            let after = open(stage);
            assert_eq!(label_groups(&doc), label_groups(&after), "{stage}: the removal's label group set");
            assert_eq!(doc.entities().count(), after.entities().count(), "{stage}: the removal leaves the file's entity set");
        }
        // (3) the text override on the first stored label: the update
        // writer's record equals the application's field for field.
        for (base, stage, handle) in [("P_P0.dwg", "P_P3.dwg", 0x1DC5u64), ("S_S0.dwg", "S_S5.dwg", 0x1E9F)] {
            let mut doc = open(base);
            let h = handle_of(&doc, handle);
            let n = group(&doc, handle).label_group_record_at().unwrap().0.labels.len();
            let mut lists: Vec<Vec<Vec<LabelOverrideProperty>>> = vec![Vec::new(); n];
            lists[0] = vec![text_override()];
            set_band_section_label_group(&mut doc, h, &BandSectionLabelGroupUpdate { overrides: Some(lists), ..Default::default() }).unwrap();
            let got = group(&doc, handle).label_group_record_at().unwrap().0;
            let want = group(&open(stage), handle).label_group_record_at().unwrap().0;
            assert_eq!(got, want, "{stage}: the text override's record");
            // The reference list: the application's anchor pair sits
            // after the edited label's own slot, hard-pointing the
            // derived text style (the P_P3 stage's full form).
            if stage == "P_P3.dwg" {
                let got_refs = group(&doc, handle).typed_handles();
                let want_refs = group(&open(stage), handle).typed_handles();
                assert_eq!(got_refs, want_refs, "{stage}: the text override's reference list");
            }
        }
        // (4) the anchor option edit: the settings' option word.
        let mut doc = open("S_S0.dwg");
        let h = handle_of(&doc, 0x1E9E);
        set_band_section_label_group(&mut doc, h, &BandSectionLabelGroupUpdate { settings: LabelGroupSettingsEdit { anchor_option: Some(2) }, overrides: None, style: None }).unwrap();
        let got = group(&doc, 0x1E9E).label_group_record_at().unwrap().0;
        let want = group(&open("S_S6.dwg"), 0x1E9E).label_group_record_at().unwrap().0;
        assert_eq!(got, want, "S_S6: the anchor option's record");
    }

    /// The svgrade captures (the `userclicks5` stages, gated by
    /// `SVGRADE_CAP_DIR`): the restyle and the drag reproduce the
    /// application's P2 edits record for record and reference for
    /// reference, the removals reproduce the application's P3 and P4
    /// entity sets, and a style that is not a collector style is
    /// refused by name.
    #[test]
    fn the_svgrade_stages_edit_and_remove_like_the_application() {
        let Some(dir) = std::env::var_os("SVGRADE_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let open = |name: &str| DwgReader::from_file(dir.join(name)).unwrap().read().unwrap();
        let group = |doc: &CadDocument, handle: u64| {
            doc.entities()
                .find_map(|e| match e {
                    EntityType::Extended(x) if x.common.handle.value() == handle => match &x.data {
                        ExtendedEntityData::Arch(a) => Some(a.clone()),
                        _ => None,
                    },
                    _ => None,
                })
                .unwrap()
        };
        // (1) the restyle: P1's 0x27EA's collector style 0x925 moves to
        // 0x7CF — the captured form changes that slot alone.
        let mut doc = open("P1_svgrade_1.dwg");
        set_band_section_label_group(&mut doc, Handle::new(0x27EA), &BandSectionLabelGroupUpdate { style: Some(Handle::new(0x7CF)), ..Default::default() }).unwrap();
        let p2 = open("P2_svgrade_2.dwg");
        assert_eq!(
            group(&doc, 0x27EA).label_group_record_at().unwrap().0,
            group(&p2, 0x27EA).label_group_record_at().unwrap().0,
            "P2: the restyle's record"
        );
        assert_eq!(group(&doc, 0x27EA).typed_handles(), group(&p2, 0x27EA).typed_handles(), "P2: the restyle's references");
        // A style that is not a collector style is refused by name (the
        // section — an entity, not a style object).
        assert!(matches!(
            set_band_section_label_group(&mut doc, Handle::new(0x27EA), &BandSectionLabelGroupUpdate { style: Some(Handle::new(0x1C9F)), ..Default::default() }),
            Err(_)
        ));
        // (2) the drag: P1's 0x27ED, its fourth label dragged by the
        // captured offset — the override block and the anchor pair
        // (soft 0, hard 0) after the label's slots, the closing view
        // shifting back (P2's captured form).
        let mut doc = open("P1_svgrade_1.dwg");
        let drag = vec![LabelOverrideProperty {
            id: 0x02,
            set: 0x0CC0,
            value: LabelOverrideValue::Point([16.51622249547472, 30.798094410439262, 0.0]),
        }];
        set_band_section_label_group(&mut doc, Handle::new(0x27ED), &BandSectionLabelGroupUpdate { overrides: Some(vec![Vec::new(), Vec::new(), Vec::new(), vec![drag]]), ..Default::default() }).unwrap();
        assert_eq!(
            group(&doc, 0x27ED).label_group_record_at().unwrap().0,
            group(&p2, 0x27ED).label_group_record_at().unwrap().0,
            "P2: the drag's record"
        );
        assert_eq!(group(&doc, 0x27ED).typed_handles(), group(&p2, 0x27ED).typed_handles(), "P2: the drag's references");
        // (3) the removals: P2 minus the dragged group is P3, the
        // restyled group gone is P4.
        let mut doc = open("P2_svgrade_2.dwg");
        let grade_handles = |doc: &CadDocument| {
            let mut hs: Vec<u64> = doc
                .entities()
                .filter_map(|e| match e {
                    EntityType::Extended(x) => match &x.data {
                        ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_SECTION_GRADEBREAK_LABEL_GROUP" => Some(x.common.handle.value()),
                        _ => None,
                    },
                    _ => None,
                })
                .collect();
            hs.sort_unstable();
            hs
        };
        remove_band_section_label_group(&mut doc, Handle::new(0x27ED)).unwrap();
        let p3 = open("P3_svgrade_3.dwg");
        assert_eq!(grade_handles(&doc), grade_handles(&p3), "P3: the removal's entity set");
        for h in grade_handles(&doc) {
            assert_eq!(
                group(&doc, h).label_group_record_at().unwrap().0,
                group(&p3, h).label_group_record_at().unwrap().0,
                "P3 {h:#x}: the surviving record"
            );
        }
        remove_band_section_label_group(&mut doc, Handle::new(0x27EA)).unwrap();
        let p4 = open("P4_svgrade_4.dwg");
        assert_eq!(grade_handles(&doc), grade_handles(&p4), "P4: the removal's entity set");
    }
}

