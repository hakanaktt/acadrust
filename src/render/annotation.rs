//! Annotative objects, as a layout viewport shows them.
//!
//! An annotative object keeps one representation per annotation scale in its
//! extension dictionary (see
//! [`ObjectContextData`](crate::objects::ObjectContextData)); its own fields
//! hold the default one. A viewport has an annotation scale of its own: it
//! draws the representation stored for that scale, and leaves the object out
//! when there is none, unless its layout shows all annotative objects.

use crate::document::CadDocument;
use crate::entities::{Dimension, EntityType, MText, Text, TextHorizontalAlignment, TextVerticalAlignment, Viewport};
use crate::objects::{ObjectContextData, ObjectContextKind, ObjectType};
use crate::types::{Handle, Vector3};
use crate::xdata::XDataValue;

/// The annotation scale of the viewport being drawn.
#[derive(Clone)]
pub(crate) struct AnnotationView {
    name: String,
    /// Drawing units per paper unit: 0.5 for 1:500 in a drawing in metres.
    ratio: f64,
    /// The layout's ANNOALLVISIBLE.
    show_all: bool,
}

/// What a viewport draws for an entity.
pub(crate) enum Shown {
    /// Not an annotative object, or one whose own fields are what shows.
    AsStored,
    /// An annotative object with no representation at the viewport's scale.
    Hidden(String),
    /// The entity as its representation at the viewport's scale has it.
    As {
        entity: Box<EntityType>,
        /// What DIMSCALE 0 stands for here: sizes taken from an annotative
        /// dimension style are paper sizes.
        dim_scale: f64,
    },
}

fn ratio(doc: &CadDocument, handle: Handle) -> Option<(&str, f64)> {
    let Some(ObjectType::Scale(scale)) = doc.objects.get(&handle) else {
        return None;
    };
    let ratio = scale.drawing_units / scale.paper_units;
    (ratio.is_finite() && ratio > 0.0).then_some((scale.name.as_str(), ratio))
}

fn flag(record: Option<&crate::xdata::ExtendedDataRecord>) -> bool {
    record.is_some_and(|r| matches!(r.values.last(), Some(XDataValue::Integer16(n)) if *n != 0))
}

impl AnnotationView {
    /// `None` when the viewport names no annotation scale: everything is then
    /// drawn as stored.
    pub(crate) fn of(doc: &CadDocument, viewport: &Viewport) -> Option<Self> {
        let (name, ratio) = ratio(doc, doc.viewport_annotation_scale(viewport.common.handle)?)?;
        let show_all = doc.objects.values().any(|object| match object {
            ObjectType::Layout(layout) if layout.block_record == viewport.common.owner_handle => {
                flag(doc.object_xdata(layout.handle).and_then(|x| x.get_record("AcadAnnoAV")))
            }
            _ => false,
        });
        Some(Self { name: name.to_string(), ratio, show_all })
    }
}

fn entry(doc: &CadDocument, dictionary: Handle, key: &str) -> Option<Handle> {
    match doc.objects.get(&dictionary)? {
        ObjectType::Dictionary(d) => d.get(key),
        _ => None,
    }
}

/// The representations of `entity`, empty when it is not annotative.
pub(crate) fn representations<'a>(doc: &'a CadDocument, entity: &EntityType) -> Vec<&'a ObjectContextData> {
    let Some(list) = entity
        .common()
        .xdictionary_handle
        .and_then(|x| entry(doc, x, "AcDbContextDataManager"))
        .and_then(|m| entry(doc, m, "ACDB_ANNOTATIONSCALES"))
    else {
        return Vec::new();
    };
    let Some(ObjectType::Dictionary(list)) = doc.objects.get(&list) else {
        return Vec::new();
    };
    list.entries
        .iter()
        .filter_map(|(_, handle)| match doc.objects.get(handle) {
            Some(ObjectType::ObjectContextData(leaf)) => Some(&**leaf),
            _ => None,
        })
        .collect()
}

/// `placed` is the angle of the entity's X axis on the sheet: the viewport's twist and the turn of every reference it is
/// drawn through.
pub(crate) fn resolve(doc: &CadDocument, view: &AnnotationView, entity: &EntityType, placed: f64) -> Shown {
    let all = representations(doc, entity);
    let Some(default) = all.iter().find(|leaf| leaf.is_default).or_else(|| all.first()) else {
        return Shown::AsStored;
    };
    let Some((_, stored)) = ratio(doc, default.scale) else {
        return Shown::AsStored;
    };
    let matching = all.iter().find(|leaf| {
        ratio(doc, leaf.scale).is_some_and(|(name, r)| {
            name.eq_ignore_ascii_case(&view.name) && (r - view.ratio).abs() <= view.ratio * 1e-9
        })
    });
    let (leaf, at) = match matching {
        Some(leaf) => (*leaf, view.ratio),
        None if view.show_all => (*default, stored),
        None => return Shown::Hidden(view.name.clone()),
    };
    let factor = at / stored;
    let level = flag(entity.common().extended_data.get_record("AcadAnnoPO")).then_some(-placed);
    let own_fields = leaf.is_default && level.is_none();
    let mut drawn = match (entity, &leaf.kind) {
        (EntityType::Text(t), ObjectContextKind::Text { rotation, insertion, alignment, .. }) if !own_fields => {
            EntityType::Text(text(t, factor, level.unwrap_or(*rotation), leaf.is_default, *insertion, *alignment))
        }
        (EntityType::MText(t), ObjectContextKind::MText(context)) if !own_fields => {
            let mut m: MText = (**t).clone();
            let direction = context.x_axis_dir;
            let angle = level.unwrap_or_else(|| direction.y.atan2(direction.x));
            m.rotation = angle;
            m.dwg_x_direction = Some(Vector3::new(angle.cos(), angle.sin(), 0.0));
            if !leaf.is_default {
                m.insertion_point = context.insertion;
                m.height *= factor;
                m.rectangle_width = if context.rect_width > 0.0 { context.rect_width } else { m.rectangle_width * factor };
                m.rectangle_height = m.rectangle_height.map(|h| h * factor);
                m.value = with_heights_scaled(&m.value, factor);
            }
            EntityType::MText(Box::new(m))
        }
        (EntityType::Dimension(d), ObjectContextKind::Dim(context)) if !leaf.is_default => {
            let Some(block) = doc.block_records.iter().find(|r| r.handle == context.block) else {
                return Shown::AsStored;
            };
            let mut d: Dimension = (**d).clone();
            let base = d.base_mut();
            base.block_name = block.name.clone();
            base.text_middle_point.x = context.def_pt.x;
            base.text_middle_point.y = context.def_pt.y;
            EntityType::Dimension(Box::new(d))
        }
        (EntityType::MultiLeader(m), ObjectContextKind::MLeader(context)) if !leaf.is_default => {
            let mut m = m.clone();
            let style = m.context.text_style_handle;
            m.context = context.clone();
            m.context.text_style_handle = m.context.text_style_handle.or(style);
            m.arrowhead_size = context.arrowhead_size;
            m.scale_factor = context.scale_factor;
            m.text_height = context.text_height;
            m.dogleg_length *= factor;
            m.common.graphic_data = None;
            EntityType::MultiLeader(m)
        }
        (EntityType::Leader(l), ObjectContextKind::Leader(context)) => {
            let mut l = l.clone();
            if !leaf.is_default && context.points.len() >= 2 {
                l.vertices = context.points.clone();
            }
            // DIMASZ is a paper size here; the annotation scale takes the place
            // of DIMSCALE, whatever the style or the leader's overrides say.
            if let Some(style) = doc.dim_styles.get(&l.dimension_style) {
                let style = style.with_overrides(&l.common.extended_data).unwrap_or_else(|| style.clone());
                l.arrow_size = style.dimasz * at;
            }
            // No arrowhead where the first segment is shorter than two of them.
            if let [tip, next, ..] = l.vertices[..] {
                if (next - tip).length() < 2.0 * l.arrow_size {
                    l.arrow_enabled = false;
                }
            }
            EntityType::Leader(l)
        }
        (EntityType::Tolerance(t), ObjectContextKind::Fcf { location, horizontal_direction }) => {
            let mut t = t.clone();
            if !leaf.is_default {
                t.insertion_point = *location;
                t.direction = *horizontal_direction;
            }
            EntityType::Tolerance(t)
        }
        // The pattern lines of every representation, the default one included,
        // are stored ready to draw; the hatch's own are at the unit scale.
        (EntityType::Hatch(h), ObjectContextKind::HatchScale(context)) if !context.pattern_lines.is_empty() => {
            let mut h = h.clone();
            h.pattern.lines = context.pattern_lines.clone();
            EntityType::Hatch(h)
        }
        _ => return Shown::AsStored,
    };
    drawn.common_mut().xdictionary_handle = None;
    Shown::As { entity: Box::new(drawn), dim_scale: at }
}

fn text(t: &Text, factor: f64, rotation: f64, is_default: bool, insertion: crate::types::Vector2, alignment: crate::types::Vector2) -> Text {
    let mut out = t.clone();
    out.rotation = rotation;
    if is_default {
        return out;
    }
    out.height *= factor;
    let z = t.insertion_point.z;
    let by_alignment = t.horizontal_alignment != TextHorizontalAlignment::Left || t.vertical_alignment != TextVerticalAlignment::Baseline;
    match t.alignment_point {
        // Justified text hangs off its alignment point; where its baseline
        // starts follows from that, and is not reliably stored per scale.
        Some(anchor) if by_alignment => {
            let new = Vector3::new(alignment.x, alignment.y, anchor.z);
            let (sin, cos) = (rotation - t.rotation).sin_cos();
            let d = (t.insertion_point - anchor) * factor;
            out.insertion_point = new + Vector3::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos, d.z);
            out.alignment_point = Some(new);
        }
        other => {
            out.insertion_point = Vector3::new(insertion.x, insertion.y, z);
            out.alignment_point = other.map(|p| Vector3::new(alignment.x, alignment.y, p.z));
        }
    }
    out
}

/// MTEXT contents with every absolute height code (`\H3;`, not `\H0.7x;`)
/// multiplied by `factor`.
fn with_heights_scaled(value: &str, factor: f64) -> String {
    let mut out = String::with_capacity(value.len());
    let mut rest = value;
    while let Some(at) = rest.find('\\') {
        let (before, code) = rest.split_at(at);
        out.push_str(before);
        let mut chars = code.chars();
        chars.next();
        match chars.next() {
            Some('H') => {
                let after = chars.as_str();
                let end = after.find(|c: char| !(c.is_ascii_digit() || c == '.')).unwrap_or(after.len());
                let (number, tail) = after.split_at(end);
                match number.parse::<f64>() {
                    Ok(height) if !tail.starts_with(['x', 'X']) => {
                        out.push_str("\\H");
                        out.push_str(&(height * factor).to_string());
                    },
                    _ => {
                        out.push_str("\\H");
                        out.push_str(number);
                    }
                }
                rest = tail;
            }
            Some(other) => {
                out.push('\\');
                out.push(other);
                rest = chars.as_str();
            }
            None => {
                out.push('\\');
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}
