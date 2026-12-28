//! Dimensions a caller adds: their graphics block and their association with
//! the geometry they measure.

use super::CadDocument;
use crate::entities::modification::explode::{
    dimension_block_entities, dimension_scale, DimensionArrow,
};
use crate::entities::{Dimension, EntityType, MText};
use crate::error::Result;
use crate::objects::{
    AssocDimensionAssociation, AssocDimensionReference, AssociativeData, AssociativeObject,
    DimensionOsnap, ObjectType,
};
use crate::tables::{BlockRecord, DimStyle, Layer};
use crate::types::{Handle, Vector3};

impl CadDocument {
    /// `style` as one dimension, leader or tolerance uses it: with the
    /// overrides of the entity's `DSTYLE` extended data
    /// ([`DimStyle::with_overrides`]) applied, and with
    /// [`dimtxsty`](DimStyle::dimtxsty) naming the text style that
    /// [`dimtxsty_handle`](DimStyle::dimtxsty_handle) (DIMTXSTY, which an
    /// override gives as a handle) refers to in this drawing. A handle that
    /// is null or not a text style of the drawing leaves the name as it is.
    pub fn dim_style_in_effect(
        &self,
        style: &DimStyle,
        xdata: &crate::xdata::ExtendedData,
    ) -> DimStyle {
        let mut style = style
            .with_overrides(xdata)
            .unwrap_or_else(|| style.clone());
        if !style.dimtxsty_handle.is_null() {
            if let Some(text) = self
                .text_styles
                .iter()
                .find(|text| text.handle == style.dimtxsty_handle)
            {
                style.dimtxsty.clone_from(&text.name);
            }
        }
        style
    }

    /// Names the linetype of each of `parts` that carries a linetype handle
    /// and no name, as the parts of an exploded dimension do for DIMLTYPE,
    /// DIMLTEX1 and DIMLTEX2. A handle that is not a linetype of the drawing
    /// leaves the part ByLayer.
    pub(crate) fn name_linetypes(&self, parts: &mut [EntityType]) {
        for part in parts {
            let common = part.common_mut();
            let Some(handle) = common.linetype_handle().filter(|_| common.linetype.is_empty())
            else {
                continue;
            };
            match self
                .line_types
                .iter()
                .find(|linetype| linetype.handle == handle)
            {
                Some(linetype) => common.linetype.clone_from(&linetype.name),
                None => common.extras_mut().linetype_handle = None,
            }
        }
    }

    /// The entities of `dim`'s graphics block as [`Self::build_dimension_block`]
    /// builds it, without adding anything to the drawing.
    pub(crate) fn dimension_block_parts(
        &self,
        dim: &Dimension,
        measure: &mut dyn FnMut(&MText) -> Option<(f64, f64)>,
    ) -> Result<Vec<EntityType>> {
        let base = dim.base();
        let family = match dim {
            Dimension::Linear(_) | Dimension::Aligned(_) => Some(0),
            Dimension::Angular2Ln(_) | Dimension::Angular3Pt(_) => Some(2),
            Dimension::Diameter(_) => Some(3),
            Dimension::Radius(_) => Some(4),
            _ => None,
        };
        let style = family
            .filter(|_| !base.style_name.contains('$'))
            .and_then(|k| self.dim_styles.get(&format!("{}${k}", base.style_name)))
            .or_else(|| self.dim_styles.get(&base.style_name))
            .ok_or("the dimension's style is not in the drawing")?;
        let mut style = self.dim_style_in_effect(style, &base.common.extended_data());
        let fixed = self
            .text_styles
            .get(&style.dimtxsty)
            .map(|text| text.height)
            .filter(|height| *height > 0.0);
        if let Some(height) = fixed {
            // A fixed height is the text's size as it stands, not scaled.
            style.dimtxt = height / dimension_scale(&style);
        }
        let arrows = if style.dimsah {
            [
                self.dimension_arrow(style.dimblk1, &style.dimblk1_name)?,
                self.dimension_arrow(style.dimblk2, &style.dimblk2_name)?,
            ]
        } else {
            let arrow = self.dimension_arrow(style.dimblk, &style.dimblk_name)?;
            [arrow.clone(), arrow]
        };
        let mut parts = dimension_block_entities(dim, &style, &arrows, measure)?;
        self.name_linetypes(&mut parts);
        Ok(parts)
    }

    /// Build `dimension`'s graphics block (`*D`) from the dimension and its
    /// style as ACAD draws it, and name it in the dimension's `block_name`.
    /// A `*D` block the dimension already names is rebuilt in place.
    ///
    /// Linear, aligned, angular (two-line and three-point), radius and
    /// diameter dimensions,
    /// with closed filled or `_None` arrows, or for linear and aligned the
    /// tick blocks `_Oblique` and `_ArchTick` when the drawing defines them.
    /// The values come from the style's child for the dimension's type
    /// (`<style>$0` linear and aligned, `$2` angular, `$3` diameter, `$4`
    /// radius) when the drawing has one, as ACAD's dimension commands name
    /// that child; a text style with a fixed height sets the text height.
    /// Text the dimension does not mark user-positioned is placed where ACAD
    /// puts it by default, and its middle point is written back. Text is
    /// measured by the font's nominal widths; [`Self::build_dimension_block_measured`]
    /// takes a measure of the real font. What this cannot build as ACAD does
    /// is refused.
    pub fn build_dimension_block(&mut self, dimension: Handle) -> Result<String> {
        self.build_dimension_block_measured(dimension, &mut |_| None)
    }

    /// [`Self::build_dimension_block`], with `measure` giving the width and
    /// height of the dimension's text, an MTEXT at the origin, unrotated, in
    /// its style and height. `None` falls back to the nominal widths.
    pub fn build_dimension_block_measured(
        &mut self,
        dimension: Handle,
        measure: &mut dyn FnMut(&MText) -> Option<(f64, f64)>,
    ) -> Result<String> {
        let Some(EntityType::Dimension(dim)) = self.get_entity(dimension) else {
            return Err("no dimension with that handle".into());
        };
        let dim = dim.clone();
        let parts = self.dimension_block_parts(&dim, measure)?;
        let base = dim.base();

        if !self.layers.contains("Defpoints") {
            let mut layer = Layer::new("Defpoints");
            layer.handle = self.allocate_handle();
            layer.is_plottable = false;
            self.layers.add_or_replace(layer);
        }
        let existing = self
            .block_records
            .get(&base.block_name)
            .filter(|record| record.name.starts_with("*D"))
            .map(|record| (record.handle, record.entity_handles.clone()));
        let (record, name) = match existing {
            Some((handle, old)) => {
                for part in old {
                    self.remove_entity(part);
                }
                if let Some(record) = self.block_records.iter_mut().find(|r| r.handle == handle) {
                    record.entity_handles.clear();
                }
                (handle, base.block_name.clone())
            }
            None => {
                let next = self
                    .block_records
                    .iter()
                    .filter_map(|record| record.name.strip_prefix("*D")?.parse::<u64>().ok())
                    .max()
                    .map_or(1, |n| n + 1);
                let mut record = BlockRecord::new(format!("*D{next}"));
                record.handle = self.allocate_handle();
                record.block_entity_handle = self.allocate_handle();
                record.block_end_handle = self.allocate_handle();
                record.flags.anonymous = true;
                let handle = record.handle;
                let name = record.name.clone();
                self.block_records.add(record)?;
                (handle, name)
            }
        };
        let text_at = parts.iter().find_map(|part| match part {
            EntityType::MText(text) => Some(text.insertion_point),
            _ => None,
        });
        for mut part in parts {
            part.common_mut().owner_handle = record;
            self.push_entity(part);
        }
        if let Some(EntityType::Dimension(dim)) = self.get_entity_mut(dimension) {
            let base = dim.base_mut();
            base.block_name = name.clone();
            // Text the block placed itself is where the dimension says it is.
            if let (false, Some(at)) = (base.text_user_positioned, text_at) {
                base.text_middle_point = at;
            }
        }
        Ok(name)
    }

    /// The arrow a style's block handle or name selects.
    fn dimension_arrow(&self, handle: Handle, name: &str) -> Result<DimensionArrow> {
        let name = self
            .block_records
            .iter()
            .find(|record| !handle.is_null() && record.handle == handle)
            .map_or_else(|| name.trim().to_owned(), |record| record.name.clone());
        let bare = name.strip_prefix('_').unwrap_or(&name);
        match bare.to_ascii_lowercase().as_str() {
            "" | "." | "closedfilled" => Ok(DimensionArrow::Closed),
            "none" => Ok(DimensionArrow::Suppressed),
            "oblique" | "archtick" => [name.clone(), format!("_{bare}")]
                .iter()
                .find_map(|candidate| self.block_records.get(candidate))
                .map(|record| DimensionArrow::Tick(record.name.clone()))
                .ok_or_else(|| format!("the arrow block {name} is not in the drawing").into()),
            _ => Err(format!("the arrow block {name} is not built").into()),
        }
    }

    /// Associate point `slot` (0 to 3) of `dimension` with `entity` by
    /// `osnap`, as ACAD does when its dimension commands pick the geometry:
    /// the DIMASSOC under `ACAD_DIMASSOC` in the dimension's extension
    /// dictionary (made when missing), owned by that dictionary and its
    /// reactor, holds an `AcDbOsnapPointRef` in the slot, and is added to
    /// the entity's reactors. `Start` and `End` take a line or an arc,
    /// `Center` an arc or a circle; a polyline's vertex is
    /// [`Self::associate_dimension_vertex`]. Returns the DIMASSOC's handle.
    pub fn associate_dimension_point(
        &mut self,
        dimension: Handle,
        slot: usize,
        entity: Handle,
        osnap: DimensionOsnap,
    ) -> Result<Handle> {
        // A curve's point is its parameter alone; z 2e50 says no point is
        // stored. An arc's parameter is its angle, the end's unwrapped past
        // the start; a centre is stored at parameter 0.
        let unstored = Vector3::new(0.0, 0.0, 2.0e50);
        let (parameter, point) = match (osnap, self.get_entity(entity)) {
            (DimensionOsnap::Start, Some(EntityType::Line(_))) => (0.0, unstored),
            (DimensionOsnap::End, Some(EntityType::Line(_))) => (1.0, unstored),
            (DimensionOsnap::Start, Some(EntityType::Arc(arc))) => (arc.start_angle, unstored),
            (DimensionOsnap::End, Some(EntityType::Arc(arc))) => {
                let turn = 2.0 * std::f64::consts::PI;
                let mut end = arc.end_angle;
                while end <= arc.start_angle {
                    end += turn;
                }
                (end, unstored)
            }
            (DimensionOsnap::Center, Some(EntityType::Arc(_))) => (0.0, Vector3::ZERO),
            (DimensionOsnap::Center, Some(EntityType::Circle(_))) => (0.0, Vector3::ZERO),
            _ => {
                return Err(
                    "start and end snap to a line or an arc, centre to an arc or a circle".into(),
                )
            }
        };
        self.associate_dimension_reference(dimension, slot, entity, osnap, 0, parameter, point)
    }

    /// Associate point `slot` (0 to 3) of `dimension` with vertex `vertex` of
    /// the LWPOLYLINE `polyline`, as ACAD 2026 does: the end of the segment
    /// reaching the vertex, and for the first vertex the start of the first
    /// segment, named by the segment's GS marker (its number, from 1).
    /// Returns the DIMASSOC's handle.
    pub fn associate_dimension_vertex(
        &mut self,
        dimension: Handle,
        slot: usize,
        polyline: Handle,
        vertex: usize,
    ) -> Result<Handle> {
        let Some(EntityType::LwPolyline(line)) = self.get_entity(polyline) else {
            return Err("no lightweight polyline with that handle".into());
        };
        let count = line.vertices.len();
        let segments = if line.is_closed { count } else { count.saturating_sub(1) };
        if vertex >= count || segments == 0 {
            return Err("the polyline has no such vertex".into());
        }
        let (osnap, segment, parameter) = if vertex == 0 {
            (DimensionOsnap::Start, 1, 0.0)
        } else {
            (DimensionOsnap::End, vertex, 1.0)
        };
        let unstored = Vector3::new(0.0, 0.0, 2.0e50);
        self.associate_dimension_reference(
            dimension,
            slot,
            polyline,
            osnap,
            segment as i32,
            parameter,
            unstored,
        )
    }

    #[expect(
        clippy::too_many_arguments,
        reason = "one reference's fields, each set by its caller"
    )]
    fn associate_dimension_reference(
        &mut self,
        dimension: Handle,
        slot: usize,
        entity: Handle,
        osnap: DimensionOsnap,
        gs_marker: i32,
        parameter: f64,
        point: Vector3,
    ) -> Result<Handle> {
        if !matches!(self.get_entity(dimension), Some(EntityType::Dimension(_))) {
            return Err("no dimension with that handle".into());
        }
        if slot >= 4 {
            return Err("a dimension has point slots 0 to 3".into());
        }
        let reference = AssocDimensionReference {
            class_name: "AcDbOsnapPointRef".to_owned(),
            osnap_type: osnap.osnap_type(),
            xrefs: vec![entity],
            main_subent_type: 2,
            main_gs_marker: gs_marker,
            osnap_distance: parameter,
            osnap_point: point,
            ..Default::default()
        };

        let dictionary = self.ensure_extension_dictionary(dimension);
        let existing = match self.objects.get(&dictionary) {
            Some(ObjectType::Dictionary(d)) => d.get("ACAD_DIMASSOC"),
            _ => None,
        }
        .filter(|handle| {
            matches!(
                self.objects.get(handle),
                Some(ObjectType::Associative(object))
                    if matches!(object.data, AssociativeData::DimensionAssociation(_))
            )
        });
        let association = match existing {
            Some(handle) => handle,
            None => {
                let handle = self.allocate_handle();
                let mut object = AssociativeObject::new("DIMASSOC", "AcDbDimAssoc");
                object.handle = handle;
                object.owner = dictionary;
                object.reactors = vec![dictionary];
                object.data = AssociativeData::DimensionAssociation(AssocDimensionAssociation {
                    dimension,
                    ..Default::default()
                });
                self.objects.insert(handle, ObjectType::Associative(object));
                if let Some(ObjectType::Dictionary(d)) = self.objects.get_mut(&dictionary) {
                    d.insert("ACAD_DIMASSOC", handle);
                }
                handle
            }
        };

        // Entities the slot referred to before, and no other slot does, stop
        // reacting to the association.
        let mut released = Vec::new();
        if let Some(ObjectType::Associative(object)) = self.objects.get_mut(&association) {
            if let AssociativeData::DimensionAssociation(value) = &mut object.data {
                let old = std::mem::replace(&mut value.references[slot], vec![reference]);
                value.associativity |= 1 << slot;
                let kept = |handle: &Handle| {
                    value
                        .references
                        .iter()
                        .flatten()
                        .any(|r| r.xrefs.contains(handle))
                };
                released = old
                    .iter()
                    .flat_map(|r| r.xrefs.iter().copied())
                    .filter(|handle| !kept(handle))
                    .collect();
            }
        }
        for handle in released {
            if let Some(other) = self.get_entity_mut(handle) {
                other.common_mut().extras_mut().reactors.retain(|r| *r != association);
            }
        }
        if let Some(target) = self.get_entity_mut(entity) {
            let common = target.common_mut();
            let reactors = &mut common.extras_mut().reactors;
            if !reactors.contains(&association) {
                reactors.push(association);
            }
        }
        Ok(association)
    }
}
