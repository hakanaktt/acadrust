//! Modeler data in the format of an older drawing version.
//!
//! Each DWG version before 2013 holds modeler data of its own release, and a
//! reader of that version cannot load a later one. AutoCAD converts the data
//! when it saves an older version. The rules here are those its 2010, 2007
//! and 2004 saves of the same bodies show. Data made of planes, cones,
//! spheres, tori, straight lines and ellipses differs in a few fields only.
//! Spline geometry does so down to 2010; for an earlier release it is
//! computed anew by the modeler, which is not done here.

use super::{SatDocument, SatRecord, SatToken, SatVersion};
use crate::types::DxfVersion;

/// The release number a version's modeler data has at most, as
/// `SatVersion::major`; `None` from 2013 on, and for versions before 2004,
/// whose data is of the ACIS 4.0 text form.
pub fn release_of(version: DxfVersion) -> Option<u32> {
    match version {
        DxfVersion::AC1018 => Some(208),
        DxfVersion::AC1021 => Some(212),
        DxfVersion::AC1024 => Some(215),
        _ => None,
    }
}

/// Further bits AutoCAD sets beside the history flag in the header of the data
/// of an R2010 and an R2007 file; without them it does not load spline data.
pub(super) fn header_bits(header: &super::SatHeader) -> u32 {
    match header.version.major {
        215 => 24,
        212 => 26,
        _ => 0,
    }
}

impl SatDocument {
    /// The same data in the format of `release`, or `None` when it cannot be
    /// converted.
    pub fn for_release(&self, release: u32) -> Option<SatDocument> {
        let from = self.header.version.major;
        let mut made = self.clone();
        if from <= release {
            return Some(made);
        }
        let computed = |record: &SatRecord| {
            let kind = record.entity_type.as_str();
            kind.starts_with("tcoedge")
                || kind.starts_with("tedge")
                || kind.starts_with("tvertex")
                || matches!(kind, "spline-surface" | "intcurve-curve" | "pcurve")
        };
        if release < 215 && self.records.iter().any(computed) {
            return None;
        }
        for record in &mut made.records {
            let kind = record.entity_type.clone();
            let tokens = &mut record.tokens;
            if from > 215 {
                match kind.as_str() {
                    // an integer between the loop and the parameter curve
                    "coedge" | "tcoedge-coedge" if tokens.get(7).is_some_and(is_integer) => {
                        tokens.remove(7);
                    }
                    "spline-surface" | "intcurve-curve" | "pcurve" => older_spline(tokens),
                    _ => {}
                }
            }
            // which end of the edge the vertex is
            if from > 208 && release <= 208 && kind == "vertex" {
                if tokens.get(2).is_some_and(is_integer) {
                    tokens.remove(2);
                }
            }
            record.raw_text = None;
        }
        made.header.version = SatVersion::new(release, 0, 0);
        Some(made)
    }
}

fn is_integer(token: &SatToken) -> bool {
    !matches!(token, SatToken::Pointer(_) | SatToken::Float(_)) && token.as_integer().is_some()
}

fn is_flag(token: &SatToken) -> bool {
    matches!(
        token,
        SatToken::True | SatToken::False | SatToken::Enum(_) | SatToken::Sab { tag: 0x0A | 0x0B, .. }
    )
}

fn names(token: &SatToken, name: &str) -> bool {
    token.as_ident() == Some(name) || token.as_string() == Some(name)
}

/// The fields a release after 215 added to three kinds of spline definition.
fn older_spline(tokens: &mut Vec<SatToken>) {
    let mut at = 0;
    while at < tokens.len() {
        let kind = ["par_int_cur", "sweep_sur", "loft_spl_sur"]
            .into_iter()
            .find(|name| names(&tokens[at], name));
        let Some(kind) = kind else {
            at += 1;
            continue;
        };
        let end = definition_end(tokens, at);
        match kind {
            // a flag that ends the definition
            "par_int_cur" => {
                if end > at + 1 && is_flag(&tokens[end - 1]) && is_flag(&tokens[end - 2]) {
                    tokens.remove(end - 1);
                }
            }
            // whether a law is used, and a field before the surface data
            _ => {
                if kind == "sweep_sur" {
                    if let Some(token) = tokens.get_mut(at + 3) {
                        if token.as_integer() == Some(-1) {
                            *token = SatToken::Sab {
                                tag: 0x04,
                                data: 1_i32.to_le_bytes().to_vec(),
                            };
                        }
                    }
                }
                let data = (at + 2..end.min(tokens.len()))
                    .rev()
                    .find(|&i| names(&tokens[i], "nubs") || names(&tokens[i], "nurbs"));
                if let Some(data) = data.filter(|data| data - 2 > at) {
                    let extra = &tokens[data - 2];
                    if is_flag(extra) || extra.as_integer() == Some(0) {
                        tokens.remove(data - 2);
                    }
                }
            }
        }
        at += 1;
    }
}

/// Where the definition named at `at` closes: its `}` token.
fn definition_end(tokens: &[SatToken], at: usize) -> usize {
    let mut depth = 1;
    for (i, token) in tokens.iter().enumerate().skip(at + 1) {
        if names(token, "{") || matches!(token, SatToken::Sab { tag: 0x0F, .. }) {
            depth += 1;
        } else if names(token, "}") || matches!(token, SatToken::Sab { tag: 0x10, .. }) {
            depth -= 1;
            if depth == 0 {
                return i;
            }
        }
    }
    tokens.len()
}
