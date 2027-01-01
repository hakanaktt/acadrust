//! Annotative objects: which of their representations is drawn.
//!
//! An annotative object keeps one representation per annotation scale it
//! supports, as `AcDb*ObjectContextData` objects behind its extension
//! dictionary (`AcDbContextDataManager`, then `ACDB_ANNOTATIONSCALES`). The
//! entity itself stores the placement of the default one. AutoCAD shows the
//! representation of the annotation scale in effect: `CANNOSCALE` in model
//! space, the viewport's own scale inside a layout viewport. An object that
//! does not support that scale is shown, with the representation it stores,
//! only while `ANNOALLVISIBLE` of the tab is on, which it is by default.
//!
//! What a representation holds differs by object: a block reference its
//! placement, a text its placement (its height follows from the two
//! scales), a dimension the block drawn for that scale, a multileader its
//! whole content, a hatch its pattern.

use crate::document::CadDocument;
use crate::entities::{
    EntityCommon, EntityType, Text, TextHorizontalAlignment, TextVerticalAlignment,
};
use crate::objects::{ObjectContextData, ObjectContextKind, ObjectType};
use crate::types::{Handle, Vector3};
use crate::xdata::XDataValue;

/// The annotation scale in effect where an entity is drawn.
#[derive(Debug, Clone, PartialEq)]
pub(crate) struct ScaleInEffect {
    /// Name of the scale, as `CANNOSCALE` gives it.
    pub name: String,
    /// Paper units per drawing unit; `None` when the drawing's scale list
    /// does not hold the scale.
    pub factor: Option<f64>,
    /// `ANNOALLVISIBLE` of the tab: objects that do not support the scale
    /// are shown all the same.
    pub all_visible: bool,
}

/// What is drawn of an entity at the scale in effect.
pub(crate) enum Shown {
    /// The entity as it is stored: not annotative, or its default
    /// representation, or one that needs no change.
    Stored,
    /// Nothing: the object does not support the scale.
    Hidden,
    /// The entity changed into its representation for the scale.
    Other(Box<EntityType>),
}

/// The scale called `name` in the scale list of `doc`.
fn scale_factor_named(doc: &CadDocument, name: &str) -> Option<f64> {
    doc.objects.values().find_map(|object| match object {
        ObjectType::Scale(scale) if scale.name.eq_ignore_ascii_case(name) => Some(scale.factor()),
        _ => None,
    })
}

/// `ANNOALLVISIBLE` of the tab `layout_name`, which AutoCAD keeps as
/// `AcadAnnoAV` extended data on the LAYOUT object. On when nothing is
/// stored: that is the variable's initial value.
pub(crate) fn all_visible(doc: &CadDocument, layout_name: &str) -> bool {
    let Some(layout) = super::paper::find_layout(doc, layout_name) else {
        return true;
    };
    let value = doc
        .object_xdata(layout.handle)
        .and_then(|xdata| xdata.get_record("AcadAnnoAV"))
        .and_then(|record| {
            record.values.iter().find_map(|value| match value {
                XDataValue::Integer16(value) => Some(i64::from(*value)),
                XDataValue::Integer32(value) => Some(i64::from(*value)),
                _ => None,
            })
        });
    value != Some(0)
}

/// The scale in effect in model space: `CANNOSCALE`, with the Model tab's
/// `ANNOALLVISIBLE`.
pub(crate) fn model_scale(doc: &CadDocument) -> ScaleInEffect {
    let name = doc.header.current_annotation_scale.clone();
    ScaleInEffect {
        factor: scale_factor_named(doc, &name),
        name,
        all_visible: all_visible(doc, "Model"),
    }
}

/// The scale in effect inside `viewport` of the layout `layout_name`: the
/// viewport's annotation scale. `None` for a viewport that has none (drawn
/// by a program that knows no annotation scales): every object then shows
/// what it stores.
pub(crate) fn viewport_scale(
    doc: &CadDocument,
    viewport: Handle,
    layout_name: Option<&str>,
) -> Option<ScaleInEffect> {
    let handle = doc.viewport_annotation_scale(viewport)?;
    let ObjectType::Scale(scale) = doc.objects.get(&handle)? else {
        return None;
    };
    Some(ScaleInEffect {
        name: scale.name.clone(),
        factor: Some(scale.factor()),
        all_visible: layout_name.is_none_or(|name| all_visible(doc, name)),
    })
}

/// The representations of the object with `common`, with the factor (paper
/// units per drawing unit) and the name of the scale of each. Empty for an
/// object that is not annotative.
pub(super) fn representations<'a>(
    doc: &'a CadDocument,
    common: &EntityCommon,
) -> Vec<(&'a ObjectContextData, Option<(&'a str, f64)>)> {
    let dictionary = |handle: Handle| match doc.objects.get(&handle) {
        Some(ObjectType::Dictionary(dictionary)) => Some(dictionary),
        _ => None,
    };
    let entry = |dictionary: &crate::objects::Dictionary, key: &str| {
        dictionary
            .entries
            .iter()
            .find(|(name, _)| name.eq_ignore_ascii_case(key))
            .map(|(_, handle)| *handle)
    };
    let Some(scales) = common
        .xdictionary_handle
        .and_then(dictionary)
        .and_then(|extension| entry(extension, "AcDbContextDataManager"))
        .and_then(dictionary)
        .and_then(|manager| entry(manager, "ACDB_ANNOTATIONSCALES"))
        .and_then(dictionary)
    else {
        return Vec::new();
    };
    scales
        .entries
        .iter()
        .filter_map(|(_, handle)| match doc.objects.get(handle) {
            Some(ObjectType::ObjectContextData(leaf)) => {
                let scale = match doc.objects.get(&leaf.scale) {
                    Some(ObjectType::Scale(scale)) => Some((scale.name.as_str(), scale.factor())),
                    _ => None,
                };
                Some((&**leaf, scale))
            }
            _ => None,
        })
        .collect()
}

/// A viewport identifies a scale by name and ratio, even when two scale
/// records have different handles. An xref can name the same ratio differently.
fn is_scale(scale: Option<(&str, f64)>, wanted: &ScaleInEffect, xref: bool) -> bool {
    scale.is_some_and(|(name, factor)| {
        let same_name = name.eq_ignore_ascii_case(&wanted.name);
        match wanted.factor {
            Some(other) => {
                (same_name || xref)
                    && (factor - other).abs() <= 1e-9 * factor.abs().max(other.abs())
            }
            None => same_name,
        }
    })
}

/// What is drawn of the entity at this scale. The angle placed on the sheet
/// includes the viewport twist and the turn of each enclosing reference.
pub(crate) fn shown(
    doc: &CadDocument,
    entity: &EntityType,
    scale: &ScaleInEffect,
    placed: f64,
    xref: bool,
) -> Shown {
    let leaves = representations(doc, entity.common());
    let Some(default) = leaves
        .iter()
        .find(|(leaf, _)| leaf.is_default)
        .or_else(|| leaves.first())
    else {
        return Shown::Stored;
    };
    let (leaf, leaf_scale) = match leaves.iter().find(|(_, leaf)| is_scale(*leaf, scale, xref)) {
        Some(pair) => pair,
        None if scale.all_visible => default,
        None => return Shown::Hidden,
    };
    let level = entity
        .common()
        .extended_data
        .get_record("AcadAnnoPO")
        .filter(|record| matches!(record.values.last(), Some(XDataValue::Integer16(n)) if *n != 0))
        .map(|_| -placed);
    represent(doc, entity, leaf, size_ratio(default.1, *leaf_scale), level)
        .map_or(Shown::Stored, |entity| Shown::Other(Box::new(entity)))
}

/// Every representation of `entity` other than the stored one, for the
/// extents a viewport culls by: the object may be drawn as any of them.
pub(crate) fn others(doc: &CadDocument, entity: &EntityType) -> Vec<EntityType> {
    if entity.common().xdictionary_handle.is_none() {
        return Vec::new();
    }
    let leaves = representations(doc, entity.common());
    let stored = leaves
        .iter()
        .find(|(leaf, _)| leaf.is_default)
        .and_then(|(_, scale)| *scale);
    leaves
        .iter()
        .filter_map(|(leaf, scale)| represent(doc, entity, leaf, size_ratio(stored, *scale), None))
        .collect()
}

/// How much larger an object is drawn at the scale `shown` than at the scale
/// `stored` its entity keeps the size of: the size on paper is the same at
/// both, so the size in the model goes with drawing units per paper unit.
fn size_ratio(stored: Option<(&str, f64)>, shown: Option<(&str, f64)>) -> f64 {
    match (stored, shown) {
        (Some((_, stored)), Some((_, shown))) if stored > 0.0 && shown > 0.0 => stored / shown,
        _ => 1.0,
    }
}

/// `entity` as its representation `leaf`; `None` when the leaf says nothing
/// this entity can take, or is the default one whose placement the entity
/// stores already. `ratio` is the [`size_ratio`] of the leaf's scale.
fn represent(
    doc: &CadDocument,
    entity: &EntityType,
    leaf: &ObjectContextData,
    ratio: f64,
    level: Option<f64>,
) -> Option<EntityType> {
    // Even at the default placement a dimension can use a different block,
    // a hatch its saved pattern, a leader its paper size and text the sheet angle.
    if leaf.is_default
        && !matches!(
            leaf.kind,
            ObjectContextKind::Dim(_)
                | ObjectContextKind::Leader(_)
                | ObjectContextKind::HatchScale(_)
        )
        && !(level.is_some() && matches!(entity, EntityType::Text(_) | EntityType::MText(_)))
    {
        return None;
    }
    let ratio = if ratio.is_finite() && ratio > 0.0 {
        ratio
    } else {
        1.0
    };
    match (&leaf.kind, entity) {
        (
            ObjectContextKind::BlkRef {
                rotation,
                insertion,
                scale_factor,
            },
            EntityType::Insert(insert),
        ) => {
            let mut insert = insert.clone();
            insert.insert_point = *insertion;
            insert.rotation = *rotation;
            if [scale_factor.x, scale_factor.y, scale_factor.z]
                .iter()
                .all(|factor| factor.is_finite() && factor.abs() > 1e-12)
            {
                insert.set_x_scale(scale_factor.x);
                insert.set_y_scale(scale_factor.y);
                insert.set_z_scale(scale_factor.z);
            }
            Some(EntityType::Insert(insert))
        }
        (
            ObjectContextKind::Text {
                horizontal_mode,
                rotation,
                insertion,
                alignment,
            },
            EntityType::Text(text),
        ) => {
            let mut text = text.clone();
            if leaf.is_default {
                text.rotation = level.unwrap_or(text.rotation);
                return Some(EntityType::Text(text));
            }
            text.horizontal_alignment = match horizontal_mode {
                1 => TextHorizontalAlignment::Center,
                2 => TextHorizontalAlignment::Right,
                3 => TextHorizontalAlignment::Aligned,
                4 => TextHorizontalAlignment::Middle,
                5 => TextHorizontalAlignment::Fit,
                _ => TextHorizontalAlignment::Left,
            };
            place_text(
                &mut text,
                ratio,
                level.unwrap_or(*rotation),
                *insertion,
                *alignment,
            );
            Some(EntityType::Text(text))
        }
        (
            ObjectContextKind::Text {
                rotation,
                insertion,
                alignment,
                ..
            },
            EntityType::AttributeEntity(attribute),
        ) => {
            let mut attribute = attribute.clone();
            let z = attribute.insertion_point.z;
            attribute.insertion_point = Vector3::new(insertion.x, insertion.y, z);
            attribute.alignment_point = Vector3::new(alignment.x, alignment.y, z);
            attribute.rotation = *rotation;
            attribute.height *= ratio;
            Some(EntityType::AttributeEntity(attribute))
        }
        (ObjectContextKind::MTextAttribute(context), EntityType::AttributeEntity(attribute)) => {
            let mut attribute = attribute.clone();
            let z = attribute.insertion_point.z;
            attribute.insertion_point = Vector3::new(context.insertion.x, context.insertion.y, z);
            attribute.alignment_point = Vector3::new(context.alignment.x, context.alignment.y, z);
            attribute.rotation = context.rotation;
            attribute.height *= ratio;
            Some(EntityType::AttributeEntity(attribute))
        }
        (ObjectContextKind::MText(context), EntityType::MText(mtext)) => {
            let mut mtext = mtext.clone();
            if let Some(angle) = level {
                mtext.set_x_direction(Vector3::new(angle.cos(), angle.sin(), 0.0));
            } else if context.x_axis_dir.length_squared() > 1e-18 {
                mtext.set_x_direction(context.x_axis_dir);
            }
            if !leaf.is_default {
                mtext.insertion_point = context.insertion;
                mtext.rectangle_width = if context.rect_width > 0.0 {
                    context.rect_width
                } else {
                    mtext.rectangle_width * ratio
                };
                mtext.rectangle_height = mtext.rectangle_height.map(|height| height * ratio);
                mtext.height *= ratio;
                mtext.value = with_heights_scaled(&mtext.value, ratio);
            }
            Some(EntityType::MText(mtext))
        }
        (ObjectContextKind::Dim(context), EntityType::Dimension(dimension)) => {
            let block = doc
                .block_records
                .iter()
                .find(|record| !context.block.is_null() && record.handle == context.block)?;
            if block.name == dimension.base().block_name {
                return None;
            }
            let mut dimension = dimension.clone();
            let base = dimension.base_mut();
            base.block_name = block.name.clone();
            base.text_middle_point.x = context.def_pt.x;
            base.text_middle_point.y = context.def_pt.y;
            Some(EntityType::Dimension(dimension))
        }
        (ObjectContextKind::MLeader(context), EntityType::MultiLeader(leader)) => {
            let mut leader = leader.clone();
            let style = leader.context.text_style_handle;
            leader.context = context.clone();
            leader.context.text_style_handle = leader.context.text_style_handle.or(style);
            leader.arrowhead_size = context.arrowhead_size;
            leader.scale_factor = context.scale_factor;
            leader.text_height = context.text_height;
            leader.dogleg_length *= ratio;
            leader.common.graphic_data = None;
            Some(EntityType::MultiLeader(leader))
        }
        (ObjectContextKind::Leader(context), EntityType::Leader(leader)) => {
            let mut leader = leader.clone();
            if !leaf.is_default && context.points.len() >= 2 {
                leader.vertices = context.points.clone();
            }
            // DIMASZ is a paper size. The annotation scale replaces DIMSCALE.
            if let Some(ObjectType::Scale(scale)) = doc.objects.get(&leaf.scale) {
                let factor = scale.factor();
                if factor.is_finite() && factor > 0.0 {
                    if let Some(style) = doc.dim_styles.get(&leader.dimension_style) {
                        let style = style
                            .with_overrides(&leader.common.extended_data)
                            .unwrap_or_else(|| style.clone());
                        leader.arrow_size = (style.dimasz / factor).abs();
                    }
                }
            }
            Some(EntityType::Leader(leader))
        }
        (ObjectContextKind::HatchScale(context), EntityType::Hatch(hatch))
            if !context.pattern_lines.is_empty() =>
        {
            let mut hatch = hatch.clone();
            hatch.pattern.lines = context.pattern_lines.clone();
            if context.pattern_scale.is_finite() && context.pattern_scale > 0.0 {
                hatch.pattern_scale = context.pattern_scale;
            }
            Some(EntityType::Hatch(hatch))
        }
        (
            ObjectContextKind::Fcf {
                location,
                horizontal_direction,
            },
            EntityType::Tolerance(tolerance),
        ) => {
            let mut tolerance = tolerance.clone();
            tolerance.insertion_point = *location;
            if horizontal_direction.length_squared() > 1e-18 {
                tolerance.direction = *horizontal_direction;
            }
            Some(EntityType::Tolerance(tolerance))
        }
        _ => None,
    }
}

fn place_text(
    t: &mut Text,
    factor: f64,
    rotation: f64,
    insertion: crate::types::Vector2,
    alignment: crate::types::Vector2,
) {
    t.height *= factor;
    let z = t.insertion_point.z;
    let by_alignment = t.horizontal_alignment != TextHorizontalAlignment::Left
        || t.vertical_alignment != TextVerticalAlignment::Baseline;
    match t.alignment_point {
        // Justified text hangs off its alignment point; where its baseline
        // starts follows from that, and is not reliably stored per scale.
        Some(anchor) if by_alignment => {
            let new = Vector3::new(alignment.x, alignment.y, anchor.z);
            let (sin, cos) = (rotation - t.rotation).sin_cos();
            let d = (t.insertion_point - anchor) * factor;
            t.insertion_point =
                new + Vector3::new(d.x * cos - d.y * sin, d.x * sin + d.y * cos, d.z);
            t.alignment_point = Some(new);
        }
        other => {
            t.insertion_point = Vector3::new(insertion.x, insertion.y, z);
            t.alignment_point = other.map(|p| Vector3::new(alignment.x, alignment.y, p.z));
        }
    }
    t.rotation = rotation;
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
                let end = after
                    .find(|c: char| !(c.is_ascii_digit() || c == '.'))
                    .unwrap_or(after.len());
                let (number, tail) = after.split_at(end);
                match number.parse::<f64>() {
                    Ok(height) if !tail.starts_with(['x', 'X']) => {
                        out.push_str("\\H");
                        out.push_str(&(height * factor).to_string());
                    }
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
