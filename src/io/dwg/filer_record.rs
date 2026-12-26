//! Typed fields of a DWG class record whose layout the codec does not model.
//!
//! An application class (an object enabler's `dwgOutFields`) writes its body
//! through the DWG filer: bit-coded numbers into the main stream, strings into
//! the R2007+ string stream and object references into the handle stream.
//! [`decode_record`] splits such a body into those typed values;
//! [`encode_record`] writes a record back from them. The common object/entity
//! data that precedes the body is carried over unchanged from the source
//! record.
//!
//! The main stream does not say which filer call wrote a value, so its values
//! are read in the cheapest canonical tokenization (bit-coded long, bit-coded
//! double, bit), after any leading fields a class layout names. Every value is
//! one the canonical encoder writes back to the same bits, and a decode is only
//! returned when encoding it reproduces the source record byte for byte.

use crate::io::dwg::dwg_stream_readers::object_reader::DwgObjectReader;
use crate::io::dwg::dwg_stream_writers::merged_writer::DwgMergedWriter;
use crate::io::dwg::dwg_version::DwgVersion;
use crate::types::DxfVersion;

/// One value the class wrote to the main stream.
#[derive(Debug, Clone, Copy, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum FilerValue {
    Bit(bool),
    Long(i32),
    Double(f64),
}

/// A main-stream value, named when the class layout names it.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FilerField {
    /// Field name from the class layout; empty when the layout does not name it.
    pub name: String,
    pub value: FilerValue,
}

/// An object reference from the handle stream, with the reference code it was
/// stored with (2–5 absolute; 6, 8, 0xA, 0xC relative to the record's handle).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FilerReference {
    pub code: u8,
    pub handle: u64,
}

/// The class body of one record.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct FilerRecord {
    pub fields: Vec<FilerField>,
    pub texts: Vec<String>,
    pub references: Vec<FilerReference>,
    /// String-stream bits after the last whole string.
    pub text_tail: Vec<bool>,
    /// Handle-stream bits after the last whole reference (byte padding).
    pub handle_tail: Vec<bool>,
}

impl FilerRecord {
    /// The value of the field the class layout names `name`.
    pub fn field(&self, name: &str) -> Option<FilerValue> {
        self.fields.iter().find(|f| f.name == name).map(|f| f.value)
    }
}

/// Leading main-stream fields (bit-coded longs) of the classes whose layout is
/// known. The rest of the body follows as unnamed values.
fn layout(dxf_name: &str) -> &'static [&'static str] {
    const VEHICLE_TRACKING_ARCHIVE: &[&str] = &[
        "archive_version",
        "",
        "product_version",
        "",
        "sequence",
    ];
    const JUNCTION: &[&str] = &[
        "class_version",
        "archive_version",
        "",
        "product_version",
        "",
        "sequence",
    ];
    const SETTINGS: &[&str] = &["archive_version", "product_version"];
    // AcDbIndex: the time the index was last updated (Julian day, milliseconds).
    const SPATIAL_INDEX: &[&str] = &["updated_julian_day", "updated_milliseconds"];
    const VERSION: &[&str] = &["version"];
    // The bytes of the stream follow the count.
    const BYTE_STREAM: &[&str] = &["class_version", "byte_count"];
    match dxf_name {
        "VehicleTrackingPath" | "VehicleTrackingParkingRow" => VEHICLE_TRACKING_ARCHIVE,
        "VehicleTrackingJunction" => JUNCTION,
        "VehicleTrackingSettings" => SETTINGS,
        "SPATIAL_INDEX" => SPATIAL_INDEX,
        "ACDBIDWSTREAM" => BYTE_STREAM,
        "ACDBIDWVERSION" => VERSION,
        name if name.starts_with("DM") || name == "MAPRESOURCEMANAGEROBJECT" => VERSION,
        _ => &[],
    }
}

/// MSB-first bit cursor over a record.
struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
    end: usize,
}

impl<'a> Bits<'a> {
    fn new(data: &'a [u8], pos: usize, end: usize) -> Self {
        Self { data, pos, end }
    }
    fn left(&self) -> usize {
        self.end.saturating_sub(self.pos)
    }
    fn bit_at(&self, i: usize) -> bool {
        self.data[i / 8] & (0x80 >> (i % 8)) != 0
    }
    fn bit(&mut self) -> Option<bool> {
        (self.pos < self.end).then(|| {
            self.pos += 1;
            self.bit_at(self.pos - 1)
        })
    }
    fn bits(&mut self, n: usize) -> Option<u64> {
        (self.left() >= n).then(|| {
            let mut v = 0u64;
            for _ in 0..n {
                v = (v << 1) | u64::from(self.bit_at(self.pos));
                self.pos += 1;
            }
            v
        })
    }
    /// `n` raw bytes, least significant first.
    fn le(&mut self, n: usize) -> Option<u64> {
        let mut v = 0u64;
        for i in 0..n {
            v |= self.bits(8)? << (8 * i);
        }
        Some(v)
    }
    fn short(&mut self) -> Option<i16> {
        match self.bits(2)? {
            0 => Some(self.le(2)? as u16 as i16),
            1 => Some(self.bits(8)? as i16),
            2 => Some(0),
            _ => Some(256),
        }
    }
    fn long(&mut self) -> Option<i32> {
        match self.bits(2)? {
            0 => Some(self.le(4)? as u32 as i32),
            1 => Some(self.bits(8)? as i32),
            2 => Some(0),
            _ => None,
        }
    }
    fn rest(&mut self) -> Vec<bool> {
        let mut out = Vec::with_capacity(self.left());
        while let Some(b) = self.bit() {
            out.push(b);
        }
        out
    }
}

/// Token kinds of the main-stream tokenization, in tie-break order. The
/// token of each kind as [`token`] reads it is what the tests check
/// `Search::tokens_at` against.
#[cfg(test)]
const TOKENS: [u8; 6] = [0, 1, 2, 3, 4, 5];

/// Bits, value, cost and kind of a token read bit by bit, the reference the
/// tests hold the search to. 0: BL 0 / 1: BL 1..255 / 2: BD 1.0 / 3: BL other /
/// 4: BD other / 5: bit.
#[cfg(test)]
fn token(bits: &Bits<'_>, pos: usize, kind: u8) -> Option<(usize, FilerValue, f32)> {
    let mut c = Bits::new(bits.data, pos, bits.end);
    match kind {
        0 => (c.bits(2)? == 2).then_some((2, FilerValue::Long(0), 0.3)),
        1 => {
            if c.bits(2)? != 1 {
                return None;
            }
            // `01` with a zero byte is not how the encoder writes 0.
            let v = c.bits(8)? as i32;
            (v != 0).then_some((10, FilerValue::Long(v), 0.3))
        }
        2 => (c.bits(2)? == 1).then_some((2, FilerValue::Double(1.0), 1.0)),
        3 => {
            if c.bits(2)? != 0 {
                return None;
            }
            let v = c.le(4)? as u32 as i32;
            if (0..256).contains(&v) {
                return None;
            }
            let cost = if v.unsigned_abs() < 50_000_000 { 0.4 } else { 30.0 };
            Some((34, FilerValue::Long(v), cost))
        }
        4 => {
            if c.bits(2)? != 0 {
                return None;
            }
            let raw = c.le(8)?;
            let v = f64::from_bits(raw);
            // The encoder writes 0.0, -0.0 and 1.0 in their short forms.
            if v == 0.0 || v == 1.0 {
                return None;
            }
            let a = v.abs();
            let cost = if !v.is_finite() {
                50.0
            } else if a == f64::MAX || (1e-7..1e8).contains(&a) {
                0.6
            } else {
                40.0
            };
            Some((66, FilerValue::Double(v), cost))
        }
        _ => Some((1, FilerValue::Bit(c.bit()?), 3.0)),
    }
}

/// Bits each token kind covers.
const LEN: [usize; 6] = [2, 10, 2, 34, 66, 1];

/// How a stream position was reached, as the four bits kept for it. A
/// token's length names its kind, save that kinds 0 and 2 share two bits, so
/// each kind has a code; [`KIND`] and [`SIZE`] read one back.
const CODE: [u8; 6] = [1, 3, 2, 4, 5, 0];
const KIND: [u8; 6] = [5, 0, 2, 1, 3, 4];
const SIZE: [usize; 6] = [1, 2, 2, 10, 34, 66];

/// Stream positions whose path cost the search keeps. A position is reached
/// only by a token starting in the 66 bits before it, and once the search
/// stands on it its cost is read and its slot freed, so a ring of 128
/// positions never holds two at once.
const RING: usize = 128;

/// The search for the cheapest tokenization, advancing one stream bit at a
/// time.
struct Search<'a> {
    data: &'a [u8],
    /// The stream's first bit, as a bit offset into `data`.
    origin: usize,
    /// Stream bits.
    len: usize,
    /// The cheapest path to each stream position, at `position % RING`.
    cost: [f32; RING],
    /// For each stream position past the first, the [`CODE`] of the token
    /// that ends there: four bits, low for an even position.
    back: Vec<u8>,
}

impl<'a> Search<'a> {
    fn new(data: &'a [u8], origin: usize, len: usize) -> Self {
        let mut cost = [f32::INFINITY; RING];
        cost[0] = 0.0;
        Self { data, origin, len, cost, back: vec![0; len / 2 + 1] }
    }

    /// Stream bits `pos..pos + 64`, zero past the end of `data`.
    #[inline]
    fn word(&self, pos: usize) -> u64 {
        let bit = self.origin + pos;
        let (byte, off) = (bit / 8, bit % 8);
        // The window starts `off` bits into a byte, so it ends in the ninth
        // byte after: nine bytes, then take the 64 the window covers.
        let ninth = |byte: usize| u128::from(self.data.get(byte).copied().unwrap_or(0));
        let wide = if byte + 9 <= self.data.len() {
            let low = u64::from_be_bytes(self.data[byte..byte + 8].try_into().expect("eight bytes"));
            u128::from(low) << 8 | ninth(byte + 8)
        } else {
            let mut wide = 0u128;
            for at in byte..byte + 9 {
                wide = wide << 8 | ninth(at);
            }
            wide
        };
        (wide >> (8 - off)) as u64
    }

    /// The tokens at stream bit `pos`, as `(kind, cost)` in the tie-break
    /// order of the tokenization (kind 0, the cheapest long, to kind 5, the
    /// bit): three at the most, the bit always last, and `None` after them.
    #[inline]
    fn tokens_at(&self, pos: usize) -> [Option<(u8, f32)>; 3] {
        // The bit needs one stream bit; each other token its whole length.
        let left = self.len - pos;
        let mut tokens = [None, None, Some((5, 3.0))];
        if left < LEN[0] {
            return tokens;
        }
        let word = self.word(pos);
        let mut next = 0;
        match word >> 62 {
            // `10`: bit-coded long 0.
            2 => tokens[0] = Some((0, 0.3)),
            // `01`: a one-byte long (not when its byte is zero), then
            // bit-coded double 1.0.
            1 => {
                if left >= LEN[1] && (word >> 54) as u8 != 0 {
                    tokens[0] = Some((1, 0.3));
                    next = 1;
                }
                tokens[next] = Some((2, 1.0));
            }
            // `00`: a bit-coded long other than 0..255, then a bit-coded
            // double other than 0 and 1; both store their bytes least
            // significant first.
            0 => {
                if left >= LEN[3] {
                    let value = ((word >> 30) as u32).swap_bytes() as i32;
                    if !(0..256).contains(&value) {
                        let cost = if value.unsigned_abs() < 50_000_000 { 0.4 } else { 30.0 };
                        tokens[next] = Some((3, cost));
                        next += 1;
                    }
                }
                if left >= LEN[4] {
                    let bits = word << 2 | self.word(pos + 64) >> 62;
                    let value = f64::from_bits(bits.swap_bytes());
                    // -0.0 compares equal to 0.0; -1.0 is a double of its own.
                    if value != 0.0 && value != 1.0 {
                        let magnitude = value.abs();
                        let cost = if !value.is_finite() {
                            50.0
                        } else if magnitude == f64::MAX || (1e-7..1e8).contains(&magnitude) {
                            0.6
                        } else {
                            40.0
                        };
                        tokens[next] = Some((4, cost));
                    }
                }
            }
            // `11`: the bit alone.
            _ => {}
        }
        tokens
    }

    /// The value of token `kind` at stream bit `pos`, where [`Self::tokens_at`]
    /// lists it.
    #[inline]
    fn value_at(&self, pos: usize, kind: u8) -> FilerValue {
        let word = self.word(pos);
        match kind {
            0 => FilerValue::Long(0),
            1 => FilerValue::Long((word >> 54) as u8 as i32),
            2 => FilerValue::Double(1.0),
            3 => FilerValue::Long(((word >> 30) as u32).swap_bytes() as i32),
            4 => FilerValue::Double(f64::from_bits((word << 2 | self.word(pos + 64) >> 62).swap_bytes())),
            _ => FilerValue::Bit(word >> 63 == 1),
        }
    }

    /// The four bits kept for stream position `at`. Position 0 keeps none.
    #[inline]
    fn code(&self, at: usize) -> u8 {
        let pair = self.back[at >> 1];
        if at & 1 == 0 { pair & 0x0F } else { pair >> 4 }
    }

    /// Record that token `code` reaches `at` along a path costing `next`:
    /// the cheapest such path so far, or none. The updates read as few
    /// branches as may be, as which path is cheaper does not predict.
    #[inline]
    fn reach(&mut self, at: usize, code: u8, next: f32) {
        let slot = at & (RING - 1);
        let now = self.cost[slot];
        let kept = self.back[at >> 1];
        // The low four bits for an even position, the high for an odd one.
        let shift = (at & 1) as u32 * 4;
        let improved = next < now;
        self.cost[slot] = if improved { next } else { now };
        self.back[at >> 1] = if improved { kept & !(0x0F << shift) | (code << shift) } else { kept };
    }

    /// Take every token in turn where it is canonical, keeping the cheapest
    /// path to each position reached, and for each the token that ends it.
    fn advance(&mut self) {
        for pos in 0..self.len {
            let slot = pos & (RING - 1);
            let base = self.cost[slot];
            if !base.is_finite() {
                continue;
            }
            // The cost is read once: free the slot, so no later position finds
            // this cost when the ring wraps and keeps it over its own path.
            self.cost[slot] = f32::INFINITY;
            for (kind, cost) in self.tokens_at(pos).into_iter().flatten() {
                self.reach(pos + LEN[kind as usize], CODE[kind as usize], base + cost);
            }
        }
    }
}

/// Cheapest canonical tokenization of `bits.pos..bits.end`.
///
/// The tokenization is the cheapest path over the stream bits, each token a
/// step of its own cost. The search walks the stream once; a
/// position is reached only from the 66 bits before it, so its cost lives in a
/// ring of the last [`RING`] positions and not in a table over the whole
/// stream, and the token that ends it in four bits. A multi-megabyte stream
/// then costs half a byte per bit, where two full entries per bit made
/// reading a large record's fields take half a minute in the application.
fn tokenize(bits: &Bits<'_>) -> Vec<FilerValue> {
    let mut search = Search::new(bits.data, bits.pos, bits.left());
    search.advance();
    let mut out = Vec::new();
    let mut at = search.len;
    while at > 0 {
        let code = search.code(at);
        let size = SIZE[code as usize];
        out.push(search.value_at(at - size, KIND[code as usize]));
        at -= size;
    }
    out.reverse();
    out
}

/// Where the class body sits in a record.
struct Layout {
    version: DwgVersion,
    dxf_version: DxfVersion,
    body_start: usize,
    main_end: usize,
    text_bits: usize,
    handle_start: usize,
    handle_body_start: usize,
    own_handle: u64,
}

fn locate(raw: &[u8], handle_bits: i64, version: DxfVersion, is_entity: bool) -> Option<Layout> {
    let dwg = DwgVersion::from_dxf_version(version).ok()?;
    // ponytail: R2010+ only. R2007 and older embed the main-data size in the
    // common prefix; support them when such a file needs it.
    if !dwg.r2010_plus() {
        return None;
    }
    let objects = DwgObjectReader::new(Vec::new(), version, Default::default()).ok()?;
    let (type_code, mut reader) = objects.read_raw_record(raw, handle_bits).ok()?;
    let handle_bits_before = reader.handle_remaining_bits();
    let own_handle = if is_entity {
        objects.read_common_entity_data(&mut reader, type_code).common.handle
    } else {
        objects
            .read_common_non_entity_data(&mut reader, type_code)
            .common
            .handle
    };
    reader.check_error().ok()?;
    let body_start = reader.position_in_bits() as usize;
    let main_end = body_start + reader.main_remaining_bits().max(0) as usize;
    let handle_start = reader.handle_start().max(0) as usize;
    let common_handle_bits = (handle_bits_before - reader.handle_remaining_bits()).max(0) as usize;
    Some(Layout {
        version: dwg,
        dxf_version: version,
        body_start,
        main_end,
        text_bits: reader.text_remaining_bits().max(0) as usize,
        handle_start,
        handle_body_start: handle_start + common_handle_bits,
        own_handle,
    })
}

/// Decode the class body of `raw` (an R2010+ record as read: merged data
/// without size, handle-bit count and CRC). `None` when the record is not
/// R2010+, its common data does not decode, or the decoded body does not
/// encode back to the same bytes.
pub fn decode_record(
    dxf_name: &str,
    raw: &[u8],
    handle_bits: i64,
    version: DxfVersion,
    is_entity: bool,
) -> Option<FilerRecord> {
    decode_checked(dxf_name, raw, handle_bits, version, is_entity).ok()
}

/// [`decode_record`], saying why a record does not decode.
pub fn decode_checked(
    dxf_name: &str,
    raw: &[u8],
    handle_bits: i64,
    version: DxfVersion,
    is_entity: bool,
) -> Result<FilerRecord, &'static str> {
    let at = locate(raw, handle_bits, version, is_entity).ok_or("common data")?;
    let mut main = Bits::new(raw, at.body_start, at.main_end);
    let mut fields = Vec::new();
    for name in layout(dxf_name) {
        fields.push(FilerField {
            name: (*name).to_string(),
            value: FilerValue::Long(main.long().ok_or("layout field")?),
        });
    }
    fields.extend(tokenize(&main).into_iter().map(|value| FilerField {
        name: String::new(),
        value,
    }));

    let mut text = Bits::new(raw, at.main_end, at.main_end + at.text_bits);
    let mut texts = Vec::new();
    loop {
        let mark = text.pos;
        let Some(count) = text.short().filter(|c| *c >= 0) else {
            text.pos = mark;
            break;
        };
        let units: Option<Vec<u16>> = (0..count).map(|_| text.le(2).map(|u| u as u16)).collect();
        match units.and_then(|u| String::from_utf16(&u).ok()) {
            Some(s) => texts.push(s),
            None => {
                text.pos = mark;
                break;
            }
        }
    }
    let text_tail = text.rest();

    let mut handles = Bits::new(raw, at.handle_body_start, raw.len() * 8);
    let mut references = Vec::new();
    while handles.left() >= 8 {
        let mark = handles.pos;
        let header = handles.bits(8).unwrap_or(0) as u8;
        let (code, count) = (header >> 4, usize::from(header & 0x0F));
        let Some(value) = handles.bits(8 * count) else {
            handles.pos = mark;
            break;
        };
        let handle = match code {
            6 => at.own_handle.wrapping_add(1),
            8 => at.own_handle.wrapping_sub(1),
            0xA => at.own_handle.wrapping_add(value),
            0xC => at.own_handle.wrapping_sub(value),
            _ => value,
        };
        references.push(FilerReference { code, handle });
    }
    let handle_tail = handles.rest();

    let record = FilerRecord {
        fields,
        texts,
        references,
        text_tail,
        handle_tail,
    };
    let (bytes, bits) = encode_with(&record, raw, &at).ok_or("encode")?;
    if bits != handle_bits {
        return Err("handle bit count differs");
    }
    if bytes.len() != raw.len() {
        return Err("record length differs");
    }
    if bytes != raw {
        return Err("record bytes differ");
    }
    Ok(record)
}

/// Write `record` as the class body of `raw` (the source record it was decoded
/// from, which supplies the common data). Returns the merged data and its
/// handle-stream bit count, the pair a record's raw storage holds.
pub fn encode_record(
    record: &FilerRecord,
    raw: &[u8],
    handle_bits: i64,
    version: DxfVersion,
    is_entity: bool,
) -> Option<(Vec<u8>, i64)> {
    let at = locate(raw, handle_bits, version, is_entity)?;
    encode_with(record, raw, &at)
}

fn encode_with(record: &FilerRecord, raw: &[u8], at: &Layout) -> Option<(Vec<u8>, i64)> {
    let mut w = DwgMergedWriter::new(at.version, at.dxf_version);
    let source = Bits::new(raw, 0, raw.len() * 8);
    for i in 0..at.body_start {
        w.write_bit(source.bit_at(i));
    }
    for field in &record.fields {
        match field.value {
            FilerValue::Bit(v) => w.write_bit(v),
            FilerValue::Long(v) => w.write_bit_long(v),
            FilerValue::Double(v) => w.write_bit_double(v),
        }
    }
    for text in &record.texts {
        w.write_variable_text(text);
    }
    for &bit in &record.text_tail {
        w.write_text_bit(bit);
    }
    // The handle stream runs bit-exact from its start to the end of the
    // record; `merge` would byte-align it on its own, so append it here.
    let mut handles: Vec<bool> = (at.handle_start..at.handle_body_start)
        .map(|i| source.bit_at(i))
        .collect();
    let mut byte = |b: u8| handles.extend((0..8).rev().map(|i| b >> i & 1 != 0));
    for reference in &record.references {
        let own = at.own_handle;
        let (code, value) = match reference.code {
            6 if reference.handle == own.wrapping_add(1) => (6, None),
            8 if reference.handle == own.wrapping_sub(1) => (8, None),
            6 | 8 | 0xA | 0xC if reference.handle >= own => (0xA, Some(reference.handle - own)),
            6 | 8 | 0xA | 0xC => (0xC, Some(own - reference.handle)),
            code => (code, Some(reference.handle)),
        };
        let count = value.map_or(0, |v| (64 - v.leading_zeros()).div_ceil(8) as usize);
        byte((code << 4) | count as u8);
        for i in (0..count).rev() {
            byte((value.unwrap_or(0) >> (8 * i)) as u8);
        }
    }
    handles.extend_from_slice(&record.handle_tail);
    let merged = w.merge();
    let start = usize::try_from(w.handle_start_bits()).ok()?;
    let total = start + handles.len();
    let mut data = vec![0u8; total.div_ceil(8)];
    let head = start.div_ceil(8).min(merged.len());
    data[..head].copy_from_slice(&merged[..head]);
    for i in start..data.len() * 8 {
        let bit = handles.get(i - start).copied().unwrap_or(false);
        let mask = 0x80 >> (i % 8);
        if bit {
            data[i / 8] |= mask;
        } else {
            data[i / 8] &= !mask;
        }
    }
    let handle_bits = (data.len() * 8 - start) as i64;
    Some((data, handle_bits))
}

/// Decode and re-encode the record a value was read from.
macro_rules! record_access {
    ($ty:ty, $is_entity:expr, $name:ident, $raw:ident, $bits:ident, $version:ident) => {
        impl $ty {
            /// The class body's typed fields, decoded from the DWG record this
            /// was read from. `None` without a decodable R2010+ record.
            pub fn filer_record(&self) -> Option<FilerRecord> {
                decode_record(
                    &self.$name,
                    self.$raw.as_deref()?,
                    self.$bits,
                    self.$version?,
                    $is_entity,
                )
            }

            /// Write `record` as the class body of the DWG record this is saved
            /// from. `false` (nothing changed) without a decodable record.
            pub fn set_filer_record(&mut self, record: &FilerRecord) -> bool {
                let (Some(raw), Some(version)) = (self.$raw.as_deref(), self.$version) else {
                    return false;
                };
                let Some((data, bits)) =
                    encode_record(record, raw, self.$bits, version, $is_entity)
                else {
                    return false;
                };
                self.$raw = Some(data);
                self.$bits = bits;
                true
            }
        }
    };
}

record_access!(
    crate::entities::UnknownEntity,
    true,
    dxf_name,
    raw_dwg_data,
    dwg_handle_bits,
    dwg_source_version
);
record_access!(
    crate::classes::ToolsetEntity,
    true,
    dxf_name,
    raw_dwg_data,
    dwg_handle_bits,
    dwg_source_version
);
record_access!(
    crate::classes::ToolsetObject,
    false,
    dxf_name,
    raw_dwg_data,
    raw_dwg_handle_bits,
    raw_dwg_version
);

impl crate::objects::ObjectType {
    /// The class body's typed fields for an object the codec keeps as a raw
    /// DWG record (an unknown class or a toolset object).
    pub fn filer_record(&self) -> Option<FilerRecord> {
        match self {
            Self::Unknown {
                type_name,
                raw_dwg_data,
                raw_dwg_handle_bits,
                raw_dwg_version,
                ..
            } => decode_record(
                type_name,
                raw_dwg_data.as_deref()?,
                *raw_dwg_handle_bits,
                (*raw_dwg_version)?,
                false,
            ),
            other => other.toolset_record()?.1.filer_record(),
        }
    }

    /// Write `record` as the class body of the object's raw DWG record.
    pub fn set_filer_record(&mut self, record: &FilerRecord) -> bool {
        match self {
            Self::Unknown {
                raw_dwg_data,
                raw_dwg_handle_bits,
                raw_dwg_version,
                ..
            } => {
                let (Some(raw), Some(version)) = (raw_dwg_data.as_deref(), *raw_dwg_version) else {
                    return false;
                };
                let Some((data, bits)) =
                    encode_record(record, raw, *raw_dwg_handle_bits, version, false)
                else {
                    return false;
                };
                *raw_dwg_data = Some(data);
                *raw_dwg_handle_bits = bits;
                true
            }
            other => other
                .toolset_record_mut()
                .is_some_and(|(_, object)| object.set_filer_record(record)),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The search as a table over every stream bit: the tokenization the
    /// streaming one in `tokenize` must reproduce exactly.
    fn tokenize_by_table(bits: &Bits<'_>) -> Vec<FilerValue> {
        let (start, n) = (bits.pos, bits.left());
        let mut cost = vec![f32::INFINITY; n + 1];
        let mut back = vec![(0u32, 0u8); n + 1];
        cost[0] = 0.0;
        for i in 0..n {
            if !cost[i].is_finite() {
                continue;
            }
            for kind in TOKENS {
                if let Some((len, _, c)) = token(bits, start + i, kind) {
                    let j = i + len;
                    if j <= n && cost[i] + c < cost[j] {
                        cost[j] = cost[i] + c;
                        back[j] = (i as u32, kind);
                    }
                }
            }
        }
        let mut out = Vec::new();
        let mut j = n;
        while j > 0 {
            let (i, kind) = back[j];
            out.push(token(bits, start + i as usize, kind).expect("tokenized").1);
            j = i as usize;
        }
        out.reverse();
        out
    }


    /// A deterministic 64-bit generator, so a failure repeats.
    fn next(state: u64) -> u64 {
        state.wrapping_mul(6364136223846793005).wrapping_add(1442695040888963407)
    }

    fn random_bytes(seed: u64, len: usize) -> Vec<u8> {
        let mut state = seed | 1;
        (0..len)
            .map(|_| {
                state = next(state);
                (state >> 33) as u8
            })
            .collect()
    }

    fn check(data: &[u8], start: usize, end: usize) {
        let bits = Bits::new(data, start, end);
        assert_eq!(tokenize(&bits), tokenize_by_table(&bits), "bits {start}..{end} of {data:?}");
    }

    #[test]
    fn matches_the_bit_by_bit_table_search_on_short_streams() {
        // Every stream of up to sixteen bits, at every bit offset.
        let mut data = [0u8; 4];
        for bits in 0..=16u32 {
            for pattern in 0..1u32 << bits {
                data.fill(0);
                for i in 0..bits {
                    if pattern >> i & 1 == 1 {
                        data[i as usize / 8] |= 0x80 >> (i % 8);
                    }
                }
                for offset in [0, 1, 3, 7] {
                    check(&data, offset, offset + bits as usize);
                }
            }
        }
    }

    #[test]
    fn matches_table_on_structured_and_random_streams() {
        let reference: Vec<u8> = (0..=255).collect();
        let structured = [
            vec![0u8; 5000],
            vec![0xFF; 5000],
            vec![0b0101_0101; 5000],
            // Many small doubles kind 4 (0.6) cannot beat the bits they hold (3).
            vec![0b0000_0000; 2000],
            vec![0x55; 66],
            (0..5000).map(|i| i as u8).collect(),
            reference.iter().cycle().take(9000).cloned().collect(),
            vec![0x40, 0x00, 0x00, 0x00, 0x00, 0x00, 0x00, 0x40].iter().cycle().take(4096).cloned().collect(),
            vec![0x7F, 0xF0].iter().cycle().take(4096).cloned().collect(),
        ];
        for data in &structured {
            check(data, 0, data.len() * 8);
        }
        for seed in 1..=400 {
            let mut data = random_bytes(seed, (seed % 97) as usize + (seed % 7) as usize * 257);
            let chosen = (seed % 9 == 0).then(|| random_bytes(seed ^ 0x51, 23));
            if let Some(other) = chosen {
                data.extend_from_slice(&other);
            }
            for offset in [0, 1, 5, 7] {
                check(&data, offset, (data.len() * 8 - offset).saturating_sub(seed as usize % 5).max(offset + 1));
            }
        }
    }

    #[test]
    fn matches_table_on_streams_longer_than_one_table_entry_run() {
        // A few hundred kilobytes: the table search allocates two entries per bit for it.
        let mut pieces = Vec::new();
        let mut seed = 7u64;
        for _ in 0..12 {
            seed = next(seed);
            pieces.extend_from_slice(&match pieces.len() % 3 {
                0 => random_bytes(seed, 65536),
                1 => vec![seed as u8; 70000],
                _ => vec![0u8; 65000],
            });
        }
        let data = pieces;
        check(&data, 3, data.len() * 8 - 5);
    }

    /// The search must not cost a full entry per stream bit. On a large body
    /// it has to take clearly less than the table search over every bit that
    /// read a record's fields before, timed on a quarter of the body in the
    /// same run, so the budget follows the machine and the build.
    #[test]
    fn large_body_tokenizes_faster_than_the_table_search() {
        let data = random_bytes(0x5EED, 4 << 20);
        let quarter = Bits::new(&data, 0, 8 << 20);
        let started = std::time::Instant::now();
        let table_tokens = tokenize_by_table(&quarter);
        // The table search costs time in proportion to the bits.
        let table_time = started.elapsed() * 4;
        let whole = Bits::new(&data, 0, data.len() * 8);
        let started = std::time::Instant::now();
        let mine = tokenize(&whole);
        let mine_time = started.elapsed();
        assert!(!table_tokens.is_empty() && !mine.is_empty());
        assert!(mine_time * 4 < table_time * 3, "tokenizing took {mine_time:?}, the table search about {table_time:?}");
    }
}
