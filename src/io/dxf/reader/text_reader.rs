//! DXF ASCII text reader

use super::stream_reader::{CodePairValue, DxfCodePair, DxfStreamContext, DxfStreamReader};
use crate::error::{DxfError, Result};
use crate::io::dxf::code_page::LegacyEncoding;
use crate::io::dxf::GroupCodeValueType;
use std::io::{BufRead, BufReader, Read, Seek, SeekFrom};

/// Parse a DXF group code from one ASCII line.
///
/// Accepts an optional sign and digits, with ASCII whitespace at either end.
/// Anything else, including overflow past `i32`, returns `None` so the caller
/// can use the existing UTF-8 and `str::parse` path.
#[inline]
fn parse_i32_ascii(bytes: &[u8]) -> Option<i32> {
    let mut i = 0;
    let mut end = bytes.len();
    while i < end && bytes[i].is_ascii_whitespace() {
        i += 1;
    }
    while end > i && bytes[end - 1].is_ascii_whitespace() {
        end -= 1;
    }
    let b = &bytes[i..end];
    if b.is_empty() {
        return None;
    }
    let (neg, digits) = match b[0] {
        b'-' => (true, &b[1..]),
        b'+' => (false, &b[1..]),
        _ => (false, b),
    };
    if digits.is_empty() {
        return None;
    }
    let mut acc: i64 = 0;
    for &c in digits {
        if !c.is_ascii_digit() {
            return None;
        }
        acc = acc.checked_mul(10)?.checked_add(i64::from(c - b'0'))?;
    }
    let signed = if neg { acc.checked_neg()? } else { acc };
    i32::try_from(signed).ok()
}

/// Same typed parse as [`DxfCodePair::new`]. Used so a plain ASCII value can
/// skip parsing the string a second time.
fn typed_value_from_text(value_type: GroupCodeValueType, text: &str) -> CodePairValue {
    let trimmed = text.trim();
    match value_type {
        GroupCodeValueType::Double => trimmed
            .parse::<f64>()
            .map(CodePairValue::Double)
            .unwrap_or(CodePairValue::None),
        GroupCodeValueType::Int16
        | GroupCodeValueType::Int32
        | GroupCodeValueType::Int64
        | GroupCodeValueType::Byte => trimmed
            .parse::<i64>()
            .map(CodePairValue::Int)
            .unwrap_or(CodePairValue::None),
        GroupCodeValueType::Bool => trimmed
            .parse::<i32>()
            .map(|v| CodePairValue::Bool(v != 0))
            .unwrap_or(CodePairValue::None),
        _ => CodePairValue::None,
    }
}

/// Plain ASCII with no DXF caret control and no `\` escape. Those two bytes
/// change the text before it is parsed, so they stay on the decode path.
fn is_plain_ascii_value(bytes: &[u8]) -> bool {
    bytes.is_ascii()
        && memchr::memchr(b'^', bytes).is_none()
        && memchr::memchr(b'\\', bytes).is_none()
}

/// DXF ASCII text file reader
pub struct DxfTextReader<R: Read + Seek> {
    reader: BufReader<R>,
    line_number: usize,
    stream_offset: u64,
    peeked_pair: Option<DxfCodePair>,
    /// Declared legacy encoding. `None` uses UTF-8 with Latin-1 fallback.
    encoding: Option<LegacyEncoding>,
    /// Reusable buffer for line reading to avoid per-line allocation.
    line_buf: Vec<u8>,
    context: DxfStreamContext,
}

impl<R: Read + Seek> DxfTextReader<R> {
    /// Create a new DXF text reader
    pub fn new(reader: BufReader<R>) -> Result<Self> {
        Ok(Self {
            reader,
            line_number: 0,
            stream_offset: 0,
            peeked_pair: None,
            encoding: None,
            line_buf: Vec::with_capacity(256),
            context: DxfStreamContext::default(),
        })
    }

    /// Read a single line from the stream into a new String, handling non-UTF8
    /// bytes gracefully.  Uses the configured encoding for fallback, or Latin-1
    /// if none set.
    fn read_line(&mut self) -> Result<Option<String>> {
        // Reuse a temporary buffer from line_buf to avoid per-line Vec allocation.
        // We must swap it out because read_line_raw also uses line_buf.
        let mut buf = std::mem::take(&mut self.line_buf);
        buf.clear();
        let bytes_read = self.reader.read_until(b'\n', &mut buf)?;
        if bytes_read == 0 {
            self.line_buf = buf; // give it back
            return Ok(None);
        }

        self.line_number += 1;
        self.stream_offset = self.stream_offset.saturating_add(bytes_read as u64);

        // Strip trailing \n and \r in-place
        if buf.last() == Some(&b'\n') {
            buf.pop();
        }
        if buf.last() == Some(&b'\r') {
            buf.pop();
        }

        self.line_buf = buf;
        Ok(Some(self.decode_line_buf_to_string()))
    }

    /// Decode the bytes currently in `line_buf` into an owned `String`.
    ///
    /// Matches the text `read_line` returns: the configured code page, Latin-1
    /// when the bytes are not UTF-8 and no code page is set, then MIF/CIF
    /// escapes. The line buffer is put back so the next line can reuse it.
    fn decode_line_buf_to_string(&mut self) -> String {
        let buf = std::mem::take(&mut self.line_buf);
        // Copy into an exactly sized String and keep `buf` for the next line. Handing `buf`
        // itself to the String gave every value its 256-byte buffer and cost one fresh
        // 256-byte allocation per line; in the browser (wasm dlmalloc) that dominated
        // reading a DXF.
        let line = if let Some(encoding) = self.encoding {
            let text = encoding.decode(&buf).0.into_owned();
            self.line_buf = buf;
            text
        } else {
            match std::str::from_utf8(&buf) {
                Ok(s) => {
                    let line = s.to_owned();
                    self.line_buf = buf;
                    line
                }
                Err(_) => {
                    let result = buf.iter().map(|&b| b as char).collect();
                    self.line_buf = buf; // reclaim Vec allocation
                    result
                }
            }
        };
        // Characters outside the code page arrive as MIF escapes.
        if crate::io::dxf::code_page::has_legacy_escape(&line) {
            match self.encoding {
                Some(encoding) => {
                    crate::io::dxf::code_page::decode_legacy_escapes_in(&line, encoding)
                }
                None => crate::io::dxf::code_page::decode_legacy_escapes(&line),
            }
        } else {
            line
        }
    }

    /// Read a line into the reusable `line_buf` without allocating a String.
    /// Returns `Ok(true)` if a line was read, `Ok(false)` on EOF.
    fn read_line_raw(&mut self) -> Result<bool> {
        self.line_buf.clear();
        let bytes_read = self.reader.read_until(b'\n', &mut self.line_buf)?;
        if bytes_read == 0 {
            return Ok(false);
        }
        self.line_number += 1;
        self.stream_offset = self.stream_offset.saturating_add(bytes_read as u64);
        if self.line_buf.last() == Some(&b'\n') {
            self.line_buf.pop();
        }
        if self.line_buf.last() == Some(&b'\r') {
            self.line_buf.pop();
        }
        Ok(true)
    }

    /// Read a code/value pair from the stream
    fn read_pair_internal(&mut self) -> Result<Option<DxfCodePair>> {
        let pair_offset = Some(self.stream_offset);
        self.context.source_offset = pair_offset;
        self.context.source_line = Some(self.line_number.saturating_add(1));

        // Read code line into reusable buffer (no String allocation needed)
        if !self.read_line_raw()? {
            return Ok(None);
        }

        let code = self.group_code_from_line_buf()?;
        let value_type = GroupCodeValueType::from_raw_code(code);
        let pair = match value_type {
            GroupCodeValueType::Double
            | GroupCodeValueType::Int16
            | GroupCodeValueType::Int32
            | GroupCodeValueType::Int64
            | GroupCodeValueType::Byte
            | GroupCodeValueType::Bool => self.read_plain_or_decoded_value(code, value_type)?,
            _ => {
                let value_line = match self.read_line()? {
                    Some(line) => line,
                    None => {
                        return Err(DxfError::Parse(format!(
                            "Unexpected EOF after code {} at line {}",
                            code, self.line_number
                        )))
                    }
                };
                let value = self.process_string_value(value_line);
                DxfCodePair::new(code, value)
            }
        };

        self.observe_pair(&pair, pair_offset);
        Ok(Some(pair))
    }

    fn group_code_from_line_buf(&self) -> Result<i32> {
        if let Some(code) = parse_i32_ascii(&self.line_buf) {
            return Ok(code);
        }
        // Not a plain ASCII integer: keep the previous error text, and still
        // accept a code that `str::parse` accepts after Unicode trimming.
        let code_str = std::str::from_utf8(&self.line_buf).map_err(|e| {
            DxfError::Parse(format!(
                "Invalid UTF-8 in code at line {}: {e}",
                self.line_number
            ))
        })?;
        code_str.trim().parse::<i32>().map_err(|_not_a_number| {
            DxfError::Parse(format!(
                "Invalid DXF code at line {}: '{}'",
                self.line_number, code_str
            ))
        })
    }

    /// Read a numeric value. Plain ASCII skips the escape decode and keeps one
    /// string; the original text stays on the pair because true-color groups
    /// and raw DXF codes read `value_string`.
    fn read_plain_or_decoded_value(
        &mut self,
        code: i32,
        value_type: GroupCodeValueType,
    ) -> Result<DxfCodePair> {
        if !self.read_line_raw()? {
            return Err(DxfError::Parse(format!(
                "Unexpected EOF after code {} at line {}",
                code, self.line_number
            )));
        }
        if is_plain_ascii_value(&self.line_buf) {
            // ASCII bytes are valid UTF-8. A failure here is a broken check.
            let text = std::str::from_utf8(&self.line_buf).map_err(|e| {
                DxfError::Parse(format!(
                    "Invalid UTF-8 in value at line {}: {e}",
                    self.line_number
                ))
            })?;
            let typed_value = typed_value_from_text(value_type, text);
            return Ok(DxfCodePair::new_typed(code, text.to_owned(), typed_value));
        }
        let decoded = self.decode_line_buf_to_string();
        let value = self.process_string_value(decoded);
        Ok(DxfCodePair::new(code, value))
    }

    fn observe_pair(&mut self, pair: &DxfCodePair, pair_offset: Option<u64>) {
        self.context.source_offset = pair_offset;
        self.context.source_line = Some(self.line_number.saturating_sub(1));
        if pair.code == 0 {
            self.context.record_type = Some(pair.value_string.clone());
            self.context.record_handle = None;
        } else if pair.code == 105
            || (pair.code == 5 && self.context.record_type.as_deref() != Some("DIMSTYLE"))
        {
            self.context.record_handle = pair.as_handle();
        }
    }

    /// Replace DXF caret controls. A value with no `^` is returned unchanged.
    fn process_string_value(&self, value: String) -> String {
        if memchr::memchr(b'^', value.as_bytes()).is_none() {
            return value;
        }
        value
            .replace("^J", "\n")
            .replace("^M", "\r")
            .replace("^I", "\t")
            .replace("^ ", "^")
    }
}

impl<R: Read + Seek> DxfStreamReader for DxfTextReader<R> {
    fn read_pair(&mut self) -> Result<Option<DxfCodePair>> {
        // If we have a peeked pair, return it
        if let Some(pair) = self.peeked_pair.take() {
            return Ok(Some(pair));
        }

        self.read_pair_internal()
    }

    fn peek_code(&mut self) -> Result<Option<i32>> {
        // If we already have a peeked pair, return its code
        if let Some(ref pair) = self.peeked_pair {
            return Ok(Some(pair.code));
        }

        // Read the next pair and store it
        if let Some(pair) = self.read_pair_internal()? {
            let code = pair.code;
            self.peeked_pair = Some(pair);
            Ok(Some(code))
        } else {
            Ok(None)
        }
    }

    fn push_back(&mut self, pair: DxfCodePair) {
        self.peeked_pair = Some(pair);
    }

    fn reset(&mut self) -> Result<()> {
        self.reader.seek(SeekFrom::Start(0))?;
        self.line_number = 0;
        self.stream_offset = 0;
        self.peeked_pair = None;
        self.context = DxfStreamContext::default();
        Ok(())
    }

    fn set_encoding(&mut self, encoding: LegacyEncoding) {
        self.encoding = Some(encoding);
    }

    fn diagnostic_context(&self) -> DxfStreamContext {
        self.context.clone()
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::Entity;
    use std::io::Cursor;

    #[test]
    fn a_group_code_that_is_not_utf8_names_the_byte() {
        let cursor = Cursor::new(b"1\xFF\nX\n".as_slice());
        let mut reader = DxfTextReader::new(BufReader::new(cursor)).unwrap();
        let error = reader.read_pair().unwrap_err().to_string();
        assert!(error.contains("from index 1"), "{error}");
    }

    #[test]
    fn test_read_simple_pair() {
        let data = "0\nSECTION\n";
        let cursor = Cursor::new(data.as_bytes());
        let buf_reader = BufReader::new(cursor);
        let mut reader = DxfTextReader::new(buf_reader).unwrap();

        let pair = reader.read_pair().unwrap().unwrap();
        assert_eq!(pair.code, 0);
        assert_eq!(pair.value_string, "SECTION");
    }

    #[test]
    fn test_read_integer_pair() {
        let data = "70\n42\n";
        let cursor = Cursor::new(data.as_bytes());
        let buf_reader = BufReader::new(cursor);
        let mut reader = DxfTextReader::new(buf_reader).unwrap();

        let pair = reader.read_pair().unwrap().unwrap();
        assert_eq!(pair.code, 70);
        assert_eq!(pair.as_int(), Some(42));
    }

    #[test]
    fn test_read_double_pair() {
        let data = "10\n123.456\n";
        let cursor = Cursor::new(data.as_bytes());
        let buf_reader = BufReader::new(cursor);
        let mut reader = DxfTextReader::new(buf_reader).unwrap();

        let pair = reader.read_pair().unwrap().unwrap();
        assert_eq!(pair.code, 10);
        assert_eq!(pair.as_double(), Some(123.456));
    }

    #[test]
    fn test_peek_code() {
        let data = "0\nSECTION\n2\nHEADER\n";
        let cursor = Cursor::new(data.as_bytes());
        let buf_reader = BufReader::new(cursor);
        let mut reader = DxfTextReader::new(buf_reader).unwrap();

        // Peek should return 0
        assert_eq!(reader.peek_code().unwrap(), Some(0));

        // Read should return the same pair
        let pair = reader.read_pair().unwrap().unwrap();
        assert_eq!(pair.code, 0);

        // Next peek should return 2
        assert_eq!(reader.peek_code().unwrap(), Some(2));
    }

    #[test]
    fn test_special_characters() {
        let data = "1\nLine1^JLine2^MLine3\n";
        let cursor = Cursor::new(data.as_bytes());
        let buf_reader = BufReader::new(cursor);
        let mut reader = DxfTextReader::new(buf_reader).unwrap();

        let pair = reader.read_pair().unwrap().unwrap();
        assert_eq!(pair.value_string, "Line1\nLine2\rLine3");
    }

    fn pair_from(data: &[u8]) -> DxfCodePair {
        let mut reader = DxfTextReader::new(BufReader::new(Cursor::new(data))).unwrap();
        reader.read_pair().unwrap().unwrap()
    }

    fn pair_with_encoding(data: &[u8], encoding: LegacyEncoding) -> DxfCodePair {
        let mut reader = DxfTextReader::new(BufReader::new(Cursor::new(data))).unwrap();
        reader.set_encoding(encoding);
        reader.read_pair().unwrap().unwrap()
    }

    #[test]
    fn parse_i32_ascii_accepts_plain_group_codes() {
        assert_eq!(parse_i32_ascii(b"42"), Some(42));
        assert_eq!(parse_i32_ascii(b"  -17\t"), Some(-17));
        assert_eq!(parse_i32_ascii(b"+8"), Some(8));
        assert_eq!(parse_i32_ascii(b"007"), Some(7));
        assert_eq!(parse_i32_ascii(b"2147483647"), Some(i32::MAX));
        assert_eq!(parse_i32_ascii(b"-2147483648"), Some(i32::MIN));
        assert_eq!(parse_i32_ascii(b"+0"), Some(0));
        assert_eq!(parse_i32_ascii(b"-0"), Some(0));
    }

    #[test]
    fn parse_i32_ascii_rejects_what_is_not_a_group_code() {
        for text in [
            "",
            "   ",
            "+",
            "-",
            "1.5",
            "1a",
            "12 3",
            "2147483648",
            "-2147483649",
            "0x10",
        ] {
            assert_eq!(parse_i32_ascii(text.as_bytes()), None, "{text}");
        }
    }

    #[test]
    fn decode_line_buf_to_string_covers_utf8_latin1_and_a_code_page() {
        let mut reader = DxfTextReader::new(BufReader::new(Cursor::new(b"".as_slice()))).unwrap();
        reader.line_buf = Vec::with_capacity(128);
        reader.line_buf.extend_from_slice(b"SECTION");
        assert_eq!(reader.decode_line_buf_to_string(), "SECTION");
        assert!(reader.line_buf.capacity() >= 128);

        reader.line_buf.clear();
        reader.line_buf.extend_from_slice(b"A\xFF");
        assert_eq!(reader.decode_line_buf_to_string(), "A\u{00FF}");
        assert!(reader.line_buf.capacity() >= 128);

        reader.encoding = Some(encoding_rs::WINDOWS_1252.into());
        reader.line_buf.clear();
        reader.line_buf.push(0x80);
        assert_eq!(reader.decode_line_buf_to_string(), "\u{20AC}");
        assert!(reader.line_buf.capacity() >= 128);

        reader.encoding = None;
        reader.line_buf.clear();
        reader.line_buf.extend_from_slice(br"caf\U+00E9");
        assert_eq!(reader.decode_line_buf_to_string(), "caf\u{00E9}");
    }

    #[test]
    fn cif_escapes_follow_the_active_code_page() {
        let data = b"1\ncaf\\U+00E9\n";
        assert_eq!(pair_from(data).value_string, "caf\u{00E9}");
        assert_eq!(
            pair_with_encoding(data, encoding_rs::UTF_8.into()).value_string,
            r"caf\U+00E9"
        );
        assert_eq!(
            pair_with_encoding(data, encoding_rs::WINDOWS_1252.into()).value_string,
            "caf\u{00E9}"
        );
    }

    #[test]
    fn a_code_page_decodes_a_string_and_bare_bytes_stay_latin1() {
        let coded = pair_with_encoding(b"1\n\x80\n", encoding_rs::WINDOWS_1252.into());
        assert_eq!(coded.value_string, "\u{20AC}");
        assert_eq!(pair_from(b"1\nA\xFFB\n").value_string, "A\u{00FF}B");
    }

    #[test]
    fn caret_controls_expand() {
        assert_eq!(pair_from(b"1\nA^IB^ C\n").value_string, "A\tB^C");
        assert_eq!(pair_from(b"1\nLAYER\n").value_string, "LAYER");
    }

    #[test]
    fn plain_ascii_numbers_match_code_pair_new_and_keep_their_text() {
        let samples: &[(&[u8], i32, &str)] = &[
            (b"10\n  -1.25e1 \n", 10, "  -1.25e1 "),
            (b"70\n42\n", 70, "42"),
            (b"160\n9223372036854775807\n", 160, "9223372036854775807"),
            (b"280\n255\n", 280, "255"),
            (b"290\n0\n", 290, "0"),
            (b"290\n2\n", 290, "2"),
            (b"420\n3271526400\n", 420, "3271526400"),
            (b"420\n-1023440896\n", 420, "-1023440896"),
            (b"421\n16746496\n", 421, "16746496"),
        ];
        for (data, code, text) in samples {
            let pair = pair_from(data);
            let expected = DxfCodePair::new(*code, (*text).to_string());
            assert_eq!(
                pair.code,
                expected.code,
                "{}",
                String::from_utf8_lossy(data)
            );
            assert_eq!(pair.value_string, expected.value_string);
            assert_eq!(pair.as_int(), expected.as_int());
            assert_eq!(pair.as_i32(), expected.as_i32());
            assert_eq!(pair.as_i32_bits(), expected.as_i32_bits());
            assert_eq!(pair.as_double(), expected.as_double());
            assert_eq!(pair.as_bool(), expected.as_bool());
        }
    }

    #[test]
    fn a_numeric_group_that_does_not_parse_keeps_the_text() {
        let overflow = pair_from(b"160\n9223372036854775808\n");
        assert_eq!(overflow.value_string, "9223372036854775808");
        assert_eq!(overflow.as_int(), None);

        let caret = pair_from(b"70\n4^J2\n");
        assert_eq!(caret.value_string, "4\n2");
        assert_eq!(caret.as_int(), None);
    }

    #[test]
    fn a_handle_stays_text() {
        let pair = pair_from(b"5\n1A2B\n");
        assert_eq!(pair.value_string, "1A2B");
        assert_eq!(pair.as_handle(), Some(0x1A2B));
        assert_eq!(pair.as_int(), None);
    }

    #[test]
    fn spaced_and_crlf_group_codes_parse() {
        let pair = pair_from(b"  70 \r\n  42 \r\n");
        assert_eq!(pair.code, 70);
        assert_eq!(pair.value_string, "  42 ");
        assert_eq!(pair.as_int(), Some(42));
    }

    #[test]
    fn a_group_code_with_a_unicode_space_still_parses() {
        let pair = pair_from("\u{00A0}70\n42\n".as_bytes());
        assert_eq!(pair.code, 70);
        assert_eq!(pair.value_string, "42");
        assert_eq!(pair.as_int(), Some(42));
    }

    #[test]
    fn eof_after_a_group_code_is_an_error() {
        let mut reader =
            DxfTextReader::new(BufReader::new(Cursor::new(b"70\n".as_slice()))).unwrap();
        let error = reader.read_pair().unwrap_err().to_string();
        assert!(error.contains("Unexpected EOF after code 70"), "{error}");
    }

    #[test]
    fn a_group_code_that_is_not_a_number_names_the_text() {
        let mut reader =
            DxfTextReader::new(BufReader::new(Cursor::new(b"ABC\n1\n".as_slice()))).unwrap();
        let error = reader.read_pair().unwrap_err().to_string();
        assert!(error.contains("Invalid DXF code"), "{error}");
        assert!(error.contains("ABC"), "{error}");
    }

    #[test]
    fn successive_pairs_keep_reading_after_a_plain_number() {
        let mut reader = DxfTextReader::new(BufReader::new(Cursor::new(
            b"10\n1.5\n1\nName\n20\n2.5\n".as_slice(),
        )))
        .unwrap();
        let first = reader.read_pair().unwrap().unwrap();
        assert_eq!(first.as_double(), Some(1.5));
        let second = reader.read_pair().unwrap().unwrap();
        assert_eq!(second.value_string, "Name");
        let third = reader.read_pair().unwrap().unwrap();
        assert_eq!(third.code, 20);
        assert_eq!(third.as_double(), Some(2.5));
        assert!(reader.read_pair().unwrap().is_none());
    }

    fn read_drawing(bytes: &[u8]) -> crate::CadDocument {
        crate::DxfReader::from_reader(Cursor::new(bytes.to_vec()))
            .expect("DXF reader")
            .read()
            .expect("DXF read")
    }

    #[test]
    fn mtext_true_color_and_raw_codes_keep_the_original_numeric_text() {
        let dxf = "\
0
SECTION
2
ENTITIES
0
LINE
8
0
420
3271526400
10
0
20
0
30
0
11
3
21
4
31
0
0
LWPOLYLINE
8
0
90
2
70
1
10
0
20
0
10
5
20
6
0
MTEXT
8
0
10
1.5
20
2.5
30
0
40
2.5
1
Line1^JLine2
90
1
63
1
421
3271526400
0
MYCUST
8
Notes
1
payload
10
  12.5
70
7
420
16746496
0
ENDSEC
0
EOF
";
        let document = read_drawing(dxf.as_bytes());
        let mut saw_line = false;
        let mut saw_poly = false;
        let mut saw_mtext = false;
        let mut saw_custom = false;
        for entity in document.entities() {
            match entity {
                crate::entities::EntityType::Line(line) => {
                    assert_eq!(line.start, crate::Vector3::new(0.0, 0.0, 0.0));
                    assert_eq!(line.end, crate::Vector3::new(3.0, 4.0, 0.0));
                    assert_eq!(
                        line.common.color,
                        crate::Color::Rgb {
                            r: 255,
                            g: 136,
                            b: 0
                        }
                    );
                    saw_line = true;
                }
                crate::entities::EntityType::LwPolyline(poly) => {
                    assert_eq!(poly.vertices.len(), 2);
                    assert_eq!(poly.vertices[0].location.x, 0.0);
                    assert_eq!(poly.vertices[0].location.y, 0.0);
                    assert_eq!(poly.vertices[1].location.x, 5.0);
                    assert_eq!(poly.vertices[1].location.y, 6.0);
                    saw_poly = true;
                }
                crate::entities::EntityType::MText(mtext) => {
                    assert_eq!(mtext.value, "Line1\nLine2");
                    assert_eq!(mtext.background_fill_flags, 1);
                    assert_eq!(
                        mtext.background_color,
                        crate::Color::Rgb {
                            r: 255,
                            g: 136,
                            b: 0
                        }
                    );
                    saw_mtext = true;
                }
                crate::entities::EntityType::Unknown(custom) => {
                    assert_eq!(custom.dxf_name, "MYCUST");
                    assert_eq!(custom.common.layer, "Notes");
                    assert_eq!(
                        custom.common.color,
                        crate::Color::Rgb {
                            r: 255,
                            g: 136,
                            b: 0
                        }
                    );
                    assert_eq!(
                        custom.raw_dxf_codes.as_deref(),
                        Some(
                            [
                                (1, "payload".to_string()),
                                (10, "  12.5".to_string()),
                                (70, "7".to_string()),
                            ]
                            .as_slice()
                        )
                    );
                    saw_custom = true;
                }
                other => panic!("unexpected entity {}", other.entity_type()),
            }
        }
        assert!(saw_line && saw_poly && saw_mtext && saw_custom);
    }

    #[test]
    fn a_legacy_code_page_and_a_utf8_fallback_reach_text_entities() {
        let mut legacy = b"\
0
SECTION
2
HEADER
9
$ACADVER
1
AC1015
9
$DWGCODEPAGE
3
ANSI_1252
0
ENDSEC
0
SECTION
2
ENTITIES
0
TEXT
8
0
10
0
20
0
30
0
40
2.5
1
caf"
        .to_vec();
        legacy.push(0xE9);
        legacy.extend_from_slice(
            b"
0
ENDSEC
0
EOF
",
        );
        let legacy_doc = read_drawing(&legacy);
        let text = legacy_doc.entities().next().expect("legacy text");
        let crate::entities::EntityType::Text(text) = text else {
            panic!("expected TEXT");
        };
        assert_eq!(text.value, "caf\u{00E9}");

        let mut bare = b"\
0
SECTION
2
ENTITIES
0
TEXT
8
0
10
0
20
0
30
0
40
2.5
1
A"
        .to_vec();
        bare.push(0xFF);
        bare.extend_from_slice(
            b"B
0
ENDSEC
0
EOF
",
        );
        let bare_doc = read_drawing(&bare);
        let text = bare_doc.entities().next().expect("fallback text");
        let crate::entities::EntityType::Text(text) = text else {
            panic!("expected TEXT");
        };
        assert_eq!(text.value, "A\u{00FF}B");
    }
}
