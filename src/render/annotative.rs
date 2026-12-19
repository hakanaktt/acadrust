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
use crate::entities::{EntityCommon, EntityType, TextHorizontalAlignment};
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
fn representations<'a>(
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

/// Whether a representation's scale is the one in effect: the same name, or
/// the same ratio (an xref's scale list is its own).
fn is_scale(scale: Option<(&str, f64)>, wanted: &ScaleInEffect) -> bool {
    scale.is_some_and(|(name, factor)| {
        name.eq_ignore_ascii_case(&wanted.name)
            || wanted
                .factor
                .is_some_and(|other| (factor - other).abs() <= 1e-9 * factor.abs().max(other.abs()))
    })
}

/// What is drawn of `entity` at `scale`.
pub(crate) fn shown(doc: &CadDocument, entity: &EntityType, scale: &ScaleInEffect) -> Shown {
    if entity.common().xdictionary_handle.is_none() {
        return Shown::Stored;
    }
    let leaves = representations(doc, entity.common());
    if leaves.is_empty() {
        return Shown::Stored;
    }
    let Some((leaf, leaf_scale)) = leaves.iter().find(|(_, leaf)| is_scale(*leaf, scale)) else {
        return if scale.all_visible {
            Shown::Stored
        } else {
            Shown::Hidden
        };
    };
    let stored = leaves
        .iter()
        .find(|(leaf, _)| leaf.is_default)
        .and_then(|(_, scale)| *scale);
    represent(doc, entity, leaf, size_ratio(stored, *leaf_scale))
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
        .filter_map(|(leaf, scale)| represent(doc, entity, leaf, size_ratio(stored, *scale)))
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
) -> Option<EntityType> {
    // The entity keeps the placement of its default representation. A
    // dimension is the exception: its block is the one of the scale that was
    // current when it was saved.
    if leaf.is_default && !matches!(leaf.kind, ObjectContextKind::Dim(_)) {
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
            let z = text.insertion_point.z;
            text.insertion_point = Vector3::new(insertion.x, insertion.y, z);
            text.alignment_point = text
                .alignment_point
                .map(|_| Vector3::new(alignment.x, alignment.y, z));
            text.rotation = *rotation;
            text.horizontal_alignment = match horizontal_mode {
                1 => TextHorizontalAlignment::Center,
                2 => TextHorizontalAlignment::Right,
                3 => TextHorizontalAlignment::Aligned,
                4 => TextHorizontalAlignment::Middle,
                5 => TextHorizontalAlignment::Fit,
                _ => TextHorizontalAlignment::Left,
            };
            text.height *= ratio;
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
            mtext.insertion_point = context.insertion;
            if context.x_axis_dir.length_squared() > 1e-18 {
                // The direction is in the text's own plane, like its rotation.
                let to_plane = crate::types::Matrix3::arbitrary_axis(mtext.normal).transpose();
                let local = to_plane * context.x_axis_dir;
                mtext.rotation = local.y.atan2(local.x);
                mtext.dwg_x_direction = mtext.dwg_x_direction.map(|_| context.x_axis_dir);
            }
            mtext.rectangle_width = context.rect_width;
            mtext.height *= ratio;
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
            dimension.base_mut().block_name = block.name.clone();
            Some(EntityType::Dimension(dimension))
        }
        (ObjectContextKind::MLeader(context), EntityType::MultiLeader(leader)) => {
            let mut leader = leader.clone();
            leader.context = context.clone();
            Some(EntityType::MultiLeader(leader))
        }
        (ObjectContextKind::Leader(context), EntityType::Leader(leader))
            if context.points.len() >= 2 =>
        {
            let mut leader = leader.clone();
            leader.vertices = context.points.clone();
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
