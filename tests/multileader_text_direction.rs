//! A multileader keeps the angle of its text as a direction. A drawing made
//! in a turned view can leave the rotation beside it at zero, and the text is
//! still turned.

use acadrust::entities::{EntityType, MText, MultiLeader};
use acadrust::types::Vector3;

/// The text of a multileader whose text runs along `direction`, with the
/// stored rotation left at zero.
fn text_of(direction: Vector3) -> MText {
    let mut leader = MultiLeader::with_text(
        "NOTE",
        Vector3::new(10.0, 10.0, 0.0),
        vec![Vector3::ZERO, Vector3::new(8.0, 10.0, 0.0)],
    );
    leader.context.text_direction = direction;
    leader.context.text_rotation = 0.0;
    EntityType::MultiLeader(Box::new(leader))
        .explode()
        .into_iter()
        .find_map(|part| match part {
            EntityType::MText(text) => Some(*text),
            _ => None,
        })
        .expect("the leader has text")
}

#[test]
fn text_is_turned_to_its_direction() {
    for angle in [-0.08_f64, 0.5, std::f64::consts::FRAC_PI_2] {
        let text = text_of(Vector3::new(angle.cos(), angle.sin(), 0.0));
        assert!(
            (text.rotation - angle).abs() < 1e-9,
            "{angle}: {}",
            text.rotation
        );
    }
}

#[test]
fn text_along_x_stays_level() {
    assert_eq!(text_of(Vector3::new(1.0, 0.0, 0.0)).rotation, 0.0);
}

/// A leader built in code with only the rotation set keeps it.
#[test]
fn a_rotation_without_a_direction_is_kept() {
    let mut leader = MultiLeader::with_text("NOTE", Vector3::ZERO, vec![Vector3::ZERO]);
    leader.context.text_rotation = 0.5;
    let turned = EntityType::MultiLeader(Box::new(leader))
        .explode()
        .into_iter()
        .any(|part| matches!(part, EntityType::MText(text) if text.rotation == 0.5));
    assert!(turned);
}
