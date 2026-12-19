//! SHX and SHP shape fonts.
//!
//! These are the stroke fonts TEXT, SHAPE, and complex linetypes reference.
//! A missing text file is drawn with [`super::stroke_font`] by the compiler.
//! This module does not synthesize glyphs of its own, and a missing shape
//! file stays missing so linetype shapes are not replaced with letters.
//!
//! Compiled files are read by [`crate::shx`]; shape source text is compiled
//! to a `shapes 1.0` file first, so both go through the same interpreter.

use std::collections::HashMap;
use std::path::Path;

use crate::shx::{ShxFont, ShxKind};
use crate::types::Vector2;

#[derive(Clone, Debug)]
pub(crate) struct ShapeFont {
    font: ShxFont,
    above: f64,
    names: HashMap<String, u16>,
}

impl ShapeFont {
    pub(crate) fn load(path: &Path) -> Option<Self> {
        let bytes = std::fs::read(path).ok()?;
        Self::load_bytes(&bytes)
    }

    pub(crate) fn load_bytes(bytes: &[u8]) -> Option<Self> {
        if let Some(font) = parse_shx(bytes) {
            return Some(font);
        }
        let text = String::from_utf8(bytes.to_vec()).ok()?;
        parse_shx(&compile_shp(&text)?)
    }

    pub(crate) fn above(&self) -> f64 {
        if self.above > 0.0 {
            self.above
        } else {
            1.0
        }
    }

    pub(crate) fn contains_number(&self, number: u16) -> bool {
        self.font.glyph(number as u32).is_some()
    }

    /// Strokes in font units, and the pen advance.
    pub(crate) fn glyph(&self, number: u16) -> (Vec<Vec<Vector2>>, f64) {
        let Ok(expanded) = self.font.strokes(number as u32, false) else {
            return (Vec::new(), self.above() * 0.6);
        };
        let mut chains: Vec<Vec<Vector2>> = Vec::new();
        let mut current: Vec<Vector2> = Vec::new();
        for stroke in expanded.strokes {
            let from = Vector2::new(stroke.from[0], stroke.from[1]);
            if !stroke.pen_down || current.last() != Some(&from) {
                finish(&mut current, &mut chains);
            }
            if !stroke.pen_down {
                continue;
            }
            if current.is_empty() {
                current.push(from);
            }
            if let Some(arc) = stroke.arc {
                let steps = ((arc.sweep.abs() / (std::f64::consts::PI / 8.0)).ceil() as usize).max(1);
                for k in 1..steps {
                    let angle = arc.start_angle + arc.sweep * k as f64 / steps as f64;
                    current.push(Vector2::new(
                        arc.center[0] + arc.radius * angle.cos(),
                        arc.center[1] + arc.radius * angle.sin(),
                    ));
                }
            }
            current.push(Vector2::new(stroke.to[0], stroke.to[1]));
        }
        finish(&mut current, &mut chains);
        (chains, expanded.end[0])
    }

    pub(crate) fn glyph_for_char(&self, ch: char) -> (Vec<Vec<Vector2>>, f64) {
        self.glyph(ch as u16)
    }

    pub(crate) fn glyph_by_name(&self, name: &str) -> Option<(Vec<Vec<Vector2>>, f64)> {
        let number = self.names.get(&name.to_ascii_uppercase()).copied()?;
        Some(self.glyph(number))
    }
}

fn finish(current: &mut Vec<Vector2>, chains: &mut Vec<Vec<Vector2>>) {
    if current.len() >= 2 {
        chains.push(std::mem::take(current));
    } else {
        current.clear();
    }
}

/// A shapes, shapes 1.1 or unifont file. Big fonts are left to the caller:
/// their two byte codes do not line up with characters.
pub(super) fn parse_shx(data: &[u8]) -> Option<ShapeFont> {
    let font = ShxFont::parse(data).ok()?;
    if font.kind() == ShxKind::Bigfont {
        return None;
    }
    // A header that gives a height of 0 stands for 8; a file of shapes has no header.
    let above = font.info().map_or(0.0, |_| font.above());
    let names = font
        .glyphs()
        .filter(|glyph| !glyph.name.is_empty() && glyph.code <= u16::MAX as u32)
        .map(|glyph| (glyph.name_lossy().to_ascii_uppercase(), glyph.code as u16))
        .collect();
    Some(ShapeFont { font, above, names })
}

/// Writes records as a compiled `shapes 1.0` file: first and last number,
/// count, the index of numbers and lengths, then each name and its codes.
pub(super) fn write_shapes10(records: &[(u16, String, Vec<u8>)]) -> Vec<u8> {
    let mut out = b"AutoCAD-86 shapes 1.0\r\n\x1a".to_vec();
    let first = records.iter().map(|r| r.0).min().unwrap_or(0);
    let last = records.iter().map(|r| r.0).max().unwrap_or(0);
    for value in [first, last, records.len() as u16] {
        out.extend_from_slice(&value.to_le_bytes());
    }
    for (number, name, codes) in records {
        out.extend_from_slice(&number.to_le_bytes());
        out.extend_from_slice(&((name.len() + 1 + codes.len()) as u16).to_le_bytes());
    }
    for (_, name, codes) in records {
        out.extend_from_slice(name.as_bytes());
        out.push(0);
        out.extend_from_slice(codes);
    }
    out
}

/// Compiles shape source text (`*number,length,name` lines followed by codes)
/// into a `shapes 1.0` file.
fn compile_shp(text: &str) -> Option<Vec<u8>> {
    let mut records: Vec<(u16, String, Vec<i32>)> = Vec::new();
    for line in text.lines() {
        let line = line.split(';').next().unwrap_or("").trim();
        if line.is_empty() {
            continue;
        }
        if let Some(rest) = line.strip_prefix('*') {
            let mut parts = rest.splitn(3, ',');
            let number = shp_number(parts.next()?)? as u16;
            let _length = parts.next();
            let name = parts.next().unwrap_or("").trim().to_string();
            records.push((number, name, Vec::new()));
        } else if let Some(record) = records.last_mut() {
            record.2.extend(
                line.replace(['(', ')'], ",")
                    .split(',')
                    .filter(|token| !token.trim().is_empty())
                    .filter_map(shp_number),
            );
        }
    }
    if records.is_empty() {
        return None;
    }
    let records: Vec<_> = records
        .into_iter()
        .map(|(number, name, codes)| {
            let codes = if number == 0 {
                codes.iter().map(|&v| v as u8).collect()
            } else {
                encode_shp_codes(&codes)
            };
            (number, name, codes)
        })
        .collect();
    Some(write_shapes10(&records))
}

/// A shape-source number: decimal, or hexadecimal when it has a leading zero.
fn shp_number(token: &str) -> Option<i32> {
    let token = token.trim();
    let (negative, digits) = match token.strip_prefix('-') {
        Some(rest) => (true, rest.trim()),
        None => (false, token.strip_prefix('+').unwrap_or(token).trim()),
    };
    let value = match digits.strip_prefix('0') {
        Some(hex) if !hex.is_empty() => i32::from_str_radix(hex, 16).ok()?,
        _ => digits.parse().ok()?,
    };
    Some(if negative { -value } else { value })
}

/// Turns signed source values into bytes. Displacements and bulges are two's
/// complement; the direction of an octant or fractional arc is sign and
/// magnitude (`0x80` set for clockwise).
fn encode_shp_codes(codes: &[i32]) -> Vec<u8> {
    let byte = |v: i32| v as i8 as u8;
    let spec = |v: i32| if v < 0 { 0x80 | (-v) as u8 } else { v as u8 };
    let mut out = Vec::with_capacity(codes.len());
    let mut i = 0;
    let take = |i: &mut usize| {
        let v = codes.get(*i).copied().unwrap_or(0);
        *i += 1;
        v
    };
    while i < codes.len() {
        let code = take(&mut i);
        out.push(byte(code));
        match code {
            3 | 4 | 7 => out.push(byte(take(&mut i))),
            8 => {
                out.push(byte(take(&mut i)));
                out.push(byte(take(&mut i)));
            }
            9 | 13 => loop {
                let (x, y) = (take(&mut i), take(&mut i));
                out.extend([byte(x), byte(y)]);
                if (x == 0 && y == 0) || i >= codes.len() {
                    break;
                }
                if code == 13 {
                    out.push(byte(take(&mut i)));
                }
            },
            10 => {
                out.push(byte(take(&mut i)));
                out.push(spec(take(&mut i)));
            }
            11 => {
                for _ in 0..4 {
                    out.push(byte(take(&mut i)));
                }
                out.push(spec(take(&mut i)));
            }
            12 => {
                for _ in 0..3 {
                    out.push(byte(take(&mut i)));
                }
            }
            _ => {}
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn shp_letter_advances_and_strokes() {
        let font = ShapeFont::load_bytes(
            b"*0,4,TEST\n6,2,0,0\n*65,12,A\n1,8,(4,6),8,(4,-6),2,8,(2,0),0\n",
        )
        .unwrap();
        assert!((font.above() - 6.0).abs() < 1e-9);
        let (strokes, advance) = font.glyph_for_char('A');
        assert!((advance - 10.0).abs() < 1e-6);
        assert_eq!(strokes.len(), 1);
        assert!(strokes[0].iter().any(|point| (point.y - 6.0).abs() < 1e-6));
    }

    #[test]
    fn binary_shx_reads_sequential_shape_records() {
        let mut data = b"AutoCAD-86 unifont 1.0\r\n".to_vec();
        data.push(0x1a);
        data.extend_from_slice(&2_u16.to_le_bytes());
        // Shape 0 carries the font name in its payload.
        data.extend_from_slice(&0_u16.to_le_bytes());
        data.extend_from_slice(&4_u16.to_le_bytes());
        data.extend_from_slice(b"TXT\0");
        // Shape 65 (A): pen down, one unit to the right, end.
        data.extend_from_slice(&65_u16.to_le_bytes());
        data.extend_from_slice(&4_u16.to_le_bytes());
        data.extend_from_slice(&[0, 1, 0x10, 0]);

        let font = parse_shx(&data).expect("valid sequential SHX records");
        let (strokes, advance) = font.glyph_for_char('A');
        assert_eq!(strokes.len(), 1);
        assert!((advance - 1.0).abs() < 1e-6);
        assert_eq!(strokes[0][0], Vector2::new(0.0, 0.0));
        assert_eq!(strokes[0][1], Vector2::new(1.0, 0.0));
    }

    #[test]
    fn classic_shapes_file_with_arcs_and_half_step_vectors() {
        // Shape 0 first (first number 0), as real fonts are laid out.
        // 65: pen down, length 2 in direction 1 (half a step up), then a
        // clockwise half circle of radius 1 starting at octant 4 (0x80 | 0x44).
        let file = write_shapes10(&[
            (0, "XARAB".to_string(), vec![8, 2, 0, 0]),
            (65, String::new(), vec![1, 0x21, 10, 1, 0xC4, 0]),
        ]);
        let font = parse_shx(&file).expect("shapes 1.0 starting at shape 0");
        assert!((font.above() - 8.0).abs() < 1e-9);
        let (strokes, advance) = font.glyph_for_char('A');
        let last = *strokes[0].last().unwrap();
        assert_eq!(strokes[0][1], Vector2::new(2.0, 1.0));
        // Clockwise from the left of the circle (centre one unit to the right) over the top.
        assert!((last.x - 4.0).abs() < 1e-9 && (last.y - 1.0).abs() < 1e-9, "{last:?}");
        assert!(strokes[0].iter().any(|p| p.y > 1.9), "arc goes over the top");
        assert!((advance - 4.0).abs() < 1e-9);
        // The same glyph from shape source: -044 is hexadecimal and clockwise.
        let shp = ShapeFont::load_bytes(b"*0,4,XARAB\n8,2,0,0\n*65,6,A\n1,021,10,(1,-044),0\n").unwrap();
        assert_eq!(shp.glyph_for_char('A'), (strokes, advance));
    }

    #[test]
    fn header_height_of_zero_and_a_faulty_glyph() {
        // A header that gives a height of 0 stands for 8, as AutoCAD takes it.
        // 65: two units right, then a pop with nothing pushed, which ends the glyph.
        let file = write_shapes10(&[
            (0, "ZERO".to_string(), vec![0, 2, 0, 0]),
            (65, String::new(), vec![1, 0x20, 6, 0x24, 0]),
        ]);
        let font = parse_shx(&file).expect("shapes 1.0");
        assert!((font.above() - 8.0).abs() < 1e-9);
        // The glyph is drawn up to the fault, not dropped.
        let (strokes, advance) = font.glyph_for_char('A');
        assert_eq!(strokes, vec![vec![Vector2::new(0.0, 0.0), Vector2::new(2.0, 0.0)]]);
        assert!((advance - 2.0).abs() < 1e-9);
        // A file of shapes has no header: its units are the drawing's.
        let shapes = write_shapes10(&[(130, "BOX".to_string(), vec![1, 0x10, 0])]);
        assert!((parse_shx(&shapes).expect("shapes").above() - 1.0).abs() < 1e-9);
    }
}
