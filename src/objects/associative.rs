//! Semantic model for associative-network objects.
//!
//! ACAD stores most associative objects as short inheritance chains.  The
//! shared structs below mirror those chains so DWG and DXF use one lossless
//! representation instead of class-specific byte blobs.

use crate::entities::{AcisData, Silhouette, Wire};
use crate::types::{DxfVersion, Handle, Vector2, Vector3};

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssociativeObject {
    pub handle: Handle,
    pub owner: Handle,
    pub reactors: Vec<Handle>,
    pub xdictionary_handle: Option<Handle>,
    pub dxf_name: String,
    pub cpp_class_name: String,
    pub data: AssociativeData,
    /// Known source version, retained as provenance without raw-record storage.
    /// Missing values in field-named Serde input default to `None`.
    #[cfg_attr(feature = "serde", serde(default))]
    pub source_version: Option<DxfVersion>,
}

impl AssociativeObject {
    pub fn new(dxf_name: impl Into<String>, cpp_class_name: impl Into<String>) -> Self {
        Self {
            dxf_name: dxf_name.into(),
            cpp_class_name: cpp_class_name.into(),
            ..Self::default()
        }
    }

    pub(crate) fn visit_handles_mut(&mut self, visit: &mut impl FnMut(&mut Handle)) {
        visit(&mut self.owner);
        for handle in &mut self.reactors {
            visit(handle);
        }
        if let Some(handle) = self.xdictionary_handle.as_mut() {
            visit(handle);
        }
        self.data.visit_handles_mut(visit);
    }

    /// Whether any owner/reactor/payload reference points at `target`.
    ///
    /// This read-side query deliberately reuses the exhaustive handle visitor,
    /// so new associative payload variants cannot silently disappear from
    /// document relationship lookups.
    pub fn references_handle(&self, target: Handle) -> bool {
        self.owner == target
            || self.reactors.contains(&target)
            || self.xdictionary_handle == Some(target)
            || self.data.references_handle(target)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssociativeData {
    #[default]
    Unknown,
    Dependency(AssocDependency),
    ValueDependency(Box<AssocValueDependency>),
    GeomDependency(Box<AssocGeomDependency>),
    SurfaceActionBody(Box<AssocSurfaceActionBody>),
    Action(AssocAction),
    Network(Box<AssocNetwork>),
    AnnotationActionBody(Box<AssocAnnotationActionBody>),
    PersSubentManager(AssocPersSubentManager),
    EdgeActionParam(AssocEdgeActionParam),
    ConstraintGroup(Box<Assoc2dConstraintGroup>),
    Variable(Box<AssocVariable>),
    ActionParam(AssocActionParam),
    CompoundActionParam(AssocCompoundActionParam),
    OsnapPointRefActionParam(AssocOsnapPointRefActionParam),
    PointRefActionParam(AssocCompoundActionParam),
    ObjectActionParam(AssocSingleDependencyActionParam),
    PathActionParam(AssocPathActionParam),
    TrimmingPathActionParam(AssocTrimmingPathActionParam),
    DimDependencyBody(AssocDimDependencyBody),
    FaceActionParam(AssocFaceActionParam),
    VertexActionParam(AssocVertexActionParam),
    AsmBodyActionParam(Box<AssocAsmBodyActionParam>),
    TrimmingBodyActionParam(Box<AssocTrimmingBodyActionParam>),
    ImpliedSurfaceActionBody(AssocImpliedSurfaceActionBody),
    ArrayParameters(AssocArrayParameters),
    ArrayActionBody(Box<AssocArrayActionBody>),
    ArrayModifyActionBody(Box<AssocArrayModifyActionBody>),
    DimensionAssociation(AssocDimensionAssociation),
    PersSubentManagerStatic(PersSubentManager),
    ViewRepActionBody(AssocViewRepActionBody),
    ViewObjectActionParam(AssocViewObjectActionParam),
    ViewRepHatchManager(Box<AssocViewRepHatchManager>),
    ViewRepHatchActionParam(AssocViewRepHatchActionParam),
    ViewLabelActionParam(AssocViewLabelActionParam),
    SmartCenterActionBody(AssocSmartCenterActionBody),
}

impl AssociativeData {
    fn references_handle(&self, target: Handle) -> bool {
        match self {
            Self::Unknown
            | Self::ActionParam(_)
            | Self::DimDependencyBody(_)
            | Self::PersSubentManager(_)
            | Self::PersSubentManagerStatic(_) => false,
            Self::Dependency(value) => dependency_references(value, target),
            Self::ValueDependency(value) => {
                dependency_references(&value.dependency, target)
                    || eval_references(&value.value, target)
            }
            Self::GeomDependency(value) => dependency_references(&value.dependency, target),
            Self::SurfaceActionBody(value) => {
                parameter_body_references(&value.parameter_body, target)
                    || value.surface_body.dependency == target
            }
            Self::Action(value) => action_references(value, target),
            Self::Network(value) => {
                action_references(&value.action, target)
                    || value
                        .actions
                        .iter()
                        .any(|dependency| dependency.dependency == target)
                    || value.owned_actions.contains(&target)
            }
            Self::AnnotationActionBody(value) => {
                parameter_body_references(&value.annotation.parameter_body, target)
                    || value.annotation.dependency == target
                    || value.entity == target
                    || value
                        .actions
                        .iter()
                        .any(|dependency| dependency.dependency == target)
                    || value.read_node == target
                    || value.dimension_node == target
                    || value.dependency == target
            }
            Self::EdgeActionParam(value) => {
                single_dependency_references(&value.single_dependency, target)
                    || value.parameter == target
            }
            Self::ConstraintGroup(value) => {
                action_references(&value.action, target)
                    || value.dependency == target
                    || value.actions.contains(&target)
                    || value.nodes.iter().any(|node| match &node.data {
                        AssocConstraintNodeData::Angle {
                            value_dependency,
                            dimension_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Distance {
                            value_dependency,
                            dimension_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::RadiusDiameter {
                            value_dependency,
                            dimension_dependency,
                            ..
                        } => *value_dependency == target || *dimension_dependency == target,
                        AssocConstraintNodeData::ImplicitPoint {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Point {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Line {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::BoundedLine {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Circle {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Arc {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Ellipse {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::BoundedEllipse {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::RigidSet {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Spline {
                            geometry_dependency,
                            ..
                        } => *geometry_dependency == target,
                        _ => false,
                    })
            }
            Self::Variable(value) => {
                action_references(&value.action, target)
                    || eval_references(&value.value, target)
                    || value
                        .dependencies
                        .iter()
                        .any(|item| item.dependency == target)
            }
            Self::CompoundActionParam(value)
            | Self::PointRefActionParam(value)
            | Self::PathActionParam(AssocPathActionParam {
                compound: value, ..
            })
            | Self::TrimmingPathActionParam(AssocTrimmingPathActionParam {
                path: AssocPathActionParam {
                    compound: value, ..
                },
                ..
            }) => compound_references(value, target),
            Self::OsnapPointRefActionParam(value) => compound_references(&value.compound, target),
            Self::ObjectActionParam(value)
            | Self::FaceActionParam(AssocFaceActionParam {
                single_dependency: value,
                ..
            })
            | Self::VertexActionParam(AssocVertexActionParam {
                single_dependency: value,
                ..
            }) => single_dependency_references(value, target),
            Self::AsmBodyActionParam(value) => {
                single_dependency_references(&value.single_dependency, target)
                    || value.history == target
            }
            Self::TrimmingBodyActionParam(value) => {
                single_dependency_references(&value.body.single_dependency, target)
            }
            Self::ImpliedSurfaceActionBody(_) => false,
            Self::ArrayParameters(value) => array_items_reference(&value.items, target),
            Self::ArrayActionBody(value) => {
                parameter_body_references(&value.parameter_body, target)
                    || array_items_reference(&value.items, target)
            }
            Self::ArrayModifyActionBody(value) => {
                parameter_body_references(&value.body.parameter_body, target)
                    || array_items_reference(&value.body.items, target)
            }
            Self::DimensionAssociation(value) => {
                value.dimension == target
                    || value.references.iter().flatten().any(|reference| {
                        reference.xrefs.contains(&target)
                            || reference.intersection_objects.contains(&target)
                    })
            }
            Self::ViewRepActionBody(value) => value.view_rep == target,
            Self::ViewObjectActionParam(value) => {
                single_dependency_references(&value.single_dependency, target)
            }
            Self::ViewRepHatchManager(value) => {
                compound_references(&value.compound, target)
                    || value.items.iter().any(|item| item.parameter == target)
            }
            Self::ViewRepHatchActionParam(value) => {
                single_dependency_references(&value.single_dependency, target)
            }
            Self::ViewLabelActionParam(value) => {
                single_dependency_references(&value.single_dependency, target)
            }
            Self::SmartCenterActionBody(value) => {
                parameter_body_references(&value.parameter_body, target)
            }
        }
    }

    pub(crate) fn visit_handles_mut(&mut self, visit: &mut impl FnMut(&mut Handle)) {
        match self {
            Self::Unknown
            | Self::ActionParam(_)
            | Self::DimDependencyBody(_)
            | Self::PersSubentManager(_)
            | Self::PersSubentManagerStatic(_) => {}
            Self::Dependency(value) => visit_dependency(value, visit),
            Self::ValueDependency(value) => {
                visit_dependency(&mut value.dependency, visit);
                visit_eval(&mut value.value, visit);
            }
            Self::GeomDependency(value) => {
                visit_dependency(&mut value.dependency, visit);
            }
            Self::SurfaceActionBody(value) => {
                visit_parameter_body(&mut value.parameter_body, visit);
                visit(&mut value.surface_body.dependency);
            }
            Self::Action(value) => visit_action(value, visit),
            Self::Network(value) => {
                visit_action(&mut value.action, visit);
                for dependency in &mut value.actions {
                    visit(&mut dependency.dependency);
                }
                for handle in &mut value.owned_actions {
                    visit(handle);
                }
            }
            Self::AnnotationActionBody(value) => {
                visit_parameter_body(&mut value.annotation.parameter_body, visit);
                visit(&mut value.annotation.dependency);
                visit(&mut value.entity);
                for dependency in &mut value.actions {
                    visit(&mut dependency.dependency);
                }
                visit(&mut value.read_node);
                visit(&mut value.dimension_node);
                visit(&mut value.dependency);
            }
            Self::EdgeActionParam(value) => {
                visit_single_dependency(&mut value.single_dependency, visit);
                visit(&mut value.parameter);
            }
            Self::ConstraintGroup(value) => {
                visit_action(&mut value.action, visit);
                visit(&mut value.dependency);
                for handle in &mut value.actions {
                    visit(handle);
                }
                for node in &mut value.nodes {
                    match &mut node.data {
                        AssocConstraintNodeData::Angle {
                            value_dependency,
                            dimension_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Distance {
                            value_dependency,
                            dimension_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::RadiusDiameter {
                            value_dependency,
                            dimension_dependency,
                            ..
                        } => {
                            visit(value_dependency);
                            visit(dimension_dependency);
                        }
                        AssocConstraintNodeData::ImplicitPoint {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Point {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Line {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::BoundedLine {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Circle {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Arc {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Ellipse {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::BoundedEllipse {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::RigidSet {
                            geometry_dependency,
                            ..
                        }
                        | AssocConstraintNodeData::Spline {
                            geometry_dependency,
                            ..
                        } => visit(geometry_dependency),
                        _ => {}
                    }
                }
            }
            Self::Variable(value) => {
                visit_action(&mut value.action, visit);
                visit_eval(&mut value.value, visit);
                for item in &mut value.dependencies {
                    visit(&mut item.dependency);
                }
            }
            Self::CompoundActionParam(value)
            | Self::PointRefActionParam(value)
            | Self::PathActionParam(AssocPathActionParam {
                compound: value, ..
            })
            | Self::TrimmingPathActionParam(AssocTrimmingPathActionParam {
                path: AssocPathActionParam {
                    compound: value, ..
                },
                ..
            }) => visit_compound(value, visit),
            Self::OsnapPointRefActionParam(value) => {
                visit_compound(&mut value.compound, visit);
            }
            Self::ObjectActionParam(value)
            | Self::FaceActionParam(AssocFaceActionParam {
                single_dependency: value,
                ..
            })
            | Self::VertexActionParam(AssocVertexActionParam {
                single_dependency: value,
                ..
            })
            => visit_single_dependency(value, visit),
            Self::AsmBodyActionParam(param) => {
                visit_single_dependency(&mut param.single_dependency, visit)
            }
            Self::TrimmingBodyActionParam(param) => {
                visit_single_dependency(&mut param.body.single_dependency, visit)
            }
            Self::ImpliedSurfaceActionBody(_) => {}
            Self::ArrayParameters(value) => {
                visit_array_items(&mut value.items, visit);
            }
            Self::ArrayActionBody(value) => {
                visit_parameter_body(&mut value.parameter_body, visit);
                visit_array_items(&mut value.items, visit);
            }
            Self::ArrayModifyActionBody(value) => {
                visit_parameter_body(&mut value.body.parameter_body, visit);
                visit_array_items(&mut value.body.items, visit);
            }
            Self::DimensionAssociation(value) => {
                visit(&mut value.dimension);
                for reference in value.references.iter_mut().flatten() {
                    for handle in &mut reference.xrefs {
                        visit(handle);
                    }
                    for handle in &mut reference.intersection_objects {
                        visit(handle);
                    }
                }
            }
            Self::ViewRepActionBody(value) => visit(&mut value.view_rep),
            Self::ViewObjectActionParam(value) => {
                visit_single_dependency(&mut value.single_dependency, visit);
            }
            Self::ViewRepHatchManager(value) => {
                visit_compound(&mut value.compound, visit);
                for item in &mut value.items {
                    visit(&mut item.parameter);
                }
            }
            Self::ViewRepHatchActionParam(value) => {
                visit_single_dependency(&mut value.single_dependency, visit);
            }
            Self::ViewLabelActionParam(value) => {
                visit_single_dependency(&mut value.single_dependency, visit);
            }
            Self::SmartCenterActionBody(value) => {
                visit_parameter_body(&mut value.parameter_body, visit);
            }
        }
        if let Self::AsmBodyActionParam(value) = self {
            visit(&mut value.history);
        }
    }
}

fn eval_references(value: &AssocEvalVariant, target: Handle) -> bool {
    matches!(value.value, AssocEvalValue::Handle(handle) if handle == target)
}

fn array_items_reference(items: &[AssocArrayItem], target: Handle) -> bool {
    items
        .iter()
        .any(|item| item.first_handle == Some(target) || item.second_handle == Some(target))
}

fn visit_array_items(items: &mut [AssocArrayItem], visit: &mut impl FnMut(&mut Handle)) {
    for item in items {
        for handle in item
            .first_handle
            .iter_mut()
            .chain(item.second_handle.iter_mut())
        {
            visit(handle);
        }
    }
}

fn value_param_references(value: &AssocValueParam, target: Handle) -> bool {
    value.controlled_object_dependency == target
        || value
            .variables
            .iter()
            .any(|variable| variable.handle == target || eval_references(&variable.value, target))
}

fn dependency_references(value: &AssocDependency, target: Handle) -> bool {
    value.dependent_on == target
        || value.read_dependency == target
        || value.node == target
        || value.dependency_body == target
}

fn action_references(value: &AssocAction, target: Handle) -> bool {
    value.owning_network == target
        || value.action_body == target
        || value
            .dependencies
            .iter()
            .any(|dependency| dependency.dependency == target)
        || value.owned_parameters.contains(&target)
        || value
            .values
            .iter()
            .any(|parameter| value_param_references(parameter, target))
}

fn parameter_body_references(value: &AssocParamBasedActionBody, target: Handle) -> bool {
    value.dependencies.contains(&target)
        || value.dependency == target
        || value
            .values
            .iter()
            .any(|parameter| value_param_references(parameter, target))
}

fn single_dependency_references(value: &AssocSingleDependencyActionParam, target: Handle) -> bool {
    value.dependency == target
}

fn compound_references(value: &AssocCompoundActionParam, target: Handle) -> bool {
    value.parameters.contains(&target)
        || value.child_parameter.as_ref().is_some_and(|child| {
            child.parameter == target
                || child.secondary_parameter == target
                || child.tertiary_parameter == target
        })
}

fn visit_eval(value: &mut AssocEvalVariant, visit: &mut impl FnMut(&mut Handle)) {
    if let AssocEvalValue::Handle(handle) = &mut value.value {
        visit(handle);
    }
}

fn visit_value_param(value: &mut AssocValueParam, visit: &mut impl FnMut(&mut Handle)) {
    for variable in &mut value.variables {
        visit_eval(&mut variable.value, visit);
        visit(&mut variable.handle);
    }
    visit(&mut value.controlled_object_dependency);
}

fn visit_dependency(value: &mut AssocDependency, visit: &mut impl FnMut(&mut Handle)) {
    visit(&mut value.dependent_on);
    visit(&mut value.read_dependency);
    visit(&mut value.node);
    visit(&mut value.dependency_body);
}

fn visit_action(value: &mut AssocAction, visit: &mut impl FnMut(&mut Handle)) {
    visit(&mut value.owning_network);
    visit(&mut value.action_body);
    for dependency in &mut value.dependencies {
        visit(&mut dependency.dependency);
    }
    for handle in &mut value.owned_parameters {
        visit(handle);
    }
    for parameter in &mut value.values {
        visit_value_param(parameter, visit);
    }
}

fn visit_parameter_body(
    value: &mut AssocParamBasedActionBody,
    visit: &mut impl FnMut(&mut Handle),
) {
    for handle in &mut value.dependencies {
        visit(handle);
    }
    for parameter in &mut value.values {
        visit_value_param(parameter, visit);
    }
    visit(&mut value.dependency);
}

fn visit_single_dependency(
    value: &mut AssocSingleDependencyActionParam,
    visit: &mut impl FnMut(&mut Handle),
) {
    visit(&mut value.dependency);
}

fn visit_compound(value: &mut AssocCompoundActionParam, visit: &mut impl FnMut(&mut Handle)) {
    for handle in &mut value.parameters {
        visit(handle);
    }
    if let Some(child) = value.child_parameter.as_mut() {
        visit(&mut child.parameter);
        visit(&mut child.secondary_parameter);
        visit(&mut child.tertiary_parameter);
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocDependency {
    pub class_version: i16,
    pub status: i32,
    pub is_read_dependency: bool,
    pub is_write_dependency: bool,
    pub is_attached_to_object: bool,
    pub is_delegating_to_owning_action: bool,
    pub order: i32,
    pub dependent_on: Handle,
    pub name: Option<String>,
    pub read_dependency: Handle,
    pub node: Handle,
    pub dependency_body: Handle,
    pub dependency_body_id: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocValueDependency {
    pub dependency: AssocDependency,
    pub class_version: i32,
    pub name: String,
    pub value: AssocEvalVariant,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocPersistentSubentId {
    pub class_name: String,
    pub dependent_on_compound_object: bool,
    pub class_code: i32,
    pub values: Vec<i32>,
    pub leading_flag: bool,
}

/// Subentity id classes: R2013+ DWG class code, class name and the number of
/// class fields (a BS class version, then BL indexes; DXF writes each as a
/// 90). `None` marks the class whose record counts them itself: a class
/// version, a count, and that many ids.
const PERS_SUBENT_CLASSES: [(i32, &str, Option<usize>); 3] = [
    (1, "AcDbAssocSingleEdgePersSubentId", Some(0)),
    (3, "AcDbAssocEdgePersSubentId", Some(3)),
    (5, ASM_BASED_SUBENT, None),
];

const ASM_BASED_SUBENT: &str = "AcDbAssocAsmBasedEntityPersSubentId";

/// The class of a face's id before R2013, with three fields; it has no class
/// code of its own here, as later files do not hold it.
const SIMPLE_SUBENT: &str = "AcDbAssocSimplePersSubentId";

/// The type field of a face's id of that class.
const FACE_SUBENT: i32 = -1001;

impl AssocPersistentSubentId {
    pub fn class_name_for_code(code: i32) -> Option<&'static str> {
        PERS_SUBENT_CLASSES
            .iter()
            .find(|(value, ..)| *value == code)
            .map(|(_, name, _)| *name)
    }

    pub fn code_for_class_name(name: &str) -> Option<i32> {
        PERS_SUBENT_CLASSES
            .iter()
            .find(|(_, value, _)| value.eq_ignore_ascii_case(name))
            .map(|(code, ..)| *code)
    }

    /// Number of fields the named class stores, if its layout is known.
    pub fn field_count_for_class_name(name: &str) -> Option<usize> {
        if name.eq_ignore_ascii_case(SIMPLE_SUBENT) {
            return Some(3);
        }
        PERS_SUBENT_CLASSES
            .iter()
            .find(|(_, value, _)| value.eq_ignore_ascii_case(name))
            .and_then(|(.., count)| *count)
    }

    /// The id as a file of the version holds it. A face of a surface or solid
    /// is an `AcDbAssocSimplePersSubentId` (class version, type -1001, id)
    /// before R2013 and an `AcDbAssocAsmBasedEntityPersSubentId` (class
    /// version, count, ids) from then on. An id of several faces has not been
    /// seen in an older file and stays as it is.
    pub(crate) fn for_version(&self, r2013_plus: bool) -> std::borrow::Cow<'_, Self> {
        let (class_name, middle) = match (self.resolved_class_name(), &self.values[..]) {
            (SIMPLE_SUBENT, [_, FACE_SUBENT, _]) if r2013_plus => (ASM_BASED_SUBENT, 1),
            (ASM_BASED_SUBENT, [_, 1, _]) if !r2013_plus => (SIMPLE_SUBENT, FACE_SUBENT),
            _ => return std::borrow::Cow::Borrowed(self),
        };
        std::borrow::Cow::Owned(Self {
            class_name: class_name.to_string(),
            class_code: Self::code_for_class_name(class_name).unwrap_or_default(),
            values: vec![self.values[0], middle, self.values[2]],
            ..self.clone()
        })
    }

    /// The class name, falling back to the name registered for the code.
    pub fn resolved_class_name(&self) -> &str {
        if self.class_name.is_empty() {
            Self::class_name_for_code(self.class_code).unwrap_or_default()
        } else {
            &self.class_name
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocGeomDependency {
    pub dependency: AssocDependency,
    pub class_version: i16,
    pub enabled: bool,
    pub persistent_subent: AssocPersistentSubentId,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssocEvalValue {
    #[default]
    None,
    Real(f64),
    Long(i32),
    Short(i16),
    Byte(u8),
    Text(String),
    Handle(Handle),
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocEvalVariant {
    /// DXF/resbuf type code describing `value`.
    pub code: i16,
    pub value: AssocEvalValue,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocValueParamVariable {
    pub value: AssocEvalVariant,
    pub handle: Handle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocValueParam {
    pub class_version: i32,
    pub name: String,
    pub unit_type: i32,
    pub variables: Vec<AssocValueParamVariable>,
    pub controlled_object_dependency: Handle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocActionDependency {
    pub is_owned: bool,
    pub dependency: Handle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocAction {
    pub class_version: i16,
    pub geometry_status: i32,
    pub owning_network: Handle,
    pub action_body: Handle,
    pub action_index: i32,
    pub max_dependency_index: i32,
    pub dependencies: Vec<AssocActionDependency>,
    pub owned_parameters: Vec<Handle>,
    pub values: Vec<AssocValueParam>,
}

/// Before R2013 an action is class version 1 and its body, version 1 as well,
/// holds the action's parameters and values and owns the parameters. From
/// R2013 on both are version 2, and the action holds and owns them. AutoCAD
/// refuses a drawing with the later form in an older file, so an action read
/// from one version is written in the form of the other.
impl AssocAction {
    pub(crate) fn for_version(
        &self,
        document: &crate::CadDocument,
        r2013: bool,
    ) -> std::borrow::Cow<'_, Self> {
        if !r2013 && self.class_version > 1 {
            return std::borrow::Cow::Owned(Self {
                class_version: 1,
                owned_parameters: Vec::new(),
                values: Vec::new(),
                ..self.clone()
            });
        }
        match parameter_body_of(document, self.action_body) {
            Some(body)
                if r2013
                    && self.class_version < 2
                    && !(body.values.is_empty() && body.dependencies.is_empty()) =>
            {
                std::borrow::Cow::Owned(Self {
                    class_version: 2,
                    owned_parameters: body.dependencies.clone(),
                    values: body.values.clone(),
                    ..self.clone()
                })
            }
            _ => std::borrow::Cow::Borrowed(self),
        }
    }
}

impl AssocActionBody {
    /// The body of the action `owner`, see [`AssocAction::for_version`]; one
    /// without an action stays as it is.
    pub(crate) fn for_version(
        &self,
        document: &crate::CadDocument,
        owner: Handle,
        r2013: bool,
    ) -> Self {
        let version = match action_of(document, owner) {
            Some(action) if !r2013 && action.class_version > 1 => self.version.min(1),
            Some(action) if r2013 && action.class_version < 2 => self.version.max(2),
            _ => self.version,
        };
        Self { version }
    }
}

impl AssocParamBasedActionBody {
    /// The parameters and values of the action `owner`, where the version
    /// has them in the body, see [`AssocAction::for_version`].
    pub(crate) fn for_version(
        &self,
        document: &crate::CadDocument,
        owner: Handle,
        r2013: bool,
    ) -> std::borrow::Cow<'_, Self> {
        match action_of(document, owner) {
            Some(action) if !r2013 && action.class_version > 1 => std::borrow::Cow::Owned(Self {
                dependencies: action.owned_parameters.clone(),
                values: action.values.clone(),
                ..self.clone()
            }),
            _ => std::borrow::Cow::Borrowed(self),
        }
    }
}

fn action_of(document: &crate::CadDocument, handle: Handle) -> Option<&AssocAction> {
    match document.objects.get(&handle)? {
        crate::objects::ObjectType::Associative(AssociativeObject {
            data: AssociativeData::Action(action),
            ..
        }) => Some(action),
        _ => None,
    }
}

/// The parameter section of the action body `handle`, if it is of a kind that
/// has one.
fn parameter_body_of(
    document: &crate::CadDocument,
    handle: Handle,
) -> Option<&AssocParamBasedActionBody> {
    let crate::objects::ObjectType::Associative(object) = document.objects.get(&handle)? else {
        return None;
    };
    match &object.data {
        AssociativeData::ArrayActionBody(value) => Some(&value.parameter_body),
        AssociativeData::ArrayModifyActionBody(value) => Some(&value.body.parameter_body),
        AssociativeData::SurfaceActionBody(value) => Some(&value.parameter_body),
        AssociativeData::SmartCenterActionBody(value) => Some(&value.parameter_body),
        AssociativeData::AnnotationActionBody(value) => Some(&value.annotation.parameter_body),
        _ => None,
    }
}

/// Refuses a save before R2013 that would drop the parameters or values of an
/// action: that version holds them in the action's body, see
/// [`AssocAction::for_version`], and here there is none that takes them.
pub(crate) fn validate_action_lists(
    document: &crate::CadDocument,
    version: DxfVersion,
) -> crate::Result<()> {
    if version >= DxfVersion::AC1027 {
        return Ok(());
    }
    for (handle, object) in crate::document::in_key_order(&document.objects) {
        let crate::objects::ObjectType::Associative(object) = object else {
            continue;
        };
        let (action, in_body) = match &object.data {
            AssociativeData::Action(action) => (action, true),
            AssociativeData::Network(value) => (&value.action, false),
            AssociativeData::ConstraintGroup(value) => (&value.action, false),
            AssociativeData::Variable(value) => (&value.action, false),
            _ => continue,
        };
        if action.class_version < 2
            || (action.owned_parameters.is_empty() && action.values.is_empty())
            || (in_body && takes_lists(document, action.action_body, *handle))
        {
            continue;
        }
        return Err(crate::error::DxfError::NotImplemented(format!(
            "{} {handle} has {} parameters and {} values, which a file before R2013 holds only in \
             the body of an action, and it has no such body; save as R2013 or later to keep them",
            object.dxf_name,
            action.owned_parameters.len(),
            action.values.len(),
        )));
    }
    Ok(())
}

/// Whether the body is written with the lists of `action` before R2013.
fn takes_lists(document: &crate::CadDocument, body: Handle, action: Handle) -> bool {
    let Some(crate::objects::ObjectType::Associative(object)) = document.objects.get(&body) else {
        return false;
    };
    object.owner == action
        && parameter_body_of(document, body).is_some()
        && !matches!(&object.data, AssociativeData::AnnotationActionBody(value)
            if value.kind == AssocAnnotationKind::RestoreEntityState)
}

impl AssociativeObject {
    /// The object as a file of the version holds it, see
    /// [`AssocAction::for_version`].
    pub(crate) fn for_version(
        &self,
        document: &crate::CadDocument,
        r2013: bool,
    ) -> std::borrow::Cow<'_, Self> {
        let owner = self.owner_for_version(document, r2013);
        let body = |body: &mut AssocActionBody| {
            *body = body.for_version(document, self.owner, r2013);
        };
        let parameters = |parameters: &mut AssocParamBasedActionBody| {
            *parameters = parameters
                .for_version(document, self.owner, r2013)
                .into_owned();
        };
        let mut data = match &self.data {
            data @ (AssociativeData::Action(_)
            | AssociativeData::Network(_)
            | AssociativeData::ConstraintGroup(_)
            | AssociativeData::Variable(_)
            | AssociativeData::ArrayActionBody(_)
            | AssociativeData::ArrayModifyActionBody(_)
            | AssociativeData::SurfaceActionBody(_)
            | AssociativeData::SmartCenterActionBody(_)
            | AssociativeData::AnnotationActionBody(_)
            | AssociativeData::ImpliedSurfaceActionBody(_)
            | AssociativeData::EdgeActionParam(_)) => data.clone(),
            _ if owner == self.owner => return std::borrow::Cow::Borrowed(self),
            data => data.clone(),
        };
        match &mut data {
            AssociativeData::Action(value) => {
                *value = value.for_version(document, r2013).into_owned();
            }
            AssociativeData::Network(value) => {
                value.action = value.action.for_version(document, r2013).into_owned();
            }
            AssociativeData::ConstraintGroup(value) => {
                value.action = value.action.for_version(document, r2013).into_owned();
                // An R2010 file lists the nodes in any order; from R2013 on
                // AutoCAD hangs unless they go by id.
                if r2013 {
                    value.nodes.sort_by_key(|node| node.node_id);
                }
            }
            AssociativeData::Variable(value) => {
                value.action = value.action.for_version(document, r2013).into_owned();
            }
            AssociativeData::ArrayActionBody(value) => {
                body(&mut value.action_body);
                parameters(&mut value.parameter_body);
            }
            AssociativeData::ArrayModifyActionBody(value) => {
                body(&mut value.body.action_body);
                parameters(&mut value.body.parameter_body);
            }
            AssociativeData::SurfaceActionBody(value) => {
                body(&mut value.action_body);
                parameters(&mut value.parameter_body);
            }
            AssociativeData::SmartCenterActionBody(value) => {
                body(&mut value.action_body);
                parameters(&mut value.parameter_body);
            }
            AssociativeData::AnnotationActionBody(value) => {
                body(&mut value.action_body);
                body(&mut value.annotation.action_body);
                if !r2013 && value.kind != AssocAnnotationKind::RestoreEntityState {
                    let mut older = value.annotation.older_body().into_owned();
                    parameters(&mut older);
                    value.annotation.parameter_body = older;
                }
            }
            AssociativeData::ImpliedSurfaceActionBody(value) => body(&mut value.action_body),
            AssociativeData::EdgeActionParam(value) => {
                // Completed only when it moves with its action from an older
                // version: an arc without its fourth real is damaged else.
                if !r2013 || owner != self.owner {
                    value.curve = value.curve_for_version(r2013).into_owned();
                }
            }
            _ => {}
        }
        std::borrow::Cow::Owned(Self {
            owner,
            data,
            ..self.clone()
        })
    }

    /// The owner in a file of the version: an action's parameter is owned by
    /// the action's body before R2013 and by the action from then on.
    fn owner_for_version(&self, document: &crate::CadDocument, r2013: bool) -> Handle {
        if let Some(action) = action_of(document, self.owner) {
            let moved = !r2013
                && action.class_version > 1
                && !action.action_body.is_null()
                && action.owned_parameters.contains(&self.handle);
            return if moved { action.action_body } else { self.owner };
        }
        let owned = parameter_body_of(document, self.owner)
            .is_some_and(|body| r2013 && body.dependencies.contains(&self.handle));
        let above = match document.objects.get(&self.owner) {
            Some(crate::objects::ObjectType::Associative(body)) if owned => body.owner,
            _ => return self.owner,
        };
        match action_of(document, above) {
            Some(action) if action.class_version < 2 => above,
            _ => self.owner,
        }
    }
}

impl AssocEdgeActionParam {
    /// The curve as a file of the version holds it: an arc has a fourth real
    /// from R2013 on.
    pub(crate) fn curve_for_version(&self, r2013: bool) -> std::borrow::Cow<'_, [AssocCurveValue]> {
        let wanted = if r2013 { 7 } else { 6 };
        if self.action_type != 11 || self.curve.len() == wanted || self.curve.len() < 6 {
            return std::borrow::Cow::Borrowed(&self.curve);
        }
        let mut curve = self.curve[..6].to_vec();
        if r2013 {
            curve.push(AssocCurveValue::Real(0.0));
        }
        std::borrow::Cow::Owned(curve)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocNetwork {
    pub action: AssocAction,
    pub network_version: i16,
    pub network_action_index: i32,
    pub actions: Vec<AssocActionDependency>,
    pub owned_actions: Vec<Handle>,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocActionParam {
    pub is_r2013: i16,
    pub version: i32,
    pub name: String,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocActionBody {
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocParamBasedActionBody {
    pub version: i32,
    pub minor: i32,
    pub dependencies: Vec<Handle>,
    pub marker: i32,
    pub values: Vec<AssocValueParam>,
    pub empty_value_marker: i32,
    pub dependency: Handle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocSurfaceBody {
    pub version: i32,
    pub dependency: Handle,
    pub is_semi_associative: bool,
    pub marker: i32,
    pub is_semi_override: bool,
    pub grip_status: i16,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssocSurfaceActionKind {
    #[default]
    Plane,
    Extend,
    Extruded,
    Lofted,
    Network,
    Offset,
    Revolved,
    Trim,
    Blend,
    Patch,
    Fillet,
    Swept,
    EdgeChamfer,
    EdgeFillet,
}

impl AssocSurfaceActionKind {
    /// Whether the action body derives from the path-based one, which adds a
    /// path status. The offset and the fillet derive from the surface action
    /// body itself.
    pub fn is_path_based(self) -> bool {
        !matches!(self, Self::Offset | Self::Fillet)
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocSurfaceActionBody {
    pub kind: AssocSurfaceActionKind,
    pub action_body: AssocActionBody,
    pub parameter_body: AssocParamBasedActionBody,
    pub surface_body: AssocSurfaceBody,
    pub path_status: i32,
    pub class_version: i32,
    pub option: u8,
    pub flags: [bool; 5],
    pub status: i16,
    pub secondary_status: i16,
    pub distance: f64,
    pub first_point: Vector2,
    pub second_point: Vector2,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocAnnotationBase {
    pub action_body: AssocActionBody,
    pub parameter_body: AssocParamBasedActionBody,
    pub version: i16,
    pub dependency: Handle,
}

impl AssocAnnotationBase {
    /// The annotation's version and dependency in the layout from R2013
    /// (after the action body version): as read, or, for a body read in the
    /// older layout, the empty-value marker and dependency its parameter-based
    /// body holds in their place.
    pub(crate) fn later_fields(&self) -> (i16, Handle) {
        let older = &self.parameter_body;
        if self.version == 0
            && self.dependency.is_null()
            && *older != AssocParamBasedActionBody::default()
        {
            return (older.empty_value_marker as i16, older.dependency);
        }
        (self.version, self.dependency)
    }

    /// The parameter-based body in the layout before R2013: as read, or, for
    /// a body read in the later layout, one holding only its version and
    /// dependency.
    pub(crate) fn older_body(&self) -> std::borrow::Cow<'_, AssocParamBasedActionBody> {
        if self.parameter_body != AssocParamBasedActionBody::default() {
            return std::borrow::Cow::Borrowed(&self.parameter_body);
        }
        std::borrow::Cow::Owned(AssocParamBasedActionBody {
            empty_value_marker: i32::from(self.version),
            dependency: self.dependency,
            ..AssocParamBasedActionBody::default()
        })
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssocAnnotationKind {
    #[default]
    RestoreEntityState,
    MLeader,
    AlignedDimension,
    ThreePointAngularDimension,
    OrdinateDimension,
    RotatedDimension,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocAnnotationDependency {
    pub dependency_id: i32,
    pub dependency: Handle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocAnnotationActionBody {
    pub kind: AssocAnnotationKind,
    pub annotation: AssocAnnotationBase,
    pub action_body: AssocActionBody,
    pub class_version: i32,
    pub entity: Handle,
    pub actions: Vec<AssocAnnotationDependency>,
    pub read_node: Handle,
    pub dimension_node: Handle,
    pub dependency: Handle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocPersSubentManager {
    pub class_version: i32,
    pub markers: [i32; 3],
    /// The last id the steps have given.
    #[cfg_attr(feature = "serde", serde(default))]
    pub last_id: i32,
    #[cfg_attr(feature = "serde", serde(default))]
    pub steps: Vec<AssocPersSubentStep>,
    /// The integers after the steps.
    pub values: Vec<i32>,
    pub final_flag: bool,
}

/// A modelling step the persistent subentity manager keeps. Each list is
/// stored after its count.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocPersSubentStep {
    pub kind: i32,
    pub status: i32,
    pub ids: Vec<i32>,
    pub integers: Vec<i32>,
    /// A trim (kind 8) has two; the other kinds seen have none.
    pub reals: Vec<f64>,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocSingleDependencyActionParam {
    pub action_param: AssocActionParam,
    pub dependency_class_version: i32,
    pub dependency: Handle,
    pub class_version: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocSmartCenterActionBody {
    pub action_body: AssocActionBody,
    pub parameter_body: AssocParamBasedActionBody,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocViewRepActionBody {
    pub action_body: AssocActionBody,
    pub class_version: i16,
    pub view_rep: Handle,
    pub view_type: i32,
    pub rotation: f64,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssocViewObjectActionParamKind {
    #[default]
    ViewBorder,
    ViewRep,
    ViewSymbol,
    ViewStyle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocViewObjectActionParam {
    pub kind: AssocViewObjectActionParamKind,
    pub single_dependency: AssocSingleDependencyActionParam,
    pub class_version: i16,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocViewRepHatchManagerItem {
    pub first_id: i64,
    pub second_id: i64,
    pub status: i32,
    pub parameter: Handle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocViewRepHatchManager {
    pub compound: AssocCompoundActionParam,
    pub class_version: i16,
    pub items: Vec<AssocViewRepHatchManagerItem>,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocViewRepHatchActionParam {
    pub single_dependency: AssocSingleDependencyActionParam,
    pub class_version: i16,
    pub normal: Vector3,
    pub hatch_index: i32,
    pub flags: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocViewLabelActionParam {
    pub single_dependency: AssocSingleDependencyActionParam,
    pub class_version: i16,
    pub label_version: i16,
    pub offset: Vector2,
    pub flag: u8,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssocSubcurveKind {
    #[default]
    None,
    Arc,
    Ellipse,
    Line,
    LineSegment3d,
    Nurb3d,
    Curve3d,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocEdgeActionParam {
    pub single_dependency: AssocSingleDependencyActionParam,
    pub parameter: Handle,
    pub has_action: bool,
    pub action_type: i32,
    pub subcurve_kind: AssocSubcurveKind,
    pub curve: Vec<AssocCurveValue>,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssocCurveValue {
    Bool(bool),
    Int(i32),
    Real(f64),
    Point(Vector3),
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocConstraintNode {
    pub node_id: i32,
    pub status: u8,
    pub connections: Vec<i32>,
    pub class_name: String,
    pub registry_flag: bool,
    pub data: AssocConstraintNodeData,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub enum AssocConstraintNodeData {
    #[default]
    None,
    Geometrical {
        owner_id: i32,
        is_implied: bool,
        is_active: bool,
    },
    Composite {
        owner_id: i32,
        is_implied: bool,
        is_active: bool,
        owned_constraint_ids: Vec<i32>,
    },
    HelpParameter {
        value: f64,
        reserved: bool,
    },
    Angle {
        owner_id: i32,
        is_implied: bool,
        is_active: bool,
        value_dependency: Handle,
        dimension_dependency: Handle,
        sector_type: u8,
    },
    Parallel {
        owner_id: i32,
        is_implied: bool,
        is_active: bool,
        datum_line_index: Option<i32>,
    },
    Distance {
        owner_id: i32,
        is_implied: bool,
        is_active: bool,
        value_dependency: Handle,
        dimension_dependency: Handle,
        direction_type: u8,
        distance: Option<Vector3>,
    },
    RadiusDiameter {
        owner_id: i32,
        is_implied: bool,
        is_active: bool,
        value_dependency: Handle,
        dimension_dependency: Handle,
        mode: u8,
    },
    ImplicitPoint {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        point: Option<Vector3>,
        point_type: u8,
        point_index: i32,
        curve_id: i32,
    },
    Point {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        point: Option<Vector3>,
    },
    RigidSet {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        reserved: bool,
        transform: [f64; 16],
        geometry_ids: Vec<i32>,
    },
    Line {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        point: Vector3,
        direction: Vector3,
    },
    BoundedLine {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        point: Vector3,
        direction: Vector3,
        is_ray: bool,
        start_point: Vector3,
        end_point: Vector3,
    },
    Circle {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        center: Vector3,
        normal: Vector3,
        direction: Vector3,
        radius: f64,
        start_parameter: f64,
        end_parameter: f64,
        reserved: f64,
    },
    Arc {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        center: Vector3,
        normal: Vector3,
        direction: Vector3,
        radius: f64,
        start_parameter: f64,
        end_parameter: f64,
        reserved: f64,
        start_point: Vector3,
        end_point: Vector3,
    },
    Ellipse {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        center: Vector3,
        major_axis: Vector3,
        axis_ratio: f64,
    },
    BoundedEllipse {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        center: Vector3,
        major_axis: Vector3,
        axis_ratio: f64,
        start_point: Vector3,
        end_point: Vector3,
    },
    Spline {
        geometry_dependency: Handle,
        geometry_node_id: i32,
        rational: bool,
        periodic: bool,
        degree: i32,
        knot_tolerance: f64,
        knot_physical_length: i32,
        knot_grow_length: i32,
        knots: Vec<f64>,
        weight_physical_length: i32,
        weight_grow_length: i32,
        weights: Vec<f64>,
        control_point_physical_length: i32,
        control_point_grow_length: i32,
        control_points: Vec<Vector3>,
        implicit_point_ids: Vec<i32>,
    },
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Assoc2dConstraintGroup {
    pub action: AssocAction,
    pub version: i32,
    pub flag: bool,
    pub work_plane: [Vector3; 3],
    pub dependency: Handle,
    pub actions: Vec<Handle>,
    /// Id the group gives its next new node; above every id in use, deleted
    /// ones included. Writers raise it past the largest id in `nodes`.
    pub next_node_id: i32,
    pub nodes: Vec<AssocConstraintNode>,
}

impl Assoc2dConstraintGroup {
    /// `next_node_id`, raised past every node id the group holds.
    pub fn effective_next_node_id(&self) -> i32 {
        self.nodes
            .iter()
            .map(|node| node.node_id.saturating_add(1))
            .fold(self.next_node_id, i32::max)
    }
}

impl Default for Assoc2dConstraintGroup {
    fn default() -> Self {
        Self {
            action: AssocAction::default(),
            version: 0,
            flag: false,
            work_plane: [Vector3::ZERO; 3],
            dependency: Handle::NULL,
            actions: Vec::new(),
            next_node_id: 0,
            nodes: Vec::new(),
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocVariable {
    pub action: AssocAction,
    pub class_version: i32,
    pub name: String,
    pub expression: String,
    pub evaluator: String,
    pub description: String,
    pub value: AssocEvalVariant,
    pub has_cached_value: bool,
    pub cached_value: String,
    pub flag: bool,
    /// The value dependencies the variable owns, one per variable its
    /// expression reads (an unnamed variable holding `k1*45` owns one on
    /// `k1`).
    pub dependencies: Vec<AssocVariableDependency>,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocVariableDependency {
    /// The owned AcDbAssocValueDependency.
    pub dependency: Handle,
    /// The integer written after each dependency (0 in every file seen).
    pub flags: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocCompoundActionParam {
    pub action_param: AssocActionParam,
    pub class_version: i16,
    pub status: i16,
    pub parameters: Vec<Handle>,
    pub child_parameter: Option<AssocChildParameter>,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocChildParameter {
    pub status: i16,
    pub id: i32,
    pub parameter: Handle,
    pub secondary_parameter: Handle,
    pub marker: i32,
    pub tertiary_parameter: Handle,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocOsnapPointRefActionParam {
    pub compound: AssocCompoundActionParam,
    pub status: i16,
    pub osnap_mode: u8,
    pub parameter: f64,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocPathActionParam {
    pub compound: AssocCompoundActionParam,
    pub version: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocDimDependencyBody {
    pub dependency_body_version: i16,
    pub base_version: i16,
    pub name: String,
    pub class_version: i16,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocFaceActionParam {
    /// Its class version is the body parameter's (`AcDbAssocAsmBodyActionParam`),
    /// which the face parameter derives from.
    pub single_dependency: AssocSingleDependencyActionParam,
    #[cfg_attr(feature = "serde", serde(default))]
    pub class_version: i32,
    pub index: i32,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocVertexActionParam {
    pub single_dependency: AssocSingleDependencyActionParam,
    pub point: Vector3,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocAsmBodyActionParam {
    pub single_dependency: AssocSingleDependencyActionParam,
    pub acis_data: AcisData,
    pub point_of_reference: Vector3,
    pub wires: Vec<Wire>,
    pub silhouettes: Vec<Silhouette>,
    pub history: Handle,
}

/// The path a surface is trimmed by.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocTrimmingPathActionParam {
    pub path: AssocPathActionParam,
    pub class_version: i32,
    /// The direction the path is projected in.
    pub direction: Vector3,
    /// DXF 90, the last one; a byte in a DWG.
    pub option: u8,
}

/// The body a surface is trimmed by: a face parameter that keeps a body.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocTrimmingBodyActionParam {
    pub body: AssocAsmBodyActionParam,
    pub face_class_version: i32,
    pub index: i32,
    pub class_version: i32,
    /// DXF 280.
    pub option: u8,
}

/// The action of a surface or solid that stands for one an action made.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocImpliedSurfaceActionBody {
    pub action_body: AssocActionBody,
    pub class_version: i32,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocArrayItem {
    pub class_version: i32,
    pub location: [i32; 3],
    pub flags: i32,
    pub uses_default_transform: bool,
    pub x_direction: Vector3,
    pub transform: [f64; 16],
    pub relative_transform: Option<[f64; 16]>,
    pub first_handle: Option<Handle>,
    pub second_handle: Option<Handle>,
}

impl Default for AssocArrayItem {
    fn default() -> Self {
        Self {
            class_version: 0,
            location: [0; 3],
            flags: 0,
            uses_default_transform: false,
            x_direction: Vector3::ZERO,
            transform: [0.0; 16],
            relative_transform: None,
            first_handle: None,
            second_handle: None,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocArrayParameters {
    pub version: i32,
    pub class_name: String,
    pub items: Vec<AssocArrayItem>,
    pub item_count: i32,
    pub row_count: i32,
    pub level_count: i32,
}

#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocArrayActionBody {
    pub action_body: AssocActionBody,
    pub parameter_body: AssocParamBasedActionBody,
    pub version: i32,
    pub parameter_block: String,
    pub item_list_version: i32,
    pub item_class: String,
    pub items: Vec<AssocArrayItem>,
    pub transform: [f64; 16],
}

impl Default for AssocArrayActionBody {
    fn default() -> Self {
        Self {
            action_body: AssocActionBody::default(),
            parameter_body: AssocParamBasedActionBody::default(),
            version: 0,
            parameter_block: String::new(),
            item_list_version: 0,
            item_class: String::new(),
            items: Vec::new(),
            transform: [0.0; 16],
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocArrayModifyActionBody {
    pub body: AssocArrayActionBody,
    pub status: i16,
    pub item_locations: Vec<[i32; 3]>,
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocDimensionReference {
    pub class_name: String,
    pub osnap_type: u8,
    pub xrefs: Vec<Handle>,
    pub main_subent_type: i32,
    pub main_gs_marker: i32,
    pub xref_paths: Vec<String>,
    pub osnap_distance: f64,
    pub osnap_point: Vector3,
    pub intersection_objects: Vec<Handle>,
    pub intersection_subent_type: i32,
    pub intersection_gs_marker: i32,
    pub intersection_xref_paths: Vec<String>,
    pub has_last_point_reference: bool,
}

impl AssocDimensionReference {
    /// Whether a reference with this osnap type and number of referenced
    /// objects stores its main sub-entity (subent type, GS marker, xref
    /// paths). A reference that snaps to no object has none to describe:
    /// AutoCAD writes an `_End` "last point" reference with no objects as
    /// class name, osnap type, object count, distance, point and the
    /// continuation bit only, in DWG and DXF alike. Any reference with an
    /// object stores it, whatever the osnap type: a geometry point reference
    /// (osnap type 0) names its object's sub-entity too.
    pub fn stores_main_subentity(_osnap_type: u8, object_count: usize) -> bool {
        object_count > 0
    }

    /// Whether an intersection snap stores its intersection objects.
    pub fn stores_intersection(osnap_type: u8) -> bool {
        osnap_type == 6 || osnap_type == 11
    }

    /// Whether the intersection subentity (type, marker, paths) follows the
    /// intersection objects: as for the main subentity, only when there is
    /// an object to name.
    pub fn stores_intersection_subentity(osnap_type: u8, object_count: usize) -> bool {
        Self::stores_intersection(osnap_type) && object_count > 0
    }
}

/// The object snaps a dimension's point can follow, with the osnap type an
/// `AcDbOsnapPointRef` stores for each.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DimensionOsnap {
    /// A line's start (parameter 0), an arc's (its start angle) or a
    /// polyline segment's: osnap type 13.
    Start,
    /// A line's end (parameter 1), an arc's (its end angle) or a polyline
    /// segment's: osnap type 1.
    End,
    /// An arc's or circle's centre: osnap type 3.
    Center,
}

impl DimensionOsnap {
    /// The osnap type stored for this snap.
    pub fn osnap_type(self) -> u8 {
        match self {
            Self::Start => 13,
            Self::End => 1,
            Self::Center => 3,
        }
    }
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct AssocDimensionAssociation {
    pub associativity: i32,
    pub trans_space: bool,
    pub rotated_type: u8,
    pub dimension: Handle,
    /// Four associativity slots. Each active slot contains one or more chained
    /// `AcDbOsnapPointRef` records; the on-disk continuation bit links records
    /// within the same slot.
    pub references: [Vec<AssocDimensionReference>; 4],
}

#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct PersSubentManager {
    pub class_version: i32,
    pub marker_zero: i32,
    pub marker_two: i32,
    pub associative_step_count: i32,
    pub associative_subent_count: i32,
    pub values: Vec<i32>,
}

pub fn associative_canonical_name(name: &str) -> String {
    let upper = name.to_ascii_uppercase();
    let canonical = if let Some(rest) = upper.strip_prefix("ACDBASSOC") {
        format!("ASSOC{rest}")
    } else {
        upper
    };
    match canonical.as_str() {
        // Native class tables include this spelling without the second `D`.
        "ASSOCALIGNEDIMACTIONBODY" => "ASSOCALIGNEDDIMACTIONBODY".to_string(),
        "ACDBPERSSUBENTMANAGER" => "PERSUBENTMGR".to_string(),
        "ACDBDIMASSOC" => "DIMASSOC".to_string(),
        _ => canonical,
    }
}

pub fn is_associative_object_name(name: &str) -> bool {
    matches!(
        associative_canonical_name(name).as_str(),
        "ASSOCDEPENDENCY"
            | "ASSOCPLANESURFACEACTIONBODY"
            | "ASSOCEXTENDSURFACEACTIONBODY"
            | "ASSOCEXTRUDEDSURFACEACTIONBODY"
            | "ASSOCLOFTEDSURFACEACTIONBODY"
            | "ASSOCNETWORKSURFACEACTIONBODY"
            | "ASSOCOFFSETSURFACEACTIONBODY"
            | "ASSOCREVOLVEDSURFACEACTIONBODY"
            | "ASSOCTRIMSURFACEACTIONBODY"
            | "ASSOCBLENDSURFACEACTIONBODY"
            | "ASSOCPATCHSURFACEACTIONBODY"
            | "ASSOCFILLETSURFACEACTIONBODY"
            | "ASSOCACTION"
            | "ASSOCVALUEDEPENDENCY"
            | "ASSOCGEOMDEPENDENCY"
            | "ASSOCNETWORK"
            | "ASSOCSWEPTSURFACEACTIONBODY"
            | "ASSOCEDGECHAMFERACTIONBODY"
            | "ASSOCEDGEFILLETACTIONBODY"
            | "ASSOCRESTOREENTITYSTATEACTIONBODY"
            | "ASSOCMLEADERACTIONBODY"
            | "ASSOCALIGNEDDIMACTIONBODY"
            | "ASSOC3POINTANGULARDIMACTIONBODY"
            | "ASSOCORDINATEDIMACTIONBODY"
            | "ASSOCROTATEDDIMACTIONBODY"
            | "ASSOCPERSSUBENTMANAGER"
            | "ASSOCEDGEACTIONPARAM"
            | "ASSOC2DCONSTRAINTGROUP"
            | "ASSOCVARIABLE"
            | "ASSOCACTIONPARAM"
            | "ASSOCCOMPOUNDACTIONPARAM"
            | "ASSOCOSNAPPOINTREFACTIONPARAM"
            | "ASSOCPOINTREFACTIONPARAM"
            | "ASSOCOBJECTACTIONPARAM"
            | "ASSOCPATHACTIONPARAM"
            | "ASSOCDIMDEPENDENCYBODY"
            | "ASSOCFACEACTIONPARAM"
            | "ASSOCVERTEXACTIONPARAM"
            | "ASSOCASMBODYACTIONPARAM"
            | "ASSOCTRIMMINGPATHACTIONPARAM"
            | "ASSOCTRIMMINGBODYACTIONPARAM"
            | "ASSOCIMPLIEDSURFACEORSOLIACTIONBODY"
            | "ASSOCARRAYMODIFYPARAMETERS"
            | "ASSOCARRAYPATHPARAMETERS"
            | "ASSOCARRAYPOLARPARAMETERS"
            | "ASSOCARRAYRECTANGULARPARAMETERS"
            | "ASSOCARRAYACTIONBODY"
            | "ASSOCARRAYMODIFYACTIONBODY"
            | "DIMASSOC"
            | "PERSUBENTMGR"
            | "ASSOCVIEWREPACTIONBODY"
            | "ASSOCVIEWBORDERACTIONPARAM"
            | "ASSOCVIEWREPHATCHMANAGER"
            | "ASSOCVIEWREPACTIONPARAM"
            | "ASSOCVIEWREPHATCHACTIONPARAM"
            | "ASSOCVIEWSYMBOLACTIONPARAM"
            | "ASSOCVIEWSTYLEACTIONPARAM"
            | "ASSOCVIEWLABELACTIONPARAM"
            | "ACDBCENTERMARKACTIONBODY"
            | "ACDBCENTERLINEACTIONBODY"
    )
}

pub fn associative_cpp_class_name(name: &str) -> Option<&'static str> {
    Some(match associative_canonical_name(name).as_str() {
        "ASSOCDEPENDENCY" => "AcDbAssocDependency",
        "ASSOCPLANESURFACEACTIONBODY" => "AcDbAssocPlaneSurfaceActionBody",
        "ASSOCEXTENDSURFACEACTIONBODY" => "AcDbAssocExtendSurfaceActionBody",
        "ASSOCEXTRUDEDSURFACEACTIONBODY" => "AcDbAssocExtrudedSurfaceActionBody",
        "ASSOCLOFTEDSURFACEACTIONBODY" => "AcDbAssocLoftedSurfaceActionBody",
        "ASSOCNETWORKSURFACEACTIONBODY" => "AcDbAssocNetworkSurfaceActionBody",
        "ASSOCOFFSETSURFACEACTIONBODY" => "AcDbAssocOffsetSurfaceActionBody",
        "ASSOCREVOLVEDSURFACEACTIONBODY" => "AcDbAssocRevolvedSurfaceActionBody",
        "ASSOCTRIMSURFACEACTIONBODY" => "AcDbAssocTrimSurfaceActionBody",
        "ASSOCBLENDSURFACEACTIONBODY" => "AcDbAssocBlendSurfaceActionBody",
        "ASSOCPATCHSURFACEACTIONBODY" => "AcDbAssocPatchSurfaceActionBody",
        "ASSOCFILLETSURFACEACTIONBODY" => "AcDbAssocFilletSurfaceActionBody",
        "ASSOCACTION" => "AcDbAssocAction",
        "ASSOCVALUEDEPENDENCY" => "AcDbAssocValueDependency",
        "ASSOCGEOMDEPENDENCY" => "AcDbAssocGeomDependency",
        "ASSOCNETWORK" => "AcDbAssocNetwork",
        "ASSOCSWEPTSURFACEACTIONBODY" => "AcDbAssocSweptSurfaceActionBody",
        "ASSOCEDGECHAMFERACTIONBODY" => "AcDbAssocEdgeChamferActionBody",
        "ASSOCEDGEFILLETACTIONBODY" => "AcDbAssocEdgeFilletActionBody",
        "ASSOCRESTOREENTITYSTATEACTIONBODY" => "AcDbAssocRestoreEntityStateActionBody",
        "ASSOCMLEADERACTIONBODY" => "AcDbAssocMLeaderActionBody",
        "ASSOCALIGNEDDIMACTIONBODY" => "AcDbAssocAlignedDimActionBody",
        "ASSOC3POINTANGULARDIMACTIONBODY" => "AcDbAssoc3PointAngularDimActionBody",
        "ASSOCORDINATEDIMACTIONBODY" => "AcDbAssocOrdinateDimActionBody",
        "ASSOCROTATEDDIMACTIONBODY" => "AcDbAssocRotatedDimActionBody",
        "ASSOCPERSSUBENTMANAGER" => "AcDbAssocPersSubentManager",
        "ASSOCEDGEACTIONPARAM" => "AcDbAssocEdgeActionParam",
        "ASSOC2DCONSTRAINTGROUP" => "AcDbAssoc2dConstraintGroup",
        "ASSOCVARIABLE" => "AcDbAssocVariable",
        "ASSOCACTIONPARAM" => "AcDbAssocActionParam",
        "ASSOCCOMPOUNDACTIONPARAM" => "AcDbAssocCompoundActionParam",
        "ASSOCOSNAPPOINTREFACTIONPARAM" => "AcDbAssocOsnapPointRefActionParam",
        "ASSOCPOINTREFACTIONPARAM" => "AcDbAssocPointRefActionParam",
        "ASSOCOBJECTACTIONPARAM" => "AcDbAssocObjectActionParam",
        "ASSOCPATHACTIONPARAM" => "AcDbAssocPathActionParam",
        "ASSOCDIMDEPENDENCYBODY" => "AcDbAssocDimDependencyBody",
        "ASSOCFACEACTIONPARAM" => "AcDbAssocFaceActionParam",
        "ASSOCVERTEXACTIONPARAM" => "AcDbAssocVertexActionParam",
        "ASSOCASMBODYACTIONPARAM" => "AcDbAssocAsmBodyActionParam",
        "ASSOCTRIMMINGPATHACTIONPARAM" => "AcDbAssocTrimmingPathActionParam",
        "ASSOCTRIMMINGBODYACTIONPARAM" => "AcDbAssocTrimmingBodyActionParam",
        "ASSOCIMPLIEDSURFACEORSOLIACTIONBODY" => "AcDbAssocImpliedSurfaceOrSolidActionBody",
        "ASSOCARRAYMODIFYPARAMETERS" => "AcDbAssocArrayModifyParameters",
        "ASSOCARRAYPATHPARAMETERS" => "AcDbAssocArrayPathParameters",
        "ASSOCARRAYPOLARPARAMETERS" => "AcDbAssocArrayPolarParameters",
        "ASSOCARRAYRECTANGULARPARAMETERS" => "AcDbAssocArrayRectangularParameters",
        "ASSOCARRAYACTIONBODY" => "AcDbAssocArrayActionBody",
        "ASSOCARRAYMODIFYACTIONBODY" => "AcDbAssocArrayModifyActionBody",
        "DIMASSOC" => "AcDbDimAssoc",
        "PERSUBENTMGR" => "AcDbPersSubentManager",
        "ASSOCVIEWREPACTIONBODY" => "AcDbAssocViewRepActionBody",
        "ASSOCVIEWBORDERACTIONPARAM" => "AcDbAssocViewBorderActionParam",
        "ASSOCVIEWREPHATCHMANAGER" => "AcDbAssocViewRepHatchManager",
        "ASSOCVIEWREPACTIONPARAM" => "AcDbAssocViewRepActionParam",
        "ASSOCVIEWREPHATCHACTIONPARAM" => "AcDbAssocViewRepHatchActionParam",
        "ASSOCVIEWSYMBOLACTIONPARAM" => "AcDbAssocViewSymbolActionParam",
        "ASSOCVIEWSTYLEACTIONPARAM" => "AcDbAssocViewStyleActionParam",
        "ASSOCVIEWLABELACTIONPARAM" => "AcDbAssocViewLabelActionParam",
        "ACDBCENTERMARKACTIONBODY" => "AcDbCenterMarkActionBody",
        "ACDBCENTERLINEACTIONBODY" => "AcDbCenterLineActionBody",
        _ => return None,
    })
}
