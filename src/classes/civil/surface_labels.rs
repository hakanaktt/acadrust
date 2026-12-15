//! The surface labels — the slope label and the spot elevation label
//! the application hangs on a TIN surface (`AECC_SURFACE_SLOPE_LABEL`,
//! the application's `AeccDbSurfaceSlopeLabel`, and
//! `AECC_SURFACE_ELEVATION_LABEL`, the application's
//! `AeccDbSurfaceElevLabel`).
//!
//! Both classes share the one label-record grammar (see
//! [`super::labels::LabelGroupRecord`]) with exactly one stored label
//! and the standard settings with one reference key (the label style
//! kind's collection key):
//!
//! ```text
//! shared header (see create/section_grade_break.rs `header`)
//! BL 1, 1 x label        the label, no nested label
//! settings               one reference key, two words, four doubles,
//!                        the stagger
//! class run              the class's own bits, carried verbatim
//! B, BS 0x04BE           closes the record
//! ```
//!
//! The stored label's one key is the label's anchor point on the
//! surface (`0x0600102B`, a 2-double point; the key id is the surface
//! point property both classes share). The slope the slope label shows
//! and the elevation the spot elevation label shows are **not stored**:
//! the application computes both from the surface at the anchor when
//! it draws the label (the capture's records carry neither value — the
//! surface elevations at the two anchors appear nowhere in either
//! record's class body). The surface the label sits on, its label
//! style (the style collector) and — a spot elevation label — the
//! drawing's roadway marker style are the entity's references, not
//! stored fields.
//!
//! The capture's records (Civil 3D 2027, 2026-12-13: one slope label
//! on the style "Run over Rise" and one spot elevation label on the
//! style "EL:100.00", both added through the application's own
//! commands over a crate-built surface drawing) both store these
//! forms; the reader refuses a record that stores any other. An
//! undecoded part is a typed `None` by name — never a scan.

use super::alignment::KeyValue;
use super::labels::{self, LabelOverride};

/// The key storing the label's anchor point on the surface (a 2-double
/// point; the surface point property both classes' records carry).
pub const ANCHOR_KEY: u32 = 0x0600_102B;

/// Which surface label a record is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum SurfaceLabelKind {
    /// A slope label (`AECC_SURFACE_SLOPE_LABEL`): the surface slope
    /// at its anchor, drawn run over rise or as a percentage by its
    /// style.
    Slope,
    /// A spot elevation label (`AECC_SURFACE_ELEVATION_LABEL`): the
    /// surface elevation at its anchor.
    SpotElevation,
}

impl SurfaceLabelKind {
    /// The kind a DXF name names; `None` for every other class.
    pub fn of_dxf_name(dxf_name: &str) -> Option<Self> {
        match dxf_name {
            "AECC_SURFACE_SLOPE_LABEL" => Some(Self::Slope),
            "AECC_SURFACE_ELEVATION_LABEL" => Some(Self::SpotElevation),
            _ => None,
        }
    }

    /// The settings' reference key the kind's records carry: the label
    /// style collection the application reads the default styles from
    /// (`0x0F00B42F` slope, `0x0F00B431` spot elevation — the same ids
    /// the label style templates chain on).
    pub fn style_key(self) -> u32 {
        match self {
            Self::Slope => 0x0F00_B42F,
            Self::SpotElevation => 0x0F00_B431,
        }
    }
}

/// What a surface label record maps, by its fields.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SurfaceLabel {
    /// The class whose record the label was read from; the classes'
    /// settings keys differ (see [`SurfaceLabelKind::style_key`]).
    pub kind: SurfaceLabelKind,
    /// The label's anchor point on the surface (key `0x0600102B`), in
    /// drawing coordinates.
    pub anchor: [f64; 2],
    /// The label's override blocks (a dragged label's state; the
    /// capture's slope label carries none, its spot elevation label
    /// one — the property reference a placed label re-states).
    pub overrides: Vec<LabelOverride>,
    /// The settings' one reference key (the label style collection's;
    /// `0x0F00B42F` slope, `0x0F00B431` spot elevation in the
    /// capture's records — the type byte `0x0F` marks the reference,
    /// the handle it takes sits in the record's handle stream).
    pub style_key: u32,
    /// The settings' two words (124 and the default dimension anchor
    /// option 1 in the capture's slope record, 77 and 1 in its spot
    /// elevation record).
    pub words: (u32, u32),
    /// The settings' four doubles (the anchor value, the weeding and
    /// the two stagger line heights; `0.0, 0.0, 0.025, 0.05` in the
    /// capture's records).
    pub doubles: [f64; 4],
    /// The label stagger (0 none in the capture's records).
    pub stagger: u32,
    /// The 16 bytes the record carries after its class tag (zero in
    /// the capture's records — residual bytes the reader carries, so a
    /// label rebuilt from a recorded drawing writes them back
    /// verbatim; the #688 `guid` precedent).
    #[cfg_attr(feature = "serde", serde(default))]
    pub guid: [u8; 16],
    /// The class's own run: the bits between the settings' end and the
    /// closing bit, byte-aligned from the section's start, carried
    /// verbatim (`run_bits` may be fewer than `run.len() * 8` — the
    /// last byte holds the run's final bits; the #688 `guid`
    /// precedent).
    pub run: Vec<u8>,
    /// The class run's bit count (199 in the capture's records).
    pub run_bits: usize,
}

/// The typed label over the shared grammar's fields, for `kind`'s
/// class; `None` for a form the recorded grammar does not map: an
/// unknown class tag or header form, not exactly one label, a nested
/// label, a key block beyond the class's own anchor key or with
/// another value type, a node head or id list of another form, or a
/// settings key block that is not the kind's one reference key.
fn of_record(kind: SurfaceLabelKind, record: &labels::LabelGroupRecord) -> Option<SurfaceLabel> {
    if record.labels.len() != 1 {
        return None;
    }
    // The shared header's recorded form: the plain class tag, the
    // 0xFFFFFF word and the 3 trailing bits 0b010, not closed early.
    if record.tag != 0b01_0010
        || record.tag_bits.is_some()
        || record.word != 0x00FF_FFFF
        || record.bits != 0b010
        || record.close
    {
        return None;
    }
    // The node head and id list the class's records carry.
    let node = &record.labels[0].node;
    if node.head != (0, 1, 1) || node.ids != [ANCHOR_KEY] || !node.nested.is_empty() {
        return None;
    }
    // The class's one key: the anchor point, finite.
    let [key] = node.keys.as_slice() else { return None };
    let KeyValue::Point(anchor) = key.1 else { return None };
    if key.0 != ANCHOR_KEY || !anchor.iter().all(|v| v.is_finite()) {
        return None;
    }
    // The settings' one reference key: the kind's own.
    let [setting] = record.settings.keys.as_slice() else { return None };
    if setting.0 != kind.style_key() || !matches!(setting.1, super::alignment::KeyValue::None) {
        return None;
    }
    Some(SurfaceLabel {
        kind,
        anchor,
        overrides: record.labels[0].overrides.clone(),
        style_key: setting.0,
        words: record.settings.words,
        doubles: record.settings.doubles,
        stagger: record.settings.stagger,
        guid: record.guid,
        run: record.residual.clone(),
        run_bits: record.residual_bits,
    })
}

/// The slope label's record, by its fields; `None` for a form the
/// recorded grammar does not map (see [`of_record`]) and for a record
/// of the spot elevation class — each reader reads its own class only.
pub fn surface_slope_label(data: &[u8], start: usize, end: usize) -> Option<SurfaceLabel> {
    of_record(SurfaceLabelKind::Slope, &labels::record_full(data, start, end)?)
}

/// The spot elevation label's record, by its fields; `None` for a form
/// the recorded grammar does not map (see [`of_record`]) and for a
/// record of the slope class.
pub fn spot_elevation_label(data: &[u8], start: usize, end: usize) -> Option<SurfaceLabel> {
    of_record(SurfaceLabelKind::SpotElevation, &labels::record_full(data, start, end)?)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::civil::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};

    /// A record of the captured form: the plain class tag, the
    /// writers' header words, exactly one label over the anchor key,
    /// the kind's one reference key and a 199-bit class run.
    fn captured_form(kind: SurfaceLabelKind) -> LabelGroupRecord {
        LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: [0; 16],
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![(ANCHOR_KEY, KeyValue::Point([298_597.348_444_087_43, 54_301.479_403_899_07]))],
                    head: (0, 1, 1),
                    ids: vec![ANCHOR_KEY],
                    nested: Vec::new(),
                },
                overrides: Vec::new(),
            }],
            settings: LabelGroupSettings {
                keys: vec![(kind.style_key(), KeyValue::None)],
                words: if kind == SurfaceLabelKind::Slope { (124, 1) } else { (77, 1) },
                doubles: [0.0, 0.0, 0.025, 0.05],
                stagger: 0,
            },
            residual: vec![0; 25],
            residual_bits: 199,
            close: false,
        }
    }

    #[test]
    fn the_recorded_form_reads_by_its_fields() {
        let record = captured_form(SurfaceLabelKind::Slope);
        let label = of_record(SurfaceLabelKind::Slope, &record).expect("the recorded form reads");
        assert_eq!(label.kind, SurfaceLabelKind::Slope);
        assert_eq!(label.anchor, [298_597.348_444_087_43, 54_301.479_403_899_07]);
        assert_eq!(label.style_key, SurfaceLabelKind::Slope.style_key());
        assert_eq!(label.words, (124, 1));
        assert_eq!(label.run_bits, 199);
        // The other class's record: refused, the kinds' keys differ.
        assert_eq!(of_record(SurfaceLabelKind::SpotElevation, &record), None);
        // The spot elevation form reads, the slope reader refuses it.
        let record = captured_form(SurfaceLabelKind::SpotElevation);
        assert_eq!(
            of_record(SurfaceLabelKind::SpotElevation, &record).map(|l| l.words),
            Some((77, 1))
        );
        assert_eq!(of_record(SurfaceLabelKind::Slope, &record), None);
    }

    #[test]
    fn unmapped_forms_are_not_read() {
        let record = captured_form(SurfaceLabelKind::Slope);
        // no label: the class's records store exactly one
        let mut none = record.clone();
        none.labels.clear();
        assert_eq!(of_record(SurfaceLabelKind::Slope, &none), None);
        // two labels: refused
        let mut two = record.clone();
        two.labels.push(two.labels[0].clone());
        assert_eq!(of_record(SurfaceLabelKind::Slope, &two), None);
        // a key of another form (a double, not the anchor point)
        let mut other = record.clone();
        other.labels[0].node.keys[0].0 = 0x0200_1026;
        assert_eq!(of_record(SurfaceLabelKind::Slope, &other), None);
        // a settings key that is not the kind's reference key
        let mut setting = record;
        setting.settings.keys[0].0 = 0x0F00_B43B;
        assert_eq!(of_record(SurfaceLabelKind::Slope, &setting), None);
    }
}
