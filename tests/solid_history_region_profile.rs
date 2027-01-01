//! A solid history profile kept as a modeler body (`EmbeddedEntity::Body`,
//! here a REGION) survives a DXF save and read in every operation that
//! embeds a profile.

use acadrust::entities::{acis, solid3d::Solid3D, AcisData, EmbeddedEntity, EntityType};
use acadrust::objects::{
    SolidHistoryLoft, SolidHistoryLoftOptions, SolidHistoryNodeBase, SolidHistoryOperation,
    SolidHistoryRevolve, SolidHistorySweep,
};
use acadrust::types::DxfVersion;
use acadrust::{CadDocument, DxfReader, DxfWriter, SabWriter};
use std::io::Cursor;

const REGION: i32 = 37;

fn region_profile(size: f64) -> EmbeddedEntity {
    let body = acis::primitives::build_box([0.0, 0.0, 0.0], size, size, size);
    EmbeddedEntity::Body {
        type_code: REGION,
        acis_data: AcisData::from_sab(SabWriter::write(&body)),
    }
}

fn through_dxf(operation: SolidHistoryOperation) -> SolidHistoryOperation {
    let mut document = CadDocument::with_version(DxfVersion::AC1032);
    let entity = document
        .add_entity(EntityType::Solid3D(Box::new(Solid3D::new())))
        .unwrap();
    document.create_solid_history(entity, operation).unwrap();
    let bytes = DxfWriter::new(&document).write_to_vec().unwrap();
    let read = DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap();
    read.solid_history_operations(entity).unwrap()[0].clone()
}

fn assert_region(profile: Option<&EmbeddedEntity>, size: f64) {
    let sat = |entity: &EmbeddedEntity| match entity {
        EmbeddedEntity::Body {
            type_code: REGION,
            acis_data,
        } => acis_data.parse().map(|body| body.to_sat_string()),
        _ => None,
    };
    let read = profile.and_then(sat).expect("the REGION profile was lost");
    assert_eq!(Some(read), sat(&region_profile(size)));
}

#[test]
fn an_extrusion_keeps_its_region_profile_through_dxf() {
    let read = through_dxf(SolidHistoryOperation::Extrusion(Box::new(
        SolidHistorySweep {
            base: SolidHistoryNodeBase::new(1),
            sweep_entity: Some(region_profile(2.0)),
            align_option: 2,
            ..SolidHistorySweep::default()
        },
    )));
    let SolidHistoryOperation::Extrusion(value) = read else {
        panic!("history operation changed type: {read:?}");
    };
    assert_region(value.sweep_entity.as_ref(), 2.0);
    assert!(value.path_entity.is_none());
    // Group 70 is both a body's SAT version and the alignment option.
    assert_eq!(value.align_option, 2);
}

#[test]
fn a_loft_keeps_its_region_sections_and_its_options_through_dxf() {
    let options = SolidHistoryLoftOptions {
        surface_option: 3,
        start_magnitude: 0.5,
        ..SolidHistoryLoftOptions::default()
    };
    let read = through_dxf(SolidHistoryOperation::Loft(Box::new(SolidHistoryLoft {
        base: SolidHistoryNodeBase::new(1),
        cross_sections: vec![region_profile(2.0), region_profile(3.0)],
        options: options.clone(),
        ..SolidHistoryLoft::default()
    })));
    let SolidHistoryOperation::Loft(value) = read else {
        panic!("history operation changed type: {read:?}");
    };
    assert_eq!(value.cross_sections.len(), 2);
    assert_region(value.cross_sections.first(), 2.0);
    assert_region(value.cross_sections.last(), 3.0);
    // Group 70 is both a body's SAT version and the surface option.
    assert_eq!(value.options, options);
}

#[test]
fn a_revolve_keeps_its_region_profile_through_dxf() {
    let read = through_dxf(SolidHistoryOperation::Revolve(Box::new(
        SolidHistoryRevolve {
            base: SolidHistoryNodeBase::new(1),
            sweep_entity: Some(region_profile(2.0)),
            ..SolidHistoryRevolve::default()
        },
    )));
    let SolidHistoryOperation::Revolve(value) = read else {
        panic!("history operation changed type: {read:?}");
    };
    assert_region(value.sweep_entity.as_ref(), 2.0);
}
