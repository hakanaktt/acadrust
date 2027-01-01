//! The section views' labels, written by their fields.
//!
//! Two writers for the section-view label classes the readers decode:
//! the offset elevation label (`AECC_OFFSET_ELEVATION_LABEL`, the
//! application's `AeccDbOffsetElevLabel` — the plan production section
//! sheets' label type, read by
//! [`offset_elevation_label`](super::super::offset_labels)) and the
//! section view depth label (`AECC_SECTION_VIEW_DEPTH_LABEL`,
//! `AeccDbSectionViewDepthLabel`, read by
//! [`section_view_depth_label`](super::super::depth_labels)). Each
//! writes the record the class stores over the shared label-group
//! grammar: the header with the label's 16 residual bytes, the one
//! label over the class's own keys, the settings with the label set's
//! reference key, the class's own run and the `B, BS 0x04BE` close.
//! The section view, its collector style and — the offset elevation
//! labels — the label style ride the entity's reference list, the
//! captured corpus form:
//!
//! ```text
//! offset elevation:  soft 0, soft 0, the view (soft), the collector
//!                    style (hard), the view (hard), soft 0, hard 0,
//!                    the label style (hard)
//! depth:             soft 0, soft 0, the view (soft), the collector
//!                    style (hard), the view (hard), soft 0, hard 0
//! ```
//!
//! A label the reader refuses is not writable: the typed fields cannot
//! hold a second or nested label, a key beyond the class's own keys,
//! or a settings key block beyond the one reference key, and the
//! writer leaves such a label as a gap.

use super::super::depth_labels::SectionViewDepthLabel;
use super::super::offset_labels::OffsetElevationLabel;
use super::support::*;
use crate::classes::aec::civil::{LabelGroupLabel, LabelGroupRecord, LabelGroupSettings, LabelNode};
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
use crate::types::Handle;
use crate::CadDocument;

/// The class table names and record texts of the two classes: the
/// entity's dxf name, its class text (`AeccImp*Label`) and how many
/// empty texts follow (four — the corpus's records' form, like the
/// network labels').
fn class_of(depth: bool) -> (&'static str, &'static str, usize) {
    if depth {
        ("AECC_SECTION_VIEW_DEPTH_LABEL", "AeccImpSectionViewDepthLabel", 4)
    } else {
        ("AECC_OFFSET_ELEVATION_LABEL", "AeccImpOffsetElevLabel", 4)
    }
}

/// The `dxf` name of the object at `handle`, when it is a civil
/// object.
fn object_dxf(doc: &CadDocument, handle: Handle) -> Option<String> {
    object(doc, handle).map(|o| o.dxf_name.clone())
}

/// Whether `handle` names an `AECC_GRAPH_SECTION_VIEW`.
fn is_section_view(doc: &CadDocument, view: Handle) -> bool {
    match doc.get_entity(view) {
        Some(crate::entities::EntityType::Extended(x)) => match &x.data {
            crate::entities::ExtendedEntityData::Civil(a) => a.dxf_name == "AECC_GRAPH_SECTION_VIEW",
            _ => false,
        },
        _ => false,
    }
}

/// The checks both classes share: the view is a section view, the
/// collector style a label collector style, the label style (when the
/// class carries one) a civil object, the settings' key a reference
/// key (`0x0F..` — the reader reads the settings' one reference key
/// only), the label's doubles finite, and the class run in the
/// reader's own byte form (a length other than
/// `run_bits.div_ceil(8)` bytes, or padding bits in the last byte — a
/// run the reader would read back as different bytes).
#[expect(clippy::too_many_arguments, reason = "the checks two label classes share, each passing the parts of its own record")]
fn qualify(
    doc: &CadDocument,
    view: Handle,
    collector: Handle,
    style: Option<Handle>,
    style_key: u32,
    label_doubles: &[f64],
    point_doubles: &[f64],
    run: &[u8],
    run_bits: usize,
) -> Result<(), DxfError> {
    if !is_section_view(doc, view) {
        return Err(invalid("the label's view is not an AECC_GRAPH_SECTION_VIEW"));
    }
    if object_dxf(doc, collector).as_deref() != Some("AECC_LABEL_COLLECTOR_STYLE") {
        return Err(invalid("the label's collector style is not an AECC_LABEL_COLLECTOR_STYLE"));
    }
    if let Some(style) = style {
        if object_dxf(doc, style).is_none() {
            return Err(invalid("the label's style is not a civil object this crate reads"));
        }
    }
    if style_key >> 24 != 0x0F {
        return Err(invalid("the label set's key is not a reference key (0x0F..)"));
    }
    if label_doubles.iter().any(|d| !d.is_finite()) || point_doubles.iter().any(|d| !d.is_finite()) {
        return Err(invalid("a settings double or a label point is not finite"));
    }
    let bytes = run_bits.div_ceil(8);
    if run.len() != bytes {
        return Err(invalid(
            "the class run's bytes are not the reader's form (run.len() != run_bits.div_ceil(8))",
        ));
    }
    if let (Some(last), rem) = (run.last(), run_bits % 8) {
        if rem > 0 && last & ((1u8 << (8 - rem)) - 1) != 0 {
            return Err(invalid("the class run's last byte carries bits past run_bits"));
        }
    }
    Ok(())
}

/// Writes the common entity form: the label entity on `layer` (the
/// drawing's default when `None`) over the captured reference list and
/// the class's record body.
fn put(
    doc: &mut CadDocument,
    depth: bool,
    refs: Vec<Ref>,
    layer: Option<&str>,
    write: impl FnOnce(&mut DwgMergedWriter),
) -> Result<Handle, DxfError> {
    let (dxf, class_text, empties) = class_of(depth);
    let layer = layer.unwrap_or("0");
    let layer_handle = doc
        .layers
        .get(layer)
        .map(|l| l.handle)
        .ok_or_else(|| invalid("layer does not exist"))?;
    let owner = doc.header.model_space_block_handle;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: owner,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let handle = common.handle;
    let strings: Vec<String> = std::iter::once(class_text.to_string())
        .chain(std::iter::repeat_n(String::new(), empties))
        .collect();
    put_entity(doc, dxf, common, write, Body { refs, strings })?;
    Ok(handle)
}

/// Writes an offset elevation label on `view` (the `AECC_GRAPH_SECTION_VIEW`
/// the label names soft and hard) with `collector` (the view's
/// `AECC_LABEL_COLLECTOR_STYLE`, the record's hard slot 3) and `style`
/// (the label style, the record's hard slot 7), on `layer` (the
/// drawing's default when `None`).
///
/// The record is the reader's
/// [`offset_elevation_label`](super::super::offset_labels) form: the
/// one label over the offset/elevation keys (stored elevation first,
/// the corpus's order), the one override block, the settings with the
/// label set's reference key, the class's 135-bit run carried
/// verbatim.
///
/// Refused, by name: a `view` that is not an `AECC_GRAPH_SECTION_VIEW`,
/// a `collector` that is not a label collector style, a `style` that
/// is not a civil object this crate reads, a style key that is not a
/// reference key (`0x0F..`), a non-finite setting, offset or
/// elevation, an unknown layer, and a class run that is not in the
/// reader's own byte form.
pub fn add_offset_elevation_label(
    doc: &mut CadDocument,
    view: Handle,
    collector: Handle,
    style: Handle,
    layer: Option<&str>,
    label: &OffsetElevationLabel,
) -> Result<Handle, DxfError> {
    qualify(
        doc,
        view,
        collector,
        Some(style),
        label.style_key,
        &label.doubles,
        &[label.offset, label.elevation],
        &label.run,
        label.run_bits,
    )?;
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(view.value()),
        hard_pointer(collector.value()),
        hard_pointer(view.value()),
        soft_pointer(0),
        hard_pointer(0),
        hard_pointer(style.value()),
    ];
    put(doc, false, refs, layer, |w| {
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: label.guid,
            word: 0x00FF_FFFF,
            bits: 0b010,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![
                        (super::super::offset_labels::ELEVATION, crate::classes::aec::civil::KeyValue::Double(label.elevation)),
                        (super::super::offset_labels::OFFSET, crate::classes::aec::civil::KeyValue::Double(label.offset)),
                    ],
                    head: (0, 1, 1),
                    ids: vec![super::super::offset_labels::OFFSET, super::super::offset_labels::ELEVATION],
                    nested: Vec::new(),
                },
                overrides: label.overrides.clone(),
            }],
            settings: LabelGroupSettings {
                keys: vec![(label.style_key, crate::classes::aec::civil::KeyValue::None)],
                words: label.words,
                doubles: label.doubles,
                stagger: label.stagger,
            },
            residual: label.run.clone(),
            residual_bits: label.run_bits,
            close: false,
        };
        crate::classes::aec::civil::labels::write_record(w, &record);
    })
}

/// Writes a section view depth label on `view` (the
/// `AECC_GRAPH_SECTION_VIEW` the label names soft and hard) with
/// `collector` (the view's `AECC_LABEL_COLLECTOR_STYLE`, the record's
/// hard slot 3), on `layer` (the drawing's default when `None`). The
/// class carries no label style slot (the corpus's records name the
/// view, its collector style and nothing else).
///
/// The record is the reader's
/// [`section_view_depth_label`](super::super::depth_labels) form: the
/// one label over the two offset/elevation point pairs (stored
/// offset-2, elevation-1, elevation-2, offset-1 — the corpus's
/// order), the one override block, the settings with the label set's
/// reference key, the class's 135-bit run carried verbatim, the
/// header's 3 trailing bits `0b110`.
///
/// Refused, by name: a `view` that is not an `AECC_GRAPH_SECTION_VIEW`,
/// a `collector` that is not a label collector style, a style key that
/// is not a reference key (`0x0F..`), a non-finite setting, offset or
/// elevation, an unknown layer, and a class run that is not in the
/// reader's own byte form.
pub fn add_section_view_depth_label(
    doc: &mut CadDocument,
    view: Handle,
    collector: Handle,
    layer: Option<&str>,
    label: &SectionViewDepthLabel,
) -> Result<Handle, DxfError> {
    qualify(
        doc,
        view,
        collector,
        None,
        label.style_key,
        &label.doubles,
        &[label.offset_1, label.elevation_1, label.offset_2, label.elevation_2],
        &label.run,
        label.run_bits,
    )?;
    let refs = vec![
        soft_pointer(0),
        soft_pointer(0),
        soft_pointer(view.value()),
        hard_pointer(collector.value()),
        hard_pointer(view.value()),
        soft_pointer(0),
        hard_pointer(0),
    ];
    put(doc, true, refs, layer, |w| {
        let record = LabelGroupRecord {
            tag: 0b01_0010,
            tag_bits: None,
            guid: label.guid,
            word: 0x00FF_FFFF,
            bits: 0b110,
            form_byte: None,
            class_word: 0x1002_5F04,
            labels: vec![LabelGroupLabel {
                node: LabelNode {
                    keys: vec![
                        (super::super::depth_labels::OFFSET_2, crate::classes::aec::civil::KeyValue::Double(label.offset_2)),
                        (super::super::depth_labels::ELEVATION_1, crate::classes::aec::civil::KeyValue::Double(label.elevation_1)),
                        (super::super::depth_labels::ELEVATION_2, crate::classes::aec::civil::KeyValue::Double(label.elevation_2)),
                        (super::super::depth_labels::OFFSET_1, crate::classes::aec::civil::KeyValue::Double(label.offset_1)),
                    ],
                    head: (0, 1, 0xA000),
                    ids: vec![
                        super::super::depth_labels::OFFSET_1,
                        super::super::depth_labels::ELEVATION_1,
                        super::super::depth_labels::OFFSET_2,
                        super::super::depth_labels::ELEVATION_2,
                    ],
                    nested: Vec::new(),
                },
                overrides: label.overrides.clone(),
            }],
            settings: LabelGroupSettings {
                keys: vec![(label.style_key, crate::classes::aec::civil::KeyValue::None)],
                words: label.words,
                doubles: label.doubles,
                stagger: label.stagger,
            },
            residual: label.run.clone(),
            residual_bits: label.run_bits,
            close: false,
        };
        crate::classes::aec::civil::labels::write_record(w, &record);
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::classes::aec::civil::bits::Bits;
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::{DxfVersion, Vector2, Vector3};

    /// A drawing with one crate-built section view and one label
    /// collector style (the band styles' tree writes the collectors).
    fn drawing() -> (CadDocument, Handle, Handle) {
        let v = Vector2::new;
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let al = crate::classes::aec::civil::add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
        let g = crate::classes::aec::civil::add_sample_line_group(&mut doc, al, "SLG1", None).unwrap();
        let line = crate::classes::aec::civil::add_sample_line(&mut doc, g, "SL1", 50.0, 3.0, 33.0, None).unwrap();
        let p = |x: f64, y: f64| Vector3::new(x, y, 10.0);
        let surface = crate::classes::aec::civil::add_tin_surface(&mut doc, "S1", &[p(-10.0, -40.0), p(110.0, -40.0), p(110.0, 40.0)], None).unwrap();
        crate::classes::aec::civil::add_sections(&mut doc, g, surface).unwrap();
        let view = crate::classes::aec::civil::add_section_view(&mut doc, line, "SV1", Vector2::new(200.0, 0.0), None).unwrap();
        super::super::band_styles::ensure_band_styles(&mut doc).unwrap();
        let collector = doc
            .objects
            .iter()
            .find_map(|(h, o)| match o {
                crate::objects::ObjectType::Civil(a) if a.dxf_name == "AECC_LABEL_COLLECTOR_STYLE" => Some(*h),
                _ => None,
            })
            .expect("the drawing carries a label collector style");
        (doc, view, collector)
    }

    /// The corpus's offset elevation label form, as a typed label.
    fn corpus_offset() -> OffsetElevationLabel {
        OffsetElevationLabel {
            offset: -110.0,
            elevation: 630.0,
            overrides: Vec::new(),
            style_key: 0x0F00_B453,
            words: (77, 1),
            doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            guid: [0; 16],
            run: vec![0; 17],
            run_bits: 135,
        }
    }

    #[test]
    fn refused_inputs_are_named() {
        let (mut doc, view, collector) = drawing();
        let style = doc
            .objects
            .iter()
            .find_map(|(h, o)| match o {
                crate::objects::ObjectType::Civil(a)
                    if a.dxf_name.ends_with("_STYLE") && a.dxf_name != "AECC_LABEL_COLLECTOR_STYLE" =>
                {
                    Some(*h)
                }
                _ => None,
            })
            .expect("the drawing carries a civil style that is no label collector style");
        let label = corpus_offset();
        // A view that is not a section view.
        assert!(matches!(
            add_offset_elevation_label(&mut doc, collector, collector, style, None, &label),
            Err(DxfError::Parse(_))
        ));
        // A collector style that is not one.
        assert!(matches!(
            add_offset_elevation_label(&mut doc, view, style, style, None, &label),
            Err(DxfError::Parse(_))
        ));
        // A label style that is not a civil object.
        assert!(matches!(
            add_offset_elevation_label(&mut doc, view, collector, Handle::new(0xDEAD), None, &label),
            Err(DxfError::Parse(_))
        ));
        // A style key that is not a reference key.
        let bad_key = OffsetElevationLabel { style_key: 0x0101_5013, ..label.clone() };
        assert!(matches!(
            add_offset_elevation_label(&mut doc, view, collector, style, None, &bad_key),
            Err(DxfError::Parse(_))
        ));
        // A non-finite offset.
        let nan = OffsetElevationLabel { offset: f64::NAN, ..label.clone() };
        assert!(matches!(
            add_offset_elevation_label(&mut doc, view, collector, style, None, &nan),
            Err(DxfError::Parse(_))
        ));
        // A class run whose bytes are not the reader's form.
        let short = OffsetElevationLabel { run: vec![0; 5], ..label.clone() };
        assert!(matches!(
            add_offset_elevation_label(&mut doc, view, collector, style, None, &short),
            Err(DxfError::Parse(_))
        ));
        // An unknown layer.
        assert!(matches!(
            add_offset_elevation_label(&mut doc, view, collector, style, Some("NOPE"), &label),
            Err(DxfError::Parse(_))
        ));
        // The depth writer refuses the same by name.
        let depth = SectionViewDepthLabel {
            offset_1: 76.0,
            elevation_1: 622.0,
            offset_2: 130.0,
            elevation_2: 649.0,
            overrides: Vec::new(),
            style_key: 0x0F00_B454,
            words: (124, 1),
            doubles: [0.0, 0.0, 1.0 / 12.0, 1.0 / 6.0],
            stagger: 0,
            guid: [0; 16],
            run: vec![0; 17],
            run_bits: 135,
        };
        assert!(matches!(
            add_section_view_depth_label(&mut doc, Handle::new(0xDEAD), collector, None, &depth),
            Err(DxfError::Parse(_))
        ));
        assert!(matches!(
            add_section_view_depth_label(&mut doc, view, style, None, &depth),
            Err(DxfError::Parse(_))
        ));
        let padded = SectionViewDepthLabel { run: vec![0xFF, 0xFF], run_bits: 12, ..depth.clone() };
        assert!(matches!(
            add_section_view_depth_label(&mut doc, view, collector, None, &padded),
            Err(DxfError::Parse(_))
        ));
        // A written pair reads back through the readers with the typed
        // values it was written from (the read-back rule).
        let h = add_offset_elevation_label(&mut doc, view, collector, style, None, &label).unwrap();
        let back = match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.offset_elevation_label().unwrap(),
                _ => panic!("not an arch entity"),
            },
            _ => panic!("missing"),
        };
        assert_eq!(back, label);
        let h = add_section_view_depth_label(&mut doc, view, collector, None, &depth).unwrap();
        let back = match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => a.section_view_depth_label().unwrap(),
                _ => panic!("not an arch entity"),
            },
            _ => panic!("missing"),
        };
        assert_eq!(back, depth);
    }

    /// The class body bit range of an arch entity.
    fn entity_body(doc: &CadDocument, h: Handle) -> (Vec<u8>, usize, usize) {
        match doc.get_entity(h) {
            Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                crate::entities::ExtendedEntityData::Civil(a) => {
                    let reader = crate::classes::aec::decode::open_entity(a).unwrap();
                    let start = reader.position_in_bits().try_into().unwrap();
                    let len: usize = reader.main_remaining_bits().try_into().unwrap();
                    (a.raw_dwg_data.as_deref().unwrap().to_vec(), start, start + len)
                }
                _ => panic!("not an arch entity"),
            },
            _ => panic!("missing"),
        }
    }

    /// The class body bit ranges of `class`'s entities in `doc`, in
    /// entity order.
    fn class_bodies(doc: &CadDocument, class: &str) -> Vec<(Vec<u8>, usize, usize)> {
        let mut out = Vec::new();
        for e in doc.entities() {
            let crate::entities::EntityType::Extended(x) = e else { continue };
            let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
            if a.dxf_name != class {
                continue;
            }
            out.push(entity_body(doc, x.common.handle));
        }
        out
    }

    /// The corpus's records, rebuilt in their own drawing from their
    /// decoded typed values, come back bit for bit: the class body of
    /// every written record equals the source record's class body, the
    /// class run included. (The class body holds no handles, so the
    /// written records' references — the drawing's own view, collector
    /// style and label style — do not enter the compare.) Runs only
    /// with the corpus mounted (`ACADRUST_CIVIL_TUTORIALS_DIR`).
    #[test]
    fn the_corpus_labels_rebuild_bit_for_bit() {
        let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
        let corpus = std::path::Path::new(&dir);
        for (file, class, depth, count) in [
            ("Plan Production-Section Sheets-Create.dwg", "AECC_OFFSET_ELEVATION_LABEL", false, 12usize),
            ("Sections-Data-Band.dwg", "AECC_SECTION_VIEW_DEPTH_LABEL", true, 3),
        ] {
            let path = corpus.join(file);
            if !path.exists() {
                return;
            }
            let mut doc = DwgReader::from_file(&path).unwrap().read().unwrap();
            // The sources: the typed labels, the drawing's own view,
            // collector style and label style handles, the entity's
            // layer, and the records' bit ranges.
            let mut typed: Vec<(OffsetElevationLabel, Option<SectionViewDepthLabel>, Handle, Handle, Handle, String)> = Vec::new();
            for e in doc.entities() {
                let crate::entities::EntityType::Extended(x) = e else { continue };
                let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name != class {
                    continue;
                }
                let refs = a.typed_handles();
                let Some((_, _, _)) = a.label_group_record_at() else { panic!("reads as a label record") };
                let layer = x.common.layer.clone();
                let (view, collector) = (Handle::new(refs[2].0), Handle::new(refs[3].0));
                let style = if depth { Handle::new(0) } else { Handle::new(refs[7].0) };
                let off = (!depth).then(|| a.offset_elevation_label().unwrap());
                let dep = depth.then(|| a.section_view_depth_label().unwrap());
                typed.push((off.unwrap_or_else(corpus_offset), dep, view, collector, style, layer));
            }
            assert_eq!(typed.len(), count, "{file}: the corpus's label census");
            let source_bodies = class_bodies(&doc, class);
            assert_eq!(source_bodies.len(), count, "{file}: the sources' bodies");
            // Write one label per source over the drawing's own
            // references, on the source's layer.
            let mut handles = Vec::new();
            for (off, dep, view, collector, style, layer) in &typed {
                let h = if depth {
                    add_section_view_depth_label(&mut doc, *view, *collector, Some(layer), dep.as_ref().unwrap())
                } else {
                    add_offset_elevation_label(&mut doc, *view, *collector, *style, Some(layer), off)
                }
                .unwrap_or_else(|e| panic!("{file}: {e}"));
                handles.push(h);
            }
            // Save, re-read: the written records' class bodies equal
            // the sources' bit for bit.
            let out = std::env::temp_dir().join(format!("rt_svlabels_{}_{}.dwg", depth as u8, std::process::id()));
            DwgWriter::write_to_file(&out, &doc).unwrap();
            let back = DwgReader::from_file(&out).unwrap().read().unwrap();
            if let Err(e) = std::fs::remove_file(&out) {
                eprintln!("the round-trip scratch file stayed: {e}");
            }
            let mut bodies = class_bodies(&back, class);
            assert_eq!(bodies.len(), 2 * count, "{file}: every written record persists beside its source");
            bodies.drain(..count);
            for (n, ((raw, start, end), (got_raw, got_start, got_end))) in source_bodies.iter().zip(&bodies).enumerate() {
                let mut a = Bits::new(raw, *start, *end);
                let mut b = Bits::new(got_raw, *got_start, *got_end);
                assert_eq!(a.remaining(), b.remaining(), "{file}: bit length of rebuilt label {n}");
                let mut byte = 0;
                while a.remaining() >= 8 {
                    let (x, y) = (a.raw_short_byte(), b.raw_short_byte());
                    assert_eq!(x, y, "{file}: rebuilt label {n} differs at byte {byte}");
                    byte += 1;
                }
                let last = a.remaining();
                assert_eq!(a.bits_value(last), b.bits_value(last), "{file}: a rebuilt label's final bits");
            }
            // Every written record reads back through the reader with
            // the typed values it was written from (the read-back
            // rule).
            let mut read_back: Vec<Handle> = Vec::new();
            for e in back.entities() {
                let crate::entities::EntityType::Extended(x) = e else { continue };
                let crate::entities::ExtendedEntityData::Civil(a) = &x.data else { continue };
                if a.dxf_name == class {
                    read_back.push(x.common.handle);
                }
            }
            read_back.drain(..count);
            for (n, (off, dep, ..)) in typed.iter().enumerate() {
                let reads = match back.get_entity(read_back[n]) {
                    Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                        crate::entities::ExtendedEntityData::Civil(a) => {
                            if depth {
                                a.section_view_depth_label().map(|l| l == *dep.as_ref().unwrap())
                            } else {
                                a.offset_elevation_label().map(|l| l == *off)
                            }
                        }
                        _ => panic!("not an arch entity"),
                    },
                    _ => panic!("missing"),
                };
                assert_eq!(reads, Some(true), "{file}: written label {n} equals its typed source");
            }
        }
    }

    /// The O5 capture's two at-birth offset elevation labels (the
    /// application's offset-elevation-label command, two labels placed
    /// in one command on one section view) carry the create writer's
    /// exact form: the class, the eight reference slots (the view soft
    /// and hard, the collector style hard, the label style hard, the
    /// two zero slots and the null anchor pair) and a record that
    /// decodes to what the writer builds from the label's own typed
    /// fields — and the written form re-encodes bit for bit. #1305's
    /// create form is this command's at-birth form.
    #[test]
    fn the_added_offset_elevation_labels_match_the_create_writer() {
        let Some(dir) = std::env::var_os("MINOFFSET_CAP_DIR").map(std::path::PathBuf::from) else { return };
        let mut doc = DwgReader::from_file(dir.join("O5_offsetelev_1.dwg")).unwrap().read().unwrap();
        let added: Vec<(Handle, OffsetElevationLabel)> = doc
            .entities()
            .filter_map(|e| match e {
                crate::entities::EntityType::Extended(x) => match &x.data {
                    crate::entities::ExtendedEntityData::Civil(a) if a.dxf_name == "AECC_OFFSET_ELEVATION_LABEL" => {
                        Some((x.common.handle, a.offset_elevation_label().expect("the at-birth record decodes")))
                    }
                    _ => None,
                },
                _ => None,
            })
            .collect();
        assert_eq!(added.len(), 2, "the command added two labels");
        for (handle, label) in added {
            let refs = match doc.get_entity(handle) {
                Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                    crate::entities::ExtendedEntityData::Civil(a) => a.typed_handles(),
                    _ => panic!("not an arch entity"),
                },
                _ => panic!("missing"),
            };
            assert_eq!(refs.len(), 8, "the eight reference slots");
            assert_eq!((refs[5], refs[6]), ((0, 4), (0, 5)), "the null anchor pair at birth");
            // The writer's own form, written with the captured label's
            // typed fields and the captured record's references.
            let made = add_offset_elevation_label(
                &mut doc,
                Handle::new(refs[2].0),
                Handle::new(refs[3].0),
                Handle::new(refs[7].0),
                None,
                &label,
            )
            .unwrap();
            let arch = |doc: &CadDocument, h: Handle| match doc.get_entity(h) {
                Some(crate::entities::EntityType::Extended(x)) => match &x.data {
                    crate::entities::ExtendedEntityData::Civil(a) => a.clone(),
                    _ => panic!("not an arch entity"),
                },
                _ => panic!("missing"),
            };
            let (made_record, made_start, made_end) = arch(&doc, made).label_group_record_at().unwrap();
            let captured = arch(&doc, handle);
            let (cap_record, cap_start, cap_end) = captured.label_group_record_at().unwrap();
            assert_eq!(made_record, cap_record, "the written record equals the application's at-birth record");
            assert_eq!(arch(&doc, made).typed_handles(), captured.typed_handles(), "the references");
            assert!(super::super::label_group_edit::reencodes(
                &arch(&doc, made).raw_dwg_data.clone().unwrap_or_default(),
                &made_record,
                made_start,
                made_end
            ));
            assert!(super::super::label_group_edit::reencodes(
                &captured.raw_dwg_data.clone().unwrap_or_default(),
                &cap_record,
                cap_start,
                cap_end
            ));
        }
    }
}
