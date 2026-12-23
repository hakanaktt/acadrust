//! The string a TEXT, ATTRIB or ATTDEF value shows.

use crate::entities::mtext_format::{decode_single_line, SingleLineText};
use crate::io::dxf::code_page;

/// Decodes `value` as single-line text draws it in a drawing of code page
/// `page` (`$DWGCODEPAGE`): `\U+XXXX` and `\M+nxxxx` are the characters they
/// name, `%%nnn` above 127 is character `nnn` of the code page, the other
/// `%%` codes are as [`decode_single_line`] reads them, and a control
/// character (a tab) is a blank.
pub(crate) fn display_text(value: &str, page: &str) -> SingleLineText {
    let escaped;
    let value = if value.contains("\\U+") || value.contains("\\M+") {
        escaped = code_page::decode_legacy_escapes(value);
        escaped.as_str()
    } else {
        value
    };
    let paged;
    let value = if value.contains("%%") {
        paged = page_codes(value, page);
        paged.as_str()
    } else {
        value
    };
    let mut decoded = decode_single_line(value);
    if decoded.text.chars().any(char::is_control) {
        decoded.text = decoded
            .text
            .chars()
            .map(|ch| if ch.is_control() { ' ' } else { ch })
            .collect();
    }
    decoded
}

/// Replaces each `%%nnn` that names a byte above 127 by the character the
/// code page gives that byte.
fn page_codes(value: &str, page: &str) -> String {
    let Some(encoding) = code_page::encoding_from_code_page(page) else {
        return value.to_string();
    };
    let chars: Vec<char> = value.chars().collect();
    let mut out = String::with_capacity(value.len());
    let mut at = 0;
    while at < chars.len() {
        if chars.get(at..at + 2) != Some(&['%', '%']) {
            out.push(chars[at]);
            at += 1;
            continue;
        }
        let digits: String = chars[at + 2..]
            .iter()
            .take(3)
            .take_while(|ch| ch.is_ascii_digit())
            .collect();
        let byte = digits.parse::<u8>().ok().filter(|byte| *byte > 127);
        match byte {
            Some(byte) => {
                let bytes = [byte];
                let (text, _, failed) = encoding.decode(&bytes);
                if failed || text.chars().count() != 1 {
                    out.extend(&chars[at..at + 2 + digits.len()]);
                } else {
                    out.push_str(&text);
                }
                at += 2 + digits.len();
            }
            None => {
                // `%%%` and `%%%%` are one percent sign: keep them whole.
                let run = chars[at..]
                    .iter()
                    .take(4)
                    .take_while(|ch| **ch == '%')
                    .count();
                out.extend(&chars[at..at + run]);
                at += run;
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::display_text;
    use crate::entities::mtext_format::TextLineKind;

    #[test]
    fn unicode_and_multibyte_escapes_are_their_characters() {
        assert_eq!(display_text(r"45\U+00B0", "ANSI_1252").text, "45°");
        assert_eq!(display_text(r"\M+5BCFE", "ANSI_1252").text, "件");
    }

    #[test]
    fn a_character_code_is_read_in_the_code_page() {
        // 225 is á in both pages; 232 is è in 1252 and č in 1250.
        assert_eq!(display_text("%%232", "ANSI_1252").text, "è");
        assert_eq!(display_text("%%232", "ANSI_1250").text, "č");
        assert_eq!(display_text("%%65%%%", "ANSI_1250").text, "A%");
    }

    #[test]
    fn strike_through_code_marks_its_span() {
        let decoded = display_text("A%%kBC%%kD", "ANSI_1252");
        assert_eq!(decoded.text, "ABCD");
        assert_eq!(decoded.lines.len(), 1);
        assert_eq!(decoded.lines[0].kind, TextLineKind::Strikethrough);
        assert_eq!(decoded.lines[0].chars, 1..3);
    }

    #[test]
    fn a_tab_is_a_blank() {
        assert_eq!(display_text("A\tB", "ANSI_1252").text, "A B");
    }
}
