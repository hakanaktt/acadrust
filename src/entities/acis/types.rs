//! ACIS/SAT data types for solid modeler geometry.
//!
//! These types represent the parsed structure of ACIS SAT format data,
//! including the header, entity records, and the B-rep topology/geometry.

use std::fmt;

use super::parser::SatParser;
use super::writer::SatWriter;

// ============================================================================
// SAT Version
// ============================================================================

/// ACIS SAT version number.
///
/// Common versions:
/// - `(4, 0, 0)` → SAT version 400 (ACIS 4.0)
/// - `(7, 0, 0)` → SAT version 700 (ACIS 7.0)
/// - `(21, 0, 0)` → SAT version 21800 (ACIS 21.0)
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SatVersion {
    /// Major version (e.g. 7 for ACIS 7.0).
    pub major: u32,
    /// Minor version (e.g. 0).
    pub minor: u32,
    /// Patch / sub-minor.
    pub patch: u32,
}

impl SatVersion {
    /// Creates a new SAT version.
    pub fn new(major: u32, minor: u32, patch: u32) -> Self {
        Self {
            major,
            minor,
            patch,
        }
    }

    /// ACIS 4.0 — legacy format.
    pub const V4_0: Self = Self {
        major: 4,
        minor: 0,
        patch: 0,
    };
    /// ACIS 7.0 — introduced explicit indices and asmheader.
    pub const V7_0: Self = Self {
        major: 7,
        minor: 0,
        patch: 0,
    };
    /// ACIS 21.0 — modern format.
    pub const V21_0: Self = Self {
        major: 21,
        minor: 0,
        patch: 0,
    };

    /// Returns the SAT version number used in the header line (e.g. 700).
    pub fn sat_version_number(&self) -> u32 {
        self.major * 100 + self.minor * 10 + self.patch
    }

    /// Creates a version from the SAT version number (e.g. 700 → 7.0.0).
    pub fn from_sat_number(num: u32) -> Self {
        Self {
            major: num / 100,
            minor: (num % 100) / 10,
            patch: num % 10,
        }
    }

    /// Returns true if this version uses explicit record indices (7.0+).
    pub fn has_explicit_indices(&self) -> bool {
        self.major >= 7
    }

    /// Returns true if this version uses `@`-prefixed counted strings (7.0+).
    pub fn has_counted_strings(&self) -> bool {
        self.major >= 7
    }

    /// Returns true if this version requires an `asmheader` entity (7.0+).
    pub fn has_asm_header(&self) -> bool {
        self.major >= 7
    }
}

impl Default for SatVersion {
    fn default() -> Self {
        Self::V7_0
    }
}

impl fmt::Display for SatVersion {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

// ============================================================================
// SAT Header
// ============================================================================

/// Header of a SAT file.
///
/// The first 3 lines of a SAT file contain version info, product info,
/// and modeler tolerances.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SatHeader {
    /// ACIS version.
    pub version: SatVersion,
    /// Number of entity records.
    pub num_records: usize,
    /// Number of bodies.
    pub num_bodies: usize,
    /// Whether history data is present.
    pub has_history: bool,
    /// Product identifier string.
    pub product_id: String,
    /// Product version string.
    pub product_version: String,
    /// File creation date string.
    pub date: String,
    /// Spatial resolution (minimum edge length, typically 1e-06).
    pub spatial_resolution: f64,
    /// Normal tolerance (angular tolerance in radians, typically ~1e-07).
    pub normal_tolerance: f64,
    /// Fit tolerance for approximation (ACIS 7.0+, typically 1e-10).
    pub resfit_tolerance: Option<f64>,
}

impl SatHeader {
    /// Creates a default header for ACIS 7.0.
    pub fn new() -> Self {
        Self {
            version: SatVersion::V7_0,
            num_records: 0,
            num_bodies: 0,
            has_history: false,
            product_id: "acadrust".to_string(),
            product_version: "ACIS 7.0".to_string(),
            date: "Thu Jan 01 00:00:00 2023".to_string(),
            spatial_resolution: 10.0,
            normal_tolerance: 9.9999999999999995e-07,
            resfit_tolerance: Some(1e-10),
        }
    }

    /// Creates a header with the specified version.
    pub fn with_version(version: SatVersion) -> Self {
        let mut header = Self::new();
        header.version = version;
        header.product_version = format!("ACIS {}.{}", version.major, version.minor);
        header
    }
}

impl Default for SatHeader {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Entity Pointer
// ============================================================================

/// A pointer/reference to another SAT entity record.
///
/// In SAT text, pointers appear as `$<index>` (e.g. `$3`) or `$-1` for null.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SatPointer(pub i32);

impl SatPointer {
    /// Null pointer (`$-1`).
    pub const NULL: Self = Self(-1);

    /// Creates a pointer to the given record index.
    pub fn new(index: i32) -> Self {
        Self(index)
    }

    /// Returns true if this is a null pointer.
    pub fn is_null(&self) -> bool {
        self.0 < 0
    }

    /// Returns the index, or `None` if null.
    pub fn index(&self) -> Option<usize> {
        if self.0 >= 0 {
            Some(self.0 as usize)
        } else {
            None
        }
    }
}

impl Default for SatPointer {
    fn default() -> Self {
        Self::NULL
    }
}

impl fmt::Display for SatPointer {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "${}", self.0)
    }
}

// ============================================================================
// SAT Token
// ============================================================================

/// A single token in a SAT entity record.
///
/// SAT records consist of a sequence of tokens separated by spaces.
/// Tokens can be entity-type identifiers, pointers, numbers, strings,
/// or enum values.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Deserialize))]
pub enum SatToken {
    /// An identifier/keyword (entity type, sense, etc.).
    Ident(String),
    /// A pointer reference (`$<index>`).
    Pointer(SatPointer),
    /// An integer value.
    Integer(i64),
    /// A floating-point value.
    Float(f64),
    /// A counted string (`@<len> <text>`).
    String(String),
    /// A position/point value `(x y z)`.
    Position(f64, f64, f64),
    /// The boolean true literal.
    True,
    /// The boolean false literal.
    False,
    /// The record terminator `#`.
    Terminator,
    /// An enum-like keyword (forward, reversed, single, double, etc.).
    Enum(String),
    /// A losslessly preserved SAB token. `data` contains every byte after
    /// `tag`, including any length prefix, exactly as it appeared in the
    /// binary stream.
    Sab {
        /// SAB type tag.
        tag: u8,
        /// Raw tag payload.
        data: Vec<u8>,
    },
}

/// Serde representation for [`SatToken`].
///
/// SAB tags retain their raw bytes in memory so a SAB writer can reproduce
/// them exactly. JSON consumers, however, historically saw the corresponding
/// semantic SAT token. Unsupported or malformed tags remain raw `Sab` values.
#[cfg(feature = "serde")]
#[derive(serde::Serialize)]
enum SatTokenJson<'a> {
    Ident(&'a str),
    Pointer(SatPointer),
    Integer(i64),
    Float(f64),
    String(&'a str),
    Position(f64, f64, f64),
    True,
    False,
    Terminator,
    Enum(&'a str),
    Sab { tag: u8, data: &'a [u8] },
}

#[cfg(feature = "serde")]
impl serde::Serialize for SatToken {
    fn serialize<S>(&self, serializer: S) -> Result<S::Ok, S::Error>
    where
        S: serde::Serializer,
    {
        let token = match self {
            Self::Ident(value) => SatTokenJson::Ident(value),
            Self::Pointer(value) => SatTokenJson::Pointer(*value),
            Self::Integer(value) => SatTokenJson::Integer(*value),
            Self::Float(value) => SatTokenJson::Float(*value),
            Self::String(value) => SatTokenJson::String(value),
            Self::Position(x, y, z) => SatTokenJson::Position(*x, *y, *z),
            Self::True => SatTokenJson::True,
            Self::False => SatTokenJson::False,
            Self::Terminator => SatTokenJson::Terminator,
            Self::Enum(value) => SatTokenJson::Enum(value),
            Self::Sab { tag, data } => self.semantic_json_token(*tag, data),
        };
        serde::Serialize::serialize(&token, serializer)
    }
}

impl SatToken {
    #[cfg(feature = "serde")]
    fn semantic_json_token<'a>(&'a self, tag: u8, data: &'a [u8]) -> SatTokenJson<'a> {
        let raw = || SatTokenJson::Sab { tag, data };

        match tag {
            0x02 | 0x03 | 0x04 | 0x15 | 0x17 => self
                .as_integer()
                .map(SatTokenJson::Integer)
                .unwrap_or_else(raw),
            0x05 | 0x06 => self.as_float().map(SatTokenJson::Float).unwrap_or_else(raw),
            0x07 | 0x08 | 0x09 | 0x12 => sab_string_bytes_exact(tag, data)
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(SatTokenJson::String)
                .unwrap_or_else(raw),
            0x0A if data.is_empty() => SatTokenJson::False,
            0x0B if data.is_empty() => SatTokenJson::True,
            0x0C if data.len() == 4 => SatTokenJson::Pointer(SatPointer::new(i32::from_le_bytes(
                data.try_into().expect("checked pointer length"),
            ))),
            0x0D | 0x0E => sab_string_bytes_exact(tag, data)
                .and_then(|bytes| std::str::from_utf8(bytes).ok())
                .map(SatTokenJson::Ident)
                .unwrap_or_else(raw),
            0x0F if data.is_empty() => SatTokenJson::Ident("{"),
            0x10 if data.is_empty() => SatTokenJson::Ident("}"),
            0x11 if data.is_empty() => SatTokenJson::Terminator,
            0x13 | 0x14 => match self.coordinate_components() {
                Some(([x, y, z], 3)) => SatTokenJson::Position(x, y, z),
                _ => raw(),
            },
            _ => raw(),
        }
    }

    /// Returns the token as a string if it is an identifier.
    pub fn as_ident(&self) -> Option<&str> {
        match self {
            SatToken::Ident(s) | SatToken::Enum(s) => Some(s),
            SatToken::Sab { tag: 0x0F, .. } => Some("{"),
            SatToken::Sab { tag: 0x10, .. } => Some("}"),
            SatToken::Sab { tag, data } => {
                sab_string_bytes(*tag, data).and_then(|bytes| std::str::from_utf8(bytes).ok())
            }
            _ => None,
        }
    }

    /// Returns the token as a pointer if it is one.
    pub fn as_pointer(&self) -> Option<SatPointer> {
        match self {
            SatToken::Pointer(p) => Some(*p),
            _ => None,
        }
    }

    /// Returns the token as an integer if it is one.
    pub fn as_integer(&self) -> Option<i64> {
        match self {
            SatToken::Integer(v) => Some(*v),
            SatToken::Float(v) => exact_integer(*v),
            SatToken::Sab { tag: 0x02, data } if data.len() == 1 => {
                Some(i8::from_le_bytes([data[0]]) as i64)
            }
            SatToken::Sab { tag: 0x03, data } if data.len() == 2 => {
                Some(i16::from_le_bytes([data[0], data[1]]) as i64)
            }
            SatToken::Sab {
                tag: 0x04 | 0x15,
                data,
            } if data.len() == 4 => {
                Some(i32::from_le_bytes([data[0], data[1], data[2], data[3]]) as i64)
            }
            SatToken::Sab { tag: 0x17, data } if data.len() == 8 => Some(i64::from_le_bytes([
                data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
            ])),
            SatToken::Sab { tag: 0x05, data } if data.len() == 4 => {
                exact_integer(f32::from_le_bytes([data[0], data[1], data[2], data[3]]) as f64)
            }
            SatToken::Sab { tag: 0x06, data } if data.len() == 8 => {
                exact_integer(f64::from_le_bytes([
                    data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
                ]))
            }
            _ => None,
        }
    }

    /// Returns the token as a float if it is one.
    pub fn as_float(&self) -> Option<f64> {
        match self {
            SatToken::Float(v) => Some(*v),
            SatToken::Integer(v) => Some(*v as f64),
            SatToken::Sab { tag: 0x02, data } if data.len() == 1 => {
                Some(i8::from_le_bytes([data[0]]) as f64)
            }
            SatToken::Sab { tag: 0x03, data } if data.len() == 2 => {
                Some(i16::from_le_bytes([data[0], data[1]]) as f64)
            }
            SatToken::Sab {
                tag: 0x04 | 0x15,
                data,
            } if data.len() == 4 => {
                Some(i32::from_le_bytes([data[0], data[1], data[2], data[3]]) as f64)
            }
            SatToken::Sab { tag: 0x05, data } if data.len() == 4 => {
                Some(f32::from_le_bytes([data[0], data[1], data[2], data[3]]) as f64)
            }
            SatToken::Sab { tag: 0x06, data } if data.len() == 8 => Some(f64::from_le_bytes([
                data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
            ])),
            SatToken::Sab { tag: 0x17, data } if data.len() == 8 => Some(i64::from_le_bytes([
                data[0], data[1], data[2], data[3], data[4], data[5], data[6], data[7],
            ]) as f64),
            _ => None,
        }
    }

    /// Returns the token as a string value.
    pub fn as_string(&self) -> Option<&str> {
        match self {
            SatToken::String(s) => Some(s),
            SatToken::Sab { tag, data } => {
                sab_string_bytes(*tag, data).and_then(|bytes| std::str::from_utf8(bytes).ok())
            }
            _ => None,
        }
    }

    /// Returns the coordinate components carried by a SAT/SAB vector token.
    ///
    /// The returned length is two for SAB U-V vectors and three for positions
    /// and directions.
    pub fn coordinate_components(&self) -> Option<([f64; 3], usize)> {
        match self {
            SatToken::Position(x, y, z) => Some(([*x, *y, *z], 3)),
            SatToken::Sab {
                tag: 0x13 | 0x14,
                data,
            } if data.len() == 24 => Some((
                [
                    f64::from_le_bytes(data[0..8].try_into().ok()?),
                    f64::from_le_bytes(data[8..16].try_into().ok()?),
                    f64::from_le_bytes(data[16..24].try_into().ok()?),
                ],
                3,
            )),
            SatToken::Sab { tag: 0x16, data } if data.len() == 16 => Some((
                [
                    f64::from_le_bytes(data[0..8].try_into().ok()?),
                    f64::from_le_bytes(data[8..16].try_into().ok()?),
                    0.0,
                ],
                2,
            )),
            _ => None,
        }
    }
}

fn exact_integer(value: f64) -> Option<i64> {
    (value.is_finite()
        && value.fract() == 0.0
        && value >= i64::MIN as f64
        && value <= i64::MAX as f64)
        .then_some(value as i64)
}

fn sab_string_bytes(tag: u8, data: &[u8]) -> Option<&[u8]> {
    let prefix = match tag {
        0x07 | 0x0D | 0x0E => 1,
        0x08 => 2,
        0x09 | 0x12 => 4,
        _ => return None,
    };
    (data.len() >= prefix).then_some(&data[prefix..])
}

#[cfg(feature = "serde")]
fn sab_string_bytes_exact(tag: u8, data: &[u8]) -> Option<&[u8]> {
    let prefix = match tag {
        0x07 | 0x0D | 0x0E => 1,
        0x08 => 2,
        0x09 | 0x12 => 4,
        _ => return None,
    };
    if data.len() < prefix {
        return None;
    }

    let declared_length = match prefix {
        1 => data[0] as usize,
        2 => u16::from_le_bytes(data[..2].try_into().ok()?) as usize,
        4 => u32::from_le_bytes(data[..4].try_into().ok()?) as usize,
        _ => unreachable!(),
    };
    let bytes = &data[prefix..];
    (bytes.len() == declared_length).then_some(bytes)
}

impl fmt::Display for SatToken {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SatToken::Ident(s) => write!(f, "{}", s),
            SatToken::Pointer(p) => write!(f, "{}", p),
            SatToken::Integer(v) => write!(f, "{}", v),
            SatToken::Float(v) => {
                if v.fract() == 0.0 && !v.is_infinite() && !v.is_nan() {
                    write!(f, "{:.1}", v)
                } else {
                    write!(f, "{}", v)
                }
            }
            SatToken::String(s) => write!(f, "@{} {}", s.len(), s),
            SatToken::Position(x, y, z) => write!(f, "{} {} {}", x, y, z),
            SatToken::True => write!(f, "TRUE"),
            SatToken::False => write!(f, "FALSE"),
            SatToken::Terminator => write!(f, "#"),
            SatToken::Enum(s) => write!(f, "{}", s),
            SatToken::Sab { tag, data } => {
                if let Some((values, len)) = self.coordinate_components() {
                    for (index, value) in values[..len].iter().enumerate() {
                        if index != 0 {
                            write!(f, " ")?;
                        }
                        write!(f, "{}", super::writer::format_float(*value))?;
                    }
                    Ok(())
                } else if let Some(value) = self.as_float().filter(|_| matches!(*tag, 0x05 | 0x06))
                {
                    // The ACIS number form, as `SatWriter` writes `SatToken::Float`.
                    write!(f, "{}", super::writer::format_float(value))
                } else if let Some(value) = self.as_integer() {
                    write!(f, "{}", value)
                } else if let Some(value) =
                    sab_string_bytes(*tag, data).and_then(|bytes| std::str::from_utf8(bytes).ok())
                {
                    if matches!(*tag, 0x0D | 0x0E) {
                        write!(f, "{}", value)
                    } else if *tag == 0x12 {
                        // An ASM literal string is the record's own fields
                        // (a `transform` body), not a counted string.
                        write!(f, "{}", value.trim_end())
                    } else {
                        write!(f, "@{} {}", value.len(), value)
                    }
                } else {
                    match *tag {
                        0x0F => write!(f, "{{"),
                        0x10 => write!(f, "}}"),
                        _ => write!(f, "<sab:{:02X}:{}>", tag, data.len()),
                    }
                }
            }
        }
    }
}

// ============================================================================
// SAT Entity Record
// ============================================================================

/// A single entity record in a SAT file.
///
/// Each record represents a topological or geometric entity in the B-rep model.
/// Records are terminated by `#` in the text format.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SatRecord {
    /// Record index (explicit in ACIS 7.0+, implicit/sequential in earlier).
    pub index: i32,
    /// Entity type name (e.g. "body", "face", "plane-surface").
    pub entity_type: String,
    /// Entity sub-type (for entities like "xxx-surface", "xxx-curve").
    pub sub_type: Option<String>,
    /// Attribute pointer (first pointer after entity type).
    pub attribute: SatPointer,
    /// Subtype/ID field (integer after attribute, always -1 for standard entities).
    pub subtype_id: i32,
    /// Remaining tokens in the record (after entity type, attribute, and subtype_id).
    pub tokens: Vec<SatToken>,
    /// Raw text of the record (preserved for roundtrip fidelity).
    pub raw_text: Option<String>,
}

impl SatRecord {
    /// Creates a new empty record.
    pub fn new(index: i32, entity_type: &str) -> Self {
        Self {
            index,
            entity_type: entity_type.to_string(),
            sub_type: None,
            attribute: SatPointer::NULL,
            subtype_id: -1,
            tokens: Vec::new(),
            raw_text: None,
        }
    }

    /// Returns whether this record is the requested ACIS class or derives
    /// from it through a hyphen-separated SAB class name.
    pub fn is_a(&self, entity_type: &str) -> bool {
        self.entity_type == entity_type || base_entity_type(&self.entity_type) == entity_type
    }

    /// Returns all pointer references in this record.
    pub fn pointers(&self) -> Vec<SatPointer> {
        let mut ptrs = vec![self.attribute];
        for token in &self.tokens {
            if let SatToken::Pointer(p) = token {
                ptrs.push(*p);
            }
        }
        ptrs
    }

    /// Returns the token at the given position (0-based, after the attribute).
    pub fn token(&self, index: usize) -> Option<&SatToken> {
        self.tokens.get(index)
    }

    /// Returns the integer value of the token at the given position.
    pub fn token_integer(&self, index: usize) -> Option<i64> {
        self.tokens.get(index).and_then(|t| t.as_integer())
    }

    /// Returns the float value of the token at the given position.
    pub fn token_float(&self, index: usize) -> Option<f64> {
        // Coordinate-aware flat-float indexing. SAT text stores a point/vector
        // as three separate float tokens, so the geometry accessors read
        // px,py,pz / nx,ny,nz at consecutive indices. SAB/ASM (ACAD 2013+)
        // packs each coordinate triple into ONE Position/Direction token, so
        // expand those into three consecutive float slots here. Records with
        // no Position tokens (all SAT, most SAB scalars) index 1:1 as before.
        let mut slot = 0usize;
        for t in &self.tokens {
            if let Some((components, len)) = t.coordinate_components() {
                for &c in &components[..len] {
                    if slot == index {
                        return Some(c);
                    }
                    slot += 1;
                }
            } else {
                if slot == index {
                    return t.as_float();
                }
                slot += 1;
            }
        }
        None
    }

    /// Returns the pointer at the given token position.
    pub fn token_pointer(&self, index: usize) -> Option<SatPointer> {
        self.tokens.get(index).and_then(|t| t.as_pointer())
    }

    /// Pointer by ordinal: the `index`-th pointer token, skipping interleaved
    /// scalar tokens. Most accessors use absolute positions (`token_pointer`)
    /// because ACIS keeps parameters in fixed slots, but a few records gained
    /// an extra scalar field in ASM (ShapeManager, ACAD 2013+) — e.g. a
    /// vertex's tolerance int between its edge and point — where ordinal
    /// indexing stays correct for both ACIS and ASM.
    pub fn nth_pointer(&self, index: usize) -> Option<SatPointer> {
        self.tokens.iter().filter_map(|t| t.as_pointer()).nth(index)
    }

    /// Returns the string value at the given token position.
    pub fn token_string(&self, index: usize) -> Option<&str> {
        self.tokens
            .get(index)
            .and_then(|token| token.as_ident().or_else(|| token.as_string()))
    }

    /// Read an edge/coedge sense from token `index`, accepting both the
    /// keyword form (`forward` / `reversed`, ACIS 4.0+) and the numeric form
    /// pre-4.0 SAT uses (`0` = forward, `1` = reversed) — the latter tokenizes
    /// as an Integer, so `token_string` misses it and every coedge defaults to
    /// forward, collapsing reversed-coedge loops to a duplicate vertex.
    pub fn token_sense(&self, index: usize) -> Sense {
        match self.tokens.get(index) {
            Some(token) if token.as_integer().is_some() => {
                if token.as_integer().unwrap_or(0) != 0 {
                    Sense::Reversed
                } else {
                    Sense::Forward
                }
            }
            _ => self
                .token_string(index)
                .map(Sense::from_str)
                .unwrap_or_default(),
        }
    }
}

impl fmt::Display for SatRecord {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{} {} {}", self.index, self.entity_type, self.attribute)?;
        for token in &self.tokens {
            write!(f, " {}", token)?;
        }
        write!(f, " #")
    }
}

// ============================================================================
// SAT Entity Types (Typed Accessors)
// ============================================================================

/// The sense of a surface normal or curve direction.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Sense {
    /// Forward sense.
    Forward,
    /// Reversed sense.
    Reversed,
}

impl Sense {
    /// Parse from SAT token.
    pub fn from_str(s: &str) -> Self {
        match s {
            // Keyword form (ACIS 4.0+) and the numeric form pre-4.0 SAT uses
            // (0 = forward, 1 = reversed).
            "reversed" | "REVERSED" | "reversed_v" | "REVERSED_V" | "reverse_v" | "REVERSE_V"
            | "1" => Self::Reversed,
            _ => Self::Forward,
        }
    }

    /// Returns the SAT string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Forward => "forward",
            Self::Reversed => "reversed",
        }
    }
}

impl Default for Sense {
    fn default() -> Self {
        Self::Forward
    }
}

/// Surface sidedness.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum Sidedness {
    /// Single-sided surface.
    Single,
    /// Double-sided surface.
    Double,
}

impl Sidedness {
    /// Parse from SAT token.
    pub fn from_str(s: &str) -> Self {
        match s {
            "double" | "DOUBLE" => Self::Double,
            _ => Self::Single,
        }
    }

    /// Returns the SAT string representation.
    pub fn as_str(&self) -> &'static str {
        match self {
            Self::Single => "single",
            Self::Double => "double",
        }
    }
}

impl Default for Sidedness {
    fn default() -> Self {
        Self::Single
    }
}

// ============================================================================
// Typed Entity Accessors
// ============================================================================

/// Accessor for a `body` entity record.
///
/// Body record layout: `body $<attrib> <id> $<next_body> $<lump> $<wire> $<transform>`
#[derive(Debug, Clone)]
pub struct SatBody<'a> {
    record: &'a SatRecord,
}

impl<'a> SatBody<'a> {
    /// Wraps a record as a body entity. Returns None if not a body.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("body") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Pointer to the next body.
    pub fn next_body(&self) -> SatPointer {
        self.record.token_pointer(0).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the first lump.
    pub fn lump(&self) -> SatPointer {
        self.record.token_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the wire body (if any).
    pub fn wire_body(&self) -> SatPointer {
        self.record.token_pointer(2).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the transform.
    pub fn transform(&self) -> SatPointer {
        self.record.token_pointer(3).unwrap_or(SatPointer::NULL)
    }
}

/// Accessor for a `lump` entity record.
///
/// Lump record layout: `lump $<attrib> $<next_lump> $<shell> $<body>`
#[derive(Debug, Clone)]
pub struct SatLump<'a> {
    record: &'a SatRecord,
}

impl<'a> SatLump<'a> {
    /// Wraps a record as a lump entity. Returns None if not a lump.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("lump") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Pointer to the next lump.
    pub fn next_lump(&self) -> SatPointer {
        self.record.token_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the shell.
    pub fn shell(&self) -> SatPointer {
        self.record.token_pointer(2).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the owner body.
    pub fn body(&self) -> SatPointer {
        self.record.token_pointer(3).unwrap_or(SatPointer::NULL)
    }
}

/// Accessor for a `shell` entity record.
///
/// Shell record layout: `shell $<attrib> $<next_shell> $<subshell> $<face> $<wire> $<lump>`
#[derive(Debug, Clone)]
pub struct SatShell<'a> {
    record: &'a SatRecord,
}

impl<'a> SatShell<'a> {
    /// Wraps a record as a shell entity. Returns None if not a shell.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("shell") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Pointer to the next shell.
    pub fn next_shell(&self) -> SatPointer {
        self.record.token_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the subshell.
    pub fn subshell(&self) -> SatPointer {
        self.record.token_pointer(2).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the first face.
    pub fn face(&self) -> SatPointer {
        self.record.token_pointer(3).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the wire.
    pub fn wire(&self) -> SatPointer {
        self.record.token_pointer(4).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the owner lump.
    pub fn lump(&self) -> SatPointer {
        self.record.token_pointer(5).unwrap_or(SatPointer::NULL)
    }
}

/// Accessor for a `subshell` topology record.
///
/// ACIS/ASM releases extend this record differently, so links after the
/// common pattern pointer are exposed by ordinal instead of assigning an
/// unsafe version-specific meaning to them.
#[derive(Debug, Clone)]
pub struct SatSubshell<'a> {
    record: &'a SatRecord,
}

impl<'a> SatSubshell<'a> {
    /// Wraps a record as a subshell entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("subshell") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Pattern-feature pointer introduced in newer ACIS save versions.
    pub fn pattern(&self) -> SatPointer {
        self.record.token_pointer(0).unwrap_or(SatPointer::NULL)
    }

    /// Returns a topology link after the common pattern pointer.
    pub fn link(&self, ordinal: usize) -> SatPointer {
        self.record
            .nth_pointer(ordinal + 1)
            .unwrap_or(SatPointer::NULL)
    }

    /// Underlying lossless record.
    pub fn record(&self) -> &'a SatRecord {
        self.record
    }
}

/// Accessor for a `wire` topology record.
///
/// Wire payloads changed across ACIS/ASM versions. The stable pattern pointer
/// is named; subsequent topology links remain ordinal and lossless.
#[derive(Debug, Clone)]
pub struct SatWire<'a> {
    record: &'a SatRecord,
}

impl<'a> SatWire<'a> {
    /// Wraps a record as a wire entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("wire") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Pattern-feature pointer introduced in newer ACIS save versions.
    pub fn pattern(&self) -> SatPointer {
        self.record.token_pointer(0).unwrap_or(SatPointer::NULL)
    }

    /// Returns a topology link after the common pattern pointer.
    pub fn link(&self, ordinal: usize) -> SatPointer {
        self.record
            .nth_pointer(ordinal + 1)
            .unwrap_or(SatPointer::NULL)
    }

    /// Underlying lossless record.
    pub fn record(&self) -> &'a SatRecord {
        self.record
    }
}

/// Accessor for any class derived from ACIS `attrib`.
///
/// Attribute common data is stable: next attribute, previous attribute and
/// owner pointers, followed by class-specific payload.
#[derive(Debug, Clone)]
pub struct SatAttribute<'a> {
    record: &'a SatRecord,
}

impl<'a> SatAttribute<'a> {
    /// Wraps a derived attribute record.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if classify_entity_type(&record.entity_type) == SatEntityCategory::Attribute {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Next attribute in the owner's attribute chain.
    pub fn next(&self) -> SatPointer {
        self.record.token_pointer(0).unwrap_or(SatPointer::NULL)
    }

    /// Previous attribute in the owner's attribute chain.
    pub fn previous(&self) -> SatPointer {
        self.record.token_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Entity which owns this attribute.
    pub fn owner(&self) -> SatPointer {
        self.record.token_pointer(2).unwrap_or(SatPointer::NULL)
    }

    /// Class-specific payload after the three common attribute links.
    pub fn payload(&self) -> &'a [SatToken] {
        self.record.tokens.get(3..).unwrap_or(&[])
    }

    /// Underlying lossless record.
    pub fn record(&self) -> &'a SatRecord {
        self.record
    }
}

/// Accessor for a `face` entity record.
///
/// Face record layout: `face $<attrib> <id> $<unknown> $<next_face> $<loop> $<shell> $<subshell> $<surface> <sense> <sidedness>`
#[derive(Debug, Clone)]
pub struct SatFace<'a> {
    record: &'a SatRecord,
}

impl<'a> SatFace<'a> {
    /// Wraps a record as a face entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("face") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// First attribute attached to this face.
    pub fn attribute(&self) -> SatPointer {
        self.record.attribute
    }

    /// Underlying lossless face record.
    pub fn record(&self) -> &'a SatRecord {
        self.record
    }

    /// Pointer to the next face.
    pub fn next_face(&self) -> SatPointer {
        self.record.token_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the first loop.
    pub fn first_loop(&self) -> SatPointer {
        self.record.token_pointer(2).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the owner shell.
    pub fn shell(&self) -> SatPointer {
        self.record.token_pointer(3).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the subshell.
    pub fn subshell(&self) -> SatPointer {
        self.record.token_pointer(4).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the surface geometry.
    pub fn surface(&self) -> SatPointer {
        self.record.token_pointer(5).unwrap_or(SatPointer::NULL)
    }

    /// Surface sense.
    pub fn sense(&self) -> Sense {
        self.record
            .token_string(6)
            .map(Sense::from_str)
            .unwrap_or_default()
    }

    /// Surface sidedness.
    pub fn sidedness(&self) -> Sidedness {
        self.record
            .token_string(7)
            .map(Sidedness::from_str)
            .unwrap_or_default()
    }
}

/// Accessor for a `loop` entity record.
///
/// Loop record layout: `loop $<attrib> <id> $<pattern> $<next_loop> $<coedge> $<face>`
///
/// The leading `$<pattern>` pointer is the ACIS pattern-feature reference
/// (present from the PATTERN save version on, NULL in practice). There is no
/// outer-vs-hole / loop-type field: ACIS does not record which loop is the
/// outer boundary and which are holes — the kernel classifies them at runtime
/// from geometry (coedge winding vs the face's outward normal). Consumers must
/// derive the distinction themselves.
#[derive(Debug, Clone)]
pub struct SatLoop<'a> {
    record: &'a SatRecord,
}

impl<'a> SatLoop<'a> {
    /// Wraps a record as a loop entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("loop") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Pointer to the next loop in the face's loop list. The first token is the
    /// ACIS pattern-feature pointer (NULL in practice); the next-loop link is
    /// the second. Loop order is not significant — the outer boundary is not
    /// guaranteed to come first.
    pub fn next_loop(&self) -> SatPointer {
        self.record.token_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the first coedge.
    pub fn first_coedge(&self) -> SatPointer {
        self.record.token_pointer(2).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the owner face.
    pub fn face(&self) -> SatPointer {
        self.record.token_pointer(3).unwrap_or(SatPointer::NULL)
    }
}

/// Accessor for a `coedge` entity record.
///
/// Coedge record layout: `coedge $<attrib> $<next> $<prev> $<partner> $<edge> <sense> $<loop>`
#[derive(Debug, Clone)]
pub struct SatCoedge<'a> {
    record: &'a SatRecord,
}

impl<'a> SatCoedge<'a> {
    /// Wraps a record as a coedge entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("coedge") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Pointer to the next coedge in the loop.
    pub fn next(&self) -> SatPointer {
        self.record.token_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the previous coedge in the loop.
    pub fn prev(&self) -> SatPointer {
        self.record.token_pointer(2).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the partner coedge (on adjacent face).
    pub fn partner(&self) -> SatPointer {
        self.record.token_pointer(3).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the edge.
    pub fn edge(&self) -> SatPointer {
        self.record.token_pointer(4).unwrap_or(SatPointer::NULL)
    }

    /// Sense of this coedge relative to the edge.
    pub fn sense(&self) -> Sense {
        self.record.token_sense(5)
    }

    /// Pointer to the owner loop.
    pub fn owner_loop(&self) -> SatPointer {
        self.record.token_pointer(6).unwrap_or(SatPointer::NULL)
    }

    /// Optional parametric curve on the owner face's surface.
    pub fn pcurve(&self) -> SatPointer {
        self.record.nth_pointer(6).unwrap_or(SatPointer::NULL)
    }
}

/// Accessor for an `edge` entity record.
///
/// Edge record layout:
///
/// * ACIS 6.0 and later: `edge $<attrib> $<start_vertex> <start_param>
///   $<end_vertex> <end_param> $<coedge> $<curve> <sense> ...`
/// * ACIS 4.00: `edge $<attrib> $<start_vertex> $<end_vertex> $<coedge>
///   $<curve> <sense>`, with no parameter range.
///
/// The layout is read from the record itself (a pointer where the start
/// parameter would be), because some data carries one version's header and
/// the other's records.
#[derive(Debug, Clone)]
pub struct SatEdge<'a> {
    record: &'a SatRecord,
}

impl<'a> SatEdge<'a> {
    /// Wraps a record as an edge entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("edge") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// True for the ACIS 4.00 layout, which has no parameter range.
    fn without_parameters(&self) -> bool {
        self.record.token_pointer(2).is_some()
    }

    /// Token position of a field that sits `modern` places in, or two places
    /// earlier in the ACIS 4.00 layout.
    fn slot(&self, modern: usize) -> usize {
        if self.without_parameters() {
            modern - 2
        } else {
            modern
        }
    }

    /// Pointer to the start vertex.
    pub fn start_vertex(&self) -> SatPointer {
        self.record.token_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Start parameter along the curve, or 0 for an ACIS 4.00 edge; see
    /// [`parameters`](Self::parameters).
    pub fn start_param(&self) -> f64 {
        self.parameters().map_or(0.0, |(start, _)| start)
    }

    /// Pointer to the end vertex.
    pub fn end_vertex(&self) -> SatPointer {
        let slot = if self.without_parameters() { 2 } else { 3 };
        self.record.token_pointer(slot).unwrap_or(SatPointer::NULL)
    }

    /// End parameter along the curve, or 0 for an ACIS 4.00 edge; see
    /// [`parameters`](Self::parameters).
    pub fn end_param(&self) -> f64 {
        self.parameters().map_or(0.0, |(_, end)| end)
    }

    /// Start and end parameters along the curve. `None` for an ACIS 4.00
    /// edge, which stores no range: it runs between its vertices.
    pub fn parameters(&self) -> Option<(f64, f64)> {
        if self.without_parameters() {
            return None;
        }
        Some((
            self.record.token_float(2).unwrap_or(0.0),
            self.record.token_float(4).unwrap_or(0.0),
        ))
    }

    /// Pointer to the first coedge using this edge.
    pub fn coedge(&self) -> SatPointer {
        self.record
            .token_pointer(self.slot(5))
            .unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the curve geometry.
    pub fn curve(&self) -> SatPointer {
        self.record
            .token_pointer(self.slot(6))
            .unwrap_or(SatPointer::NULL)
    }

    /// Edge sense.
    pub fn sense(&self) -> Sense {
        self.record.token_sense(self.slot(7))
    }
}

/// Accessor for a `vertex` entity record.
///
/// Vertex record layout: `vertex $<attrib> $<edge> $<point>`
#[derive(Debug, Clone)]
pub struct SatVertex<'a> {
    record: &'a SatRecord,
}

impl<'a> SatVertex<'a> {
    /// Wraps a record as a vertex entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.is_a("vertex") {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Pointer to the edge.
    pub fn edge(&self) -> SatPointer {
        self.record.nth_pointer(1).unwrap_or(SatPointer::NULL)
    }

    /// Pointer to the point geometry.
    ///
    /// Uses pointer-ordinal indexing so the ASM (ACAD 2013+) vertex layout
    /// `$attr $edge <tolerance:int> $point` resolves the same as the classic
    /// ACIS `$attr $edge $point`.
    pub fn point(&self) -> SatPointer {
        self.record.nth_pointer(2).unwrap_or(SatPointer::NULL)
    }
}

// ============================================================================
// Geometry Entity Accessors
// ============================================================================

/// Accessor for a `point` entity record.
///
/// Point record layout: `point $<attrib> <x> <y> <z>`
#[derive(Debug, Clone)]
pub struct SatPoint<'a> {
    record: &'a SatRecord,
}

impl<'a> SatPoint<'a> {
    /// Wraps a record as a point entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "point" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Returns the coordinates as (x, y, z).
    pub fn position(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(1).unwrap_or(0.0);
        let y = self.record.token_float(2).unwrap_or(0.0);
        let z = self.record.token_float(3).unwrap_or(0.0);
        (x, y, z)
    }
}

/// Accessor for a `straight-curve` entity record.
///
/// Straight-curve layout: `straight-curve $<attrib> <px> <py> <pz> <dx> <dy> <dz> ...`
#[derive(Debug, Clone)]
pub struct SatStraightCurve<'a> {
    record: &'a SatRecord,
}

impl<'a> SatStraightCurve<'a> {
    /// Wraps a record as a straight-curve entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "straight-curve" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Root point (position on the line).
    pub fn root_point(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(1).unwrap_or(0.0);
        let y = self.record.token_float(2).unwrap_or(0.0);
        let z = self.record.token_float(3).unwrap_or(0.0);
        (x, y, z)
    }

    /// Direction vector.
    pub fn direction(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(4).unwrap_or(0.0);
        let y = self.record.token_float(5).unwrap_or(0.0);
        let z = self.record.token_float(6).unwrap_or(1.0);
        (x, y, z)
    }
}

/// Accessor for an `ellipse-curve` entity record.
///
/// Ellipse-curve layout: `ellipse-curve $<attrib> <cx> <cy> <cz> <nx> <ny> <nz> <major_x> <major_y> <major_z> <ratio> ...`
#[derive(Debug, Clone)]
pub struct SatEllipseCurve<'a> {
    record: &'a SatRecord,
}

impl<'a> SatEllipseCurve<'a> {
    /// Wraps a record as an ellipse-curve entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "ellipse-curve" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Center point.
    pub fn center(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(1).unwrap_or(0.0);
        let y = self.record.token_float(2).unwrap_or(0.0);
        let z = self.record.token_float(3).unwrap_or(0.0);
        (x, y, z)
    }

    /// Normal vector.
    pub fn normal(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(4).unwrap_or(0.0);
        let y = self.record.token_float(5).unwrap_or(0.0);
        let z = self.record.token_float(6).unwrap_or(1.0);
        (x, y, z)
    }

    /// Major axis direction.
    pub fn major_axis(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(7).unwrap_or(1.0);
        let y = self.record.token_float(8).unwrap_or(0.0);
        let z = self.record.token_float(9).unwrap_or(0.0);
        (x, y, z)
    }

    /// Ratio of minor to major axis.
    pub fn ratio(&self) -> f64 {
        self.record.token_float(10).unwrap_or(1.0)
    }
}

/// Accessor for `intcurve-curve`, `bs3-curve` and `exactcur-curve` records.
/// Their geometry is an embedded `nubs` or rational `nurbs` block:
/// `... <degree> <form> <n_knots> [<knot> <mult>]* [<x> <y> <z> [w]]* ...`.
/// Straight and elliptic edges have their own dedicated accessors; this covers
/// the general spline edges (fillet/blend boundaries), which otherwise decode
/// to nothing and leave a face un-trimmable.
#[derive(Debug, Clone)]
pub struct SatIntCurve<'a> {
    record: &'a SatRecord,
}

/// Direct bs3-curve records use the interpolated-curve B-spline accessor.
pub type SatBs3Curve<'a> = SatIntCurve<'a>;

impl<'a> SatIntCurve<'a> {
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        let entity_type = record.entity_type.as_str();
        if matches!(
            entity_type,
            "intcurve-curve" | "bs3-curve" | "exactcur-curve"
        ) || entity_type.ends_with("-intcurve-curve")
            || entity_type.ends_with("-bs3-curve")
            || entity_type.ends_with("-exactcur-curve")
        {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Sense of the curve against its B-spline (the token after the history
    /// pointer, `forward` or `reversed`). A `reversed` intcurve runs against
    /// its spline: curve parameter t is spline parameter −t.
    pub fn sense(&self) -> Sense {
        self.record.token_sense(1)
    }

    /// Parse the embedded spline block into homogeneous control points.
    pub fn bspline(&self) -> Option<(usize, Vec<f64>, Vec<[f64; 4]>)> {
        decode_bspline_curve(&self.record.tokens)
    }

    /// Parse an inline or shared spline definition.
    pub fn bspline_in(&self, document: &SatDocument) -> Option<(usize, Vec<f64>, Vec<[f64; 4]>)> {
        self.bspline().or_else(|| {
            let reference = subtype_reference(&self.record.tokens)?;
            decode_bspline_curve(document.subtype_tokens(reference)?)
        })
    }

    pub fn support_in(
        &self,
        document: &SatDocument,
    ) -> Option<(SatBSplineSurface, (usize, Vec<f64>, Vec<[f64; 3]>), f64)> {
        let open = self
            .record
            .tokens
            .iter()
            .position(|token| token.as_ident() == Some("{"))?;
        let tokens = subtype_definition(document, &self.record.tokens, open)?;
        let mut depth = 0usize;
        let mut surface = None;
        for (index, token) in tokens.iter().enumerate().skip(1) {
            match token.as_ident() {
                Some("{") => depth += 1,
                Some("}") => depth = depth.checked_sub(1)?,
                Some(ident) if depth == 0 && is_surface_kind(ident) => {
                    surface = Some(index);
                    break;
                }
                _ => {}
            }
        }
        let surface = surface?;
        if tokens[surface].as_ident() != Some("spline") {
            return None;
        }
        let open = (surface + 1..tokens.len()).find(|&i| tokens[i].as_ident() == Some("{"))?;
        let close = block_close(tokens, open)?;
        let definition = subtype_definition(document, tokens, open)?;
        let surface = decode_spline_definition(document, definition)?;
        // A curve on an offset surface ends with the distance and two flags.
        let offset = if tokens.first()?.as_ident() == Some("off_surf_int_cur") {
            let numbers: Vec<f64> = tokens
                .iter()
                .rev()
                .take(3)
                .map(SatToken::as_float)
                .collect::<Option<_>>()?;
            numbers[2]
        } else {
            0.0
        };
        // The pcurve follows the second surface, which may be a spline of its
        // own: only a block at the top level is the first pcurve.
        let mut depth = 0usize;
        for index in close + 1..tokens.len() {
            match tokens[index].as_ident() {
                Some("{") => depth += 1,
                Some("}") => depth = depth.checked_sub(1)?,
                Some("nubs" | "nurbs") if depth == 0 => {
                    let (degree, knots, controls) = SatPCurve::bspline_at(tokens, index)?;
                    let controls = controls
                        .into_iter()
                        .map(|point| [point[0], point[1], point[3]])
                        .collect();
                    return Some((surface, (degree, knots, controls), offset));
                }
                Some("nullbs") if depth == 0 => return None,
                _ => {}
            }
        }
        None
    }

    /// Whether the spline definition is periodic or closed.
    pub fn is_closed_in(&self, document: &SatDocument) -> bool {
        let tokens = if let Some(reference) = subtype_reference(&self.record.tokens) {
            match document.subtype_tokens(reference) {
                Some(tokens) => tokens,
                None => return false,
            }
        } else {
            &self.record.tokens
        };
        let Some(start) = tokens
            .iter()
            .position(|token| matches!(token.as_ident(), Some("nubs" | "nurbs")))
        else {
            return false;
        };
        tokens.get(start + 2).is_some_and(|token| {
            matches!(token.as_ident(), Some("closed" | "periodic"))
                || token.as_integer().is_some_and(|value| value != 0)
        })
    }

    /// Sample `segs + 1` points evenly along the curve's full valid parameter
    /// range. Empty when the record has no decodable nubs geometry.
    pub fn sample(&self, segs: usize) -> Vec<(f64, f64, f64)> {
        let Some((degree, knots, _)) = self.bspline() else {
            return Vec::new();
        };
        self.sample_range(knots[degree], knots[knots.len() - degree - 1], segs)
    }

    /// Sample `segs + 1` points evenly along `[t0, t1]` — an edge's own
    /// parameter span, so only the used arc of the curve is emitted. The range
    /// is clamped to the curve's valid parameter interval. Empty when the record
    /// has no decodable nubs geometry or the span is degenerate.
    pub fn sample_range(&self, t0: f64, t1: f64, segs: usize) -> Vec<(f64, f64, f64)> {
        let Some((degree, knots, ctrl)) = self.bspline() else {
            return Vec::new();
        };
        let segs = segs.max(1);
        let (lo, hi) = (knots[degree], knots[knots.len() - degree - 1]);
        let (a, b) = (t0.min(t1).max(lo), t0.max(t1).min(hi));
        if !(b > a) {
            return Vec::new();
        }
        (0..=segs)
            .map(|s| {
                let t = a + (b - a) * (s as f64 / segs as f64);
                let p = de_boor_homogeneous(degree, &knots, &ctrl, t);
                let w = if p[3].abs() > 1e-12 { p[3] } else { 1.0 };
                (p[0] / w, p[1] / w, p[2] / w)
            })
            .collect()
    }
}

/// The highest spline degree a record may give; ACIS splines stay far
/// below it.
const MAX_SPLINE_DEGREE: usize = 64;

/// A spline degree as read: refused when negative or above
/// [`MAX_SPLINE_DEGREE`].
fn spline_degree(token: &SatToken) -> Option<usize> {
    usize::try_from(token.as_integer()?).ok().filter(|d| *d <= MAX_SPLINE_DEGREE)
}

/// `count` knots of a degree-`degree` spline from `position` on, each a
/// value and its multiplicity: refused when the count exceeds the tokens
/// left or a multiplicity exceeds `degree + 1`, so a damaged record cannot
/// ask for unbounded memory. `position` ends after the last knot.
fn read_knots(tokens: &[SatToken], position: &mut usize, count: i64, degree: usize) -> Option<Vec<f64>> {
    let count = usize::try_from(count).ok()?;
    (count <= tokens.len().saturating_sub(*position) / 2).then_some(())?;
    let mut knots = Vec::new();
    for _ in 0..count {
        let value = tokens.get(*position)?.as_float()?;
        let multiplicity = usize::try_from(tokens.get(*position + 1)?.as_integer()?).ok()?;
        (multiplicity <= degree + 1).then_some(())?;
        knots.extend(std::iter::repeat(value).take(multiplicity));
        *position += 2;
    }
    Some(knots)
}

fn decode_bspline_curve(t: &[SatToken]) -> Option<(usize, Vec<f64>, Vec<[f64; 4]>)> {
    // An intcurve saves its spline ahead of its support surfaces and their
    // pcurves. One saved without it (only a knot summary) would otherwise
    // hand its first 2-D pcurve over as the 3-D curve.
    let ni = t.iter().position(|x| {
        x.as_ident()
            .is_some_and(|ident| matches!(ident, "nubs" | "nurbs") || is_surface_kind(ident))
    })?;
    if !matches!(t[ni].as_ident(), Some("nubs" | "nurbs")) {
        return None;
    }
    let rational = t.get(ni)?.as_ident() == Some("nurbs");
    let degree = spline_degree(t.get(ni + 1)?)?;
    // t[ni + 2] is the curve form/closure flag.
    let mut i = ni + 4;
    let mut knots = read_knots(t, &mut i, t.get(ni + 3)?.as_integer()?, degree)?;
    if knots.len() < 2 {
        return None;
    }
    let stride = if rational { 4 } else { 3 };
    let available = t[i..]
        .iter()
        .take_while(|token| token.as_float().is_some())
        .count()
        / stride;
    let base_ctrl = knots.len().checked_sub(degree + 1)?;
    let n_ctrl = if available >= base_ctrl + 2 {
        let first = *knots.first()?;
        let last = *knots.last()?;
        knots.insert(0, first);
        knots.push(last);
        base_ctrl + 2
    } else {
        base_ctrl
    };
    if n_ctrl <= degree {
        return None;
    }
    let mut ctrl: Vec<[f64; 4]> = Vec::with_capacity(n_ctrl);
    for _ in 0..n_ctrl {
        let x = t.get(i)?.as_float()?;
        let y = t.get(i + 1)?.as_float()?;
        let z = t.get(i + 2)?.as_float()?;
        if rational {
            let w = t.get(i + 3)?.as_float()?;
            ctrl.push([x * w, y * w, z * w, w]);
            i += 4;
        } else {
            ctrl.push([x, y, z, 1.0]);
            i += 3;
        }
    }
    Some((degree, knots, ctrl))
}

/// Accessor for a `pcurve` entity: a 2-D B-spline in surface UV space.
#[derive(Debug, Clone)]
pub struct SatPCurve<'a> {
    record: &'a SatRecord,
}

impl<'a> SatPCurve<'a> {
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "pcurve" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Direction of an explicit pcurve relative to its underlying UV spline.
    pub fn sense(&self) -> Sense {
        match self.record.tokens.get(2) {
            Some(SatToken::False | SatToken::Sab { tag: 0x0A, .. }) => Sense::Reversed,
            Some(SatToken::True | SatToken::Sab { tag: 0x0B, .. }) => Sense::Forward,
            _ => self.record.token_sense(2),
        }
    }

    fn bspline_at(tokens: &[SatToken], start: usize) -> Option<(usize, Vec<f64>, Vec<[f64; 4]>)> {
        let rational = tokens.get(start)?.as_ident() == Some("nurbs");
        let degree = spline_degree(tokens.get(start + 1)?)?;
        let mut position = start + 4;
        let mut knots = read_knots(tokens, &mut position, tokens.get(start + 3)?.as_integer()?, degree)?;
        if knots.len() < 2 {
            return None;
        }
        let stride = if rational { 3 } else { 2 };
        let available = tokens[position..]
            .iter()
            .take_while(|token| token.as_float().is_some())
            .count()
            / stride;
        let base_count = knots.len().checked_sub(degree + 1)?;
        let control_count = if available >= base_count + 2 {
            let first = *knots.first()?;
            let last = *knots.last()?;
            knots.insert(0, first);
            knots.push(last);
            base_count + 2
        } else {
            base_count
        };
        if control_count <= degree {
            return None;
        }
        let mut control = Vec::with_capacity(control_count);
        for _ in 0..control_count {
            let u = tokens.get(position)?.as_float()?;
            let v = tokens.get(position + 1)?.as_float()?;
            if rational {
                let weight = tokens.get(position + 2)?.as_float()?;
                control.push([u * weight, v * weight, 0.0, weight]);
                position += 3;
            } else {
                control.push([u, v, 0.0, 1.0]);
                position += 2;
            }
        }
        Some((degree, knots, control))
    }

    fn sample_bspline(
        spline: (usize, Vec<f64>, Vec<[f64; 4]>),
        segments: usize,
    ) -> Vec<(f64, f64)> {
        let (degree, knots, control) = spline;
        let start = knots[degree];
        let end = knots[knots.len() - degree - 1];
        if end <= start {
            return Vec::new();
        }
        let segments = segments.max(1);
        (0..=segments)
            .map(|index| {
                let parameter = start + (end - start) * (index as f64 / segments as f64);
                let point = de_boor_homogeneous(degree, &knots, &control, parameter);
                let weight = if point[3].abs() > 1e-12 {
                    point[3]
                } else {
                    1.0
                };
                (point[0] / weight, point[1] / weight)
            })
            .collect()
    }

    fn apply_offsets(&self, points: &mut [(f64, f64)]) {
        let Some((u_offset, v_offset)) = self.offsets() else {
            return;
        };
        for point in points {
            point.0 += u_offset;
            point.1 += v_offset;
        }
    }

    fn offsets(&self) -> Option<(f64, f64)> {
        let offsets: Vec<f64> = self
            .record
            .tokens
            .iter()
            .rev()
            .filter_map(SatToken::as_float)
            .take(2)
            .collect();
        (offsets.len() == 2).then_some((offsets[1], offsets[0]))
    }

    fn referenced_bspline(
        &self,
        document: &SatDocument,
    ) -> Option<((usize, Vec<f64>, Vec<[f64; 4]>), bool)> {
        let selector = self
            .record
            .tokens
            .iter()
            .find_map(SatToken::as_integer)
            .unwrap_or(1);
        let target = self
            .record
            .nth_pointer(1)
            .and_then(|pointer| document.resolve(pointer))?;
        let mut tokens = target.tokens.as_slice();
        if !tokens
            .iter()
            .any(|token| token.as_ident() == Some("par_int_cur"))
        {
            if let Some(reference) = subtype_reference(tokens) {
                tokens = document.subtype_tokens(reference)?;
            }
        }
        // An intersection curve saves its 3D spline and then its two
        // pcurves, each a spline block or `nullbs`, all at the level of the
        // curve's own definition: slot 0 is the 3D curve, the selector names
        // the pcurve. Blocks nested inside an inline surface are skipped.
        let mut depth = 0usize;
        let mut level = None;
        let mut slots = Vec::new();
        for (index, token) in tokens.iter().enumerate() {
            match token.as_ident() {
                Some("{") => depth += 1,
                Some("}") => depth = depth.saturating_sub(1),
                Some("nubs" | "nurbs" | "nullbs") if *level.get_or_insert(depth) == depth => {
                    slots.push(index)
                }
                _ => {}
            }
        }
        let support = selector.unsigned_abs().max(1) as usize;
        let start = *slots.get(support)?;
        if tokens[start].as_ident() == Some("nullbs") {
            return None;
        }
        let spline = Self::bspline_at(tokens, start)?;
        let reversed = (selector < 0) ^ (target.token_sense(1) == Sense::Reversed);
        Some((spline, reversed))
    }

    /// Decode this UV curve into homogeneous `[uw, vw, w]` controls.
    pub fn bspline_in(&self, document: &SatDocument) -> Option<(usize, Vec<f64>, Vec<[f64; 3]>)> {
        let direct = self
            .record
            .tokens
            .iter()
            .position(|token| matches!(token.as_ident(), Some("nubs" | "nurbs")))
            .and_then(|start| Self::bspline_at(&self.record.tokens, start));
        let (spline, reversed) = match direct {
            Some(spline) => (spline, false),
            None => self.referenced_bspline(document)?,
        };
        let (degree, mut knots, controls) = spline;
        let (u_offset, v_offset) = self.offsets().unwrap_or((0.0, 0.0));
        let mut controls: Vec<[f64; 3]> = controls
            .into_iter()
            .map(|point| {
                [
                    point[0] + u_offset * point[3],
                    point[1] + v_offset * point[3],
                    point[3],
                ]
            })
            .collect();
        if reversed {
            controls.reverse();
            let sum = knots.get(degree)? + knots.get(controls.len())?;
            knots = knots.into_iter().rev().map(|knot| sum - knot).collect();
        }
        Some((degree, knots, controls))
    }

    /// Sample the complete UV curve.
    pub fn sample(&self, segments: usize) -> Vec<(f64, f64)> {
        let Some(start) = self
            .record
            .tokens
            .iter()
            .position(|token| matches!(token.as_ident(), Some("nubs" | "nurbs")))
        else {
            return Vec::new();
        };
        let Some(spline) = Self::bspline_at(&self.record.tokens, start) else {
            return Vec::new();
        };
        let mut points = Self::sample_bspline(spline, segments);
        self.apply_offsets(&mut points);
        points
    }

    /// Sample a UV curve which may reference an `intcurve-curve` subtype.
    ///
    /// ACIS shares large interpolated-curve subtypes through `{ ref n }`.
    /// A pcurve then stores a signed 1-based support-surface index, a pointer
    /// to the owning intcurve, and periodic U/V offsets. Direct inline pcurves
    /// remain supported by [`Self::sample`].
    pub fn sample_in(&self, document: &SatDocument, segments: usize) -> Vec<(f64, f64)> {
        let direct = self.sample(segments);
        if !direct.is_empty() {
            return direct;
        }

        let Some((spline, reversed)) = self.referenced_bspline(document) else {
            return Vec::new();
        };
        let mut points = Self::sample_bspline(spline, segments);
        if reversed {
            points.reverse();
        }
        self.apply_offsets(&mut points);
        points
    }
}

fn subtype_reference(tokens: &[SatToken]) -> Option<usize> {
    let start = tokens
        .iter()
        .position(|token| token.as_ident() == Some("{"))?;
    if tokens.get(start + 1).and_then(SatToken::as_ident) != Some("ref")
        || tokens.get(start + 3).and_then(SatToken::as_ident) != Some("}")
    {
        return None;
    }
    tokens
        .get(start + 2)?
        .as_integer()
        .and_then(|index| usize::try_from(index).ok())
}

/// Decoded `nubs`/`nurbs` control net shared by spline, meshsurf and bs3
/// surface records. Control points are homogeneous `[xw, yw, zw, w]`.
#[derive(Debug, Clone, PartialEq)]
pub struct SatBSplineSurface {
    pub rational: bool,
    pub degree_u: usize,
    pub degree_v: usize,
    pub u_closure: Option<String>,
    pub v_closure: Option<String>,
    pub u_singularity: Option<String>,
    pub v_singularity: Option<String>,
    pub u_knots: Vec<f64>,
    pub v_knots: Vec<f64>,
    pub control_count_u: usize,
    pub control_count_v: usize,
    pub control_points: Vec<[f64; 4]>,
    pub fit_tolerance: Option<f64>,
}

/// Surface family represented by [`SatSplineSurface`].
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SatSplineSurfaceKind {
    Spline,
    Mesh,
    Bs3,
}

/// Typed accessor for `spline-surface`, `meshsurf-surface` and `bs3-surface`.
///
/// It resolves shared `{ ref n }` subtype definitions and decodes both SAT
/// scalar control nets and SAB grouped position tokens.
#[derive(Debug, Clone)]
pub struct SatSplineSurface<'a> {
    record: &'a SatRecord,
    kind: SatSplineSurfaceKind,
}

/// Meshsurf records use the same B-spline payload accessor.
pub type SatMeshSurface<'a> = SatSplineSurface<'a>;
/// Direct bs3-surface records use the same B-spline payload accessor.
pub type SatBs3Surface<'a> = SatSplineSurface<'a>;

impl<'a> SatSplineSurface<'a> {
    /// Wraps any supported B-spline surface family.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        let entity_type = record.entity_type.as_str();
        let kind =
            if entity_type == "meshsurf-surface" || entity_type.ends_with("-meshsurf-surface") {
                SatSplineSurfaceKind::Mesh
            } else if entity_type == "bs3-surface" || entity_type.ends_with("-bs3-surface") {
                SatSplineSurfaceKind::Bs3
            } else if entity_type == "spline-surface" || entity_type.ends_with("-spline-surface") {
                SatSplineSurfaceKind::Spline
            } else {
                return None;
            };
        Some(Self { record, kind })
    }

    /// Concrete surface family.
    pub fn kind(&self) -> SatSplineSurfaceKind {
        self.kind
    }

    /// Surface parameterization sense.
    pub fn sense(&self) -> Sense {
        self.record.token_sense(1)
    }

    /// Underlying lossless record.
    pub fn record(&self) -> &'a SatRecord {
        self.record
    }

    /// Inline subtype tokens, or the shared definition addressed by `{ ref n }`.
    pub fn definition_tokens<'b>(&'b self, document: &'b SatDocument) -> Option<&'b [SatToken]> {
        if let Some(reference) = subtype_reference(&self.record.tokens) {
            document.subtype_tokens(reference)
        } else {
            Some(&self.record.tokens)
        }
    }

    /// Decode the final `nubs`/`nurbs` block into a complete control net.
    pub fn bspline(&self, document: &SatDocument) -> Option<SatBSplineSurface> {
        decode_spline_definition(document, self.definition_tokens(document)?)
    }

    /// A surface of revolution (`rot_spl_sur`, `rotsur`): its profile as a
    /// B-spline (degree, knots, homogeneous control points), the axis root
    /// point, and the axis direction. Such definitions often save no fitted
    /// spline (`nullbs`), so [`bspline`](Self::bspline) cannot read them.
    pub fn revolution_in(
        &self,
        document: &SatDocument,
    ) -> Option<((usize, Vec<f64>, Vec<[f64; 4]>), [f64; 3], [f64; 3])> {
        let tokens = scalar_tokens(self.definition_tokens(document)?);
        let name = tokens
            .iter()
            .position(|t| matches!(t.as_ident(), Some("rot_spl_sur" | "rotsur")))?;
        let open = (name..tokens.len()).find(|&i| tokens[i].as_ident() == Some("{"))?;
        let close = block_close(&tokens, open)?;
        let profile = scalar_tokens(subtype_definition(document, &tokens, open)?);
        let curve = decode_bspline_curve(&profile)?;
        // The axis follows the profile block, after the profile's interval
        // when one is saved (`I` unset, or `F` and a bound, per end).
        let mut index = close + 1;
        for _ in 0..2 {
            match tokens.get(index).and_then(SatToken::as_ident) {
                Some("I") => index += 1,
                Some("F") => index += 2,
                _ => break,
            }
        }
        let read3 = |i: usize| -> Option<[f64; 3]> {
            Some([
                tokens.get(i)?.as_float()?,
                tokens.get(i + 1)?.as_float()?,
                tokens.get(i + 2)?.as_float()?,
            ])
        };
        let root = read3(index)?;
        let axis = read3(index + 3)?;
        let length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
        (root.iter().all(|v| v.is_finite()) && length.is_finite() && length > 1e-12)
            .then_some((curve, root, axis))
    }

    pub fn offset_in(&self, document: &SatDocument) -> Option<(SatBSplineSurface, f64)> {
        let tokens = self.definition_tokens(document)?;
        // `off_spl_sur` in ASM files, `offsur` in ACIS 7 ones.
        let name = tokens
            .iter()
            .position(|t| matches!(t.as_ident(), Some("off_spl_sur" | "offsur")))?;
        let open = (name..tokens.len()).find(|&i| tokens[i].as_ident() == Some("{"))?;
        let base = decode_spline_definition(document, subtype_definition(document, tokens, open)?)?;
        // The base's u and v ranges: `I` unset, or `F` and a bound, per end.
        let mut index = block_close(tokens, open)? + 1;
        for _ in 0..4 {
            index += if tokens.get(index)?.as_ident()? == "I" {
                1
            } else {
                2
            };
        }
        let distance = tokens.get(index)?.as_float()?;
        distance.is_finite().then_some((base, distance))
    }
}

fn decode_spline_definition(
    document: &SatDocument,
    tokens: &[SatToken],
) -> Option<SatBSplineSurface> {
    // A record's own tokens lead with its sense and the block's brace; a
    // shared definition starts at its name.
    let name = tokens.iter().filter_map(SatToken::as_ident).find(|ident| {
        !matches!(
            *ident,
            "{" | "forward" | "reversed" | "forward_v" | "reversed_v"
        )
    });
    match name {
        // A sum saves its fitted spline last; only a spline plus a line is
        // rebuilt exactly.
        Some("sum_spl_sur") => {
            decode_linear_sum_surface(tokens).or_else(|| decode_bspline_surface(tokens))
        }
        // An extrusion saves no fitted spline, only its profile, so its last
        // block is the profile's.
        Some("cyl_spl_sur") => {
            decode_extruded_surface(document, tokens).or_else(|| decode_fitted_extrusion(tokens))
        }
        // A revolution saved without its fitted spline keeps only the
        // profile, the axis and the ranges; it is rebuilt exactly from them.
        Some("rot_spl_sur") => {
            decode_revolved_surface(document, tokens).or_else(|| decode_bspline_surface(tokens))
        }
        _ => decode_bspline_surface(tokens),
    }
}

fn is_surface_kind(ident: &str) -> bool {
    matches!(
        ident,
        "null_surface" | "spline" | "plane" | "cone" | "sphere" | "torus"
    )
}

fn block_close(tokens: &[SatToken], open: usize) -> Option<usize> {
    let mut depth = 0usize;
    for (index, token) in tokens.iter().enumerate().skip(open) {
        match token.as_ident() {
            Some("{") => depth += 1,
            Some("}") => {
                depth -= 1;
                if depth == 0 {
                    return Some(index);
                }
            }
            _ => {}
        }
    }
    None
}

fn subtype_definition<'a>(
    document: &'a SatDocument,
    tokens: &'a [SatToken],
    open: usize,
) -> Option<&'a [SatToken]> {
    if tokens.get(open + 1).and_then(SatToken::as_ident) == Some("ref") {
        let index = usize::try_from(tokens.get(open + 2)?.as_integer()?).ok()?;
        return document.subtype_tokens(index);
    }
    Some(&tokens[open + 1..block_close(tokens, open)?])
}

fn scalar_tokens(source: &[SatToken]) -> Vec<SatToken> {
    source
        .iter()
        .flat_map(|token| {
            if let Some((values, len)) = token.coordinate_components() {
                values[..len].iter().copied().map(SatToken::Float).collect()
            } else {
                vec![token.clone()]
            }
        })
        .collect()
}

fn decode_fitted_extrusion(tokens: &[SatToken]) -> Option<SatBSplineSurface> {
    let name = tokens
        .iter()
        .position(|t| t.as_ident() == Some("cyl_spl_sur"))?;
    let open = (name..tokens.len()).find(|&i| tokens[i].as_ident() == Some("{"))?;
    let close = block_close(tokens, open)?;
    let last = tokens
        .iter()
        .rposition(|token| matches!(token.as_ident(), Some("nubs" | "nurbs")))?;
    (last > close)
        .then(|| decode_bspline_surface(tokens))
        .flatten()
}

fn decode_extruded_surface(
    document: &SatDocument,
    source: &[SatToken],
) -> Option<SatBSplineSurface> {
    let tokens = scalar_tokens(source);
    let name = tokens
        .iter()
        .position(|t| t.as_ident() == Some("cyl_spl_sur"))?;
    let open = (name..tokens.len()).find(|&i| tokens[i].as_ident() == Some("{"))?;
    let close = block_close(&tokens, open)?;
    let profile = scalar_tokens(subtype_definition(document, &tokens, open)?);
    let (degree_u, u_knots, controls) = decode_bspline_curve(&profile)?;
    let closed = profile
        .iter()
        .position(|t| matches!(t.as_ident(), Some("nubs" | "nurbs")))
        .and_then(|start| profile.get(start + 2))
        .is_some_and(|form| {
            matches!(form.as_ident(), Some("closed" | "periodic"))
                || form.as_integer().is_some_and(|value| value != 0)
        });
    // The profile's own interval: `I` unset, or `F` and a bound, per end.
    let mut index = close + 1;
    for _ in 0..2 {
        index += if tokens.get(index)?.as_ident()? == "I" {
            1
        } else {
            2
        };
    }
    let read3 = |i: usize| -> Option<[f64; 3]> {
        Some([
            tokens.get(i)?.as_float()?,
            tokens.get(i + 1)?.as_float()?,
            tokens.get(i + 2)?.as_float()?,
        ])
    };
    let direction = read3(index)?;
    read3(index + 3)?;
    // Level 2 saves only the ranges; a fitted spline (level 0) is read by
    // the caller instead.
    let range = index + 6;
    if tokens.get(range)?.as_integer()? != 2 {
        return None;
    }
    let mut bounds = [0.0; 4];
    for (slot, bound) in bounds.iter_mut().enumerate() {
        if tokens.get(range + 1 + slot * 2)?.as_float().is_some() {
            return None;
        }
        *bound = tokens.get(range + 2 + slot * 2)?.as_float()?;
    }
    if !bounds
        .iter()
        .chain(direction.iter())
        .all(|value| value.is_finite())
        || bounds[2] >= bounds[3]
    {
        return None;
    }
    let control_count_u = controls.len();
    let mut control_points = Vec::with_capacity(control_count_u * 2);
    for v in [bounds[2], bounds[3]] {
        for p in &controls {
            control_points.push([
                p[0] + p[3] * direction[0] * v,
                p[1] + p[3] * direction[1] * v,
                p[2] + p[3] * direction[2] * v,
                p[3],
            ]);
        }
    }
    let form = if closed { "closed" } else { "open" };
    Some(SatBSplineSurface {
        rational: controls.iter().any(|p| p[3] != 1.0),
        degree_u,
        degree_v: 1,
        u_closure: Some(form.into()),
        v_closure: Some("open".into()),
        u_singularity: None,
        v_singularity: None,
        u_knots,
        v_knots: vec![bounds[2], bounds[2], bounds[3], bounds[3]],
        control_count_u,
        control_count_v: 2,
        control_points,
        fit_tolerance: Some(0.0),
    })
}

/// Whether a sweep's `u` range runs against its profile's parameter. ACIS
/// often saves sum and revolution surfaces with `u = -t`, and their pcurves
/// then hold `-t`: a spline built along `t` leaves every pcurve off the
/// surface and the face unmeshed. `None` when the range fits neither.
fn runs_against_profile(degree: usize, knots: &[f64], low: f64, high: f64) -> Option<bool> {
    let first = *knots.get(degree)?;
    let last = *knots.get(knots.len().checked_sub(degree + 1)?)?;
    let tolerance = 1e-6 * (last - first).abs().max(1.0);
    let within = |from: f64, to: f64| low >= from - tolerance && high <= to + tolerance;
    if within(first, last) {
        Some(false)
    } else if within(-last, -first) {
        Some(true)
    } else {
        None
    }
}

/// The profile run backwards, `c(-t)`: knots negated and reversed, controls
/// reversed.
fn reversed_profile(knots: &[f64], controls: &[[f64; 4]]) -> (Vec<f64>, Vec<[f64; 4]>) {
    (
        knots.iter().rev().map(|knot| -knot).collect(),
        controls.iter().rev().copied().collect(),
    )
}

/// A profile turned about an axis (`rot_spl_sur`), as an exact rational
/// spline: each profile control point sweeps a circular arc of at most a
/// quarter turn per span. `v` is the angle, turned right-handed about the
/// axis direction; the arc spans meet it exactly at their ends only, and
/// between them the angle is close.
fn decode_revolved_surface(
    document: &SatDocument,
    source: &[SatToken],
) -> Option<SatBSplineSurface> {
    let tokens = scalar_tokens(source);
    let name = tokens
        .iter()
        .position(|t| t.as_ident() == Some("rot_spl_sur"))?;
    // Only a spline profile, saved forward: `intcurve F { ... }`.
    let curve = (name + 1..tokens.len()).find(|&i| tokens[i].as_ident().is_some())?;
    if tokens[curve].as_ident() != Some("intcurve")
        || matches!(tokens.get(curve + 1)?.as_ident(), Some("T" | "reversed"))
    {
        return None;
    }
    let open = (curve + 1..=curve + 2)
        .find(|&i| tokens.get(i).and_then(SatToken::as_ident) == Some("{"))?;
    let close = block_close(&tokens, open)?;
    let profile = scalar_tokens(subtype_definition(document, &tokens, open)?);
    let (degree_u, knots, controls) = decode_bspline_curve(&profile)?;
    let closed = profile
        .iter()
        .position(|t| matches!(t.as_ident(), Some("nubs" | "nurbs")))
        .and_then(|start| profile.get(start + 2))
        .is_some_and(|form| {
            matches!(form.as_ident(), Some("closed" | "periodic"))
                || form.as_integer().is_some_and(|value| value != 0)
        });
    // The profile's own interval: `I` unset, or `F` and a bound, per end.
    let mut index = close + 1;
    for _ in 0..2 {
        index += if tokens.get(index)?.as_ident()? == "I" {
            1
        } else {
            2
        };
    }
    let read3 = |i: usize| -> Option<[f64; 3]> {
        Some([
            tokens.get(i)?.as_float()?,
            tokens.get(i + 1)?.as_float()?,
            tokens.get(i + 2)?.as_float()?,
        ])
    };
    let root = read3(index)?;
    let axis = read3(index + 3)?;
    // Level 2 saves only the ranges; a fitted spline (level 0) is read by
    // the caller instead.
    let range = index + 6;
    if tokens.get(range)?.as_integer()? != 2 {
        return None;
    }
    let mut bounds = [0.0; 4];
    for (slot, bound) in bounds.iter_mut().enumerate() {
        if tokens.get(range + 1 + slot * 2)?.as_float().is_some() {
            return None;
        }
        *bound = tokens.get(range + 2 + slot * 2)?.as_float()?;
    }
    let length = (axis[0] * axis[0] + axis[1] * axis[1] + axis[2] * axis[2]).sqrt();
    let sweep = bounds[3] - bounds[2];
    if !bounds
        .iter()
        .chain(root.iter())
        .chain(axis.iter())
        .all(|value| value.is_finite())
        || length < 1e-12
        || !(sweep > 0.0 && sweep <= 2.0 * std::f64::consts::PI + 1e-9)
    {
        return None;
    }
    let axis = [axis[0] / length, axis[1] / length, axis[2] / length];

    let (u_knots, controls) = if runs_against_profile(degree_u, &knots, bounds[0], bounds[1])? {
        reversed_profile(&knots, &controls)
    } else {
        (knots, controls)
    };

    let spans = (sweep / std::f64::consts::FRAC_PI_2 - 1e-9).ceil().max(1.0) as usize;
    let step = sweep / spans as f64;
    let mid_weight = (step / 2.0).cos();
    let mut v_knots = vec![bounds[2]; 3];
    for span in 1..spans {
        let knot = bounds[2] + sweep * span as f64 / spans as f64;
        v_knots.extend([knot, knot]);
    }
    v_knots.extend([bounds[3]; 3]);
    // (angle, radius scale, weight) of each control row.
    let mut rows = vec![(bounds[2], 1.0, 1.0)];
    for span in 0..spans {
        let start = bounds[2] + step * span as f64;
        rows.push((start + step / 2.0, 1.0 / mid_weight, mid_weight));
        rows.push((start + step, 1.0, 1.0));
    }

    let control_count_u = controls.len();
    let mut control_points = Vec::with_capacity(control_count_u * rows.len());
    for &(angle, scale, row_weight) in &rows {
        let (sin, cos) = angle.sin_cos();
        for p in &controls {
            let w = p[3];
            let point = [p[0] / w - root[0], p[1] / w - root[1], p[2] / w - root[2]];
            let along = point[0] * axis[0] + point[1] * axis[1] + point[2] * axis[2];
            let x = [
                point[0] - axis[0] * along,
                point[1] - axis[1] * along,
                point[2] - axis[2] * along,
            ];
            let y = [
                axis[1] * x[2] - axis[2] * x[1],
                axis[2] * x[0] - axis[0] * x[2],
                axis[0] * x[1] - axis[1] * x[0],
            ];
            let weight = w * row_weight;
            let mut homogeneous = [0.0; 4];
            for c in 0..3 {
                let at = root[c] + axis[c] * along + scale * (x[c] * cos + y[c] * sin);
                homogeneous[c] = at * weight;
            }
            homogeneous[3] = weight;
            control_points.push(homogeneous);
        }
    }
    let form = if closed { "closed" } else { "open" };
    let full_turn = (sweep - 2.0 * std::f64::consts::PI).abs() < 1e-9;
    Some(SatBSplineSurface {
        rational: true,
        degree_u,
        degree_v: 2,
        u_closure: Some(form.into()),
        v_closure: Some(if full_turn { "closed" } else { "open" }.into()),
        u_singularity: None,
        v_singularity: None,
        u_knots,
        v_knots,
        control_count_u,
        control_count_v: rows.len(),
        control_points,
        fit_tolerance: Some(0.0),
    })
}

/// A spline plus a straight curve is an exact tensor-product ruled surface.
/// ACIS defines S(u,v) = C(u) + line(v) - origin; no fitting is required.
fn decode_linear_sum_surface(source: &[SatToken]) -> Option<SatBSplineSurface> {
    let tokens: Vec<SatToken> = source
        .iter()
        .flat_map(|token| {
            if let Some((values, len)) = token.coordinate_components() {
                values[..len].iter().copied().map(SatToken::Float).collect()
            } else {
                vec![token.clone()]
            }
        })
        .collect();
    let sum = tokens
        .iter()
        .position(|t| t.as_ident() == Some("sum_spl_sur"))?;
    let start = (sum + 1..tokens.len()).find(|&i| tokens[i].as_ident() == Some("intcurve"))?;
    let open = (start + 1..tokens.len()).find(|&i| tokens[i].as_ident() == Some("{"))?;
    let mut depth = 1usize;
    let mut close = open + 1;
    while close < tokens.len() {
        match tokens[close].as_ident() {
            Some("{") => depth += 1,
            Some("}") => {
                depth -= 1;
                if depth == 0 {
                    break;
                }
            }
            _ => {}
        }
        close += 1;
    }
    if depth != 0 {
        return None;
    }
    let (degree_u, u_knots, controls) = decode_bspline_curve(&tokens[open + 1..close])?;
    let straight = (close + 1..tokens.len()).find(|&i| tokens[i].as_ident() == Some("straight"))?;
    let read3 = |i: usize| -> Option<[f64; 3]> {
        Some([
            tokens.get(i)?.as_float()?,
            tokens.get(i + 1)?.as_float()?,
            tokens.get(i + 2)?.as_float()?,
        ])
    };
    let root = read3(straight + 1)?;
    let direction = read3(straight + 4)?;
    // Two unbounded line-interval markers precede the sum's reference origin.
    if tokens.get(straight + 7)?.as_float().is_some()
        || tokens.get(straight + 8)?.as_float().is_some()
    {
        return None;
    }
    let origin = read3(straight + 9)?;
    let range = straight + 12;
    if tokens.get(range)?.as_integer()? != 2 {
        return None;
    }
    let mut bounds = [0.; 4];
    for (index, bound) in bounds.iter_mut().enumerate() {
        let flag = tokens.get(range + 1 + index * 2)?;
        if flag.as_float().is_some() {
            return None;
        }
        *bound = tokens.get(range + 2 + index * 2)?.as_float()?;
    }
    if !bounds
        .iter()
        .chain(root.iter())
        .chain(direction.iter())
        .chain(origin.iter())
        .all(|v| v.is_finite())
        || bounds[0] >= bounds[1]
        || bounds[2] >= bounds[3]
    {
        return None;
    }
    let (u_knots, controls) =
        if runs_against_profile(degree_u, &u_knots, bounds[0], bounds[1]) == Some(true) {
            reversed_profile(&u_knots, &controls)
        } else {
            (u_knots, controls)
        };
    let control_count_u = controls.len();
    let mut control_points = Vec::with_capacity(control_count_u * 2);
    for v in [bounds[2], bounds[3]] {
        for p in &controls {
            control_points.push([
                p[0] + p[3] * (root[0] + direction[0] * v - origin[0]),
                p[1] + p[3] * (root[1] + direction[1] * v - origin[1]),
                p[2] + p[3] * (root[2] + direction[2] * v - origin[2]),
                p[3],
            ]);
        }
    }
    Some(SatBSplineSurface {
        rational: controls.iter().any(|p| p[3] != 1.),
        degree_u,
        degree_v: 1,
        u_closure: Some("open".into()),
        v_closure: Some("open".into()),
        u_singularity: None,
        v_singularity: None,
        u_knots,
        v_knots: vec![bounds[2], bounds[2], bounds[3], bounds[3]],
        control_count_u,
        control_count_v: 2,
        control_points,
        fit_tolerance: Some(0.),
    })
}

fn decode_bspline_surface(tokens: &[SatToken]) -> Option<SatBSplineSurface> {
    let start = tokens
        .iter()
        .rposition(|token| matches!(token.as_ident(), Some("nubs" | "nurbs")))?;
    let rational = tokens.get(start)?.as_ident() == Some("nurbs");
    let degree_u = spline_degree(tokens.get(start + 1)?)?;
    let degree_v = spline_degree(tokens.get(start + 2)?)?;

    let string_at = |index: usize| {
        tokens
            .get(index)
            .and_then(SatToken::as_ident)
            .map(str::to_owned)
    };
    let mut form_start = start + 3;
    if rational
        && matches!(
            tokens.get(form_start).and_then(SatToken::as_ident),
            Some("u" | "v" | "both" | "none")
        )
    {
        form_start += 1;
    }
    let u_closure = string_at(form_start);
    let v_closure = string_at(form_start + 1);
    let u_singularity = string_at(form_start + 2);
    let v_singularity = string_at(form_start + 3);
    let u_knot_count = tokens.get(form_start + 4)?.as_integer()?;
    let v_knot_count = tokens.get(form_start + 5)?.as_integer()?;
    let mut position = form_start + 6;
    let mut u_knots = read_knots(tokens, &mut position, u_knot_count, degree_u)?;
    let mut v_knots = read_knots(tokens, &mut position, v_knot_count, degree_v)?;
    if u_knots.len() < 2 || v_knots.len() < 2 {
        return None;
    }

    let mut values = Vec::new();
    for token in &tokens[position..] {
        if token.as_ident() == Some("}") {
            break;
        }
        if let Some((components, len)) = token.coordinate_components() {
            values.extend_from_slice(&components[..len]);
        } else if let Some(value) = token.as_float() {
            values.push(value);
        } else if let Some(value) = token.as_integer() {
            values.push(value as f64);
        }
    }

    let stride = if rational { 4 } else { 3 };
    let base_u = u_knots.len().checked_sub(degree_u + 1)?;
    let base_v = v_knots.len().checked_sub(degree_v + 1)?;
    let mut best: Option<(usize, usize, bool, bool, usize)> = None;
    for clamp_u in [false, true] {
        for clamp_v in [false, true] {
            let count_u = base_u + usize::from(clamp_u) * 2;
            let count_v = base_v + usize::from(clamp_v) * 2;
            if count_u <= degree_u || count_v <= degree_v {
                continue;
            }
            let needed = count_u.checked_mul(count_v)?.checked_mul(stride)?;
            if needed > values.len() {
                continue;
            }
            let remaining = values.len() - needed;
            if best
                .as_ref()
                .map(|candidate| remaining < candidate.4)
                .unwrap_or(true)
            {
                best = Some((count_u, count_v, clamp_u, clamp_v, remaining));
            }
        }
    }
    let (control_count_u, control_count_v, clamp_u, clamp_v, _) = best?;
    if clamp_u {
        let first = *u_knots.first()?;
        let last = *u_knots.last()?;
        u_knots.insert(0, first);
        u_knots.push(last);
    }
    if clamp_v {
        let first = *v_knots.first()?;
        let last = *v_knots.last()?;
        v_knots.insert(0, first);
        v_knots.push(last);
    }

    let control_scalar_count = control_count_u
        .checked_mul(control_count_v)?
        .checked_mul(stride)?;
    let mut control_points = Vec::with_capacity(control_count_u * control_count_v);
    for point in values[..control_scalar_count].chunks_exact(stride) {
        if rational {
            let weight = point[3];
            control_points.push([
                point[0] * weight,
                point[1] * weight,
                point[2] * weight,
                weight,
            ]);
        } else {
            control_points.push([point[0], point[1], point[2], 1.0]);
        }
    }

    Some(SatBSplineSurface {
        rational,
        degree_u,
        degree_v,
        u_closure,
        v_closure,
        u_singularity,
        v_singularity,
        u_knots,
        v_knots,
        control_count_u,
        control_count_v,
        control_points,
        fit_tolerance: values.get(control_scalar_count).copied(),
    })
}

/// Evaluate a homogeneous B-spline curve at parameter `t` via De Boor.
fn de_boor_homogeneous(degree: usize, knots: &[f64], ctrl: &[[f64; 4]], t: f64) -> [f64; 4] {
    // Knot span k: knots[k] <= t < knots[k+1], clamped into the valid interval.
    let n = ctrl.len();
    let mut k = degree;
    while k + 1 < knots.len() && knots[k + 1] <= t && k + 1 <= n {
        k += 1;
    }
    k = k.min(n - 1).max(degree);
    // Working control points for the recursion.
    let mut d: Vec<[f64; 4]> = (0..=degree)
        .map(|j| ctrl[(k - degree + j).min(n - 1)])
        .collect();
    for r in 1..=degree {
        for j in (r..=degree).rev() {
            let i = k - degree + j;
            let denom = knots[i + degree - r + 1] - knots[i];
            let a = if denom.abs() > 1e-12 {
                (t - knots[i]) / denom
            } else {
                0.0
            };
            for c in 0..4 {
                d[j][c] = (1.0 - a) * d[j - 1][c] + a * d[j][c];
            }
        }
    }
    d[degree]
}

/// Accessor for a `plane-surface` entity record.
///
/// Plane-surface layout: `plane-surface $<attrib> <px> <py> <pz> <nx> <ny> <nz> <ux> <uy> <uz> ...`
#[derive(Debug, Clone)]
pub struct SatPlaneSurface<'a> {
    record: &'a SatRecord,
}

impl<'a> SatPlaneSurface<'a> {
    /// Wraps a record as a plane-surface entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "plane-surface" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Root point on the plane.
    pub fn root_point(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(1).unwrap_or(0.0);
        let y = self.record.token_float(2).unwrap_or(0.0);
        let z = self.record.token_float(3).unwrap_or(0.0);
        (x, y, z)
    }

    /// Normal vector.
    pub fn normal(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(4).unwrap_or(0.0);
        let y = self.record.token_float(5).unwrap_or(0.0);
        let z = self.record.token_float(6).unwrap_or(1.0);
        (x, y, z)
    }

    /// U direction on the surface.
    pub fn u_direction(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(7).unwrap_or(1.0);
        let y = self.record.token_float(8).unwrap_or(0.0);
        let z = self.record.token_float(9).unwrap_or(0.0);
        (x, y, z)
    }

    pub fn sense(&self) -> Sense {
        self.record.token_sense(10)
    }
}

/// Accessor for a `cone-surface` entity record.
///
/// Cone-surface layout (v700):
/// `cone-surface $<attrib> -1 $-1 <cx> <cy> <cz> <ax_x> <ax_y> <ax_z> <rx> <ry> <rz> <ratio> I I <sin_half_angle> <cos_half_angle> <radius> forward_v I I I I`
///
/// Tokens 11–12 are spline continuation markers (`I`), so sine/cosine
/// sit at positions 13 and 14. For a cylinder, sin=0 and cos=1.
#[derive(Debug, Clone)]
pub struct SatConeSurface<'a> {
    record: &'a SatRecord,
}

impl<'a> SatConeSurface<'a> {
    /// Wraps a record as a cone-surface entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "cone-surface" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Center point (apex or center of base circle).
    pub fn center(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(1).unwrap_or(0.0);
        let y = self.record.token_float(2).unwrap_or(0.0);
        let z = self.record.token_float(3).unwrap_or(0.0);
        (x, y, z)
    }

    /// Axis direction.
    pub fn axis(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(4).unwrap_or(0.0);
        let y = self.record.token_float(5).unwrap_or(0.0);
        let z = self.record.token_float(6).unwrap_or(1.0);
        (x, y, z)
    }

    /// Major radius direction.
    pub fn major_axis(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(7).unwrap_or(1.0);
        let y = self.record.token_float(8).unwrap_or(0.0);
        let z = self.record.token_float(9).unwrap_or(0.0);
        (x, y, z)
    }

    /// Ratio of minor to major radius.
    pub fn ratio(&self) -> f64 {
        self.record.token_float(10).unwrap_or(1.0)
    }

    /// Sine of half angle (position 13, after two `I` continuation tokens).
    /// For a cylinder this is 0.0.
    pub fn sin_half_angle(&self) -> f64 {
        self.record.token_float(13).unwrap_or(0.0)
    }

    /// Cosine of half angle (position 14, after two `I` continuation tokens).
    /// For a cylinder this is 1.0.
    pub fn cos_half_angle(&self) -> f64 {
        self.record.token_float(14).unwrap_or(1.0)
    }

    /// Radius at the reference cross-section (position 15).
    pub fn radius(&self) -> f64 {
        self.record.token_float(15).unwrap_or(1.0)
    }

    pub fn sense(&self) -> Sense {
        self.record.token_sense(16)
    }
}

/// Accessor for a `sphere-surface` entity record.
///
/// Sphere-surface layout: `sphere-surface $<attrib> <cx> <cy> <cz> <radius> <ux> <uy> <uz> <pole_x> <pole_y> <pole_z> ...`
#[derive(Debug, Clone)]
pub struct SatSphereSurface<'a> {
    record: &'a SatRecord,
}

impl<'a> SatSphereSurface<'a> {
    /// Wraps a record as a sphere-surface entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "sphere-surface" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Center point.
    pub fn center(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(1).unwrap_or(0.0);
        let y = self.record.token_float(2).unwrap_or(0.0);
        let z = self.record.token_float(3).unwrap_or(0.0);
        (x, y, z)
    }

    /// Radius.
    pub fn radius(&self) -> f64 {
        self.record.token_float(4).unwrap_or(1.0)
    }

    /// U direction.
    pub fn u_direction(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(5).unwrap_or(1.0);
        let y = self.record.token_float(6).unwrap_or(0.0);
        let z = self.record.token_float(7).unwrap_or(0.0);
        (x, y, z)
    }

    /// Pole direction.
    pub fn pole(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(8).unwrap_or(0.0);
        let y = self.record.token_float(9).unwrap_or(0.0);
        let z = self.record.token_float(10).unwrap_or(1.0);
        (x, y, z)
    }

    pub fn sense(&self) -> Sense {
        self.record.token_sense(11)
    }
}

/// Accessor for a `torus-surface` entity record.
///
/// Torus-surface layout: `torus-surface $<attrib> <cx> <cy> <cz> <nx> <ny> <nz> <major_r> <minor_r> <ux> <uy> <uz> ...`
#[derive(Debug, Clone)]
pub struct SatTorusSurface<'a> {
    record: &'a SatRecord,
}

impl<'a> SatTorusSurface<'a> {
    /// Wraps a record as a torus-surface entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "torus-surface" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Center point.
    pub fn center(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(1).unwrap_or(0.0);
        let y = self.record.token_float(2).unwrap_or(0.0);
        let z = self.record.token_float(3).unwrap_or(0.0);
        (x, y, z)
    }

    /// Normal (axis of revolution).
    pub fn normal(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(4).unwrap_or(0.0);
        let y = self.record.token_float(5).unwrap_or(0.0);
        let z = self.record.token_float(6).unwrap_or(1.0);
        (x, y, z)
    }

    /// Major radius (distance from center to tube center).
    pub fn major_radius(&self) -> f64 {
        self.record.token_float(7).unwrap_or(1.0)
    }

    /// Minor radius (tube radius).
    pub fn minor_radius(&self) -> f64 {
        self.record.token_float(8).unwrap_or(0.5)
    }

    /// U direction.
    pub fn u_direction(&self) -> (f64, f64, f64) {
        let x = self.record.token_float(9).unwrap_or(1.0);
        let y = self.record.token_float(10).unwrap_or(0.0);
        let z = self.record.token_float(11).unwrap_or(0.0);
        (x, y, z)
    }

    pub fn sense(&self) -> Sense {
        self.record.token_sense(12)
    }
}

/// Accessor for a `transform` entity record.
///
/// Transform layout (3x3 + translation + scale):
/// `transform $<attrib> <r00> <r01> <r02> <r10> <r11> <r12> <r20> <r21> <r22> <tx> <ty> <tz> <scale> <is_rotation> <is_reflection> <is_shear>`
#[derive(Debug, Clone)]
pub struct SatTransform<'a> {
    record: &'a SatRecord,
}

impl<'a> SatTransform<'a> {
    /// Wraps a record as a transform entity.
    pub fn from_record(record: &'a SatRecord) -> Option<Self> {
        if record.entity_type == "transform" {
            Some(Self { record })
        } else {
            None
        }
    }

    /// Rotation matrix row 0 (X axis).
    pub fn row0(&self) -> (f64, f64, f64) {
        (
            self.record.token_float(1).unwrap_or(1.0),
            self.record.token_float(2).unwrap_or(0.0),
            self.record.token_float(3).unwrap_or(0.0),
        )
    }

    /// Rotation matrix row 1 (Y axis).
    pub fn row1(&self) -> (f64, f64, f64) {
        (
            self.record.token_float(4).unwrap_or(0.0),
            self.record.token_float(5).unwrap_or(1.0),
            self.record.token_float(6).unwrap_or(0.0),
        )
    }

    /// Rotation matrix row 2 (Z axis).
    pub fn row2(&self) -> (f64, f64, f64) {
        (
            self.record.token_float(7).unwrap_or(0.0),
            self.record.token_float(8).unwrap_or(0.0),
            self.record.token_float(9).unwrap_or(1.0),
        )
    }

    /// Translation vector.
    pub fn translation(&self) -> (f64, f64, f64) {
        (
            self.record.token_float(10).unwrap_or(0.0),
            self.record.token_float(11).unwrap_or(0.0),
            self.record.token_float(12).unwrap_or(0.0),
        )
    }

    /// Scale factor.
    pub fn scale(&self) -> f64 {
        self.record.token_float(13).unwrap_or(1.0)
    }
}

// ============================================================================
// SAT Document
// ============================================================================

/// A parsed SAT document representing complete ACIS solid model data.
///
/// This is the main entry point for working with ACIS geometry. Parse raw
/// SAT text from a Solid3D/Region/Body entity's `AcisData`, inspect or
/// modify the B-rep topology, and write back to SAT text.
///
/// # Example
///
/// ```rust
/// use acadrust::entities::acis::SatDocument;
///
/// let sat_text = "700 0 1 0\n\
///     @8 acadrust @8 ACIS 7.0 @24 Thu Jan 01 00:00:00 2023\n\
///     1e-06 9.9999999999999995e-07\n\
///     -0 asmheader $-1 -1 @12 700 7 0 0 @5 ACIS @3 7.0 @24 Thu Jan 01 00:00:00 2023 #\n\
///     -1 body $-1 $-1 $-1 $-1 #\n\
///     End-of-ACIS-data\n";
///
/// let doc = SatDocument::parse(sat_text).unwrap();
/// assert!(doc.records.len() >= 2);
/// ```
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct SatDocument {
    /// SAT file header.
    pub header: SatHeader,
    /// Entity records in the document.
    ///
    /// Shared subtype definitions are looked up through an index built on
    /// first use. It is rebuilt when the record list changes length or
    /// allocation and dropped by every `&mut self` method; a subtype block
    /// added or removed inside an existing record should be edited through
    /// [`SatDocument::record_mut`], not through this field in place.
    pub records: Vec<SatRecord>,
    #[cfg_attr(feature = "serde", serde(skip))]
    subtypes: SubtypeIndex,
}

/// Where each shared subtype definition starts: definition number to
/// `(record position, token position of its opening brace)`, plus the shape
/// of the record list it was built from.
#[derive(Default)]
struct SubtypeIndex(std::sync::RwLock<Option<SubtypeEntries>>);

struct SubtypeEntries {
    records_len: usize,
    records_ptr: usize,
    starts: Vec<(u32, u32)>,
}

impl SubtypeIndex {
    fn clear(&mut self) {
        *self.0.get_mut().unwrap_or_else(|e| e.into_inner()) = None;
    }
}

// A cache, not content: copies start empty, and it never makes two
// documents differ.
impl Clone for SubtypeIndex {
    fn clone(&self) -> Self {
        Self::default()
    }
}

impl PartialEq for SubtypeIndex {
    fn eq(&self, _: &Self) -> bool {
        true
    }
}

impl fmt::Debug for SubtypeIndex {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str("SubtypeIndex")
    }
}

/// Whether `tokens[at]` opens a subtype definition: a `{` that is not a
/// `{ ref n }` reference.
fn opens_subtype_definition(tokens: &[SatToken], at: usize) -> bool {
    tokens[at].as_ident() == Some("{")
        && tokens.get(at + 1).and_then(SatToken::as_ident) != Some("ref")
}

/// The definition body whose `{` is `tokens[start]`: the tokens up to its
/// matching `}`, without the braces. `None` when it is never closed.
fn subtype_body(tokens: &[SatToken], start: usize) -> Option<&[SatToken]> {
    let mut depth = 1usize;
    for end in start + 1..tokens.len() {
        match tokens[end].as_ident() {
            Some("{") => depth += 1,
            Some("}") => {
                depth -= 1;
                if depth == 0 {
                    return Some(&tokens[start + 1..end]);
                }
            }
            _ => {}
        }
    }
    None
}

pub(super) fn transform_flags(matrix: [[f64; 3]; 3], scale: f64) -> [&'static str; 3] {
    let m = crate::types::Matrix3::from_rows(matrix[0], matrix[1], matrix[2]);
    let rotated = (0..3).any(|i| (0..3).any(|j| i != j && matrix[i][j].abs() > 1e-10));
    let reflected = m.determinant() * scale < 0.0;
    let rows = matrix.map(|row| crate::types::Vector3::new(row[0], row[1], row[2]));
    let sheared = (0..3).any(|i| (i + 1..3).any(|j| rows[i].dot(&rows[j]).abs() > 1e-10));
    [
        if rotated { "rotate" } else { "no_rotate" },
        if reflected { "reflect" } else { "no_reflect" },
        if sheared { "shear" } else { "no_shear" },
    ]
}

impl SatDocument {
    /// Creates a new empty SAT document with ACIS 7.0 header.
    pub fn new() -> Self {
        Self::with_header(SatHeader::new())
    }

    /// Creates a document with the specified header.
    pub fn with_header(header: SatHeader) -> Self {
        Self::with_records(header, Vec::new())
    }

    /// Creates a document from a header and its records.
    pub fn with_records(header: SatHeader, records: Vec<SatRecord>) -> Self {
        Self {
            header,
            records,
            subtypes: SubtypeIndex::default(),
        }
    }

    /// Parses SAT text into a structured document.
    pub fn parse(text: &str) -> Result<Self, SatParseError> {
        SatParser::parse(text)
    }

    /// Writes the document back to SAT text format.
    pub fn to_sat_string(&self) -> String {
        SatWriter::write(self)
    }

    /// Read the body placement as `(matrix_rowmajor, translation, scale)` in
    /// the SAT convention `world = scale·(p·M) + T`. Returns identity when the
    /// document has no `transform` record. The first 13 numeric tokens of the
    /// transform record carry the 3×3, translation and scale; the leading
    /// book-keeping pointer and trailing rotate/reflect/shear flags are
    /// skipped by reading float-valued tokens only.
    pub fn placement(&self) -> ([[f64; 3]; 3], [f64; 3], f64) {
        const IDENTITY: ([[f64; 3]; 3], [f64; 3], f64) = (
            [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]],
            [0.0; 3],
            1.0,
        );
        let Some(rec) = self.records.iter().find(|r| r.entity_type == "transform") else {
            return IDENTITY;
        };
        // SAT text tokenizes the 13-number payload (3×3 matrix, translation,
        // scale) as individual floats, but the SAB reader groups the matrix
        // rows and the translation into `Position` triplets — flatten both.
        let mut v: Vec<f64> = Vec::with_capacity(13);
        for tok in &rec.tokens {
            if v.len() >= 13 {
                break;
            }
            if let Some((components, len)) = tok.coordinate_components() {
                v.extend_from_slice(&components[..len]);
            } else if let Some(f) = tok.as_float() {
                v.push(f);
            } else if let Some(text) = tok.as_string() {
                // ShapeManager stores the complete numeric transform payload
                // in one ASM long-string token (0x12) in some SAB files.
                // It is still the regular SAT transform sequence, followed
                // by no_rotate/no_reflect/no_shear.
                for word in text.split_ascii_whitespace() {
                    let Ok(value) = word.parse::<f64>() else {
                        break;
                    };
                    v.push(value);
                    if v.len() >= 13 {
                        break;
                    }
                }
            }
        }
        if v.len() < 13 {
            return IDENTITY;
        }
        (
            [[v[0], v[1], v[2]], [v[3], v[4], v[5]], [v[6], v[7], v[8]]],
            [v[9], v[10], v[11]],
            v[12],
        )
    }

    /// Set the body placement, creating the `transform` record (and wiring the
    /// body's transform pointer) when absent. Encodes the 3×3, translation and
    /// scale in the layout `placement()` reads back.
    pub fn set_placement(&mut self, matrix: [[f64; 3]; 3], translation: [f64; 3], scale: f64) {
        self.subtypes.clear();
        let mut tokens = Vec::with_capacity(17);
        tokens.push(SatToken::Pointer(SatPointer::NULL)); // v700 book-keeping
        for row in &matrix {
            for &x in row {
                tokens.push(SatToken::Float(x));
            }
        }
        for &x in &translation {
            tokens.push(SatToken::Float(x));
        }
        tokens.push(SatToken::Float(scale));
        tokens.extend(transform_flags(matrix, scale).map(|flag| SatToken::Ident(flag.into())));

        if let Some(rec) = self
            .records
            .iter_mut()
            .find(|r| r.entity_type == "transform")
        {
            rec.tokens = tokens;
            return;
        }
        // No transform record yet — append one. Records are position-indexed,
        // and the `End-of-ACIS-data` / `End-of-ASM-data` terminator must stay
        // last (the parser stops there). Lift any terminator off, push the
        // transform, then restore the terminator so it remains final;
        // otherwise the new record sits past the terminator and is dropped on
        // the next parse.
        let terminator = self
            .records
            .iter()
            .position(|r| r.entity_type.starts_with("End-of"))
            .map(|p| self.records.remove(p));
        let index = self.records.len() as i32;
        let mut rec = SatRecord::new(index, "transform");
        rec.attribute = SatPointer::NULL;
        rec.tokens = tokens;
        self.records.push(rec);
        // Wire the first body's transform pointer (4th pointer token:
        // next_body, lump, wire, transform).
        if let Some(body) = self.records.iter_mut().find(|r| r.entity_type == "body") {
            if body.tokens.len() >= 4 {
                body.tokens[3] = SatToken::Pointer(SatPointer::new(index));
            }
        }
        if let Some(term) = terminator {
            self.records.push(term);
        }
        self.header.num_records = self.records.len();
    }

    /// Returns the number of entity records.
    pub fn record_count(&self) -> usize {
        self.records.len()
    }

    /// Returns a record by index.
    ///
    /// Records are parsed and appended in index order, so slot `index` almost
    /// always holds the record whose `.index == index` — an O(1) hit. Only a
    /// document whose records were re-ordered or hand-built falls back to the
    /// linear scan. Tessellation resolves O(records) pointers per solid, so the
    /// old unconditional scan made every solid O(records²) — the dominant cost
    /// of meshing an ACIS-heavy drawing.
    pub fn record(&self, index: usize) -> Option<&SatRecord> {
        if let Some(r) = self.records.get(index) {
            if r.index == index as i32 {
                return Some(r);
            }
        }
        self.records.iter().find(|r| r.index == index as i32)
    }

    /// Returns a mutable record by index.
    pub fn record_mut(&mut self, index: usize) -> Option<&mut SatRecord> {
        self.subtypes.clear();
        if matches!(self.records.get(index), Some(r) if r.index == index as i32) {
            return self.records.get_mut(index);
        }
        self.records.iter_mut().find(|r| r.index == index as i32)
    }

    /// Returns all records of a given entity type.
    pub fn records_of_type(&self, entity_type: &str) -> Vec<&SatRecord> {
        self.records
            .iter()
            .filter(|r| r.entity_type == entity_type)
            .collect()
    }

    /// Returns all body records.
    pub fn bodies(&self) -> Vec<SatBody<'_>> {
        self.records
            .iter()
            .filter_map(SatBody::from_record)
            .collect()
    }

    /// Returns all subshell records.
    pub fn subshells(&self) -> Vec<SatSubshell<'_>> {
        self.records
            .iter()
            .filter_map(SatSubshell::from_record)
            .collect()
    }

    /// Returns all wire topology records.
    pub fn wires(&self) -> Vec<SatWire<'_>> {
        self.records
            .iter()
            .filter_map(SatWire::from_record)
            .collect()
    }

    /// Returns all derived attribute records.
    pub fn attributes(&self) -> Vec<SatAttribute<'_>> {
        self.records
            .iter()
            .filter_map(SatAttribute::from_record)
            .collect()
    }

    /// Returns all face records.
    pub fn faces(&self) -> Vec<SatFace<'_>> {
        self.records
            .iter()
            .filter_map(SatFace::from_record)
            .collect()
    }

    /// Returns all edge records.
    pub fn edges(&self) -> Vec<SatEdge<'_>> {
        self.records
            .iter()
            .filter_map(SatEdge::from_record)
            .collect()
    }

    /// Returns all vertex records.
    pub fn vertices(&self) -> Vec<SatVertex<'_>> {
        self.records
            .iter()
            .filter_map(SatVertex::from_record)
            .collect()
    }

    /// Returns all B-spline surface-family records.
    pub fn spline_surfaces(&self) -> Vec<SatSplineSurface<'_>> {
        self.records
            .iter()
            .filter_map(SatSplineSurface::from_record)
            .collect()
    }

    /// Adds a record and returns its index.
    pub fn add_record(&mut self, mut record: SatRecord) -> i32 {
        self.subtypes.clear();
        let index = self.records.len() as i32;
        record.index = index;
        self.records.push(record);
        self.header.num_records = self.records.len();
        index
    }

    /// Returns the record that a pointer refers to.
    pub fn resolve(&self, ptr: SatPointer) -> Option<&SatRecord> {
        if ptr.is_null() {
            None
        } else {
            self.record(ptr.0 as usize)
        }
    }

    /// Resolve a shared ACIS subtype definition by its file-global index.
    ///
    /// Subtypes are numbered in encounter order across all entity records.
    /// `{ ref n }` blocks reference an earlier definition and do not consume
    /// an index of their own. The returned slice excludes the surrounding
    /// braces but includes the subtype identifier and its complete payload.
    ///
    /// Every reference used to rescan the document from its first record, so
    /// a body resolving one reference per face cost faces x records. The
    /// definitions' positions are now indexed once (see [`Self::records`]);
    /// a lookup checks that its position still opens a definition and falls
    /// back to the scan when it does not.
    pub fn subtype_tokens(&self, requested: usize) -> Option<&[SatToken]> {
        match self.indexed_subtype(requested) {
            Ok(Some((record, at))) => subtype_body(&self.records[record].tokens, at),
            Ok(None) => None,
            Err(()) => self.scan_subtype_tokens(requested),
        }
    }

    /// The indexed `(record, token)` of definition `requested`, building the
    /// index when it is missing or was built from another record list.
    /// `Ok(None)` when there is no such definition; `Err` when the index
    /// cannot answer (the caller then scans).
    fn indexed_subtype(&self, requested: usize) -> Result<Option<(usize, usize)>, ()> {
        let shape = (self.records.len(), self.records.as_ptr() as usize);
        let lookup = |entries: &SubtypeEntries| {
            if (entries.records_len, entries.records_ptr) != shape {
                return Err(());
            }
            let Some(&(record, at)) = entries.starts.get(requested) else {
                return Ok(None);
            };
            let (record, at) = (record as usize, at as usize);
            match self.records.get(record) {
                Some(r) if at < r.tokens.len() && opens_subtype_definition(&r.tokens, at) => {
                    Ok(Some((record, at)))
                }
                _ => Err(()),
            }
        };
        {
            let guard = self.subtypes.0.read().unwrap_or_else(|e| e.into_inner());
            if let Some(entries) = guard.as_ref() {
                if let Ok(found) = lookup(entries) {
                    return Ok(found);
                }
            }
        }
        let mut guard = self.subtypes.0.write().unwrap_or_else(|e| e.into_inner());
        let mut starts = Vec::new();
        for (record, r) in self.records.iter().enumerate() {
            for at in 0..r.tokens.len() {
                if opens_subtype_definition(&r.tokens, at) {
                    let record = u32::try_from(record).map_err(|_| ())?;
                    let at = u32::try_from(at).map_err(|_| ())?;
                    starts.push((record, at));
                }
            }
        }
        let entries = guard.insert(SubtypeEntries {
            records_len: shape.0,
            records_ptr: shape.1,
            starts,
        });
        lookup(entries)
    }

    /// The definition found by walking every record in order: what the index
    /// replaces, kept for a lookup the index cannot answer.
    fn scan_subtype_tokens(&self, requested: usize) -> Option<&[SatToken]> {
        let mut current = 0usize;
        for record in &self.records {
            let tokens = &record.tokens;
            for start in 0..tokens.len() {
                if !opens_subtype_definition(tokens, start) {
                    continue;
                }
                if current == requested {
                    return subtype_body(tokens, start);
                }
                current += 1;
            }
        }
        None
    }

    /// Validates the document structure.
    ///
    /// Checks that all pointers reference valid records and that
    /// the topology is consistent.
    pub fn validate(&self) -> Vec<SatValidationError> {
        let mut errors = Vec::new();
        let max_index = self.records.len() as i32;

        for record in &self.records {
            // Check attribute pointer
            if !record.attribute.is_null() {
                if let Some(idx) = record.attribute.index() {
                    if idx as i32 >= max_index {
                        errors.push(SatValidationError::InvalidPointer {
                            record_index: record.index,
                            pointer_value: record.attribute.0,
                            context: "attribute".to_string(),
                        });
                    }
                }
            }

            // Check all token pointers
            for (i, token) in record.tokens.iter().enumerate() {
                if let SatToken::Pointer(p) = token {
                    if !p.is_null() {
                        if let Some(idx) = p.index() {
                            if idx as i32 >= max_index {
                                errors.push(SatValidationError::InvalidPointer {
                                    record_index: record.index,
                                    pointer_value: p.0,
                                    context: format!("token[{}]", i),
                                });
                            }
                        }
                    }
                }
            }
        }

        errors
    }

    /// Fill missing vertex-edge and edge-coedge links for ACIS serialization.
    /// Preserve existing non-null links.
    pub fn complete_brep_links(&mut self) {
        use std::collections::HashMap;
        self.subtypes.clear();

        let mut vertex_edges = HashMap::<i32, i32>::new();
        let mut edge_coedges = HashMap::<i32, i32>::new();

        for record in &self.records {
            if record.is_a("edge") {
                for token in [1, 3] {
                    if let Some(vertex) =
                        record.token_pointer(token).filter(|value| !value.is_null())
                    {
                        vertex_edges.entry(vertex.0).or_insert(record.index);
                    }
                }
            } else if record.is_a("coedge") {
                if let Some(edge) = record.token_pointer(4).filter(|value| !value.is_null()) {
                    edge_coedges.entry(edge.0).or_insert(record.index);
                }
            }
        }

        for record in &mut self.records {
            if record.is_a("vertex") {
                let missing_edge = record.token_pointer(1).is_none_or(|value| value.is_null());
                if missing_edge {
                    if let Some(&edge) = vertex_edges.get(&record.index) {
                        record.tokens[1] = SatToken::Pointer(SatPointer::new(edge));
                    }
                }
            } else if record.is_a("edge") {
                let missing_coedge = record.token_pointer(5).is_none_or(|value| value.is_null());
                if missing_coedge {
                    if let Some(&coedge) = edge_coedges.get(&record.index) {
                        record.tokens[5] = SatToken::Pointer(SatPointer::new(coedge));
                    }
                }
            }
        }
    }

    /// Strip non-geometry entities for SAB binary encoding.
    ///
    /// ACAD/IntelliCAD's ACIS SAB format only includes core geometric
    /// entities. Custom attribute entities (like `eye_refinement`,
    /// `vertex_template`, `*-attrib`) cause "NOT THAT KIND OF CLASS"
    /// errors in the ACIS kernel when encountered in SAB binary data.
    ///
    /// This method removes all non-core entities and remaps pointer
    /// references in the remaining records. Face and edge colour attributes
    /// stay: the modeler's own binary data carries them, and they are what
    /// gives a face a colour of its own.
    pub fn strip_for_sab(&mut self) {
        self.subtypes.clear();
        // Determine which records to keep.
        // Core ACIS base types (last segment after hyphen split):
        let keep: Vec<bool> = self
            .records
            .iter()
            .map(|r| {
                Self::is_core_geometry_type(&r.entity_type)
                    || matches!(
                        r.entity_type.as_str(),
                        "color-adesk-attrib" | "truecolor-adesk-attrib"
                    )
            })
            .collect();

        let kept_count = keep.iter().filter(|&&k| k).count();
        if kept_count == self.records.len() {
            return; // nothing to strip
        }

        // Build old-index → new-index mapping.
        // Removed records map to -1 (null pointer).
        let mut index_map = vec![-1i32; self.records.len()];
        let mut new_idx: i32 = 0;
        for (old_idx, &kept) in keep.iter().enumerate() {
            if kept {
                index_map[old_idx] = new_idx;
                new_idx += 1;
            }
        }

        // Remap a single pointer value
        let remap = |p: i32| -> i32 {
            if p < 0 || (p as usize) >= index_map.len() {
                -1
            } else {
                index_map[p as usize]
            }
        };

        // Filter and remap records
        let mut new_records = Vec::with_capacity(kept_count);
        let old_records = std::mem::take(&mut self.records);
        for (old_idx, record) in old_records.into_iter().enumerate() {
            if !keep[old_idx] {
                continue;
            }
            let mut rec = record;
            rec.index = index_map[old_idx];

            // Remap the attribute pointer: null unless a kept attribute heads it.
            rec.attribute = SatPointer::new(remap(rec.attribute.0));

            // Remap all pointer tokens
            for token in &mut rec.tokens {
                if let SatToken::Pointer(p) = token {
                    p.0 = remap(p.0);
                }
            }

            new_records.push(rec);
        }

        self.records = new_records;
        self.header.num_records = self.records.len();

        // Normalize spatial_resolution to 1.0 for SAB output.
        // IntelliCAD/ACAD always use 1.0 in native SAB data.
        // Source files from older ACIS versions may use different values
        // (e.g. 10.0) which can cause compatibility issues.
        self.header.spatial_resolution = 1.0;
    }

    pub fn completed_for_restore(&self) -> Option<SatDocument> {
        if self.header.version.major < 7 {
            return None;
        }
        let roots_uncounted = self.header.num_bodies == 0
            && self
                .records
                .iter()
                .any(|record| record.entity_type == "body");
        if !roots_uncounted && !self.records.iter().any(|r| Self::missing_tail(r).is_some()) {
            return None;
        }
        let mut doc = self.clone();
        for record in &mut doc.records {
            if let Some(tail) = Self::missing_tail(record) {
                record.tokens.extend(tail);
                record.raw_text = None;
            }
        }
        if roots_uncounted {
            doc.bodies_first();
        }
        Some(doc)
    }

    pub(crate) fn missing_tail(record: &SatRecord) -> Option<Vec<SatToken>> {
        let ident = |name: &str| SatToken::Ident(name.to_string());
        // Everything after the leading `$-1` that is neither a pointer nor a
        // number: senses, range markers, convexity.
        let keywords = record
            .tokens
            .iter()
            .skip(1)
            .filter(|token| {
                token.as_pointer().is_none()
                    && token.as_float().is_none()
                    && token.coordinate_components().is_none()
            })
            .count();
        let infinite = |sense: &str, ends: usize| {
            let mut tail = vec![ident(sense)];
            tail.extend((0..ends).map(|_| ident("I")));
            tail
        };
        match record.entity_type.as_str() {
            "plane-surface" | "sphere-surface" | "torus-surface" if keywords == 0 => {
                Some(infinite("forward_v", 4))
            }
            // A cone already carries the two `I` continuation markers before
            // its half-angle.
            "cone-surface" if keywords <= 2 => Some(infinite("forward", 4)),
            "straight-curve" | "ellipse-curve" if keywords == 0 => {
                Some(vec![ident("I"), ident("I")])
            }
            // $-1 $start t0 $end t1 $coedge $curve sense — convexity missing.
            "edge" if record.tokens.len() == 8 => {
                Some(vec![SatToken::String("unknown".to_string())])
            }
            _ => None,
        }
    }

    /// One document per `body` record, each holding that body's records —
    /// everything its pointers reach without crossing into another body —
    /// renumbered in their original order, plus any `asmheader` record.
    ///
    /// A file with several bodies restores as several objects, one each; a
    /// document with at most one body comes back unchanged.
    pub fn split_bodies(&self) -> Vec<SatDocument> {
        let position = |pointer: SatPointer| -> Option<usize> {
            let at = pointer.index()?;
            if self
                .records
                .get(at)
                .is_some_and(|record| record.index == at as i32)
            {
                return Some(at);
            }
            self.records
                .iter()
                .position(|record| record.index == pointer.0)
        };
        let bodies: Vec<usize> = (0..self.records.len())
            .filter(|&at| self.records[at].entity_type == "body")
            .collect();
        if bodies.len() <= 1 {
            return vec![self.clone()];
        }
        bodies
            .iter()
            .map(|&body| {
                let mut keep = vec![false; self.records.len()];
                for (at, record) in self.records.iter().enumerate() {
                    keep[at] = record.entity_type == "asmheader";
                }
                let mut pending = vec![body];
                keep[body] = true;
                while let Some(at) = pending.pop() {
                    for pointer in self.records[at].pointers() {
                        let Some(next) = position(pointer) else {
                            continue;
                        };
                        if !keep[next] && self.records[next].entity_type != "body" {
                            keep[next] = true;
                            pending.push(next);
                        }
                    }
                }
                let mut index_map = vec![-1i32; self.records.len()];
                let mut count = 0;
                for at in 0..self.records.len() {
                    if keep[at] {
                        index_map[at] = count;
                        count += 1;
                    }
                }
                // A pointer to a record left behind, or to none at all,
                // becomes null rather than keeping a stale number.
                let remap = |pointer: &mut SatPointer| {
                    pointer.0 = position(*pointer).map_or(-1, |at| index_map[at]);
                };
                let mut document = SatDocument::with_header(self.header.clone());
                for (at, record) in self.records.iter().enumerate() {
                    if !keep[at] {
                        continue;
                    }
                    let mut record = record.clone();
                    record.index = index_map[at];
                    record.raw_text = None;
                    remap(&mut record.attribute);
                    for token in &mut record.tokens {
                        if let SatToken::Pointer(pointer) = token {
                            remap(pointer);
                        }
                    }
                    document.records.push(record);
                }
                document.header.num_records = document.records.len();
                document.header.num_bodies = 1;
                // History records belong to no body and are left behind.
                document.header.has_history = false;
                document
            })
            .collect()
    }

    fn bodies_first(&mut self) {
        self.subtypes.clear();
        let mut order: Vec<usize> = (0..self.records.len()).collect();
        order.sort_by_key(|&at| self.records[at].entity_type != "body");
        let mut index_map = vec![-1i32; order.len()];
        for (new, &old) in order.iter().enumerate() {
            index_map[old] = new as i32;
        }
        let remap = |p: &mut SatPointer| {
            if let Some(at) = p.index().filter(|&at| at < index_map.len()) {
                p.0 = index_map[at];
            }
        };
        let mut old: Vec<Option<SatRecord>> = std::mem::take(&mut self.records)
            .into_iter()
            .map(Some)
            .collect();
        for (new, &at) in order.iter().enumerate() {
            let mut record = old[at].take().expect("each record moves once");
            record.index = new as i32;
            record.raw_text = None;
            remap(&mut record.attribute);
            for token in &mut record.tokens {
                if let SatToken::Pointer(p) = token {
                    remap(p);
                }
            }
            self.records.push(record);
        }
        self.header.num_bodies = self
            .records
            .iter()
            .filter(|record| record.entity_type == "body")
            .count();
    }

    /// Check if an entity type is a core ACIS geometry type that should
    /// be preserved in SAB output.
    fn is_core_geometry_type(entity_type: &str) -> bool {
        // Get the base type (last segment after hyphen split)
        let base = if let Some(pos) = entity_type.rfind('-') {
            &entity_type[pos + 1..]
        } else {
            entity_type
        };

        matches!(
            base,
            "body"
                | "lump"
                | "shell"
                | "subshell"
                | "face"
                | "loop"
                | "coedge"
                | "edge"
                | "vertex"
                | "wire"
                | "point"
                | "curve"
                | "surface"
                | "pcurve"
                | "transform"
                | "asmheader"
        )
    }
}

impl Default for SatDocument {
    fn default() -> Self {
        Self::new()
    }
}

// ============================================================================
// Errors
// ============================================================================

/// Error during SAT parsing.
#[derive(Debug, Clone, PartialEq)]
pub enum SatParseError {
    /// The input text is empty or too short.
    EmptyInput,
    /// Failed to parse the header line.
    InvalidHeader(String),
    /// Failed to parse the product info line.
    InvalidProductInfo(String),
    /// Failed to parse the tolerance line.
    InvalidTolerances(String),
    /// Failed to parse an entity record.
    InvalidRecord { line: usize, message: String },
    /// Unexpected token.
    UnexpectedToken { line: usize, token: String },
}

impl fmt::Display for SatParseError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::EmptyInput => write!(f, "SAT data is empty"),
            Self::InvalidHeader(msg) => write!(f, "Invalid SAT header: {}", msg),
            Self::InvalidProductInfo(msg) => write!(f, "Invalid product info: {}", msg),
            Self::InvalidTolerances(msg) => write!(f, "Invalid tolerances: {}", msg),
            Self::InvalidRecord { line, message } => {
                write!(f, "Invalid SAT record at line {}: {}", line, message)
            }
            Self::UnexpectedToken { line, token } => {
                write!(f, "Unexpected token '{}' at line {}", token, line)
            }
        }
    }
}

impl std::error::Error for SatParseError {}

/// Validation error in a SAT document.
#[derive(Debug, Clone, PartialEq)]
pub enum SatValidationError {
    /// A pointer references a non-existent record.
    InvalidPointer {
        record_index: i32,
        pointer_value: i32,
        context: String,
    },
}

impl fmt::Display for SatValidationError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Self::InvalidPointer {
                record_index,
                pointer_value,
                context,
            } => write!(
                f,
                "Record {} has invalid pointer ${} in {}",
                record_index, pointer_value, context
            ),
        }
    }
}

// ============================================================================
// Helper: SAT Entity Type Classification
// ============================================================================

/// Classification of SAT entity types.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SatEntityCategory {
    /// Assembly header (asmheader).
    Header,
    /// Topological entity (body, lump, shell, face, loop, coedge, edge, vertex).
    Topology,
    /// Geometric entity (point, curve, surface).
    Geometry,
    /// Transform entity.
    Transform,
    /// Attribute entity.
    Attribute,
    /// Unknown entity type.
    Unknown,
}

/// Classify a SAT entity type name.
pub fn classify_entity_type(entity_type: &str) -> SatEntityCategory {
    match entity_type {
        "asmheader" => SatEntityCategory::Header,
        "body" | "lump" | "shell" | "subshell" | "face" | "loop" | "coedge" | "edge" | "vertex"
        | "wire" => SatEntityCategory::Topology,
        "point" | "straight-curve" | "ellipse-curve" | "intcurve-curve" | "bs3-curve"
        | "pcurve" | "plane-surface" | "cone-surface" | "sphere-surface" | "torus-surface"
        | "spline-surface" | "meshsurf-surface" | "bs3-surface" => SatEntityCategory::Geometry,
        "transform" => SatEntityCategory::Transform,
        _ if matches!(
            base_entity_type(entity_type),
            "body"
                | "lump"
                | "shell"
                | "subshell"
                | "face"
                | "loop"
                | "coedge"
                | "edge"
                | "vertex"
                | "wire"
        ) =>
        {
            SatEntityCategory::Topology
        }
        _ if matches!(
            base_entity_type(entity_type),
            "point" | "curve" | "surface" | "pcurve"
        ) =>
        {
            SatEntityCategory::Geometry
        }
        _ if entity_type.ends_with("-attrib") || entity_type.starts_with("attrib") => {
            SatEntityCategory::Attribute
        }
        _ => SatEntityCategory::Unknown,
    }
}

/// Returns the base class from a hyphen-separated SAB entity type.
///
/// For example, `tcoedge-coedge` derives from `coedge`.
pub fn base_entity_type(entity_type: &str) -> &str {
    entity_type.rsplit('-').next().unwrap_or(entity_type)
}

#[cfg(test)]
mod subtype_index_tests {
    use super::*;

    /// The lookup as it was before the index: a walk from the first record.
    /// Kept verbatim as the reference the index must agree with.
    fn reference_scan(doc: &SatDocument, requested: usize) -> Option<&[SatToken]> {
        let mut current = 0usize;
        for record in &doc.records {
            let tokens = &record.tokens;
            for start in 0..tokens.len() {
                if tokens[start].as_ident() != Some("{")
                    || tokens.get(start + 1).and_then(SatToken::as_ident) == Some("ref")
                {
                    continue;
                }
                if current == requested {
                    let mut depth = 1usize;
                    for end in start + 1..tokens.len() {
                        match tokens[end].as_ident() {
                            Some("{") => depth += 1,
                            Some("}") => {
                                depth -= 1;
                                if depth == 0 {
                                    return Some(&tokens[start + 1..end]);
                                }
                            }
                            _ => {}
                        }
                    }
                    return None;
                }
                current += 1;
            }
        }
        None
    }

    /// A small deterministic generator, so every run builds the same document.
    struct Lcg(u64);
    impl Lcg {
        fn next(&mut self, n: u64) -> u64 {
            self.0 = self
                .0
                .wrapping_mul(6364136223846793005)
                .wrapping_add(1442695040888963407);
            (self.0 >> 33) % n
        }
    }

    #[derive(Default)]
    struct Census {
        definitions: usize,
        nested: usize,
        references: usize,
        binary_braces: usize,
    }

    /// `{` and `}` as text identifiers or as binary tags, as both readers
    /// produce them.
    fn brace(open: bool, rng: &mut Lcg, census: &mut Census) -> SatToken {
        if rng.next(2) == 0 {
            SatToken::Ident(if open { "{" } else { "}" }.to_string())
        } else {
            census.binary_braces += 1;
            SatToken::Sab {
                tag: if open { 0x0F } else { 0x10 },
                data: Vec::new(),
            }
        }
    }

    /// One definition, sometimes holding a nested one or a reference to an
    /// earlier definition (references consume no number).
    fn definition(rng: &mut Lcg, census: &mut Census, out: &mut Vec<SatToken>) {
        out.push(brace(true, rng, census));
        census.definitions += 1;
        out.push(SatToken::Ident(format!("kind{}", rng.next(7))));
        out.push(SatToken::Float(rng.next(1000) as f64 / 7.0));
        match rng.next(4) {
            0 => {
                census.nested += 1;
                definition(rng, census, out);
            }
            1 if census.definitions > 1 => {
                census.references += 1;
                out.push(brace(true, rng, census));
                out.push(SatToken::Ident("ref".to_string()));
                out.push(SatToken::Integer(
                    rng.next(census.definitions as u64 - 1) as i64
                ));
                out.push(brace(false, rng, census));
            }
            _ => {}
        }
        out.push(SatToken::Integer(rng.next(100) as i64));
        out.push(brace(false, rng, census));
    }

    fn record(at: usize, tokens: Vec<SatToken>) -> SatRecord {
        let mut r = SatRecord::new(at as i32, "spline-surface");
        r.tokens = tokens;
        r
    }

    /// Hundreds of records with zero to three definitions or references each,
    /// and a last record whose definition never closes.
    fn document(census: &mut Census) -> SatDocument {
        let mut rng = Lcg(2224);
        let mut doc = SatDocument::new();
        for at in 0..400 {
            let mut tokens = vec![SatToken::Pointer(SatPointer::NULL)];
            for _ in 0..rng.next(4) {
                if rng.next(5) == 0 && census.definitions > 0 {
                    census.references += 1;
                    tokens.push(brace(true, &mut rng, census));
                    tokens.push(SatToken::Ident("ref".to_string()));
                    tokens.push(SatToken::Integer(rng.next(census.definitions as u64) as i64));
                    tokens.push(brace(false, &mut rng, census));
                } else {
                    definition(&mut rng, census, &mut tokens);
                }
                tokens.push(SatToken::Enum("forward".to_string()));
            }
            tokens.push(SatToken::Terminator);
            doc.records.push(record(at, tokens));
        }
        let open = brace(true, &mut rng, census);
        census.definitions += 1;
        doc.records.push(record(
            400,
            vec![open, SatToken::Ident("unclosed".to_string())],
        ));
        doc
    }

    fn assert_agrees(doc: &SatDocument, definitions: usize, when: &str) {
        for n in 0..definitions + 8 {
            assert_eq!(
                doc.subtype_tokens(n),
                reference_scan(doc, n),
                "definition {n} {when}"
            );
        }
    }

    #[test]
    fn indexed_lookup_returns_what_the_scan_returns() {
        let mut census = Census::default();
        let doc = document(&mut census);
        // The document exercises what the lookup has to get right.
        assert!(
            census.definitions > 300,
            "{} definitions",
            census.definitions
        );
        assert!(census.nested > 50, "{} nested", census.nested);
        assert!(census.references > 100, "{} references", census.references);
        assert!(
            census.binary_braces > 300,
            "{} binary braces",
            census.binary_braces
        );
        assert!(
            reference_scan(&doc, census.definitions - 1).is_none(),
            "unclosed last"
        );
        assert!(reference_scan(&doc, census.definitions - 2).is_some());

        assert_agrees(&doc, census.definitions, "");
        // Every lookup was answered by the index, none by the fallback scan.
        for n in 0..census.definitions + 8 {
            let indexed = doc.indexed_subtype(n);
            assert!(indexed.is_ok(), "definition {n} fell back to the scan");
            assert_eq!(indexed.unwrap().is_some(), n < census.definitions);
        }
        // Out of order too: the index does not depend on the order of use.
        let mut rng = Lcg(7);
        for _ in 0..2000 {
            let n = rng.next(census.definitions as u64 + 8) as usize;
            assert_eq!(
                doc.subtype_tokens(n),
                reference_scan(&doc, n),
                "definition {n}"
            );
        }
    }

    #[test]
    fn indexed_lookup_follows_edits_of_the_records() {
        let mut census = Census::default();
        let mut doc = document(&mut census);
        let mut definitions = census.definitions;
        assert_agrees(&doc, definitions, "before edits");

        // A definition inserted in front of every other one renumbers them all.
        let mut rng = Lcg(11);
        let mut inserted = Vec::new();
        definition(&mut rng, &mut Census::default(), &mut inserted);
        let added = inserted
            .iter()
            .enumerate()
            .filter(|(at, _)| opens_subtype_definition(&inserted, *at))
            .count();
        let first = doc.record_mut(0).unwrap();
        first.tokens.splice(1..1, inserted).for_each(drop);
        definitions += added;
        assert_agrees(&doc, definitions, "after record_mut");

        // Records pushed straight onto the field.
        let mut tokens = Vec::new();
        definition(&mut rng, &mut Census::default(), &mut tokens);
        definitions += tokens
            .iter()
            .enumerate()
            .filter(|(at, _)| opens_subtype_definition(&tokens, *at))
            .count();
        let at = doc.records.len();
        doc.records.push(record(at, tokens));
        assert_agrees(&doc, definitions, "after a push");

        // The record list replaced, here by its own first half.
        // (`definitions` stays an upper bound: past the end both answer None.)
        let half: Vec<SatRecord> = doc.records[..200].to_vec();
        doc.records = half;
        assert!(
            reference_scan(&doc, definitions * 3 / 4).is_none(),
            "fewer definitions now"
        );
        assert_agrees(&doc, definitions, "after replacing the records");

        // A copy answers alike and does not share the original's index.
        let copy = doc.clone();
        assert_eq!(copy, doc);
        assert_agrees(&copy, definitions, "in a copy");
    }
}

#[cfg(all(test, feature = "serde"))]
mod serde_tests {
    use super::*;

    fn raw(tag: u8, data: Vec<u8>) -> SatToken {
        SatToken::Sab { tag, data }
    }

    fn counted_string(prefix_size: usize, value: &str) -> Vec<u8> {
        let mut data = match prefix_size {
            1 => vec![value.len() as u8],
            2 => (value.len() as u16).to_le_bytes().to_vec(),
            4 => (value.len() as u32).to_le_bytes().to_vec(),
            _ => unreachable!(),
        };
        data.extend_from_slice(value.as_bytes());
        data
    }

    fn assert_semantic_json(token: SatToken, expected_json: serde_json::Value, expected: SatToken) {
        let actual = serde_json::to_value(&token).unwrap();
        assert_eq!(actual, expected_json);
        assert_eq!(
            serde_json::from_value::<SatToken>(actual).unwrap(),
            expected
        );
    }

    #[test]
    fn sab_coordinate_tokens_use_the_legacy_position_json_shape() {
        let values = [8.863414495014042e-14, -1.0, 0.0];
        let data = values
            .into_iter()
            .flat_map(f64::to_le_bytes)
            .collect::<Vec<_>>();
        let token = SatToken::Sab { tag: 0x14, data };

        assert_eq!(
            serde_json::to_value(&token).unwrap(),
            serde_json::json!({ "Position": values })
        );
        assert_eq!(
            serde_json::from_value::<SatToken>(serde_json::json!({ "Position": values })).unwrap(),
            SatToken::Position(values[0], values[1], values[2])
        );
    }

    #[test]
    fn sab_numeric_tokens_use_their_legacy_json_shapes() {
        assert_semantic_json(
            raw(0x02, (-7i8).to_le_bytes().to_vec()),
            serde_json::json!({ "Integer": -7 }),
            SatToken::Integer(-7),
        );
        assert_semantic_json(
            raw(0x03, (-300i16).to_le_bytes().to_vec()),
            serde_json::json!({ "Integer": -300 }),
            SatToken::Integer(-300),
        );
        assert_semantic_json(
            raw(0x04, 42i32.to_le_bytes().to_vec()),
            serde_json::json!({ "Integer": 42 }),
            SatToken::Integer(42),
        );
        assert_semantic_json(
            raw(0x15, 2i32.to_le_bytes().to_vec()),
            serde_json::json!({ "Integer": 2 }),
            SatToken::Integer(2),
        );
        assert_semantic_json(
            raw(0x17, i64::MAX.to_le_bytes().to_vec()),
            serde_json::json!({ "Integer": i64::MAX }),
            SatToken::Integer(i64::MAX),
        );
        assert_semantic_json(
            raw(0x05, 1.5f32.to_le_bytes().to_vec()),
            serde_json::json!({ "Float": 1.5 }),
            SatToken::Float(1.5),
        );
        assert_semantic_json(
            raw(0x06, 1.0f64.to_le_bytes().to_vec()),
            serde_json::json!({ "Float": 1.0 }),
            SatToken::Float(1.0),
        );
    }

    #[test]
    fn sab_text_and_control_tokens_use_their_legacy_json_shapes() {
        for (tag, prefix_size) in [(0x07, 1), (0x08, 2), (0x09, 4), (0x12, 4)] {
            assert_semantic_json(
                raw(tag, counted_string(prefix_size, "unknown")),
                serde_json::json!({ "String": "unknown" }),
                SatToken::String("unknown".to_string()),
            );
        }
        for tag in [0x0D, 0x0E] {
            assert_semantic_json(
                raw(tag, counted_string(1, "curve")),
                serde_json::json!({ "Ident": "curve" }),
                SatToken::Ident("curve".to_string()),
            );
        }
        assert_semantic_json(
            raw(0x0A, Vec::new()),
            serde_json::json!("False"),
            SatToken::False,
        );
        assert_semantic_json(
            raw(0x0B, Vec::new()),
            serde_json::json!("True"),
            SatToken::True,
        );
        assert_semantic_json(
            raw(0x0C, 123i32.to_le_bytes().to_vec()),
            serde_json::json!({ "Pointer": 123 }),
            SatToken::Pointer(SatPointer::new(123)),
        );
        assert_semantic_json(
            raw(0x0F, Vec::new()),
            serde_json::json!({ "Ident": "{" }),
            SatToken::Ident("{".to_string()),
        );
        assert_semantic_json(
            raw(0x10, Vec::new()),
            serde_json::json!({ "Ident": "}" }),
            SatToken::Ident("}".to_string()),
        );
        assert_semantic_json(
            raw(0x11, Vec::new()),
            serde_json::json!("Terminator"),
            SatToken::Terminator,
        );
    }

    #[test]
    fn unsupported_and_malformed_sab_tokens_keep_the_raw_json_shape() {
        let tokens = [
            raw(0x06, vec![0; 7]),
            raw(0x07, vec![2, b'a']),
            raw(0x07, vec![1, 0xFF]),
            raw(0x0F, vec![0]),
            raw(0x16, vec![0; 16]),
            raw(0xFF, vec![1, 2, 3]),
        ];

        for token in tokens {
            let expected = token.clone();
            let json = serde_json::to_value(&token).unwrap();
            assert!(
                json.get("Sab").is_some(),
                "unexpected semantic JSON: {json}"
            );
            assert_eq!(serde_json::from_value::<SatToken>(json).unwrap(), expected);
        }
    }
}

#[cfg(test)]
mod spline_knot_limit_tests {
    use super::*;

    /// Tokens of a record text: integers, floats (with a '.'), identifiers.
    fn tokens(text: &str) -> Vec<SatToken> {
        text.split_whitespace()
            .map(|t| {
                if let Ok(i) = t.parse::<i64>() {
                    SatToken::Integer(i)
                } else if let Ok(f) = t.parse::<f64>() {
                    SatToken::Float(f)
                } else {
                    SatToken::Ident(t.to_string())
                }
            })
            .collect()
    }

    /// A degree-1 line from (5, 0, 0) to (5, 0, 8): knots 0 and 1, `first`
    /// the multiplicity of the first one.
    fn line(degree: i64, first: i64) -> Vec<SatToken> {
        tokens(&format!("exactcur full nubs {degree} open 2 0 {first} 1 1 5 0 0 5 0 8 0 null_surface"))
    }

    #[test]
    fn a_knot_repeats_at_most_degree_plus_one_times() {
        assert!(decode_bspline_curve(&line(1, 1)).is_some());
        assert_eq!(decode_bspline_curve(&line(1, 3)), None);
        assert_eq!(decode_bspline_curve(&line(1, 4_000_000_000)), None);
        let t = line(1, 3);
        assert_eq!(SatPCurve::bspline_at(&t, 2), None);
    }

    #[test]
    fn a_negative_degree_is_refused() {
        assert_eq!(decode_bspline_curve(&line(-1, 1)), None);
        assert_eq!(SatPCurve::bspline_at(&line(-1, 1), 2), None);
    }
}
