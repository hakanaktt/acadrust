//! The parcel segment table writer — `AECC_PARCEL_SEGMENT_TABLE`
//! (`AeccDbParcelSegmentTable`), the one segment-label family whose
//! written form the corpus attests. The readers:
//! [`crate::classes::civil::segment_labels`].
//!
//! The 2026-12-01 writer-feasibility census (the 163-file D013 tutorial
//! set, every one of the 672 segment-label records) settled the three
//! families' bodies — the class-stream bits after the shared head, schema
//! word and one-byte state word that #841 maps — as follows:
//!
//! * `AECC_PARCEL_SEGMENT_TABLE` (11 records): **constant**. The five
//!   `Labels-*` drawings (Labels-4b, -5a, -5b, -5c, -6a — distinct files,
//!   md5s `4a757a44`, `e90605f7`, `e7b36039`, `d9359c39`, `73dcf112`)
//!   each carry the same table pair, and both members' bodies are
//!   bit-identical across all five files: the style-bearing area table's
//!   2301-bit body ([`TABLE_BODY`]) and its style-less sibling's 2307-bit
//!   body ([`SIBLING_TABLE_BODY`]). Which body a record carries is
//!   decided by its mapped handle stream (a stored table style or not),
//!   so the writer can select it. Survey-5B's member-row table (state
//!   word 0x20, eight member references from slot 5) carries a different
//!   2425-bit body and stays unwritten: one instance, undecided what the
//!   body's per-member parts are.
//! * `AECC_PARCEL_SEGMENT_LABEL` (581 records): **per-record variable**.
//!   218 distinct bodies; within one drawing every record's body differs
//!   (Assembly-1b's 182 records carry 182 distinct 968-bit bodies), the
//!   three auto-label drawings (Assembly-1b/1c, Project Management-1)
//!   share the same 182 bodies, and the Survey-5B placed labels (35
//!   records, states 0x20-0x2f) share none of them. Labels of one and
//!   the same segment differ, so the body is not a function of the
//!   labeled entity's geometry either. The variable parts are per-label
//!   content no reader maps; a typed writer would have to invent them.
//! * `AECC_GENERAL_SEGMENT_LABEL` (80 records): **per-record variable**,
//!   40 distinct bodies; the Grading-6/7/8 pair repeats two constant
//!   bodies across the three drawings, but the survey drawings' 74
//!   records carry 38 distinct bodies, and the discriminator between the
//!   two Grading bodies (two records with the same mapped slots) is
//!   unmapped — a writer keyed on the mapped fields cannot select it.
//!
//! So the label families stay unwritten (the honest stop is a
//! create-capture runbook: draw one label through the application's UI,
//! save, and diff the written body against the corpus's — the
//! #838-pondnat bisection pattern); the table ships.

use super::support::*;
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType::{HardPointer, SoftPointer};
use crate::types::Handle;
use crate::CadDocument;

/// The style-bearing area table's recorded class body — the 2301 bits
/// after the shared head, schema word and state word, bit-identical in
/// the five `Labels-*` drawings' `AECC_PARCEL_SEGMENT_TABLE` records
/// that store a table style (slot 2). The tutorial tables' own payload;
/// beyond the mapped slots nothing in it is decoded, and a table over
/// other rows is not attested (see the [module](self) notes).
pub(super) const TABLE_BODY: &str = "101011101110111000000100010000100010000000111010101001000001101011000111010011100000010001001110101101010000101010010100000110101010010001010010110100000011000111101100010100101011100100011111100001011110101010010000111111000000000000000000000000000000000000000000000000111100000011111100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000101010100100110010001100010110101011001101001000000100100100000100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001111000000111111000000000000000000000000000000000000000000000000000000000000000000110001000101000001100101110100010001101001010011101010010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000011110000001111110000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000111100000011111100000000000000000000000000000000000000000000000011110000001111110000000000000000000000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000011010000101111010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000111100000011111100000000000000000000000000000000000000000000000000000000100000000000000000000000000000000000000000000000000000001010000010111101000000000000000000000000000000000000000000000000000000001000000000000000000000000000000000000000000000000000000000000000100000000000000000000000000000000000000000000000000000001111000000111111000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000011110000001111110100000010100001011111000000100";

/// The style-less pair table's recorded class body — the 2307 bits after
/// the head, in the five drawings' records whose slot 2 is null and
/// whose pair link sits in slot 4. See [`TABLE_BODY`].
pub(super) const SIBLING_TABLE_BODY: &str = "101011101110111000000100010000100010000000111010101001000001101011000111010011100000010001001110101101010000101010010100000110101001000101000100010100110100000011000111101100010100101011100100011111100001011110101010010000111111000000000000000000000000000000000000000000000000111100000011111100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000100001010000001111111010001101011111101001001010000100100100000100000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000001111000000111111000000000000000000000000000000000000000000000000000000000000000000110001000101000001100101110100010001101001010011101010010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000011110000001111110000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000111100000011111100000000000000000000000000000000000000000000000011110000001111110000000000000000000000000000000000000000000000000000000010000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000111100000011111100000000000000000000000000000000000000000000000000000000100000000000000000000000000000000000000000000000000000001010000010111101000000000000000000000000000000000000000000000000000000001000000000000000000000000000000000000000000000000000000000000000100000000000000000000000000000000000000000000000000000001111000000111111000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000000011110000001111110100000010100001011111000000100";

/// The state word every written table carries (the recorded form; the
/// Survey-5B member-row table's 0x20 stays unwritten).
const STATE: i16 = 0x27;

/// Adds a parcel segment table record paired with `sibling` (a
/// `AECC_PARCEL_SEGMENT_TABLE` the caller wrote first), optionally
/// carrying the table style `table_style`. The record opens with the
/// parcel segments' head and schema word and the state word 0x27, then
/// carries the recorded body ([`TABLE_BODY`] with a style,
/// [`SIBLING_TABLE_BODY`] without — the shapes the corpus attests, see
/// the [module](self) notes); the handle stream stores the record itself
/// (slot 1, a hard pointer), the style in slot 2 and the sibling in
/// slot 3, or — with no style — the sibling in slot 4, as the recorded
/// forms do. A null `sibling` is refused: every attested pair table
/// names its sibling.
///
/// The recorded pairs are mutual — the lower table (the style-bearing
/// one) names the handle the pair call will allocate. To write that
/// forward reference, pass `Handle::new(doc.header.handle_seed + 1)`
/// after allocating the style: the pair call then lands its record on
/// exactly that handle. No graphic-image section is emitted (the
/// recorded previews embed the captured tables' drawn rows and position;
/// the application regenerates the metafile on its own save). Returns
/// the record's handle.
pub fn add_segment_table(doc: &mut CadDocument, table_style: Option<Handle>, sibling: Handle, layer: Option<&str>) -> Result<Handle, DxfError> {
    if sibling.value() == 0 {
        return Err(invalid("a parcel segment table names the table it pairs with"));
    }
    let layer = layer.unwrap_or("0");
    let layer_handle = doc.layers.get(layer).map(|l| l.handle).ok_or_else(|| invalid("layer does not exist"))?;
    let common = EntityCommon {
        handle: doc.allocate_handle(),
        owner_handle: doc.header.model_space_block_handle,
        layer: layer.into(),
        layer_handle: Some(layer_handle),
        ..EntityCommon::default()
    };
    let own = common.handle.value();
    let refs = match table_style {
        Some(style) => vec![
            soft_pointer(0),
            hard_pointer(own),
            hard_pointer(style.value()),
            hard_pointer(sibling.value()),
            hard_pointer(0),
        ],
        None => vec![
            soft_pointer(0),
            hard_pointer(own),
            hard_pointer(0),
            hard_pointer(0),
            hard_pointer(sibling.value()),
        ],
    };
    put_entity(
        doc,
        "AECC_PARCEL_SEGMENT_TABLE",
        common,
        |w| {
            for v in [80, 0, 80, 80, 0, 0x1002_5F04] {
                w.write_bit_long(v);
            }
            w.write_bit_short(STATE);
            bits(w, if table_style.is_some() { TABLE_BODY } else { SIBLING_TABLE_BODY });
        },
        Body {
            refs,
            strings: vec!["AeccImpParcelSegmentTable".to_string(), String::new(), String::new()],
        },
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::io::dwg::{DwgReader, DwgWriter};
    use crate::types::DxfVersion;

    /// The written record's class stream, as bits.
    fn class_stream(doc: &CadDocument, handle: Handle) -> String {
        let EntityType::Extended(x) = doc.get_entity(handle).unwrap() else {
            panic!("no entity at {handle:?}")
        };
        let ExtendedEntityData::Arch(a) = &x.data else { panic!("not an arch entity") };
        let reader = crate::classes::arch::decode::open_entity(a).unwrap();
        let raw = a.raw_dwg_data.as_deref().unwrap();
        let start = usize::try_from(reader.position_in_bits()).unwrap();
        let end = start + usize::try_from(reader.main_remaining_bits()).unwrap();
        (start..end).map(|i| if raw[i / 8] >> (7 - i % 8) & 1 == 1 { '1' } else { '0' }).collect()
    }

    /// The recorded opening: the head words, the schema word and the
    /// state word, in the recorded form codes.
    fn recorded_head() -> String {
        let schema = 0x1002_5F04u32
            .to_le_bytes()
            .iter()
            .map(|b| format!("{b:08b}"))
            .collect::<String>();
        ["01", "01010000", "10", "01", "01010000", "01", "01010000", "10", "00", &schema, "01", "00100111"].concat()
    }

    /// The pair the corpus records (Labels-4b: 0x5658 → 0x565B): the
    /// style-bearing area table written first, its sibling link naming
    /// the handle the next call will write (the forward reference the
    /// recorded pairs' lower table stores), then the style-less pair
    /// table pointing back at it. Returns the style, the area table and
    /// the pair table.
    fn pair(doc: &mut CadDocument) -> (Handle, Handle, Handle) {
        let style = doc.allocate_handle();
        // the pair table's handle is the one after the area table's own:
        // the area call consumes handle_seed, the pair call lands on
        // handle_seed + 1, which the area's sibling link names ahead of
        // the write.
        let forward = Handle::new(doc.header.handle_seed + 1);
        let area = add_segment_table(doc, Some(style), forward, None).unwrap();
        let pair_table = add_segment_table(doc, None, area, None).unwrap();
        (style, area, pair_table)
    }

    #[test]
    fn the_written_tables_carry_the_recorded_bodies() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let (style, area, pair_table) = pair(&mut doc);
        assert_eq!(class_stream(&doc, area), format!("{}{TABLE_BODY}", recorded_head()));
        assert_eq!(class_stream(&doc, pair_table), format!("{}{SIBLING_TABLE_BODY}", recorded_head()));
        let typed = |doc: &CadDocument, handle: Handle| {
            let EntityType::Extended(x) = doc.get_entity(handle).unwrap() else { panic!() };
            let ExtendedEntityData::Arch(a) = &x.data else { panic!() };
            a.segment_table().unwrap()
        };
        assert_eq!(typed(&doc, area).table_style, Some(style.value()));
        // both links real, as the recorded pairs' are
        assert_eq!(typed(&doc, area).sibling, Some(pair_table.value()));
        assert_eq!(typed(&doc, area).state, 0x27);
        assert!(typed(&doc, area).members.is_empty());
        assert_eq!(typed(&doc, pair_table).table_style, None);
        assert_eq!(typed(&doc, pair_table).state, 0x27);
        assert_eq!(typed(&doc, pair_table).sibling, Some(area.value()));
    }

    #[test]
    fn the_written_tables_survive_a_file_round_trip() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let (style, area, pair_table) = pair(&mut doc);
        let path = std::env::temp_dir().join(format!("civil-segment-table-{}.dwg", std::process::id()));
        DwgWriter::write_to_file(&path, &doc).unwrap();
        let back = DwgReader::from_file(&path).unwrap().read().unwrap();
        let _ = std::fs::remove_file(&path);
        assert_eq!(class_stream(&back, area), format!("{}{TABLE_BODY}", recorded_head()));
        assert_eq!(class_stream(&back, pair_table), format!("{}{SIBLING_TABLE_BODY}", recorded_head()));
        let read = |handle: Handle| {
            let EntityType::Extended(x) = back.get_entity(handle).unwrap() else { panic!() };
            let ExtendedEntityData::Arch(a) = &x.data else { panic!() };
            a.segment_table().unwrap()
        };
        assert_eq!(read(area).table_style, Some(style.value()));
        assert_eq!(read(area).sibling, Some(pair_table.value()));
        assert_eq!(read(area).state, 0x27);
        assert_eq!(read(pair_table).table_style, None);
        assert_eq!(read(pair_table).sibling, Some(area.value()));
    }

    #[test]
    fn a_table_without_a_pair_is_refused() {
        let mut doc = CadDocument::new();
        doc.version = DxfVersion::AC1032;
        let style = doc.allocate_handle();
        let orphan = doc.allocate_handle();
        assert!(add_segment_table(&mut doc, None, Handle::new(0), None).is_err());
        assert!(add_segment_table(&mut doc, Some(style), Handle::new(0), None).is_err());
        assert!(add_segment_table(&mut doc, None, orphan, Some("no-such-layer")).is_err());
    }
}
