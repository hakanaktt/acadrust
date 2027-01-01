//! Bounded bit cursor over a DWG main stream.
//!
//! Civil 3D bodies hold large arrays at arbitrary bit offsets. Readers here
//! return `None` past `end` instead of putting a shared reader into an error
//! state, so a caller can probe a position and move on.

pub(crate) struct Bits<'a> {
    data: &'a [u8],
    pub pos: usize,
    end: usize,
}

impl<'a> Bits<'a> {
    pub fn new(data: &'a [u8], pos: usize, end: usize) -> Self {
        Self {
            data,
            pos,
            end: end.min(data.len() * 8),
        }
    }

    pub fn remaining(&self) -> usize {
        self.end.saturating_sub(self.pos)
    }

    /// Moves past `count` bits, `None` when fewer remain.
    pub fn skip(&mut self, count: usize) -> Option<()> {
        (self.remaining() >= count).then(|| self.pos += count)
    }

    pub(crate) fn bits(&mut self, count: usize) -> Option<u8> {
        if self.remaining() < count {
            return None;
        }
        let mut value = 0u8;
        for _ in 0..count {
            let bit = (self.data[self.pos / 8] >> (7 - self.pos % 8)) & 1;
            value = (value << 1) | bit;
            self.pos += 1;
        }
        Some(value)
    }

    pub(crate) fn byte(&mut self) -> Option<u8> {
        if self.remaining() < 8 {
            return None;
        }
        let index = self.pos / 8;
        let shift = self.pos % 8;
        let value = if shift == 0 {
            self.data[index]
        } else {
            (self.data[index] << shift) | (self.data[index + 1] >> (8 - shift))
        };
        self.pos += 8;
        Some(value)
    }

    fn bytes<const N: usize>(&mut self) -> Option<[u8; N]> {
        if self.remaining() < N * 8 {
            return None;
        }
        let index = self.pos / 8;
        let shift = self.pos % 8;
        let mut out = [0u8; N];
        if shift == 0 {
            out.copy_from_slice(&self.data[index..index + N]);
        } else if N <= 8 {
            // N bytes at a non-byte-aligned offset: the stream is MSB-first,
            // so the value is the big-endian window shifted left by `shift`;
            // only the last byte (N == 8) reaches past the 8-byte word, into
            // the ninth window byte.
            let mut window = [0u8; 9];
            window[..N + 1].copy_from_slice(&self.data[index..index + N + 1]);
            let low = u64::from_be_bytes(window[..8].try_into().unwrap());
            let mut word = low << shift;
            if N == 8 {
                word |= u64::from(window[8]) >> (8 - shift);
            }
            out.copy_from_slice(&word.to_be_bytes()[..N]);
        } else {
            for (item, i) in out.iter_mut().zip(0..N) {
                *item = (self.data[index + i] << shift) | (self.data[index + i + 1] >> (8 - shift));
            }
        }
        self.pos += N * 8;
        Some(out)
    }

    /// `count` (at most 8) raw bits as a number.
    pub fn bits_value(&mut self, count: usize) -> Option<u8> {
        self.bits(count)
    }

    /// One raw byte.
    pub fn raw_short_byte(&mut self) -> Option<u8> {
        self.byte()
    }

    /// RL: raw 32-bit little-endian integer.
    pub fn raw_long(&mut self) -> Option<i32> {
        self.bytes::<4>().map(i32::from_le_bytes)
    }

    /// RD: raw 64-bit little-endian double.
    pub fn raw_double(&mut self) -> Option<f64> {
        self.bytes::<8>().map(f64::from_le_bytes)
    }

    pub fn bit(&mut self) -> Option<bool> {
        self.bits(1).map(|b| b == 1)
    }

    /// BS: bit-coded 16-bit integer.
    pub fn bit_short(&mut self) -> Option<i16> {
        match self.bits(2)? {
            0 => self.bytes::<2>().map(i16::from_le_bytes),
            1 => self.byte().map(i16::from),
            2 => Some(0),
            _ => Some(256),
        }
    }

    /// BD: bit-coded double.
    pub fn bit_double(&mut self) -> Option<f64> {
        match self.bits(2)? {
            0 => self.raw_double(),
            1 => Some(1.0),
            2 => Some(0.0),
            _ => None,
        }
    }

    /// BL: bit-coded 32-bit integer.
    pub fn bit_long(&mut self) -> Option<i32> {
        match self.bits(2)? {
            0 => self.raw_long(),
            1 => self.byte().map(i32::from),
            2 => Some(0),
            _ => None,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::Bits;

    /// The word-at-a-time bulk reads (`bytes`) must agree with a per-byte
    /// walk at every bit offset — both paths of the bulk reader.
    #[test]
    fn bulk_reads_match_the_per_byte_reference_at_every_bit_offset() {
        let data: Vec<u8> = (0..=64u8).collect();
        let reference = |start: usize, n: usize| -> Vec<u8> {
            (0..n)
                .map(|i| {
                    let at = start + i * 8;
                    let (index, shift) = (at / 8, at % 8);
                    if shift == 0 {
                        data[index]
                    } else {
                        (data[index] << shift) | (data[index + 1] >> (8 - shift))
                    }
                })
                .collect()
        };
        for start in 0..(data.len() - 1) * 8 - 64 {
            let mut bits = Bits::new(&data, start, data.len() * 8);
            assert_eq!(bits.raw_long().unwrap(), i32::from_le_bytes(reference(start, 4).try_into().unwrap()), "raw_long at {start}");
            let mut bits = Bits::new(&data, start, data.len() * 8);
            assert_eq!(bits.raw_double().unwrap().to_bits(), f64::from_le_bytes(reference(start, 8).try_into().unwrap()).to_bits(), "raw_double at {start}");
        }
    }
}
