//! Type 33: the lightweight polyline record. Its payload is a 4 byte length followed by a bit stream
//! of DWG bit codes (bit short, bit long, bit double, default double), most significant bit first.
//!
//! Decoding then encoding keeps every value but not necessarily the bit pattern: the encoder always
//! picks the canonical short form of each code.
use super::Vector3;

const CLOSED_KNOWN: u16 = 1 | 2 | 4 | 8 | 16 | 32 | 1024;

/// A lightweight polyline in a proxy metafile.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct ProxyLwPolyline {
    /// Bit 512 is the closed flag. The bits that say which optional fields follow (1, 2, 4, 8, 16, 32,
    /// 1024) are rebuilt from the fields on encode, so only the others are kept as given.
    pub flags: u16,
    pub const_width: Option<f64>,
    pub elevation: Option<f64>,
    pub thickness: Option<f64>,
    pub extrusion: Option<Vector3>,
    pub points: Vec<[f64; 2]>,
    /// Empty or one a point.
    pub bulges: Vec<f64>,
    /// Empty or one a point.
    pub vertex_ids: Vec<i32>,
    /// Start and end width, empty or one pair a point.
    pub widths: Vec<[f64; 2]>,
}

impl ProxyLwPolyline {
    /// True when the closed flag (512) is set.
    pub fn is_closed(&self) -> bool {
        self.flags & 512 != 0
    }
}

struct Bits<'a> {
    data: &'a [u8],
    pos: usize,
}

impl Bits<'_> {
    fn bits(&mut self, n: usize) -> Option<u64> {
        let end = self.pos.checked_add(n)?;
        if end > self.data.len() * 8 {
            return None;
        }
        let mut value = 0u64;
        for i in self.pos..end {
            value = value << 1 | (self.data[i / 8] >> (7 - i % 8) & 1) as u64;
        }
        self.pos = end;
        Some(value)
    }
    fn byte(&mut self) -> Option<u8> {
        Some(self.bits(8)? as u8)
    }
    fn bit_short(&mut self) -> Option<u16> {
        Some(match self.bits(2)? {
            0 => self.byte()? as u16 | (self.byte()? as u16) << 8,
            1 => self.byte()? as u16,
            2 => 0,
            _ => 256,
        })
    }
    fn bit_long(&mut self) -> Option<i32> {
        Some(match self.bits(2)? {
            0 => i32::from_le_bytes([self.byte()?, self.byte()?, self.byte()?, self.byte()?]),
            1 => self.byte()? as i32,
            2 => 0,
            _ => return None,
        })
    }
    fn raw_double(&mut self) -> Option<f64> {
        let mut b = [0u8; 8];
        for x in &mut b {
            *x = self.byte()?;
        }
        Some(f64::from_le_bytes(b))
    }
    fn bit_double(&mut self) -> Option<f64> {
        match self.bits(2)? {
            0 => self.raw_double(),
            1 => Some(1.0),
            2 => Some(0.0),
            _ => None,
        }
    }
    fn default_double(&mut self, default: f64) -> Option<f64> {
        let mut b = default.to_le_bytes();
        match self.bits(2)? {
            0 => return Some(default),
            1 => {
                for x in &mut b[..4] {
                    *x = self.byte()?;
                }
            }
            2 => {
                b[4] = self.byte()?;
                b[5] = self.byte()?;
                for x in &mut b[..4] {
                    *x = self.byte()?;
                }
            }
            _ => return self.raw_double(),
        }
        Some(f64::from_le_bytes(b))
    }
}

#[derive(Default)]
struct Out {
    data: Vec<u8>,
    used: usize,
}

impl Out {
    fn put(&mut self, value: u64, n: usize) {
        for i in (0..n).rev() {
            if self.used.is_multiple_of(8) {
                self.data.push(0);
            }
            if value >> i & 1 == 1 {
                *self.data.last_mut().unwrap() |= 0x80 >> (self.used % 8);
            }
            self.used += 1;
        }
    }
    fn bit_short(&mut self, v: u16) {
        match v {
            0 => self.put(2, 2),
            256 => self.put(3, 2),
            1..=255 => {
                self.put(1, 2);
                self.put(v as u64, 8);
            }
            _ => {
                self.put(0, 2);
                self.put((v & 255) as u64, 8);
                self.put((v >> 8) as u64, 8);
            }
        }
    }
    fn bit_long(&mut self, v: i32) {
        match v {
            0 => self.put(2, 2),
            1..=255 => {
                self.put(1, 2);
                self.put(v as u64, 8);
            }
            _ => {
                self.put(0, 2);
                for b in v.to_le_bytes() {
                    self.put(b as u64, 8);
                }
            }
        }
    }
    fn raw_double(&mut self, v: f64) {
        for b in v.to_le_bytes() {
            self.put(b as u64, 8);
        }
    }
    fn bit_double(&mut self, v: f64) {
        if v.to_bits() == 1.0f64.to_bits() {
            self.put(1, 2);
        } else if v.to_bits() == 0 {
            self.put(2, 2);
        } else {
            self.put(0, 2);
            self.raw_double(v);
        }
    }
    fn default_double(&mut self, v: f64, default: f64) {
        if v.to_bits() == default.to_bits() {
            self.put(0, 2);
        } else {
            self.put(3, 2);
            self.raw_double(v);
        }
    }
}

/// Decodes the record payload. None when it is not a well formed type 33 record.
pub(super) fn decode(payload: &[u8]) -> Option<ProxyLwPolyline> {
    let length = u32::from_le_bytes(payload.get(..4)?.try_into().ok()?) as usize;
    let mut bits = Bits {
        data: payload.get(4..4usize.checked_add(length)?)?,
        pos: 0,
    };
    let limit = length * 8;
    let flags = bits.bit_short()?;
    let const_width = if flags & 4 != 0 {
        Some(bits.bit_double()?)
    } else {
        None
    };
    let elevation = if flags & 8 != 0 {
        Some(bits.bit_double()?)
    } else {
        None
    };
    let thickness = if flags & 2 != 0 {
        Some(bits.bit_double()?)
    } else {
        None
    };
    let extrusion = if flags & 1 != 0 {
        Some(Vector3::new(
            bits.bit_double()?,
            bits.bit_double()?,
            bits.bit_double()?,
        ))
    } else {
        None
    };
    let count = usize::try_from(bits.bit_long()?).ok()?;
    let count_of = |bits: &mut Bits<'_>, present: bool| -> Option<usize> {
        if !present {
            return Some(0);
        }
        let n = usize::try_from(bits.bit_long()?).ok()?;
        (n <= limit).then_some(n)
    };
    let bulge_count = count_of(&mut bits, flags & 16 != 0)?;
    let id_count = count_of(&mut bits, flags & 1024 != 0)?;
    let width_count = count_of(&mut bits, flags & 32 != 0)?;
    if count == 0 || count > limit {
        return None;
    }
    let mut points: Vec<[f64; 2]> = Vec::with_capacity(count);
    for _ in 0..count {
        points.push(match points.last() {
            None => [bits.raw_double()?, bits.raw_double()?],
            Some(prev) => [bits.default_double(prev[0])?, bits.default_double(prev[1])?],
        });
    }
    let mut bulges = Vec::with_capacity(bulge_count);
    for _ in 0..bulge_count {
        bulges.push(bits.bit_double()?);
    }
    let mut vertex_ids = Vec::with_capacity(id_count);
    for _ in 0..id_count {
        vertex_ids.push(bits.bit_long()?);
    }
    let mut widths = Vec::with_capacity(width_count);
    for _ in 0..width_count {
        widths.push([bits.bit_double()?, bits.bit_double()?]);
    }
    let all = points
        .iter()
        .flatten()
        .chain(&bulges)
        .chain(widths.iter().flatten());
    if all.into_iter().any(|v| !v.is_finite()) {
        return None;
    }
    Some(ProxyLwPolyline {
        flags: flags & !CLOSED_KNOWN,
        const_width,
        elevation,
        thickness,
        extrusion,
        points,
        bulges,
        vertex_ids,
        widths,
    })
}

/// Encodes a record payload, padded so the whole record is a multiple of 4 bytes.
pub(super) fn encode(p: &ProxyLwPolyline) -> Option<Vec<u8>> {
    let n = p.points.len();
    let aligned = |len: usize| len == 0 || len == n;
    if n == 0
        || !aligned(p.bulges.len())
        || !aligned(p.vertex_ids.len())
        || !aligned(p.widths.len())
    {
        return None;
    }
    let mut flags = p.flags & !CLOSED_KNOWN;
    for (present, bit) in [
        (p.extrusion.is_some(), 1),
        (p.thickness.is_some(), 2),
        (p.const_width.is_some(), 4),
        (p.elevation.is_some(), 8),
        (!p.bulges.is_empty(), 16),
        (!p.widths.is_empty(), 32),
        (!p.vertex_ids.is_empty(), 1024),
    ] {
        if present {
            flags |= bit;
        }
    }
    let mut out = Out::default();
    out.bit_short(flags);
    for v in [p.const_width, p.elevation, p.thickness]
        .into_iter()
        .flatten()
    {
        out.bit_double(v);
    }
    if let Some(e) = p.extrusion {
        for v in [e.x, e.y, e.z] {
            out.bit_double(v);
        }
    }
    out.bit_long(i32::try_from(n).ok()?);
    for len in [p.bulges.len(), p.vertex_ids.len(), p.widths.len()] {
        if len != 0 {
            out.bit_long(i32::try_from(len).ok()?);
        }
    }
    for (i, pt) in p.points.iter().enumerate() {
        if i == 0 {
            out.raw_double(pt[0]);
            out.raw_double(pt[1]);
        } else {
            out.default_double(pt[0], p.points[i - 1][0]);
            out.default_double(pt[1], p.points[i - 1][1]);
        }
    }
    for &b in &p.bulges {
        out.bit_double(b);
    }
    for &id in &p.vertex_ids {
        out.bit_long(id);
    }
    for w in &p.widths {
        out.bit_double(w[0]);
        out.bit_double(w[1]);
    }
    let mut payload = u32::try_from(out.data.len()).ok()?.to_le_bytes().to_vec();
    payload.extend_from_slice(&out.data);
    while (8 + payload.len()) % 4 != 0 {
        payload.push(0);
    }
    Some(payload)
}
