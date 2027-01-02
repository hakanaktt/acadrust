//! Records written down as text, one value after the other.
//!
//! The text holds the values of a record in stored order, without the version
//! numbers and the empty name every owned object starts with. Each value takes
//! the form its layout calls for:
//!
//! | Form | Value |
//! |---|---|
//! | `1`, `0.05`, `0.05m` | a number; `m` says it is in metres |
//! | `1,2` `1,2,3` | a pair, a point |
//! | `"text"` | a text |
//! | `#C3000002` | a colour by its stored number; left out, it is by layer |
//! | `@31`, `@31/4` | a reference to handle 31 (decimal), of kind 4 rather than 5 |
//! | `-` | an optional object that is not there |
//! | `(Class ...)` | an optional object |
//! | `(...)` | an object whose layout names its class |
//! | `[(Class ...) ...]` | an array of objects, or of more such arrays |
//!
//! Values left out at the end of an object are zero, empty or absent.

use super::{invalid, AecClassTag, AecField, AecRecord, AecValue, Kind, Layouts, Scope, Walk, Whole};
use crate::error::DxfError;
use crate::types::{Handle, Vector2, Vector3};
use std::collections::HashMap;

/// The version the records are written in.
const VERSION: i16 = 80;
const ARRAY: &str = "AecImpArray";

/// The record of `class_name` that `text` describes, with `metre` drawing
/// units to the metre.
pub(in crate::classes) fn from_text(class_name: &str, text: &str, metre: f64) -> Result<AecRecord, DxfError> {
    from_text_with(class_name, text, metre, HashMap::new())
}

/// `text` as [`from_text`] takes it.
pub(in crate::classes) fn quoted(text: &str) -> String {
    format!("\"{}\"", text.replace('\\', "\\\\").replace('"', "\\\""))
}

/// [`from_text`] for a layout that depends on numbers of the drawing, given
/// by their names with `$`.
pub(in crate::classes) fn from_text_with(
    class_name: &str,
    text: &str,
    metre: f64,
    values: HashMap<&'static str, i32>,
) -> Result<AecRecord, DxfError> {
    let whole = Whole { class_name: class_name.to_string(), last_version: VERSION, values };
    let layouts = Layouts::of(class_name)?;
    let mut writing = Writing { rest: text, metre, blank: false, layouts, whole };
    let record = writing.object(class_name, AecClassTag::Implied)?;
    match writing.peek() {
        None => Ok(record),
        Some(_) => Err(invalid(format!("{class_name} has no place for {}", writing.rest))),
    }
}

struct Writing<'a> {
    rest: &'a str,
    metre: f64,
    /// Nothing more is taken from the text.
    blank: bool,
    layouts: &'static Layouts,
    whole: Whole,
}

impl<'a> Writing<'a> {
    /// The first character of the next value, `None` at the end of an object.
    fn peek(&mut self) -> Option<char> {
        self.rest = self.rest.trim_start();
        self.rest.chars().next().filter(|c| !self.blank && !matches!(c, ')' | ']'))
    }

    fn close(&mut self, with: char) -> Result<(), DxfError> {
        self.rest = self
            .rest
            .trim_start()
            .strip_prefix(with)
            .ok_or_else(|| invalid(format!("expected {with} before {}", self.rest)))?;
        Ok(())
    }

    fn word(&mut self) -> &'a str {
        let end = self.rest.find([' ', '\n', '(', ')', '[', ']']).unwrap_or(self.rest.len());
        let (word, rest) = self.rest.split_at(end);
        self.rest = rest;
        word
    }

    /// The numbers of the next word, zeros when there is none.
    fn numbers<const N: usize>(&mut self) -> Result<[f64; N], DxfError> {
        let mut numbers = [0.0; N];
        if self.peek().is_none() {
            return Ok(numbers);
        }
        let word = self.word();
        let wrong = || invalid(format!("{word} is not a value of its layout"));
        let mut parts = word.split(',');
        for number in &mut numbers {
            let part = parts.next().ok_or_else(wrong)?;
            let (part, by) = part.strip_suffix('m').map_or((part, 1.0), |part| (part, self.metre));
            *number = part.parse::<f64>().ok().ok_or_else(wrong)? * by;
        }
        if parts.next().is_some() { Err(wrong()) } else { Ok(numbers) }
    }

    fn text(&mut self) -> Result<String, DxfError> {
        if self.peek().is_none() {
            return Ok(String::new());
        }
        self.close('"')?;
        let mut text = String::new();
        let mut chars = self.rest.chars();
        while let Some(letter) = chars.next() {
            match letter {
                '"' => {
                    self.rest = chars.as_str();
                    return Ok(text);
                }
                '\\' => text.extend(chars.next()),
                _ => text.push(letter),
            }
        }
        Err(invalid("a text without its closing mark"))
    }

    fn object(&mut self, class: &str, class_tag: AecClassTag) -> Result<AecRecord, DxfError> {
        let number = if let AecClassTag::Number(number) = class_tag { number } else { 0 };
        let mut scope = Scope::new(number);
        let mut fields = Vec::new();
        self.level(class, &mut scope, &mut fields)?;
        Ok(AecRecord { class_name: class.to_string(), class_tag, fields })
    }

    /// An object whose class the layout gives.
    fn named(&mut self, class: &str) -> Result<AecRecord, DxfError> {
        if self.peek().is_none() {
            let blank = std::mem::replace(&mut self.blank, true);
            let object = self.object(class, AecClassTag::Implied);
            self.blank = blank;
            return object;
        }
        if class == ARRAY {
            return self.array();
        }
        self.close('(')?;
        let object = self.object(class, AecClassTag::Implied)?;
        self.close(')')?;
        Ok(object)
    }

    /// An object that says its class.
    fn any(&mut self) -> Result<AecRecord, DxfError> {
        self.close('(')?;
        let class = self.word();
        let object = self.object(class, self.numbered(class))?;
        self.close(')')?;
        Ok(object)
    }

    /// How a record names `class` for an object of any class.
    fn numbered(&self, class: &str) -> AecClassTag {
        let number = self.layouts.numbers.iter().find(|(_, known)| **known == class).map(|(number, _)| *number);
        number.map_or(AecClassTag::Name, AecClassTag::Number)
    }

    fn array(&mut self) -> Result<AecRecord, DxfError> {
        self.close('[')?;
        let mut items = Vec::new();
        while self.peek().is_some() {
            items.push(if self.peek() == Some('[') {
                let class_tag = self.numbered(ARRAY);
                AecRecord { class_tag, ..self.array()? }
            } else {
                self.any()?
            });
        }
        self.close(']')?;
        let field = |value| AecField { name: String::new(), value };
        let mut fields = vec![
            field(AecValue::Version(VERSION)),
            AecField { name: "name".into(), value: AecValue::Text(String::new()) },
            field(AecValue::Version(VERSION)),
            field(AecValue::Long(items.len() as i32)),
        ];
        fields.extend(items.into_iter().map(|item| AecField {
            name: "item".into(),
            value: AecValue::Optional(Some(Box::new(item))),
        }));
        Ok(AecRecord { class_name: ARRAY.into(), class_tag: AecClassTag::Implied, fields })
    }
}

impl Walk for Writing<'_> {
    fn layouts(&self) -> &'static Layouts {
        self.layouts
    }

    fn whole(&mut self) -> &mut Whole {
        &mut self.whole
    }

    fn level(&mut self, class: &str, scope: &mut Scope, fields: &mut Vec<AecField>) -> Result<(), DxfError> {
        let level = self.layouts.levels.get(class).ok_or_else(|| invalid(format!("no layout for class {class}")))?;
        match level.base {
            Some(base) => self.level(base, scope, fields)?,
            None if class == "AecImpObj" => {
                fields.push(AecField { name: String::new(), value: AecValue::Version(VERSION) });
                fields.push(AecField { name: "name".into(), value: AecValue::Text(String::new()) });
                return Ok(());
            }
            None => {}
        }
        self.steps(&level.steps, scope, fields).map(|_| ()).map_err(|error| match error {
            DxfError::Parse(message) if !message.contains(" in Aec") => invalid(format!("{message} in {class}")),
            other => other,
        })
    }

    fn value(&mut self, name: &'static str, kind: Kind) -> Result<AecValue, DxfError> {
        Ok(match kind {
            Kind::Version => AecValue::Version(VERSION),
            Kind::Bit => AecValue::Bit(self.numbers::<1>()?[0] != 0.0),
            Kind::Byte => AecValue::Byte(self.numbers::<1>()?[0] as u8),
            Kind::Short => AecValue::Short(self.numbers::<1>()?[0] as i16),
            Kind::Long => AecValue::Long(self.numbers::<1>()?[0] as i32),
            Kind::Real => AecValue::Real(self.numbers::<1>()?[0]),
            Kind::Pair => {
                let [x, y] = self.numbers()?;
                AecValue::Pair(Vector2::new(x, y))
            }
            Kind::Point => {
                let [x, y, z] = self.numbers()?;
                AecValue::Point(Vector3::new(x, y, z))
            }
            Kind::Text => AecValue::Text(self.text()?),
            Kind::Reference => {
                // The anchor is the one object an entity owns.
                let usual = if name == "anchor" { 3 } else { 5 };
                if self.peek().is_none() {
                    return Ok(AecValue::Reference(Handle::NULL, usual));
                }
                let word = self.word();
                let (handle, kind) = word.split_once('/').map_or((word, None), |(handle, kind)| (handle, Some(kind)));
                let handle = handle.strip_prefix('@').and_then(|handle| handle.parse().ok());
                let kind = kind.map_or(Some(usual), |kind| kind.parse().ok());
                let (Some(handle), Some(kind)) = (handle, kind) else {
                    return Err(invalid(format!("{word} is not a reference")));
                };
                AecValue::Reference(Handle::new(handle), kind)
            }
            Kind::Color if self.peek() == Some('#') => {
                let word = self.word();
                let number = word.get(1..).and_then(|number| u32::from_str_radix(number, 16).ok());
                let number = number.ok_or_else(|| invalid(format!("{word} is not a colour")))?;
                AecValue::Color(0, number as i32, 0, Vec::new())
            }
            Kind::Color => AecValue::Color(256, 0, 0, Vec::new()),
            Kind::Named => {
                let mut object = self.any()?;
                object.class_tag = AecClassTag::Name;
                AecValue::Object(Box::new(object))
            }
            Kind::Any => match self.peek() {
                None => AecValue::Optional(None),
                Some('-') => {
                    self.close('-')?;
                    AecValue::Optional(None)
                }
                Some('[') => {
                    let mut array = self.array()?;
                    array.class_tag = self.numbered(ARRAY);
                    AecValue::Optional(Some(Box::new(array)))
                }
                Some(_) => AecValue::Optional(Some(Box::new(self.any()?))),
            },
            Kind::Optional(class) => match self.peek() {
                None => AecValue::Optional(None),
                Some('-') => {
                    self.close('-')?;
                    AecValue::Optional(None)
                }
                Some(_) => AecValue::Optional(Some(Box::new(self.named(class)?))),
            },
            Kind::Object(class) => AecValue::Object(Box::new(self.named(class)?)),
        })
    }
}
