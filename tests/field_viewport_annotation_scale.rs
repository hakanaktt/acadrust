//! An object property field read from a layout viewport: its annotation scale.

use acadrust::entities::Viewport;
use acadrust::fields::{self, FieldContext};
use acadrust::objects::{ObjectType, Scale};
use acadrust::{CadDocument, EntityType};

struct Context;

impl FieldContext for Context {
    fn now_julian(&self) -> f64 {
        2460000.0
    }
}

#[test]
fn a_viewport_field_reads_its_annotation_scale_name() {
    let mut doc = CadDocument::new();
    let viewport = doc
        .add_entity(EntityType::Viewport(Box::new(Viewport::new())))
        .unwrap();
    let code = "\\AcObjProp Object(%<\\_ObjIdx 0>%).AnnotationScale";
    // No scale attached yet: nothing to show.
    assert_eq!(fields::evaluate_code(&doc, code, &[viewport], None, &Context), None);

    let scale = doc.allocate_handle();
    let mut record = Scale::new("1:100", 1.0, 100.0);
    record.handle = scale;
    doc.objects.insert(scale, ObjectType::Scale(record));
    doc.set_viewport_annotation_scale(viewport, scale);

    assert_eq!(
        fields::evaluate_code(&doc, code, &[viewport], None, &Context).as_deref(),
        Some("1:100")
    );
}
