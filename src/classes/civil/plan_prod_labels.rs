//! The plan-production label groups: the match line label group
//! (`AECC_MATCHLINE_LABEL_GROUP`), the view frame label group
//! (`AECC_VIEWFRAME_LABEL_GROUP`) and the pipe network band label group
//! (`AECC_PIPENETWORKBAND_LABELGROUP`, the application's
//! `AeccDbMatchLineLabeling` / `AeccDbViewFrameLabeling` /
//! `AeccDbPipeNetworkBandLabeling`).
//!
//! All three store the shared label-group grammar (see
//! [`super::labels::LabelGroupRecord`]) and name their objects in the
//! class body's references, after the two null owner slots:
//!
//! ```text
//! view frame group   owner, owner, the view frame group (`AECC_PLANPROD`,
//!                    soft), the label style (hard), per label its view
//!                    frame (soft) and the group (hard)
//! match line group   owner, owner, the view frame group (soft), the label
//!                    style (hard), per label a null soft, its match line
//!                    (`AECC_MATCHLINE`, soft) and the group (hard)
//! pipe network band  owner, owner, the profile view (soft), hard 0, per
//!                    label its pipe or structure (soft) and the view (hard)
//! ```
//!
//! A record that stores any other reference layout, or whose reference
//! count disagrees with its label count, does not read. What the labels'
//! key blocks mean beyond the values the typed readers name (the band
//! labels' station range, the match line labels' `0x0206D018` double) is
//! not on record; those keys are carried verbatim in the
//! [`LabelGroupRecord`] and decode as typed `None`s where the grammar has
//! no value form (`0x0F001049`, `0x0F001059`, `0x0F00B51F`). None of the
//! three groups' records carries a station key for the group itself: a
//! match line or view frame label group has no station field.

use super::labels::{self, LabelGroupRecord};
use super::alignment::KeyValue;

/// A view frame label group: the record, its view frame group, its label
/// style and the view frames it labels, in stored order.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ViewFrameLabelGroup {
    /// The whole record, lossless (see [`LabelGroupRecord`]); its
    /// labels' key blocks carry the per-label values (each of the
    /// recorded labels carries the keys `0x0D06D016` = 1 and the
    /// value-less `0x0F001049`).
    pub record: LabelGroupRecord,
    /// The view frame group (`AECC_PLANPROD`) the labels belong to.
    pub group: u64,
    /// The label collector style the labels use.
    pub style: u64,
    /// The view frames (`AECC_VIEWFRAME`) the labels sit on, in stored
    /// order.
    pub frames: Vec<u64>,
}

/// A match line label group: the record, its view frame group, its label
/// style and the match lines it labels, in stored order.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct MatchLineLabelGroup {
    /// The whole record, lossless; each recorded label carries the keys
    /// `0x0D06D017` = 3, the value-less `0x0F001059`, the `0x0206D018`
    /// double (`0.0` in the recorded records), the value-less
    /// `0x0F001049` and `0x0D001058` = 1.
    pub record: LabelGroupRecord,
    /// The view frame group (`AECC_PLANPROD`) the labels belong to.
    pub group: u64,
    /// The label collector style the labels use.
    pub style: u64,
    /// The match lines (`AECC_MATCHLINE`) the labels sit on, in stored
    /// order.
    pub match_lines: Vec<u64>,
}

/// A pipe network band label group: the record, the profile view whose
/// band the group labels, and the network parts it labels.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PipeNetworkBandGroup {
    /// The whole record, lossless; the band labels' key blocks carry the
    /// per-part values the band shows.
    pub record: LabelGroupRecord,
    /// The profile view (`AECC_PROFILE_VIEW`) whose band the group
    /// labels.
    pub view: u64,
    /// The network parts (pipes and structures) the band labels, in
    /// stored order — one label per part.
    pub parts: Vec<u64>,
}

impl PipeNetworkBandGroup {
    /// Each label's station range in the view (the band's labeled part
    /// spans key `0x02017835` start to key `0x02017836` end), in record
    /// order; `None` for a label that stores no such pair.
    pub fn station_ranges(&self) -> Vec<Option<(f64, f64)>> {
        self.record
            .labels
            .iter()
            .map(|l| {
                let start = l.node.keys.iter().find(|(k, _)| *k == 0x0201_7835)?;
                let end = l.node.keys.iter().find(|(k, _)| *k == 0x0201_7836)?;
                let (KeyValue::Double(start), KeyValue::Double(end)) = (&start.1, &end.1) else {
                    return None;
                };
                Some((*start, *end))
            })
            .collect()
    }
}

/// Reads a view frame label group's record and references; `None` for a
/// form the grammar does not map or a reference layout of another shape.
pub(super) fn view_frame_label_group(data: &[u8], start: usize, end: usize, refs: &[(u64, u8)]) -> Option<ViewFrameLabelGroup> {
    let record = labels::record_full(data, start, end)?;
    let [(.., 4), (.., 4), (group, 4), (style, 5), rest @ ..] = refs else { return None };
    if rest.len() != record.labels.len() * 2 {
        return None;
    }
    let frames = rest
        .chunks(2)
        .map(|c| match c {
            [(frame, 4), (g, 5)] if g == group => Some(*frame),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(ViewFrameLabelGroup { record, group: *group, style: *style, frames })
}

/// Reads a match line label group's record and references; `None` for a
/// form the grammar does not map or a reference layout of another shape.
pub(super) fn match_line_label_group(data: &[u8], start: usize, end: usize, refs: &[(u64, u8)]) -> Option<MatchLineLabelGroup> {
    let record = labels::record_full(data, start, end)?;
    let [(.., 4), (.., 4), (group, 4), (style, 5), rest @ ..] = refs else { return None };
    if rest.len() != record.labels.len() * 3 {
        return None;
    }
    let match_lines = rest
        .chunks(3)
        .map(|c| match c {
            [(0, 4), (m, 4), (g, 5)] if g == group => Some(*m),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(MatchLineLabelGroup { record, group: *group, style: *style, match_lines })
}

/// Reads a pipe network band label group's record and references; `None`
/// for a form the grammar does not map or a reference layout of another
/// shape.
pub(super) fn pipe_network_band_group(data: &[u8], start: usize, end: usize, refs: &[(u64, u8)]) -> Option<PipeNetworkBandGroup> {
    let record = labels::record_full(data, start, end)?;
    let [(.., 4), (.., 4), (view, 4), (0, 5), rest @ ..] = refs else { return None };
    if rest.len() != record.labels.len() * 2 {
        return None;
    }
    let parts = rest
        .chunks(2)
        .map(|c| match c {
            [(part, 4), (v, 5)] if v == view => Some(*part),
            _ => None,
        })
        .collect::<Option<Vec<_>>>()?;
    Some(PipeNetworkBandGroup { record, view: *view, parts })
}
