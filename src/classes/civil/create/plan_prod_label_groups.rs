//! A plan-production label group, written by rebuilding a recorded
//! record.
//!
//! The view frame and match line label groups
//! (`AECC_VIEWFRAME_LABEL_GROUP`, `AECC_MATCHLINE_LABEL_GROUP`) are the
//! keyed label records a plan production run keeps for its view frames
//! and match lines (see [`super::super::plan_prod_labels`]). The record
//! form is the shared label-group grammar:
//!
//! ```text
//! header (the shared class header: 80, 0, 80, 80, 0, 0x10025F04, tag,
//!         16 bytes, 80, 80, 0x04BE0000, 0x00FFFFFF, 010)
//! BL n          (n keyed labels)
//! settings      (the label set's reference keys, two words, four
//!                doubles, the stagger)
//! class run     (the class's cached bits, carried verbatim)
//! B, BS 0x04BE  (close)
//! references: soft 0, soft 0, the view frame group (`AECC_PLANPROD`,
//!   soft), the label style (hard), per label its view frame (soft) and
//!   the group (hard) — a match line group's per-label triple is a null
//!   soft, the match line (soft) and the group (hard)
//! texts: the class's `AeccImp*` name, three empty texts
//! ```
//!
//! The writer is a rebuild form (the section band and note-form
//! precedent): the settings' reference keys are session-allocated
//! consecutive ids in the corpus records (`0x0F00B51F`/`B520`/`B521`,
//! the two match line groups' per-label keys differ between the
//! groups), so nothing of them is derivable from the drawing — a
//! created group would invent ids the application's collector does not
//! know. The record is [`ViewFrameLabelGroup::record`] /
//! [`MatchLineLabelGroup::record`], read losslessly from a recorded
//! drawing ([`super::super::labels`]); the writer re-puts it with the
//! references of the recorded form (soft 0, soft 0, the group soft, the
//! style hard, the per-label pairs), the class's `AeccImp*` first text
//! and the record carried verbatim. A group written from a decoded
//! record is the source group's record bit for bit (the round pin: the
//! corpus's three records re-encode exactly from their decoded fields).

use super::support::*;
use crate::classes::civil::labels::LabelGroupRecord;
use crate::classes::civil::{MatchLineLabelGroup, ViewFrameLabelGroup};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::types::Handle;
use crate::CadDocument;

/// The view frame label groups' `AeccImp*` first text (the corpus
/// records').
const VIEW_FRAME_CLASS_TEXT: &str = "AeccImpViewFrameLabeling";

/// The match line label groups' `AeccImp*` first text (the corpus
/// records').
const MATCH_LINE_CLASS_TEXT: &str = "AeccImpMatchLineLabeling";

/// The record's own qualifier: no label carries overrides or nested
/// labels (the recorded form; the writer refuses anything else) and the
/// class run fits its bytes.
fn qualify(record: &LabelGroupRecord) -> Result<(), DxfError> {
    if record.labels.iter().any(|l| !l.overrides.is_empty() || !l.node.nested.is_empty()) {
        return Err(invalid("the label group's labels carry overrides or nested labels — out of the recorded form"));
    }
    if record.residual_bits > record.residual.len() * 8 {
        return Err(invalid("the class run's bit count exceeds its bytes"));
    }
    Ok(())
}

/// The dxf name the handle resolves to, an entity's or an object's (the
/// label collector styles are objects).
fn record_dxf(doc: &CadDocument, handle: Handle) -> Option<String> {
    if let Some(crate::entities::EntityType::Extended(e)) = doc.get_entity(handle) {
        if let crate::entities::ExtendedEntityData::Arch(a) = &e.data {
            return Some(a.dxf_name.clone());
        }
    }
    match doc.objects.get(&handle) {
        Some(crate::objects::ObjectType::Arch(a)) => Some(a.dxf_name.clone()),
        _ => None,
    }
}

/// Puts one label group entity: the record verbatim, the references and
/// the class's `AeccImp*` first text and three empty texts.
fn put_label_group(doc: &mut CadDocument, dxf: &str, class_text: &str, record: &LabelGroupRecord, refs: Vec<Ref>, layer: Option<&str>) -> Result<Handle, DxfError> {
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let strings = vec![class_text.to_string(), String::new(), String::new(), String::new()];
    let handle = common.handle;
    put_entity(doc, dxf, common, |w| crate::classes::civil::labels::write_record(w, record), Body { refs, strings })?;
    Ok(handle)
}

/// The writer's common qualifier: the view frame group is an
/// `AECC_PLANPROD` entity and the style resolves (the corpus styles are
/// `AECC_LABEL_COLLECTOR_STYLE` objects).
fn qualify_group_and_style(doc: &CadDocument, group: Handle, style: Handle) -> Result<(), DxfError> {
    if record_dxf(doc, group).as_deref() != Some("AECC_PLANPROD") {
        return Err(invalid("the label group's view frame group is not an AECC_PLANPROD entity"));
    }
    if record_dxf(doc, style).is_none() {
        return Err(invalid("the label group's style does not resolve"));
    }
    Ok(())
}

/// Writes a view frame label group by rebuilding `group`'s record: the
/// recorded record carried verbatim, the references of the recorded
/// form (soft 0, soft 0, the view frame group soft, the style hard,
/// per label its view frame soft and the group hard), on `layer` (the
/// drawing's default when `None`).
///
/// Refuses a view frame group that is not an `AECC_PLANPROD` entity, a
/// style that does not resolve, a view frame count that disagrees with
/// the label count, a frame that is not an `AECC_VIEWFRAME` entity, a
/// record whose labels carry overrides or nested labels, and a class
/// run wider than its bytes.
pub fn add_view_frame_label_group(doc: &mut CadDocument, group: &ViewFrameLabelGroup, layer: Option<&str>) -> Result<Handle, DxfError> {
    qualify(&group.record)?;
    qualify_group_and_style(doc, Handle::new(group.group), Handle::new(group.style))?;
    if group.frames.len() != group.record.labels.len() {
        return Err(invalid("the view frame label group's frame count disagrees with its label count"));
    }
    for frame in &group.frames {
        if record_dxf(doc, Handle::new(*frame)).as_deref() != Some("AECC_VIEWFRAME") {
            return Err(invalid("a labelled view frame is not an AECC_VIEWFRAME entity"));
        }
    }
    let mut refs = vec![soft_pointer(0), soft_pointer(0), soft_pointer(group.group), hard_pointer(group.style)];
    for frame in &group.frames {
        refs.push(soft_pointer(*frame));
        refs.push(hard_pointer(group.group));
    }
    put_label_group(doc, "AECC_VIEWFRAME_LABEL_GROUP", VIEW_FRAME_CLASS_TEXT, &group.record, refs, layer)
}

/// Writes a match line label group by rebuilding `group`'s record: the
/// recorded record carried verbatim, the references of the recorded
/// form (soft 0, soft 0, the view frame group soft, the style hard,
/// per label a null soft, the match line soft and the group hard), on
/// `layer` (the drawing's default when `None`).
///
/// Refuses a view frame group that is not an `AECC_PLANPROD` entity, a
/// style that does not resolve, a match line count that disagrees with
/// the label count, a match line that is not an `AECC_MATCHLINE`
/// entity, a record whose labels carry overrides or nested labels, and
/// a class run wider than its bytes.
pub fn add_match_line_label_group(doc: &mut CadDocument, group: &MatchLineLabelGroup, layer: Option<&str>) -> Result<Handle, DxfError> {
    qualify(&group.record)?;
    qualify_group_and_style(doc, Handle::new(group.group), Handle::new(group.style))?;
    if group.match_lines.len() != group.record.labels.len() {
        return Err(invalid("the match line label group's match line count disagrees with its label count"));
    }
    for line in &group.match_lines {
        if record_dxf(doc, Handle::new(*line)).as_deref() != Some("AECC_MATCHLINE") {
            return Err(invalid("a labelled match line is not an AECC_MATCHLINE entity"));
        }
    }
    let mut refs = vec![soft_pointer(0), soft_pointer(0), soft_pointer(group.group), hard_pointer(group.style)];
    for line in &group.match_lines {
        refs.push(soft_pointer(0));
        refs.push(soft_pointer(*line));
        refs.push(hard_pointer(group.group));
    }
    put_label_group(doc, "AECC_MATCHLINE_LABEL_GROUP", MATCH_LINE_CLASS_TEXT, &group.record, refs, layer)
}

#[cfg(test)]
mod tests {
    use super::*;
    use super::super::bands::{write_group as write_band_group, BandKind, ProfileViewBand, Resolved};
    use crate::classes::civil::profile::ProfileViewFrame;
    use crate::classes::civil::alignment::KeyValue;
    use crate::classes::civil::{add_valignment_entity_label_group, ClassRun, EntityLabelGroup, EntityLabelKind};
    use crate::io::dwg::{DwgReader, DwgWriter};

    const CORPUS: &str = "Plan Production-Plan Profile Sheets-Create.dwg";
    const CAPTURE: &str = "L4_viewframe_labels_done.dwg";

    fn open(path: impl AsRef<std::path::Path>) -> CadDocument {
        DwgReader::from_file(path).expect("open").read().expect("parse")
    }

    fn corpus() -> Option<CadDocument> {
        let dir = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR").map(std::path::PathBuf::from)?;
        Some(open(dir.join(CORPUS)))
    }

    fn capture() -> Option<CadDocument> {
        let dir = std::env::var_os("VIEWFRAMELABELS_CAP_DIR").map(std::path::PathBuf::from)?;
        Some(open(dir.join(CAPTURE)))
    }

    fn roundtrip(doc: &CadDocument, tag: &str) -> CadDocument {
        let path = std::env::temp_dir().join(format!("rt_plan_prod_{tag}_{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        std::fs::remove_file(&path).unwrap();
        back
    }

    fn entity(doc: &CadDocument, h: Handle) -> crate::classes::arch::ArchEntityData {
        match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(e)) => match &e.data {
                crate::entities::ExtendedEntityData::Arch(a) => a.clone(),
                _ => panic!("not arch"),
            },
            _ => panic!("missing"),
        }
    }

    /// The class body's bits at `raw[bstart..]` equal `want`'s bits at
    /// `want[start..end]`.
    fn assert_body(want: &[u8], start: usize, end: usize, raw: &[u8], bstart: usize, what: &str) {
        let nbits = end - start;
        assert!(raw.len() * 8 - bstart >= nbits, "{what}: the written body is too short");
        for i in 0..nbits {
            let got = (raw[(bstart + i) / 8] >> (7 - ((bstart + i) % 8))) & 1;
            let expected = (want[(start + i) / 8] >> (7 - ((start + i) % 8))) & 1;
            assert_eq!(got, expected, "{what}: bit {i}");
        }
    }

    /// A view frame and both match line label groups written from their
    /// decoded records are written, re-read, and their class bodies and
    /// references equal the source records' bit for bit.
    #[test]
    fn written_plan_prod_groups_read_back_bit_for_bit() {
        let Some(doc) = corpus() else { return };
        let mut sources = Vec::new();
        for e in doc.entities() {
            let crate::entities::EntityType::Extended(x) = e else { continue };
            let crate::entities::ExtendedEntityData::Arch(a) = &x.data else { continue };
            if matches!(a.dxf_name.as_str(), "AECC_VIEWFRAME_LABEL_GROUP" | "AECC_MATCHLINE_LABEL_GROUP") {
                sources.push((x.common.handle, a.dxf_name.clone(), a.clone()));
            }
        }
        assert_eq!(sources.len(), 3, "the corpus's three plan-production records");
        for (handle, dxf, a) in sources {
            let mut doc = doc.clone();
            let raw = a.raw_dwg_data.as_deref().expect("raw body");
            let (_, start, end) = a.label_group_record_at().expect("the record's bits");
            let written = if dxf == "AECC_VIEWFRAME_LABEL_GROUP" {
                let g = a.view_frame_label_group().expect("the group decodes");
                add_view_frame_label_group(&mut doc, &g, None).expect("the group writes")
            } else {
                let g = a.match_line_label_group().expect("the group decodes");
                add_match_line_label_group(&mut doc, &g, None).expect("the group writes")
            };
            let back = roundtrip(&doc, &format!("{:X}", handle.value()));
            let w = entity(&back, written);
            assert_eq!(w.dxf_name, dxf);
            let class_text = if dxf == "AECC_VIEWFRAME_LABEL_GROUP" { VIEW_FRAME_CLASS_TEXT } else { MATCH_LINE_CLASS_TEXT };
            assert_eq!(w.decode().strings[0], class_text);
            // The class body, bit for bit against the source record.
            let wraw = w.raw_dwg_data.as_deref().expect("raw record");
            let (_, bstart, bend) = w.label_group_record_at().expect("the written group decodes");
            assert_eq!(bend - bstart, end - start, "{dxf} {:X}: the written body's length", handle.value());
            assert_body(raw, start, end, wraw, bstart, &format!("{dxf} {:X}", handle.value()));
            // The references, in the recorded layout.
            assert_eq!(w.typed_handles(), a.typed_handles(), "{dxf} {:X}: the references", handle.value());
            // The record decodes again as the source record.
            assert_eq!(w.label_group_record().unwrap(), a.label_group_record().unwrap(), "{dxf} {:X}: the written record", handle.value());
        }
    }

    /// The capture's 377-label vertical alignment line group written
    /// through the existing entity writer from its decoded values is
    /// written, re-read, and its class body and references equal the
    /// application record's bit for bit.
    #[test]
    fn the_capture_line_group_writes_bit_for_bit_through_the_entity_writer() {
        let Some(doc) = capture() else { return };
        let mut doc = doc.clone();
        let a = doc
            .entities()
            .filter_map(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_VALIGNMENT_LINE_LABEL_GROUP" => Some(a.clone()),
                    _ => None,
                },
                _ => None,
            })
            .next()
            .expect("the capture's line group");
        let record = a.label_group_record().expect("the record decodes");
        let refs = a.typed_handles();
        let profile = Handle::new(refs[2].0);
        let style = Handle::new(refs[3].0);
        let view = Handle::new(refs[4].0);
        let group = EntityLabelGroup {
            kind: EntityLabelKind::Line,
            tag: record.tag,
            tag_bits: record.tag_bits,
            guid: record.guid,
            word: record.word,
            bits: record.bits,
            class_word: record.class_word,
            labels: record.labels.clone(),
            keys: record.settings.keys.clone(),
            words: record.settings.words,
            doubles: record.settings.doubles,
            stagger: record.settings.stagger,
            class_run: ClassRun { bytes: record.residual.clone(), bits: record.residual_bits },
        };
        let raw = a.raw_dwg_data.as_deref().expect("raw body");
        let (_, start, end) = a.label_group_record_at().expect("the record's bits");
        let written = add_valignment_entity_label_group(&mut doc, profile, style, view, None, &group).expect("the group writes");
        let back = roundtrip(&doc, "capline");
        let w = entity(&back, written);
        assert_eq!(w.dxf_name, "AECC_VALIGNMENT_LINE_LABEL_GROUP");
        assert_eq!(w.decode().strings[0], EntityLabelKind::Line.class_text());
        let wraw = w.raw_dwg_data.as_deref().expect("raw record");
        let (_, bstart, bend) = w.label_group_record_at().expect("the written group decodes");
        assert_eq!(bend - bstart, end - start, "the written body's length");
        assert_body(raw, start, end, wraw, bstart, "capture line group");
        // The references, in the writer's documented corpus layout (the
        // capture's app-saved instance carries the per-label pair with
        // the kinds flipped — soft view, hard profile — an application
        // variance the record body does not carry; the targets agree).
        let wrefs = w.typed_handles();
        assert_eq!(wrefs.len(), 4 + record.labels.len() * 2, "the writer's reference count");
        assert_eq!(&wrefs[..4], &[(0, 4), (0, 4), (refs[2].0, 4), (refs[3].0, 5)][..], "the header references");
        // The targets of the capture's app-saved reference list, in its
        // order (it carries the same targets in the writer's order plus
        // one trailing soft view reference — the application variance
        // noted below).
        assert_eq!(refs.len(), wrefs.len() + 1, "the capture's one trailing reference");
        assert_eq!(refs.last().map(|r| r.0), Some(view.value()), "the capture's trailing view reference");
        for (i, r) in wrefs[4..].iter().enumerate() {
            let want = if i % 2 == 0 { (view.value(), 5) } else { (profile.value(), 4) };
            assert_eq!(*r, want, "reference {i}");
            let (target, _) = refs[4 + i];
            assert_eq!(r.0, target, "reference {i} target");
        }
        assert_eq!(w.label_group_record().unwrap(), record, "the written record");
    }

    /// The capture's 11-part pipe network band group written through the
    /// band writer's pipe network path (`network_labels` over the
    /// capture's own network, view frame and alignment, band number 2)
    /// is written, re-read, and equals the application record's
    /// structure: the same labels with the same keys and values, the
    /// same class runs, key lists, heads and ids, the same references
    /// and the same body length.
    ///
    /// The comparison is structural, not bit-for-bit, and honestly so:
    /// the application's own saved labels vary their key order between
    /// labels (label 0 keeps the writer's order, label 1 swaps the
    /// reference and 1.0 keys and moves the band number key), and its
    /// station values sit a few ulps from the writer's recomputation
    /// from the alignment's geometry (the slopes match bit for bit) —
    /// so no fixed writer form reproduces the application's bytes here.
    #[test]
    fn the_capture_pipe_band_writes_to_the_application_record_through_the_band_writer() {
        let Some(doc) = capture() else { return };
        let mut doc = doc.clone();
        let a = doc
            .entities()
            .filter_map(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_PIPENETWORKBAND_LABELGROUP" => Some(a.clone()),
                    _ => None,
                },
                _ => None,
            })
            .next()
            .expect("the capture's pipe network band group");
        let band_group = a.pipe_network_band_group().expect("the band group decodes");
        let view = Handle::new(band_group.view);
        let view_a = entity(&doc, view);
        let frame: ProfileViewFrame = view_a.profile_view_frame().expect("the view's frame");
        // The band number a label carries (the row's id word, 2 in the
        // capture's band).
        let number = match band_group.record.labels[0].node.keys.iter().find(|(k, _)| *k == 0x0101_5013) {
            Some((_, KeyValue::Long(n))) => *n,
            _ => panic!("the band number key"),
        };
        let network = doc
            .entities()
            .filter_map(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Arch(a) if a.dxf_name == "AECC_NETWORK" => Some(x.common.handle),
                    _ => None,
                },
                _ => None,
            })
            .next()
            .expect("the capture's network");
        // The alignment: the view's own (the capture view's reference
        // layout: its band label group, soft 0, hard-owner 0, view
        // style, then the alignment).
        let alignment = Handle::new(view_a.typed_handles()[5].0);
        assert_eq!(entity(&doc, alignment).dxf_name, "AECC_ALIGNMENT", "the view's alignment");
        let mut band = ProfileViewBand::new(BandKind::PipeNetwork);
        band.data_source = Some(network);
        let resolved = Resolved { band, style: 0, profile1: 0, profile2: 0 };
        let (_, start, end) = a.label_group_record_at().expect("the record's bits");
        let owner = doc.header.model_space_block_handle;
        let common = EntityCommon {
            handle: doc.allocate_handle(),
            owner_handle: owner,
            layer: "0".into(),
            layer_handle: doc.layers.get("0").map(|l| l.handle),
            ..EntityCommon::default()
        };
        let written = write_band_group(&mut doc, common, &resolved, number, view.value(), &frame, alignment).expect("the band writes");
        let back = roundtrip(&doc, "capband");
        let w = entity(&back, written);
        assert_eq!(w.dxf_name, "AECC_PIPENETWORKBAND_LABELGROUP");
        assert_eq!(w.decode().strings[0], "AeccImpPipeNetworkBandLabeling");
        // The same body length, and the same references (soft 0, soft 0,
        // the view soft, a null hard, per label its part soft and the
        // view hard).
        let (_, bstart, bend) = w.label_group_record_at().expect("the written band decodes");
        assert_eq!(bend - bstart, end - start, "the written body's length");
        assert_eq!(w.typed_handles(), a.typed_handles(), "the references");
        // The structure: the same label count, the same key sets and
        // values (the station keys within 1e-6 — the application's own
        // arithmetic sits a few ulps from the recomputed ones; the
        // slopes match bit for bit), the same runs, lists, heads, ids
        // and settings.
        let wgroup = w.pipe_network_band_group().expect("the written band decodes");
        let wr = &wgroup.record;
        let cap = &band_group.record;
        assert_eq!(wr.labels.len(), cap.labels.len(), "the label count");
        assert_eq!(wr.settings, cap.settings, "the settings");
        const STATION_KEYS: [u32; 3] = [0x0201_7835, 0x0201_7836, 0x0200_D020];
        for (i, (c, g)) in cap.labels.iter().zip(wr.labels.iter()).enumerate() {
            assert_eq!(c.node.head, g.node.head, "label {i} head");
            assert_eq!(c.node.ids, g.node.ids, "label {i} ids");
            let mut ck = c.node.keys.clone();
            let mut gk = g.node.keys.clone();
            ck.sort_by_key(|(k, _)| *k);
            gk.sort_by_key(|(k, _)| *k);
            assert_eq!(ck.len(), gk.len(), "label {i} key count");
            for ((k1, v1), (k2, v2)) in ck.iter().zip(gk.iter()) {
                assert_eq!(k1, k2, "label {i} key");
                if STATION_KEYS.contains(k1) {
                    let (crate::classes::civil::alignment::KeyValue::Double(d1), crate::classes::civil::alignment::KeyValue::Double(d2)) = (v1, v2) else {
                        panic!("label {i} key {k1:#x}: the station values");
                    };
                    assert!((d1 - d2).abs() < 1e-6, "label {i} key {k1:#x}: {d1} vs {d2}");
                } else {
                    assert_eq!(format!("{v1:?}"), format!("{v2:?}"), "label {i} key {k1:#x}");
                }
            }
        }
    }
}
