pub(crate) const DEFAULT_FONT_FLAGS: i32 = 34;

/// `code_page`: the drawing's DWG code page index, which a pre-2007 string
/// is written in (a GB2312 drawing's `宋体`).
pub(crate) fn encode(wide: bool, typeface: &str, flags: i32, code_page: u16) -> Vec<u8> {
    let mut b = vec![0];
    if wide {
        let units: Vec<u16> = typeface.encode_utf16().collect();
        b.extend_from_slice(&(units.len() as u16).to_le_bytes());
        for u in units {
            b.extend_from_slice(&u.to_le_bytes());
        }
    } else {
        let encoding = crate::io::dxf::code_page::encoding_from_dwg_code_page(code_page);
        let bytes = crate::io::dxf::code_page::encode_legacy_string(typeface, encoding);
        b.push(bytes.len().min(255) as u8);
        b.extend_from_slice(&code_page.to_be_bytes());
        b.extend_from_slice(&bytes[..bytes.len().min(255)]);
    }
    b.push(71);
    b.extend_from_slice(&flags.to_le_bytes());
    b
}

pub(crate) fn decode(bytes: &[u8], wide: bool) -> Option<(String, i32)> {
    let mut i = 0usize;
    let mut typeface: Option<String> = None;
    let mut flags = DEFAULT_FONT_FLAGS;
    while i < bytes.len() {
        let code = bytes[i];
        i += 1;
        match code {
            0 => {
                let text = if wide {
                    let n = u16::from_le_bytes([*bytes.get(i)?, *bytes.get(i + 1)?]) as usize;
                    let units: Vec<u16> = bytes
                        .get(i + 2..i + 2 + n * 2)?
                        .as_chunks::<2>().0.iter()
                        .map(|c| u16::from_le_bytes([c[0], c[1]]))
                        .collect();
                    i += 2 + n * 2;
                    String::from_utf16_lossy(&units)
                } else {
                    // Bytes in the string's own code page, read as every EED
                    // string is (`eed_codec`).
                    let n = *bytes.get(i)? as usize;
                    let raw = [*bytes.get(i + 1)?, *bytes.get(i + 2)?];
                    let mut code_page = u16::from_be_bytes(raw);
                    if code_page > 44 && u16::from_le_bytes(raw) <= 44 {
                        code_page = u16::from_le_bytes(raw);
                    }
                    let encoding = crate::io::dxf::code_page::encoding_from_dwg_code_page(code_page);
                    let decoded = encoding.decode(bytes.get(i + 3..i + 3 + n)?).0.into_owned();
                    i += 3 + n;
                    crate::io::dxf::code_page::decode_legacy_escapes_in(&decoded, encoding)
                };
                typeface.get_or_insert(text);
            }
            2 => i += 1,
            4 => {
                let n = *bytes.get(i)? as usize;
                i += 1 + n;
            }
            3 | 5 => i += 8,
            10..=13 => i += 24,
            40..=42 => i += 8,
            70 => i += 2,
            71 => {
                flags = i32::from_le_bytes(bytes.get(i..i + 4)?.try_into().ok()?);
                i += 4;
            }
            _ => return None,
        }
    }
    typeface.map(|t| (t, flags))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn roundtrip() {
        for wide in [true, false] {
            let bytes = encode(wide, "Arial", DEFAULT_FONT_FLAGS, 30);
            assert_eq!(decode(&bytes, wide), Some(("Arial".to_string(), 34)));
        }
    }

    #[test]
    fn legacy_string_in_its_code_page() {
        let gbk = crate::io::dxf::code_page::dwg_code_page_index("ANSI_936");
        let bytes = encode(false, "宋体", DEFAULT_FONT_FLAGS, gbk);
        // GBK bytes of 宋体, not UTF-8.
        assert_eq!(&bytes[4..8], &[0xCB, 0xCE, 0xCC, 0xE5]);
        assert_eq!(decode(&bytes, false), Some(("宋体".to_string(), 34)));
    }
}
