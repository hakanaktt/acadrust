//! Insert entity (block reference)

use crate::document::clear_subentity_links;
use crate::entities::{Arc, Ellipse};
use crate::entities::{AttributeEntity, Entity, EntityCommon, EntityType, SubentityData};
use crate::types::{
    BoundingBox3D, Color, Handle, LineWeight, Matrix3, Matrix4, Transform, Vector3,
};

/// Minimum absolute value accepted for scale factors (avoids degenerate geometry).
const SCALE_EPSILON: f64 = 1e-12;

/// Insert entity - a reference to a block definition
///
/// An Insert entity places an instance of a block at a specified location
/// with optional scaling, rotation, and array properties.
///
/// When the block contains attribute definitions, the insert holds a
/// collection of [`AttributeEntity`] instances with the concrete values.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Insert {
    pub common: EntityCommon,
    /// Block name (references a BlockRecord)
    pub block_name: String,
    /// Insertion point (in WCS)
    pub insert_point: Vector3,
    /// X scale factor (must not be zero)
    x_scale: f64,
    /// Y scale factor (must not be zero)
    y_scale: f64,
    /// Z scale factor (must not be zero)
    z_scale: f64,
    /// Rotation angle in radians
    pub rotation: f64,
    /// Normal vector (extrusion direction)
    pub normal: Vector3,
    /// Column count (for array inserts / MINSERT)
    pub column_count: u16,
    /// Row count (for array inserts / MINSERT)
    pub row_count: u16,
    /// Column spacing (for array inserts)
    pub column_spacing: f64,
    /// Row spacing (for array inserts)
    pub row_spacing: f64,
    /// Preserve the fixed DWG MINSERT type even for a 1×1 array.
    dwg_minsert: bool,
    /// Attribute entities attached to this insert
    pub attributes: Vec<AttributeEntity>,
    /// Model-documentation viewport referenced by
    /// `AcDbViewRepBlockReference`; `None` for ordinary INSERT entities.
    pub view_rep_handle: Option<Handle>,
    /// SEQEND handle terminating the attribute sequence.
    ///
    /// Older DWG versions require this structural record to remain adjacent
    /// to the INSERT/ATTRIB handle chain. Preserve its source handle when the
    /// insert came from a file; newly created inserts leave it unset.
    pub seqend_handle: Option<Handle>,
    /// Extended data and references of the SEQEND record, if present.
    #[cfg_attr(feature = "serde", serde(default))]
    pub seqend_data: Option<Box<SubentityData>>,
}

impl Insert {
    /// Hard upper bound for detached MINSERT expansion.  ACAD's command
    /// refuses MINSERT references; the context-free helper keeps support for
    /// ordinary arrays while refusing pathological work that would otherwise
    /// materialize billions of transforms or entities.
    const MAX_EXPLODE_ARRAY_INSTANCES: usize = 1_000_000;

    /// Create a new insert entity
    pub fn new(block_name: impl Into<String>, insert_point: Vector3) -> Self {
        Self {
            common: EntityCommon::default(),
            block_name: block_name.into(),
            insert_point,
            x_scale: 1.0,
            y_scale: 1.0,
            z_scale: 1.0,
            rotation: 0.0,
            normal: Vector3::new(0.0, 0.0, 1.0),
            column_count: 1,
            row_count: 1,
            column_spacing: 0.0,
            row_spacing: 0.0,
            dwg_minsert: false,
            attributes: Vec::new(),
            view_rep_handle: None,
            seqend_handle: None,
            seqend_data: None,
        }
    }

    // ── Scale accessors with zero-guard ─────────────────────────

    /// Get X scale factor
    pub fn x_scale(&self) -> f64 {
        self.x_scale
    }

    /// Set X scale factor. Rejects zero (uses [`SCALE_EPSILON`] instead).
    pub fn set_x_scale(&mut self, value: f64) {
        self.x_scale = if value.abs() < SCALE_EPSILON {
            SCALE_EPSILON
        } else {
            value
        };
    }

    /// Get Y scale factor
    pub fn y_scale(&self) -> f64 {
        self.y_scale
    }

    /// Set Y scale factor. Rejects zero (uses [`SCALE_EPSILON`] instead).
    pub fn set_y_scale(&mut self, value: f64) {
        self.y_scale = if value.abs() < SCALE_EPSILON {
            SCALE_EPSILON
        } else {
            value
        };
    }

    /// Get Z scale factor
    pub fn z_scale(&self) -> f64 {
        self.z_scale
    }

    /// Set Z scale factor. Rejects zero (uses [`SCALE_EPSILON`] instead).
    pub fn set_z_scale(&mut self, value: f64) {
        self.z_scale = if value.abs() < SCALE_EPSILON {
            SCALE_EPSILON
        } else {
            value
        };
    }

    /// Store the three scale factors exactly as given, with no zero guard.
    ///
    /// The checked setters above keep a drawing someone is building from holding a degenerate
    /// transform by accident. A reader has no such choice: a DWG stores the scale as a plain double,
    /// so the file can say 0.0, and the reader reports what the file says.
    pub fn set_scale_unchecked(&mut self, x: f64, y: f64, z: f64) {
        self.x_scale = x;
        self.y_scale = y;
        self.z_scale = z;
    }

    // ── Builder helpers ─────────────────────────────────────────

    /// Builder: Set the scale factors
    pub fn with_scale(mut self, x: f64, y: f64, z: f64) -> Self {
        self.set_x_scale(x);
        self.set_y_scale(y);
        self.set_z_scale(z);
        self
    }

    /// Builder: Set uniform scale
    pub fn with_uniform_scale(mut self, scale: f64) -> Self {
        self.set_x_scale(scale);
        self.set_y_scale(scale);
        self.set_z_scale(scale);
        self
    }

    /// Builder: Set the rotation angle
    pub fn with_rotation(mut self, angle: f64) -> Self {
        self.rotation = angle;
        self
    }

    /// Builder: Set the normal vector
    pub fn with_normal(mut self, normal: Vector3) -> Self {
        self.normal = normal;
        self
    }

    /// Builder: Set array properties
    pub fn with_array(
        mut self,
        columns: u16,
        rows: u16,
        col_spacing: f64,
        row_spacing: f64,
    ) -> Self {
        self.column_count = columns;
        self.row_count = rows;
        self.column_spacing = col_spacing;
        self.row_spacing = row_spacing;
        self.dwg_minsert = true;
        self
    }

    /// Preserve this block reference as the DWG MINSERT fixed type.
    pub fn mark_as_minsert(&mut self) {
        self.dwg_minsert = true;
    }

    // ── Queries ─────────────────────────────────────────────────

    /// True when the insert has attribute entities attached.
    pub fn has_attributes(&self) -> bool {
        !self.attributes.is_empty()
    }

    /// DXF group 66 and the DWG sequence flag also cover an explicitly
    /// terminated sequence whose last attribute has been removed.
    pub(crate) fn has_attribute_sequence(&self) -> bool {
        self.has_attributes() || self.seqend_handle.is_some_and(|h| !h.is_null())
    }

    /// Check if this is an array insert (MINSERT)
    pub fn is_array(&self) -> bool {
        self.column_count > 1 || self.row_count > 1
    }

    /// True when DXF object type is MINSERT (array insert).
    pub fn is_minsert(&self) -> bool {
        self.dwg_minsert || self.is_array()
    }

    /// Get the total number of instances in the array
    pub fn instance_count(&self) -> usize {
        (self.column_count as usize).saturating_mul(self.row_count as usize)
    }

    /// Initial capacity for per-instance vectors. Large MINSERT arrays grow
    /// on demand instead of reserving `rows * columns` elements up front,
    /// which can abort the process for arrays such as 65535 x 65535.
    fn array_capacity_hint(&self) -> usize {
        const MAX_PRERESERVE: usize = 4096;
        self.instance_count().min(MAX_PRERESERVE)
    }

    /// Get all insertion points for array instances
    pub fn array_points(&self) -> Vec<Vector3> {
        if self.instance_count() > Self::MAX_EXPLODE_ARRAY_INSTANCES {
            return Vec::new();
        }
        let mut points = Vec::with_capacity(self.array_capacity_hint());

        for row in 0..self.row_count {
            for col in 0..self.column_count {
                points.push(self.array_point(row, col));
            }
        }

        points
    }

    fn array_point(&self, row: u16, column: u16) -> Vector3 {
        let x = column as f64 * self.column_spacing;
        let y = row as f64 * self.row_spacing;
        let (sin, cos) = self.rotation.sin_cos();
        self.insert_point + Vector3::new(x * cos - y * sin, x * sin + y * cos, 0.0)
    }

    /// Check if the insert has uniform scale
    pub fn has_uniform_scale(&self) -> bool {
        (self.x_scale - self.y_scale).abs() < 1e-10 && (self.y_scale - self.z_scale).abs() < 1e-10
    }

    /// Get the uniform scale factor (if uniform)
    pub fn uniform_scale(&self) -> Option<f64> {
        self.has_uniform_scale().then_some(self.x_scale)
    }

    /// Return the DXF subclass marker name.
    ///
    /// `AcDbBlockReference` for normal inserts, or a conceptual "MINSERT"
    /// distinction when array counts exceed 1.
    pub fn subclass_marker(&self) -> &'static str {
        if self.is_minsert() {
            "AcDbMInsertBlock"
        } else {
            "AcDbBlockReference"
        }
    }

    // ── Transform helpers ─────────────

    /// Build the full OCS → WCS transform that positions the block
    /// contents into world space.
    ///
    /// Order: **Scale → Rotate(Z) → ArbitraryAxis(Normal) → Translate**
    pub fn get_transform(&self) -> Transform {
        let ocs = Matrix4::from_matrix3(Matrix3::arbitrary_axis(self.normal));
        let translation = Matrix4::translation(
            self.insert_point.x,
            self.insert_point.y,
            self.insert_point.z,
        );
        let rotation = Matrix4::rotation_z(self.rotation);
        let scale = Matrix4::scaling(self.x_scale, self.y_scale, self.z_scale);

        // Combined: world = OCS * translate * rotate * scale
        Transform::from_matrix(ocs * translation * rotation * scale)
    }

    /// Transform a normal vector correctly for non-uniform scaling.
    ///
    /// Uses the inverse-transpose of the 3×3 rotation/scale portion of
    /// the transform, which is the geometrically correct approach for
    /// normals under non-uniform scale. Falls back to the original
    /// normal if the matrix is singular.
    fn transform_normal(transform: &Transform, normal: Vector3) -> Vector3 {
        let m4 = transform.matrix;
        let upper3x3 = Matrix3::from_rows(
            [m4.m[0][0], m4.m[0][1], m4.m[0][2]],
            [m4.m[1][0], m4.m[1][1], m4.m[1][2]],
            [m4.m[2][0], m4.m[2][1], m4.m[2][2]],
        );
        // Inverse-transpose is the correct normal transform
        if let Some(inv) = upper3x3.inverse() {
            let inv_t = inv.transpose();
            let transformed = inv_t.transform_point(normal);
            let len = transformed.length();
            if len < 1e-10 {
                normal
            } else {
                transformed * (1.0 / len)
            }
        } else {
            normal // fallback for singular matrix
        }
    }

    /// Resolve ByBlock / layer-"0" property inheritance for an exploded entity.
    ///
    /// ACAD convention:
    /// - Entities on layer `"0"` in the block inherit the Insert's layer.
    /// - `Color::ByBlock` inherits the Insert's color.
    /// - `LineWeight::ByBlock` inherits the Insert's line weight.
    /// - Empty/ByLayer linetype with ByBlock semantic: not changed (already
    ///   resolved to ByLayer at the entity level).
    /// - Transparency `ByBlock` inherits the Insert's transparency.
    /// - Linetype `ByBlock` inherits the Insert's linetype (name + handle).
    fn resolve_properties(&self, common: &mut EntityCommon) {
        // Layer "0" → inherit insert's layer
        if common.layer == "0" {
            common.layer = self.common.layer.clone();
            common.layer_handle = self.common.layer_handle;
        }
        // Color ByBlock → inherit insert's color
        if common.color == Color::ByBlock {
            common.color = self.common.color;
            common.extras_mut().color_name = self.common.color_name().map(str::to_string);
            common.extras_mut().color_book_handle = self.common.color_book_handle();
        }
        // LineWeight ByBlock → inherit insert's line weight
        if common.line_weight == LineWeight::ByBlock {
            common.line_weight = self.common.line_weight;
        }
        // Transparency ByBlock → inherit the insert's transparency
        if common.transparency.is_by_block() {
            common.transparency = self.common.transparency;
        }
        // Linetype ByBlock → inherit the insert's linetype. The name and
        // handle move; the entity keeps its own linetype scale, which is a
        // separate property of the resulting entity.
        if common.linetype.eq_ignore_ascii_case("byblock") {
            common.linetype = self.common.linetype.clone();
            common.extras_mut().linetype_handle = self.common.linetype_handle();
        }
    }

    /// Apply this INSERT's layer/color/linetype inheritance to a detached
    /// member.  Document-level fallback blocks use this after baking nested
    /// geometry so inheritance is resolved through every containing INSERT.
    pub(crate) fn resolve_exploded_properties(&self, common: &mut EntityCommon) {
        self.resolve_properties(common);
    }

    // ── Explode ─────────────────────────────────────────────────

    /// Explode the block reference into individual entities.
    ///
    /// Returns clones (or converted equivalents) of the entities stored in
    /// the referenced block, with the insert's transform applied so they
    /// are positioned in world space.
    ///
    /// `block_entities` should be the `entities` vec from the corresponding
    /// [`BlockRecord`](crate::tables::BlockRecord), relative to the block's
    /// base point. Block/BlockEnd markers are skipped. Attribute definitions
    /// are restored as transformed definitions; instance attribute values
    /// are not included.
    ///
    /// **Property inheritance** (ACAD convention):
    /// - Entities on layer `"0"` → inherit the Insert's layer.
    /// - `Color::ByBlock` → inherit the Insert's color.
    /// - `LineWeight::ByBlock` → inherit the Insert's line weight.
    /// - `Transparency::ByBlock` → inherits the Insert's transparency.
    /// - Linetype `ByBlock` → inherits the Insert's linetype (name + handle).
    ///
    /// **MINSERT arrays**: When `column_count > 1` or `row_count > 1`,
    /// a full copy of every entity is produced at each array position.
    ///
    /// **Entity-specific handling**:
    /// * **Arc** — with uniform XY scale the arc is reconstructed from
    ///   transformed vertices.  With non-uniform XY scale the arc is
    ///   converted to an [`Ellipse`] (elliptical arc).
    /// * **Circle** — converted to an [`Ellipse`] with `ratio = 1.0`
    ///   so that non-uniform scales produce a correct ellipse.
    /// * All other entities are cloned and
    ///   [`apply_transform`](Entity::apply_transform) is called.
    pub fn explode(&self, block_entities: &[EntityType]) -> Vec<EntityType> {
        let transforms = self.array_transforms();
        let mut result = Vec::new();

        for transform in &transforms {
            for entity in block_entities {
                for mut part in self.explode_single_many(entity, transform) {
                    Self::detach_exploded_identity(&mut part);
                    result.push(part);
                }
            }
        }

        result
    }

    /// Clear source database identities from a detached clone.  Geometry and
    /// visual properties remain intact, while ownership, reactors, raw DWG
    /// provenance and embedded INSERT child IDs are regenerated by callers.
    pub(crate) fn detach_exploded_identity(entity: &mut EntityType) {
        let common = entity.common_mut();
        common.handle = Handle::NULL;
        common.owner_handle = Handle::NULL;
        common.extras_mut().xdictionary_handle = None;
        common.extras_mut().reactors.clear();
        common.extras_mut().graphic_data = None;
        common.raw_record = None;
        Self::detach_exploded_history(entity);
        if let EntityType::Insert(insert) = entity {
            for attribute in &mut insert.attributes {
                attribute.common.handle = Handle::NULL;
                attribute.common.owner_handle = Handle::NULL;
                attribute.common.extras_mut().xdictionary_handle = None;
                attribute.common.extras_mut().reactors.clear();
                attribute.common.extras_mut().graphic_data = None;
                attribute.common.raw_record = None;
            }
            insert.view_rep_handle = None;
            insert.seqend_handle = None;
            clear_subentity_links(&mut insert.seqend_data);
        }
    }

    /// Drop source solid history and heavy-polyline record identities from a copy.
    /// The history graph is hard-owned by the member in the block definition, so
    /// a copy naming it would share it: deleting the copy's history would
    /// delete the definition's, and both would claim it at DWG save time.
    pub(crate) fn detach_exploded_history(entity: &mut EntityType) {
        match entity {
            EntityType::Solid3D(solid) => solid.history_handle = None,
            EntityType::Region(region) => region.history_handle = None,
            EntityType::Body(body) => body.history_handle = None,
            EntityType::Surface(surface) => surface.history_handle = None,
            // A heavy polyline's VERTEX and SEQEND records belong to the source;
            // the copy's are allocated when written.
            EntityType::PolygonMesh(mesh) => {
                for vertex in &mut mesh.vertices {
                    vertex.common.handle = Handle::NULL;
                    vertex.common.owner_handle = Handle::NULL;
                }
                mesh.seqend_handle = None;
                clear_subentity_links(&mut mesh.seqend_data);
            }
            EntityType::PolyfaceMesh(mesh) => {
                mesh.seqend_handle = None;
                clear_subentity_links(&mut mesh.seqend_data);
            }
            EntityType::Polyline2D(polyline) => {
                for vertex in &mut polyline.vertices {
                    vertex.handle = Handle::NULL;
                    clear_subentity_links(&mut vertex.subentity);
                }
                polyline.seqend_handle = None;
                clear_subentity_links(&mut polyline.seqend_data);
            }
            EntityType::Polyline3D(polyline) => {
                polyline.seqend_handle = None;
                clear_subentity_links(&mut polyline.seqend_data);
                for vertex in &mut polyline.vertices {
                    vertex.handle = Handle::NULL;
                    clear_subentity_links(&mut vertex.subentity);
                }
            }
            _ => {}
        }
    }

    /// Expand block members using one already-composed world transform.
    ///
    /// This is used by the document-aware EXPLODE path after it has resolved
    /// the block base point and validated the reference.  It deliberately
    /// bypasses MINSERT array generation; the caller has already applied
    /// ACAD's refusal rules for array references.
    pub(crate) fn explode_with_transform(
        &self,
        block_entities: &[EntityType],
        transform: &Transform,
        detach: bool,
    ) -> Vec<EntityType> {
        let mut result = Vec::new();
        for entity in block_entities {
            for mut part in self.explode_single_many(entity, transform) {
                if detach {
                    Self::detach_exploded_identity(&mut part);
                }
                result.push(part);
            }
        }
        result
    }

    /// Build a transform for each array cell (single transform when not MINSERT).
    fn array_transforms(&self) -> Vec<Transform> {
        if !self.is_minsert() {
            return vec![self.get_transform()];
        }
        if self.instance_count() > Self::MAX_EXPLODE_ARRAY_INSTANCES {
            return Vec::new();
        }

        let ocs = Matrix4::from_matrix3(Matrix3::arbitrary_axis(self.normal));
        let rotation = Matrix4::rotation_z(self.rotation);
        let scale = Matrix4::scaling(self.x_scale, self.y_scale, self.z_scale);

        let mut transforms = Vec::with_capacity(self.array_capacity_hint());
        for row in 0..self.row_count {
            for col in 0..self.column_count {
                let cell_pt = self.array_point(row, col);
                let translation = Matrix4::translation(cell_pt.x, cell_pt.y, cell_pt.z);
                transforms.push(Transform::from_matrix(ocs * translation * rotation * scale));
            }
        }
        transforms
    }

    /// Explode a single entity with the given transform, returning `None`
    /// for structural entities that should be skipped.
    fn explode_single(&self, entity: &EntityType, transform: &Transform) -> Option<EntityType> {
        match entity {
            // Skip structural / meta entities
            EntityType::Block(_) | EntityType::BlockEnd(_) => None,

            // Arc handling — uniform XY keeps Arc, non-uniform → Ellipse
            EntityType::Arc(arc) => {
                if Self::plane_is_similarity(transform, arc.normal) {
                    Some(self.explode_arc_uniform(arc, transform))
                } else {
                    Some(self.explode_arc_to_ellipse(arc, transform))
                }
            }

            // Circle → Ellipse so non-uniform scale works
            EntityType::Circle(circle) => {
                // CIRCLE stores `center` in OCS; ELLIPSE is a WCS entity —
                // convert on the way in (identity for the Z-up normal).
                if Self::plane_is_similarity(transform, circle.normal) {
                    let mut transformed = circle.clone();
                    super::transform::transform_circle(&mut transformed, transform);
                    transformed.thickness *= transform.apply_rotation(circle.normal).length();
                    self.resolve_properties(&mut transformed.common);
                    Some(EntityType::Circle(transformed))
                } else {
                    let ocs_to_wcs = Matrix3::arbitrary_axis(circle.normal);
                    let mut ellipse = Ellipse {
                        common: circle.common.clone(),
                        center: ocs_to_wcs * circle.center,
                        major_axis: ocs_to_wcs * (Vector3::UNIT_X * circle.radius),
                        minor_axis_ratio: 1.0,
                        start_parameter: 0.0,
                        end_parameter: std::f64::consts::TAU,
                        normal: circle.normal,
                    };
                    super::transform::transform_ellipse(&mut ellipse, transform);
                    self.resolve_properties(&mut ellipse.common);
                    Some(EntityType::Ellipse(Box::new(ellipse)))
                }
            }

            // Default path — clone + transform
            _ => {
                let mut cloned = entity.clone();
                cloned.as_entity_mut().apply_transform(transform);
                self.resolve_properties(cloned.common_mut());
                Some(cloned)
            }
        }
    }

    /// Expand bulged polylines before applying a non-uniform block transform.
    /// A retained bulge would still describe a circular arc after stretching,
    /// while ACAD emits an exact elliptical segment.
    fn explode_single_many(&self, entity: &EntityType, transform: &Transform) -> Vec<EntityType> {
        let normal = match entity {
            EntityType::LwPolyline(polyline) => polyline.normal,
            EntityType::Polyline2D(polyline) => polyline.normal,
            _ => Vector3::UNIT_Z,
        };
        let has_bulge = match entity {
            EntityType::LwPolyline(polyline) => polyline
                .vertices
                .iter()
                .any(|vertex| vertex.bulge.abs() > 1e-10),
            EntityType::Polyline2D(polyline) => polyline
                .vertices
                .iter()
                .any(|vertex| vertex.bulge.abs() > 1e-10),
            _ => false,
        };
        if has_bulge && !Self::plane_is_similarity(transform, normal) {
            return entity
                .explode()
                .iter()
                .filter_map(|piece| self.explode_single(piece, transform))
                .collect();
        }
        self.explode_single(entity, transform).into_iter().collect()
    }

    /// Return true when a linear transform preserves circles in a plane.  The
    /// two transformed OCS basis vectors must remain perpendicular and have
    /// equal length; this also handles tilted source planes correctly.
    fn plane_is_similarity(transform: &Transform, normal: Vector3) -> bool {
        let basis = Matrix3::arbitrary_axis(normal);
        let x = transform.apply_rotation(basis * Vector3::UNIT_X);
        let y = transform.apply_rotation(basis * Vector3::UNIT_Y);
        let lx = x.length();
        let ly = y.length();
        lx > SCALE_EPSILON
            && ly > SCALE_EPSILON
            && (lx - ly).abs() <= 1e-10 * lx.max(ly)
            && x.dot(&y).abs() <= 1e-10 * lx * ly
    }

    /// Whether a linear transform introduces shear relative to an INSERT's
    /// orthogonal local axes.  INSERT can encode three signed scales and one
    /// rotation, so non-orthogonal transformed basis vectors require an
    /// anonymous fallback block in the document-aware EXPLODE path.
    pub(crate) fn has_unrepresentable_shear(transform: &Transform) -> bool {
        let x = transform.apply_rotation(Vector3::UNIT_X);
        let y = transform.apply_rotation(Vector3::UNIT_Y);
        let z = transform.apply_rotation(Vector3::UNIT_Z);
        let vectors = [x, y, z];
        for i in 0..vectors.len() {
            for j in (i + 1)..vectors.len() {
                let scale = vectors[i].length() * vectors[j].length();
                if scale > SCALE_EPSILON && vectors[i].dot(&vectors[j]).abs() > 1e-10 * scale {
                    return true;
                }
            }
        }
        false
    }

    /// Explode an arc with uniform XY scale — keeps it as an Arc.
    fn explode_arc_uniform(&self, arc: &Arc, transform: &Transform) -> EntityType {
        // DXF arcs store `center` in OCS (arbitrary-axis algorithm with the
        // arc's normal). Convert everything to WCS, apply the INSERT transform
        // in WCS, then project back into the new arc's OCS so the renderer
        // (which always treats `center` as OCS) reproduces the correct WCS
        // position regardless of normal direction.
        let ocs_to_wcs = Matrix3::arbitrary_axis(arc.normal);
        let center_wcs = ocs_to_wcs * arc.center;
        let wcs_start = center_wcs
            + ocs_to_wcs
                * Vector3::new(
                    arc.radius * arc.start_angle.cos(),
                    arc.radius * arc.start_angle.sin(),
                    0.0,
                );
        let wcs_end = center_wcs
            + ocs_to_wcs
                * Vector3::new(
                    arc.radius * arc.end_angle.cos(),
                    arc.radius * arc.end_angle.sin(),
                    0.0,
                );

        let new_center_wcs = transform.apply(center_wcs);
        let new_start_wcs = transform.apply(wcs_start);
        let new_end_wcs = transform.apply(wcs_end);

        let new_radius = (new_start_wcs - new_center_wcs).length();
        let mut new_normal = Self::transform_normal(transform, arc.normal);

        // Handedness correction: a transform with negative upper-3×3 determinant
        // (e.g. odd-count mirror in the INSERT scale) flips the OCS plane's
        // orientation. Arcs are always CCW around their normal, so to preserve
        // the visual sweep we flip the normal — the new OCS basis is then the
        // mirror of the old one and CCW around the flipped normal traces the
        // mirrored geometry.
        if Self::upper3x3_determinant(transform) < 0.0 {
            new_normal = new_normal * -1.0;
        }

        // Convert transformed WCS offsets back to OCS angles & center for the
        // new normal so to_truck()'s arc_pt (which applies the new OCS) gives
        // correct WCS points.
        let new_ocs_to_wcs = Matrix3::arbitrary_axis(new_normal);
        let new_wcs_to_ocs = new_ocs_to_wcs.transpose();
        let new_center_ocs = new_wcs_to_ocs * new_center_wcs;
        let ds_ocs = new_wcs_to_ocs * (new_start_wcs - new_center_wcs);
        let de_ocs = new_wcs_to_ocs * (new_end_wcs - new_center_wcs);
        let new_start_angle = ds_ocs.y.atan2(ds_ocs.x);
        let new_end_angle = de_ocs.y.atan2(de_ocs.x);

        let mut new_arc = Arc::from_center_radius_angles(
            new_center_ocs,
            new_radius,
            new_start_angle,
            new_end_angle,
        );
        new_arc.normal = new_normal;
        new_arc.thickness = arc.thickness * transform.apply_rotation(arc.normal).length();
        new_arc.common = arc.common.clone();
        self.resolve_properties(&mut new_arc.common);
        EntityType::Arc(new_arc)
    }

    /// Determinant of the upper-3×3 portion of a transform's matrix.
    /// Negative ⇒ the transform reverses handedness (a reflection).
    fn upper3x3_determinant(transform: &Transform) -> f64 {
        let m = transform.matrix.m;
        Matrix3::from_rows(
            [m[0][0], m[0][1], m[0][2]],
            [m[1][0], m[1][1], m[1][2]],
            [m[2][0], m[2][1], m[2][2]],
        )
        .determinant()
    }

    /// Explode an arc with non-uniform XY scale — converts to an elliptical arc (Ellipse).
    fn explode_arc_to_ellipse(&self, arc: &Arc, transform: &Transform) -> EntityType {
        // ARC stores `center` in OCS; ELLIPSE is a WCS entity. Convert on the
        // way in (identity for the common Z-up normal). The arc's angles are
        // measured against the OCS X axis, which becomes the ellipse's major
        // axis below — so the parameters carry over unchanged.
        let ocs_to_wcs = Matrix3::arbitrary_axis(arc.normal);
        let mut ellipse = Ellipse {
            common: arc.common.clone(),
            center: ocs_to_wcs * arc.center,
            major_axis: ocs_to_wcs * (Vector3::UNIT_X * arc.radius),
            minor_axis_ratio: 1.0,
            start_parameter: arc.start_angle,
            end_parameter: arc.end_angle,
            normal: arc.normal,
        };
        super::transform::transform_ellipse(&mut ellipse, transform);
        self.resolve_properties(&mut ellipse.common);
        EntityType::Ellipse(Box::new(ellipse))
    }

    /// The entities of this insert's block, read from `document` and moved
    /// so the block's base point is at the origin, ready for
    /// [`explode`](Self::explode). `None` when the block record is missing,
    /// refuses explosion or is an external reference.
    pub fn block_entities_from_document(
        &self,
        document: &crate::document::CadDocument,
    ) -> Option<Vec<EntityType>> {
        let br = document.block_records.get(&self.block_name)?;
        if !br.explodable
            || br.flags.is_xref
            || br.flags.is_xref_overlay
            || br.flags.is_external
        {
            return None;
        }
        let base = document
            .get_entity(br.block_entity_handle)
            .and_then(|entity| match entity {
                EntityType::Block(block) => Some(block.base_point),
                _ => None,
            })
            .unwrap_or(br.base_point);
        let to_base = Transform::from_translation(base * -1.0);
        Some(
            br.entity_handles
                .iter()
                .filter_map(|h| {
                    document.entity_index.get(h).map(|&idx| {
                        let mut entity = document.entities[idx].as_ref().clone();
                        entity.as_entity_mut().apply_transform(&to_base);
                        entity
                    })
                })
                .collect(),
        )
    }

    /// Convenience wrapper that looks up the block in a
    /// [`CadDocument`](crate::document::CadDocument) by `block_name` and
    /// calls [`explode`](Self::explode) with contents relative to its base point.
    ///
    /// Returns an empty `Vec` when the block record is not found or refuses explosion.
    pub fn explode_from_document(
        &self,
        document: &crate::document::CadDocument,
    ) -> Vec<EntityType> {
        // ACAD's EXPLODE command refuses array inserts and external
        // references.  The context-aware document API applies the same rules;
        // keep this read-only convenience wrapper consistent as well.
        if self.is_minsert() {
            return Vec::new();
        }
        self.block_entities_from_document(document)
            .map(|entities| self.explode(&entities))
            .unwrap_or_default()
    }
}

impl Entity for Insert {
    fn common(&self) -> &EntityCommon {
        &self.common
    }

    fn common_mut(&mut self) -> &mut EntityCommon {
        &mut self.common
    }

    fn bounding_box(&self) -> BoundingBox3D {
        // For now, return a bounding box at the insertion point
        // In a full implementation, this would need to reference the block definition
        BoundingBox3D::from_point(self.insert_point)
    }

    fn translate(&mut self, offset: Vector3) {
        super::translate::translate_insert(self, offset);
    }

    fn entity_type(&self) -> &'static str {
        if self.is_minsert() {
            "MINSERT"
        } else {
            "INSERT"
        }
    }

    fn apply_transform(&mut self, transform: &Transform) {
        super::transform::transform_insert(self, transform);
    }

    fn apply_mirror(&mut self, transform: &Transform) {
        super::mirror::mirror_insert(self, transform);
    }

    fn apply_mirror_with_options(&mut self, transform: &Transform, options: super::MirrorOptions) {
        super::mirror::mirror_insert_with_options(self, transform, options);
    }
}

impl Insert {
    pub(crate) fn reservation_fields(&self) {
        let Self {
            common: _,
            block_name: _,
            insert_point: _,
            x_scale: _,
            y_scale: _,
            z_scale: _,
            rotation: _,
            normal: _,
            column_count: _,
            row_count: _,
            column_spacing: _,
            row_spacing: _,
            dwg_minsert: _,
            attributes: _,
            view_rep_handle: _,
            seqend_handle: _,
            seqend_data: _,
        } = self;
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{AttributeDefinition, Block, BlockEnd, Circle, Line};
    use crate::types::Transparency;
    use std::f64::consts::{FRAC_PI_2, PI, TAU};

    #[test]
    fn detached_polygon_marker_keeps_extended_data_without_source_links() {
        use crate::entities::PolygonMeshEntity;
        use crate::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};

        let marker = Handle::new(0x72);
        let mut record = ExtendedDataRecord::new("MARKER_DATA");
        record.add_value(XDataValue::Integer16(29));
        let mut extended_data = ExtendedData::default();
        extended_data.add_record(record);
        let mut mesh = PolygonMeshEntity::new();
        mesh.seqend_handle = Some(marker);
        mesh.seqend_data = Some(Box::new(SubentityData {
            extended_data: extended_data.clone(),
            reactors: vec![Handle::new(0x70)],
            xdictionary_handle: Some(Handle::new(0x71)),
        }));
        let mut copy = EntityType::PolygonMesh(mesh);
        Insert::detach_exploded_identity(&mut copy);
        let EntityType::PolygonMesh(copy) = copy else {
            panic!("expected polygon mesh");
        };
        assert_eq!(copy.seqend_handle, None);
        let marker = copy.seqend_data.unwrap();
        assert_eq!(marker.extended_data, extended_data);
        assert!(
            marker.reactors.is_empty(),
            "polygon marker kept source reactors"
        );
        assert_eq!(
            marker.xdictionary_handle, None,
            "polygon marker kept source dictionary"
        );
    }

    #[test]
    fn detached_insert_parts_keep_subrecord_data_but_not_source_links() {
        use crate::entities::{PolyfaceMesh, Polyline2D, Polyline3D, Vertex2D, Vertex3DPolyline};
        use crate::xdata::{ExtendedData, ExtendedDataRecord, XDataValue};

        let mut record = ExtendedDataRecord::new("DETACHED_DATA");
        record.add_value(XDataValue::Integer16(7));
        let mut extended_data = ExtendedData::default();
        extended_data.add_record(record);
        let data = SubentityData {
            extended_data,
            reactors: vec![Handle::new(0x70)],
            xdictionary_handle: Some(Handle::new(0x71)),
        };
        let marker = Handle::new(0x72);
        let corner = Handle::new(0x73);
        let mut p2 = Polyline2D::new();
        let mut v2 = Vertex2D::new(Vector3::ZERO);
        v2.handle = corner;
        v2.subentity = Some(Box::new(data.clone()));
        p2.add_vertex(v2);
        p2.seqend_handle = Some(marker);
        p2.seqend_data = Some(Box::new(data.clone()));
        let mut p3 = Polyline3D::new();
        let mut v3 = Vertex3DPolyline::new(Vector3::ZERO);
        v3.handle = corner;
        v3.subentity = Some(Box::new(data.clone()));
        p3.vertices.push(v3);
        p3.seqend_handle = Some(marker);
        p3.seqend_data = Some(Box::new(data.clone()));
        let mut mesh = PolyfaceMesh::new();
        mesh.seqend_handle = Some(marker);
        mesh.seqend_data = Some(Box::new(data.clone()));
        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.seqend_handle = Some(marker);
        insert.seqend_data = Some(Box::new(data.clone()));

        for (name, source) in [
            ("2D polyline", EntityType::Polyline2D(Box::new(p2))),
            ("3D polyline", EntityType::Polyline3D(Box::new(p3))),
            ("polyface mesh", EntityType::PolyfaceMesh(Box::new(mesh))),
            ("insert", EntityType::Insert(Box::new(insert))),
        ] {
            let mut copy = source.clone();
            Insert::detach_exploded_identity(&mut copy);
            let check = |slot: &str, handle: Handle, metadata: Option<&SubentityData>| {
                let metadata = metadata.unwrap();
                assert_eq!(
                    metadata.extended_data, data.extended_data,
                    "{name} {slot} extended data"
                );
                assert!(
                    metadata.reactors.is_empty(),
                    "{name} {slot} kept source reactors"
                );
                assert_eq!(
                    metadata.xdictionary_handle, None,
                    "{name} {slot} kept source dictionary"
                );
                assert!(handle.is_null(), "{name} {slot} kept source handle");
            };
            let (handle, metadata) = match &copy {
                EntityType::Polyline2D(p) => {
                    let v = &p.vertices[0];
                    check("VERTEX", v.handle, v.subentity.as_deref());
                    (p.seqend_handle, p.seqend_data.as_deref())
                }
                EntityType::Polyline3D(p) => {
                    let v = &p.vertices[0];
                    check("VERTEX", v.handle, v.subentity.as_deref());
                    (p.seqend_handle, p.seqend_data.as_deref())
                }
                EntityType::PolyfaceMesh(p) => (p.seqend_handle, p.seqend_data.as_deref()),
                EntityType::Insert(p) => (p.seqend_handle, p.seqend_data.as_deref()),
                _ => panic!("unexpected source entity"),
            };
            check("SEQEND", handle.unwrap_or(Handle::NULL), metadata);
        }
    }

    #[test]
    fn huge_minsert_does_not_prereserve_full_array() {
        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.row_count = u16::MAX;
        insert.column_count = u16::MAX;
        assert_eq!(insert.instance_count(), 65535 * 65535);
        assert!(insert.array_capacity_hint() <= 4096);
        assert!(insert.array_points().is_empty());
        assert!(insert.explode(&[EntityType::Line(Line::new())]).is_empty());
    }

    /// A DWG stores an INSERT scale as a plain double, so a file can hold 0.0.
    /// No setter lets a caller build one (they rewrite anything under SCALE_EPSILON),
    /// so I put the zero into the private field and write the file myself.
    fn zero_scale_round_trip(
        version: crate::types::DxfVersion,
        columns: u16,
    ) -> Vec<Insert> {
        use crate::tables::BlockRecord;
        use crate::{CadDocument, DwgReader, DwgWriter};

        let mut doc = CadDocument::with_version(version);
        let mut block = BlockRecord::new("B");
        block.handle = doc.allocate_handle();
        block.block_entity_handle = doc.allocate_handle();
        block.block_end_handle = doc.allocate_handle();
        doc.block_records.add(block).unwrap();

        let mut insert = Insert::new("B", Vector3::new(5.0, 6.0, 0.0));
        insert.x_scale = 1.0;
        insert.y_scale = 0.0;
        insert.z_scale = 1.0;
        if columns > 1 {
            insert.column_count = columns;
            insert.column_spacing = 10.0;
        }
        doc.add_entity(EntityType::Insert(Box::new(insert))).unwrap();

        let bytes = DwgWriter::write_to_vec(&doc).expect("write dwg");
        let back = DwgReader::from_stream(std::io::Cursor::new(bytes))
            .read()
            .expect("read dwg");
        back.entities()
            .filter_map(|e| match e {
                EntityType::Insert(i) => Some(i.as_ref().clone()),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn dwg_reader_keeps_a_stored_zero_scale_on_insert() {
        for version in [
            crate::types::DxfVersion::AC1015,
            crate::types::DxfVersion::AC1032,
        ] {
            let inserts = zero_scale_round_trip(version, 1);
            assert_eq!(inserts.len(), 1, "{version:?}");
            assert_eq!(inserts[0].x_scale().to_bits(), 1.0f64.to_bits(), "{version:?}");
            assert_eq!(
                inserts[0].y_scale().to_bits(),
                0.0f64.to_bits(),
                "{version:?}: the file stores 0.0, the reader returned {:e}",
                inserts[0].y_scale()
            );
            assert_eq!(inserts[0].z_scale().to_bits(), 1.0f64.to_bits(), "{version:?}");
        }
    }

    #[test]
    fn dwg_reader_keeps_a_stored_zero_scale_on_minsert() {
        let inserts = zero_scale_round_trip(crate::types::DxfVersion::AC1015, 3);
        assert_eq!(inserts.len(), 1);
        assert_eq!(inserts[0].column_count, 3);
        assert_eq!(
            inserts[0].y_scale().to_bits(),
            0.0f64.to_bits(),
            "the file stores 0.0, the reader returned {:e}",
            inserts[0].y_scale()
        );
    }

    #[test]
    fn unchecked_setter_stores_what_it_is_given() {
        let mut i = Insert::new("B", Vector3::ZERO);
        i.set_scale_unchecked(1.0, 0.0, -2.5);
        assert_eq!((i.x_scale(), i.y_scale(), i.z_scale()), (1.0, 0.0, -2.5));
    }

    #[test]
    fn checked_setters_still_refuse_zero() {
        let mut i = Insert::new("B", Vector3::ZERO);
        i.set_x_scale(0.0);
        i.set_y_scale(0.0);
        i.set_z_scale(0.0);
        assert_eq!((i.x_scale(), i.y_scale(), i.z_scale()), (SCALE_EPSILON, SCALE_EPSILON, SCALE_EPSILON));
    }

    /// Helper – approximate equality for f64
    fn approx(a: f64, b: f64) -> bool {
        (a - b).abs() < 1e-6
    }

    /// Helper – approximate equality for Vector3
    fn approx_vec(a: Vector3, b: Vector3) -> bool {
        approx(a.x, b.x) && approx(a.y, b.y) && approx(a.z, b.z)
    }

    // ── basic explode ───────────────────────────────────────────

    #[test]
    fn explode_empty_block_returns_empty() {
        let insert = Insert::new("TestBlock", Vector3::ZERO);
        let result = insert.explode(&[]);
        assert!(result.is_empty());
    }

    #[test]
    fn explode_skips_block_markers_and_restores_attdefs() {
        let block_entities = vec![
            EntityType::Block(Box::new(Block::new("TestBlock", Vector3::ZERO))),
            EntityType::Line(Line::from_points(
                Vector3::ZERO,
                Vector3::new(1.0, 0.0, 0.0),
            )),
            EntityType::AttributeDefinition(Box::new(AttributeDefinition::new(
                "TAG".into(),
                "prompt".into(),
                "default".into(),
            ))),
            EntityType::BlockEnd(BlockEnd::new()),
        ];

        let mut insert = Insert::new("TestBlock", Vector3::ZERO);
        insert
            .attributes
            .push(AttributeEntity::new(
                "TAG".into(),
                "instance value".into(),
            ));
        let result = insert.explode(&block_entities);

        assert_eq!(result.len(), 2);
        assert!(matches!(result[0], EntityType::Line(_)));
        let EntityType::AttributeDefinition(definition) = &result[1] else {
            panic!("expected the attribute definition");
        };
        assert_eq!(definition.default_value, "default");
        assert_eq!(insert.attributes[0].get_value(), "instance value");
    }

    #[test]
    fn explode_minsert_transforms_attdefs_at_every_cell() {
        let mut definition =
            AttributeDefinition::new("TAG".into(), "Prompt".into(), "Default".into());
        definition.insertion_point = Vector3::new(2.0, 3.0, 0.0);
        definition.alignment_point = Vector3::new(4.0, 3.0, 0.0);
        definition.height = 1.5;
        definition.common.color = Color::ByBlock;
        definition.common.line_weight = LineWeight::ByBlock;
        definition.flags.constant = true;
        let input = vec![EntityType::AttributeDefinition(Box::new(definition.clone()))];
        let mut insert = Insert::new("B", Vector3::new(100.0, 100.0, 0.0))
            .with_uniform_scale(2.0)
            .with_rotation(FRAC_PI_2)
            .with_array(2, 2, 10.0, 20.0);
        insert.common.layer = "Labels".into();
        insert.common.color = Color::from_index(3);
        insert.common.line_weight = LineWeight::from_value(50);

        let pieces = insert.explode(&input);
        assert_eq!(pieces.len(), 4);
        let expected = [(94.0, 104.0), (94.0, 114.0), (74.0, 104.0), (74.0, 114.0)];
        for (piece, (x, y)) in pieces.iter().zip(expected) {
            let EntityType::AttributeDefinition(actual) = piece else {
                panic!("expected an attribute definition in every array cell");
            };
            assert!(approx_vec(actual.insertion_point, Vector3::new(x, y, 0.0)));
            assert!(approx_vec(
                actual.alignment_point,
                Vector3::new(x, y + 4.0, 0.0)
            ));
            assert!(approx(actual.height, 3.0));
            assert!(approx(actual.rotation, FRAC_PI_2));
            assert_eq!(actual.common.layer, "Labels");
            assert_eq!(actual.common.color, insert.common.color);
            assert_eq!(actual.common.line_weight, insert.common.line_weight);
            assert!(actual.flags.constant);
            assert_eq!(actual.tag, "TAG");
            assert_eq!(actual.prompt, "Prompt");
            assert_eq!(actual.default_value, "Default");
        }
        let EntityType::AttributeDefinition(unchanged) = &input[0] else {
            panic!("expected EntityType::AttributeDefinition")
        };
        assert_eq!(unchanged.insertion_point, definition.insertion_point);
        assert_eq!(unchanged.height, definition.height);
        assert_eq!(unchanged.common.layer, definition.common.layer);
    }

    #[test]
    fn explode_from_document_uses_block_base_and_explodable_flag() {
        let mut document = crate::CadDocument::new();
        let mut record = crate::tables::BlockRecord::new("B");
        record.handle = document.allocate_handle();
        record.base_point = Vector3::new(40.0, 50.0, 0.0);
        let owner = record.handle;
        document.block_records.add(record).unwrap();
        let mut block = Block::new("B", Vector3::new(10.0, 5.0, 0.0));
        block.common.owner_handle = owner;
        let marker = document.add_entity(EntityType::Block(Box::new(block))).unwrap();
        document
            .block_records
            .get_mut("B")
            .unwrap()
            .block_entity_handle = marker;
        let mut definition =
            AttributeDefinition::new("TAG".into(), "Prompt".into(), "Default".into());
        definition.common.owner_handle = owner;
        definition.insertion_point = Vector3::new(12.0, 8.0, 0.0);
        document
            .add_entity(EntityType::AttributeDefinition(Box::new(definition)))
            .unwrap();
        let insert = Insert::new("b", Vector3::new(100.0, 100.0, 0.0))
            .with_uniform_scale(2.0)
            .with_rotation(FRAC_PI_2);
        let pieces = insert.explode_from_document(&document);
        assert_eq!(pieces.len(), 1);
        let EntityType::AttributeDefinition(actual) = &pieces[0] else {
            panic!("expected an attribute definition");
        };
        assert!(approx_vec(
            actual.insertion_point,
            Vector3::new(94.0, 104.0, 0.0)
        ));
        document
            .block_records
            .get_mut("B")
            .unwrap()
            .block_entity_handle = Handle::NULL;
        let fallback = insert.explode_from_document(&document);
        let EntityType::AttributeDefinition(actual) = &fallback[0] else {
            panic!("expected an attribute definition using the record base");
        };
        assert!(approx_vec(
            actual.insertion_point,
            Vector3::new(184.0, 44.0, 0.0)
        ));
        // A local block may carry a path (its own name, in drawings other
        // programs wrote). Only the flags make it an external reference.
        document.block_records.get_mut("B").unwrap().xref_path = "B".into();
        assert_eq!(insert.explode_from_document(&document).len(), 1);
        assert_eq!(document.explode_insert_with_context(&insert).len(), 1);
        document.block_records.get_mut("B").unwrap().flags.is_xref = true;
        assert!(insert.explode_from_document(&document).is_empty());
        assert!(document.explode_insert_with_context(&insert).is_empty());
        document.block_records.get_mut("B").unwrap().flags.is_xref = false;
        document.block_records.get_mut("B").unwrap().explodable = false;
        assert!(insert.explode_from_document(&document).is_empty());
        assert!(Insert::new("missing", Vector3::ZERO)
            .explode_from_document(&document)
            .is_empty());
    }

    // ── identity insert ─────────────────────────────────────────

    #[test]
    fn explode_identity_insert_preserves_line() {
        let line = Line::from_points(Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 0.0, 0.0));
        let block_entities = vec![EntityType::Line(line)];

        let insert = Insert::new("B", Vector3::ZERO);
        let result = insert.explode(&block_entities);

        assert_eq!(result.len(), 1);
        if let EntityType::Line(l) = &result[0] {
            assert!(approx_vec(l.start, Vector3::new(0.0, 0.0, 0.0)));
            assert!(approx_vec(l.end, Vector3::new(10.0, 0.0, 0.0)));
        } else {
            panic!("expected Line");
        }
    }

    // ── translation ─────────────────────────────────────────────

    #[test]
    fn explode_with_translation() {
        let line = Line::from_points(Vector3::ZERO, Vector3::new(5.0, 0.0, 0.0));
        let block_entities = vec![EntityType::Line(line)];

        let insert = Insert::new("B", Vector3::new(10.0, 20.0, 0.0));
        let result = insert.explode(&block_entities);

        if let EntityType::Line(l) = &result[0] {
            assert!(approx_vec(l.start, Vector3::new(10.0, 20.0, 0.0)));
            assert!(approx_vec(l.end, Vector3::new(15.0, 20.0, 0.0)));
        } else {
            panic!("expected Line");
        }
    }

    // ── uniform scale ───────────────────────────────────────────

    #[test]
    fn explode_with_uniform_scale() {
        let line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        let block_entities = vec![EntityType::Line(line)];

        let insert = Insert::new("B", Vector3::ZERO).with_uniform_scale(3.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Line(l) = &result[0] {
            assert!(approx_vec(l.end, Vector3::new(3.0, 0.0, 0.0)));
        } else {
            panic!("expected Line");
        }
    }

    // ── rotation ────────────────────────────────────────────────

    #[test]
    fn explode_with_90_degree_rotation() {
        let line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        let block_entities = vec![EntityType::Line(line)];

        let insert = Insert::new("B", Vector3::ZERO).with_rotation(FRAC_PI_2);
        let result = insert.explode(&block_entities);

        if let EntityType::Line(l) = &result[0] {
            assert!(approx_vec(l.end, Vector3::new(0.0, 1.0, 0.0)));
        } else {
            panic!("expected Line");
        }
    }

    // ── combined scale + translation ────────────────────────────

    #[test]
    fn explode_with_scale_and_translation() {
        let line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 1.0, 0.0));
        let block_entities = vec![EntityType::Line(line)];

        let insert = Insert::new("B", Vector3::new(5.0, 5.0, 0.0)).with_scale(2.0, 3.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Line(l) = &result[0] {
            assert!(approx_vec(l.start, Vector3::new(5.0, 5.0, 0.0)));
            assert!(approx_vec(l.end, Vector3::new(7.0, 8.0, 0.0)));
        } else {
            panic!("expected Line");
        }
    }

    // ── Circle → Ellipse conversion ─────────────────────────────

    #[test]
    fn explode_circle_uniform_preserves_circle() {
        let circle = Circle::from_center_radius(Vector3::ZERO, 5.0);
        let block_entities = vec![EntityType::Circle(circle)];

        let insert = Insert::new("B", Vector3::ZERO);
        let result = insert.explode(&block_entities);

        assert_eq!(result.len(), 1);
        assert!(matches!(result[0], EntityType::Circle(_)));

        if let EntityType::Circle(e) = &result[0] {
            assert!(approx(e.radius, 5.0));
        } else {
            panic!("expected Circle");
        }
    }

    #[test]
    fn explode_circle_with_non_uniform_scale() {
        let circle = Circle::from_center_radius(Vector3::ZERO, 1.0);
        let block_entities = vec![EntityType::Circle(circle)];

        // Scale X by 2, Y by 1 → ellipse with major=2, minor=1
        let insert = Insert::new("B", Vector3::ZERO).with_scale(2.0, 1.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Ellipse(e) = &result[0] {
            let major_len = e.major_axis.length();
            let minor_len = major_len * e.minor_axis_ratio;
            assert!(approx(major_len, 2.0));
            assert!(approx(minor_len, 1.0));
            assert!(approx(e.minor_axis_ratio, 0.5));
        } else {
            panic!("expected Ellipse");
        }
    }

    #[test]
    fn explode_circle_non_uniform_scale_minor_becomes_major() {
        let circle = Circle::from_center_radius(Vector3::ZERO, 1.0);
        let block_entities = vec![EntityType::Circle(circle)];

        // Scale X by 1, Y by 3 → original minor direction (Y) becomes major
        let insert = Insert::new("B", Vector3::ZERO).with_scale(1.0, 3.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Ellipse(e) = &result[0] {
            let major_len = e.major_axis.length();
            let minor_len = major_len * e.minor_axis_ratio;
            // Major should be 3 (the larger), minor should be 1
            assert!(approx(major_len, 3.0));
            assert!(approx(minor_len, 1.0));
        } else {
            panic!("expected Ellipse");
        }
    }

    // ── Arc reconstruction ──────────────────────────────────────

    #[test]
    fn explode_arc_identity() {
        let arc = Arc::from_center_radius_angles(Vector3::ZERO, 5.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc.clone())];

        let insert = Insert::new("B", Vector3::ZERO);
        let result = insert.explode(&block_entities);

        assert_eq!(result.len(), 1);
        if let EntityType::Arc(a) = &result[0] {
            assert!(approx(a.radius, 5.0));
            assert!(approx(a.start_angle, 0.0));
            assert!(approx(a.end_angle, FRAC_PI_2));
            assert!(approx_vec(a.center, Vector3::ZERO));
        } else {
            panic!("expected Arc");
        }
    }

    #[test]
    fn explode_arc_with_translation() {
        let arc = Arc::from_center_radius_angles(Vector3::ZERO, 10.0, 0.0, PI);
        let block_entities = vec![EntityType::Arc(arc)];

        let insert = Insert::new("B", Vector3::new(100.0, 200.0, 0.0));
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            assert!(approx_vec(a.center, Vector3::new(100.0, 200.0, 0.0)));
            assert!(approx(a.radius, 10.0));
        } else {
            panic!("expected Arc");
        }
    }

    #[test]
    fn explode_arc_with_uniform_scale() {
        let arc = Arc::from_center_radius_angles(Vector3::new(1.0, 1.0, 0.0), 2.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        let insert = Insert::new("B", Vector3::ZERO).with_uniform_scale(3.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            assert!(approx(a.radius, 6.0)); // 2 * 3
            assert!(approx_vec(a.center, Vector3::new(3.0, 3.0, 0.0)));
        } else {
            panic!("expected Arc");
        }
    }

    #[test]
    fn explode_arc_non_uniform_becomes_ellipse() {
        let arc = Arc::from_center_radius_angles(Vector3::ZERO, 5.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        // Non-uniform scale → arc must become an elliptical arc
        let insert = Insert::new("B", Vector3::ZERO).with_scale(2.0, 1.0, 1.0);
        let result = insert.explode(&block_entities);

        assert_eq!(result.len(), 1);
        if let EntityType::Ellipse(e) = &result[0] {
            // Major axis should be 10 (5*2), minor 5 (5*1)
            let major_len = e.major_axis.length();
            let minor_len = major_len * e.minor_axis_ratio;
            assert!(approx(major_len, 10.0));
            assert!(approx(minor_len, 5.0));
            // It's a partial ellipse (not full)
            assert!(!e.is_full());
        } else {
            panic!("expected Ellipse for non-uniform arc");
        }
    }

    // ── multiple entities ───────────────────────────────────────

    #[test]
    fn explode_multiple_entities() {
        let block_entities = vec![
            EntityType::Line(Line::from_points(
                Vector3::ZERO,
                Vector3::new(1.0, 0.0, 0.0),
            )),
            EntityType::Circle(Circle::from_center_radius(Vector3::ZERO, 1.0)),
            EntityType::Arc(Arc::from_center_radius_angles(Vector3::ZERO, 1.0, 0.0, PI)),
        ];

        let insert = Insert::new("B", Vector3::new(10.0, 0.0, 0.0));
        let result = insert.explode(&block_entities);

        assert_eq!(result.len(), 3);
        assert!(matches!(result[0], EntityType::Line(_)));
        assert!(matches!(result[1], EntityType::Circle(_))); // uniform circle is preserved
        assert!(matches!(result[2], EntityType::Arc(_))); // uniform scale → stays Arc
    }

    // ── Layer "0" inheritance ───────────────────────────────────

    #[test]
    fn explode_layer_zero_inherits_insert_layer() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.layer = "0".to_string(); // layer "0" in block
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.layer = "Walls".to_string();
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().layer, "Walls");
    }

    #[test]
    fn explode_named_layer_preserved() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.layer = "Hidden".to_string();
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.layer = "Walls".to_string();
        let result = insert.explode(&block_entities);

        // Named layer stays — NOT replaced by insert's layer
        assert_eq!(result[0].common().layer, "Hidden");
    }

    // ── ByBlock property resolution ─────────────────────────────

    #[test]
    fn explode_byblock_color_inherits_insert_color() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.color = Color::ByBlock;
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.color = Color::from_index(1); // Red
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().color, Color::from_index(1));
    }

    #[test]
    fn explode_byblock_lineweight_inherits_insert_lineweight() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.line_weight = LineWeight::ByBlock;
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.line_weight = LineWeight::from_value(50); // 0.50mm
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().line_weight, LineWeight::from_value(50));
    }

    #[test]
    fn explode_non_byblock_color_preserved() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.color = Color::from_index(3); // Green
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.color = Color::from_index(1); // Red
        let result = insert.explode(&block_entities);

        // Green stays — NOT replaced
        assert_eq!(result[0].common().color, Color::from_index(3));
    }

    #[test]
    fn explode_byblock_transparency_inherits_insert_transparency() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.transparency = Transparency::ByBlock;
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.transparency = Transparency::new(96);
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().transparency, Transparency::new(96));
    }

    #[test]
    fn explode_byblock_linetype_inherits_insert_linetype() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.linetype = "ByBlock".to_string();
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.linetype = "DASHED".to_string();
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().linetype, "DASHED");
    }

    #[test]
    fn explode_byblock_linetype_matches_name_case_insensitively() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.linetype = "byblock".to_string();
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.linetype = "DASHED".to_string();
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().linetype, "DASHED");
    }

    #[test]
    fn explode_byblock_linetype_keeps_the_entities_own_scale() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.linetype = "ByBlock".to_string();
        line.common.linetype_scale = 2.0;
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.linetype = "DASHED".to_string();
        insert.common.linetype_scale = 0.5;
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().linetype, "DASHED");
        assert_eq!(result[0].common().linetype_scale, 2.0);
    }

    #[test]
    fn explode_non_byblock_transparency_preserved() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.transparency = Transparency::new(25);
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.transparency = Transparency::new(96);
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().transparency, Transparency::new(25));
    }

    #[test]
    fn explode_non_byblock_linetype_preserved() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.linetype = "CONTINUOUS".to_string();
        let block_entities = vec![EntityType::Line(line)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.linetype = "DASHED".to_string();
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().linetype, "CONTINUOUS");
    }

    // ── MINSERT array ───────────────────────────────────────────

    #[test]
    fn explode_minsert_produces_array_copies() {
        let line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        let block_entities = vec![EntityType::Line(line)];

        // 2 columns × 3 rows = 6 copies
        let insert = Insert::new("B", Vector3::new(0.0, 0.0, 0.0)).with_array(2, 3, 10.0, 20.0);
        let result = insert.explode(&block_entities);

        assert_eq!(result.len(), 6);
        // All should be Lines
        for e in &result {
            assert!(matches!(e, EntityType::Line(_)));
        }
    }

    #[test]
    fn explode_minsert_positions_correct() {
        let line = Line::from_points(Vector3::ZERO, Vector3::ZERO); // zero-length line at origin
        let block_entities = vec![EntityType::Line(line)];

        // 2 columns, 1 row, spacing 10
        let insert = Insert::new("B", Vector3::new(5.0, 0.0, 0.0)).with_array(2, 1, 10.0, 0.0);
        let result = insert.explode(&block_entities);

        assert_eq!(result.len(), 2);
        if let EntityType::Line(l0) = &result[0] {
            assert!(approx_vec(l0.start, Vector3::new(5.0, 0.0, 0.0)));
        }
        if let EntityType::Line(l1) = &result[1] {
            // Second column: insert_point.x + column_spacing = 5 + 10 = 15
            assert!(approx_vec(l1.start, Vector3::new(15.0, 0.0, 0.0)));
        }
    }

    #[test]
    fn explode_minsert_positions_follow_rotated_spacing_without_scaling_it() {
        let input = vec![EntityType::Line(Line::from_points(
            Vector3::ZERO,
            Vector3::ZERO,
        ))];
        let insert = Insert::new("B", Vector3::new(100.0, 100.0, 0.0))
            .with_rotation(FRAC_PI_2)
            .with_uniform_scale(3.0)
            .with_array(2, 2, 10.0, 20.0);
        let pieces = insert.explode(&input);
        assert_eq!(pieces.len(), 4);
        for (piece, (x, y)) in
            pieces
                .iter()
                .zip([(100.0, 100.0), (100.0, 110.0), (80.0, 100.0), (80.0, 110.0)])
        {
            let EntityType::Line(line) = piece else {
                panic!("expected LINE");
            };
            assert!(approx_vec(line.start, Vector3::new(x, y, 0.0)));
        }
    }

    // ── Arc + Circle property inheritance ───────────────────────

    #[test]
    fn explode_arc_layer_zero_inherits() {
        let mut arc = Arc::from_center_radius_angles(Vector3::ZERO, 1.0, 0.0, PI);
        arc.common.layer = "0".to_string();
        let block_entities = vec![EntityType::Arc(arc)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.layer = "Pipes".to_string();
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().layer, "Pipes");
    }

    #[test]
    fn explode_circle_byblock_color_inherits() {
        let mut circle = Circle::from_center_radius(Vector3::ZERO, 1.0);
        circle.common.color = Color::ByBlock;
        let block_entities = vec![EntityType::Circle(circle)];

        let mut insert = Insert::new("B", Vector3::ZERO);
        insert.common.color = Color::from_index(5); // Blue
        let result = insert.explode(&block_entities);

        if let EntityType::Circle(e) = &result[0] {
            assert_eq!(e.common.color, Color::from_index(5));
        } else {
            panic!("expected Circle");
        }
    }

    #[test]
    fn explode_preserves_entity_layer() {
        let mut line = Line::from_points(Vector3::ZERO, Vector3::new(1.0, 0.0, 0.0));
        line.common.layer = "MyLayer".to_string();
        let block_entities = vec![EntityType::Line(line)];

        let insert = Insert::new("B", Vector3::ZERO);
        let result = insert.explode(&block_entities);

        assert_eq!(result[0].common().layer, "MyLayer");
    }

    #[test]
    fn explode_arc_preserves_layer() {
        let mut arc = Arc::from_center_radius_angles(Vector3::ZERO, 1.0, 0.0, PI);
        arc.common.layer = "ArcLayer".to_string();
        let block_entities = vec![EntityType::Arc(arc)];

        let insert = Insert::new("B", Vector3::ZERO);
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            assert_eq!(a.common.layer, "ArcLayer");
        } else {
            panic!("expected Arc");
        }
    }

    // ── Mirrored INSERT arc handedness ──────────────────────────
    //
    // The visual sweep direction of an arc inside a mirrored block must match
    // the mirror of the original sweep. acadrust encodes this by emitting a
    // flipped normal so that the CCW (around-normal) parameterization traces
    // the mirrored geometry.

    /// Reconstruct an arc's three sample points (start, midpoint, end) in WCS,
    /// using the renderer's OCS-axis convention. `arc.center` is interpreted as
    /// OCS coordinates (per DXF arbitrary-axis algorithm).
    fn arc_sample_points(arc: &Arc) -> (Vector3, Vector3, Vector3) {
        let basis = Matrix3::arbitrary_axis(arc.normal);
        let center_wcs = basis * arc.center;
        let ccw_end = if arc.end_angle >= arc.start_angle {
            arc.end_angle
        } else {
            arc.end_angle + TAU
        };
        let mid = arc.start_angle + (ccw_end - arc.start_angle) * 0.5;
        let pt = |a: f64| {
            center_wcs + basis * Vector3::new(arc.radius * a.cos(), arc.radius * a.sin(), 0.0)
        };
        (pt(arc.start_angle), pt(mid), pt(arc.end_angle))
    }

    #[test]
    fn explode_arc_mirror_x_preserves_sweep_direction() {
        // Original arc traces Q1 from (r,0) through (~0.707r, ~0.707r) to (0,r).
        let arc = Arc::from_center_radius_angles(Vector3::ZERO, 1.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        // Mirror-X (x_scale = -1) should produce a CCW arc through Q2.
        let insert = Insert::new("B", Vector3::ZERO).with_scale(-1.0, 1.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            let (start, mid, end) = arc_sample_points(a);
            // Endpoints land at the mirrored positions.
            assert!(approx_vec(start, Vector3::new(-1.0, 0.0, 0.0)));
            assert!(approx_vec(end, Vector3::new(0.0, 1.0, 0.0)));
            // Crucially, the midpoint is in Q2 (mirror of the original Q1 midpoint),
            // not Q4 (which is what you would see if the sweep went the wrong way).
            let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
            assert!(approx_vec(mid, Vector3::new(-inv_sqrt2, inv_sqrt2, 0.0)));
        } else {
            panic!("expected Arc");
        }
    }

    #[test]
    fn explode_arc_mirror_y_preserves_sweep_direction() {
        let arc = Arc::from_center_radius_angles(Vector3::ZERO, 1.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        // Mirror-Y (y_scale = -1) → mirrored arc should trace Q4.
        let insert = Insert::new("B", Vector3::ZERO).with_scale(1.0, -1.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            let (start, mid, end) = arc_sample_points(a);
            assert!(approx_vec(start, Vector3::new(1.0, 0.0, 0.0)));
            assert!(approx_vec(end, Vector3::new(0.0, -1.0, 0.0)));
            let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
            assert!(approx_vec(mid, Vector3::new(inv_sqrt2, -inv_sqrt2, 0.0)));
        } else {
            panic!("expected Arc");
        }
    }

    #[test]
    fn explode_arc_double_mirror_is_rotation() {
        // x_scale = -1, y_scale = -1 has det = +1 (a 180° rotation), so the
        // normal must NOT be flipped and the arc should land in Q3.
        let arc = Arc::from_center_radius_angles(Vector3::ZERO, 1.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        let insert = Insert::new("B", Vector3::ZERO).with_scale(-1.0, -1.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            // Normal stays (0,0,1).
            assert!(approx_vec(a.normal, Vector3::new(0.0, 0.0, 1.0)));
            let (start, mid, end) = arc_sample_points(a);
            assert!(approx_vec(start, Vector3::new(-1.0, 0.0, 0.0)));
            assert!(approx_vec(end, Vector3::new(0.0, -1.0, 0.0)));
            let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
            assert!(approx_vec(mid, Vector3::new(-inv_sqrt2, -inv_sqrt2, 0.0)));
        } else {
            panic!("expected Arc");
        }
    }

    #[test]
    fn explode_arc_mirror_x_offset_center_position_preserved() {
        // Regression: when the normal flips, `arc.center` (stored in OCS) must
        // be projected into the new OCS so the renderer reconstructs the WCS
        // position correctly. Earlier the center was stored as WCS, which made
        // the renderer apply the new OCS basis a second time and flip the X
        // back — placing the arc at the mirror of where it should be.
        let arc = Arc::from_center_radius_angles(Vector3::new(5.0, 3.0, 0.0), 1.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        let insert = Insert::new("B", Vector3::ZERO).with_scale(-1.0, 1.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            // Original arc centered at (5,3,0) sweeps Q1-of-center: start (6,3) → end (5,4).
            // Mirror-X: centered at (-5,3,0), start (-6,3) → end (-5,4), midpoint upper-left.
            assert!(approx_vec(a.normal, Vector3::new(0.0, 0.0, -1.0)));
            let (start, mid, end) = arc_sample_points(a);
            assert!(approx_vec(start, Vector3::new(-6.0, 3.0, 0.0)));
            assert!(approx_vec(end, Vector3::new(-5.0, 4.0, 0.0)));
            let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
            assert!(approx_vec(
                mid,
                Vector3::new(-5.0 - inv_sqrt2, 3.0 + inv_sqrt2, 0.0)
            ));
        } else {
            panic!("expected Arc");
        }
    }

    #[test]
    fn explode_arc_mirror_x_with_translation_position_preserved() {
        // Same regression but with both mirror and INSERT translation —
        // catches any leftover confusion between WCS/OCS center.
        let arc = Arc::from_center_radius_angles(Vector3::new(2.0, 0.0, 0.0), 1.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        let insert = Insert::new("B", Vector3::new(10.0, 20.0, 0.0)).with_scale(-1.0, 1.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            let (start, mid, end) = arc_sample_points(a);
            // The block arc at (2,0,0) gets mirrored to (-2,0,0) then translated to (8,20,0).
            // Sweep: start (3,0)→mirror→(−3,0)→translate→(7,20).
            //        end   (2,1)→mirror→(−2,1)→translate→(8,21).
            assert!(approx_vec(start, Vector3::new(7.0, 20.0, 0.0)));
            assert!(approx_vec(end, Vector3::new(8.0, 21.0, 0.0)));
            let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
            assert!(approx_vec(
                mid,
                Vector3::new(8.0 - inv_sqrt2, 20.0 + inv_sqrt2, 0.0)
            ));
        } else {
            panic!("expected Arc");
        }
    }

    #[test]
    fn explode_arc_mirror_flips_normal() {
        let arc = Arc::from_center_radius_angles(Vector3::ZERO, 1.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        let insert = Insert::new("B", Vector3::ZERO).with_scale(-1.0, 1.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Arc(a) = &result[0] {
            // A single-axis mirror should flip the arc normal so the renderer's
            // CCW sweep matches the mirrored geometry.
            assert!(approx_vec(a.normal, Vector3::new(0.0, 0.0, -1.0)));
        } else {
            panic!("expected Arc");
        }
    }

    // ── Mirrored INSERT ellipse handedness ──────────────────────

    /// Reconstruct an ellipse's three sample points at t = start, mid, end in WCS.
    /// ELLIPSE is a WCS entity: `center` and `major_axis` are world coordinates.
    fn ellipse_sample_points(e: &Ellipse) -> (Vector3, Vector3, Vector3) {
        let center_wcs = e.center;
        let major_wcs = e.major_axis;
        let major_len = major_wcs.length();
        let u = major_wcs * (1.0 / major_len.max(1e-12));
        let v = e.normal.cross(&u);
        let minor_len = major_len * e.minor_axis_ratio;
        let mut t1 = e.end_parameter;
        if t1 <= e.start_parameter {
            t1 += TAU;
        }
        let pt = |t: f64| center_wcs + u * (major_len * t.cos()) + v * (minor_len * t.sin());
        let mid = e.start_parameter + (t1 - e.start_parameter) * 0.5;
        (pt(e.start_parameter), pt(mid), pt(t1))
    }

    #[test]
    fn explode_arc_mirror_x_nonuniform_to_ellipse() {
        // Non-uniform XY scale with mirror: arc → ellipse, sweep preserved.
        let arc = Arc::from_center_radius_angles(Vector3::ZERO, 1.0, 0.0, FRAC_PI_2);
        let block_entities = vec![EntityType::Arc(arc)];

        // Mirror-X plus stretch X by 2: total X factor = -2, Y factor = 1.
        let insert = Insert::new("B", Vector3::ZERO).with_scale(-2.0, 1.0, 1.0);
        let result = insert.explode(&block_entities);

        if let EntityType::Ellipse(e) = &result[0] {
            let (start, mid, end) = ellipse_sample_points(e);
            // Apply the transform manually to the original arc samples to derive expectations:
            //  start (1,0) → (-2,0)
            //  mid   (~0.707, ~0.707) → (~-1.414, ~0.707)
            //  end   (0,1) → (0,1)
            let inv_sqrt2 = std::f64::consts::FRAC_1_SQRT_2;
            assert!(approx_vec(start, Vector3::new(-2.0, 0.0, 0.0)));
            assert!(approx_vec(
                mid,
                Vector3::new(-2.0 * inv_sqrt2, inv_sqrt2, 0.0)
            ));
            assert!(approx_vec(end, Vector3::new(0.0, 1.0, 0.0)));
        } else {
            panic!("expected Ellipse for non-uniform mirrored scale");
        }
    }
}
