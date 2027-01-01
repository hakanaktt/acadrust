//! A DXF gives the turn of a POINT's figure (50) and the cone of a spot LIGHT (50, 51) in degrees; a DWG and the
//! document hold radians. AutoCAD 2025 writes a point turned by 30 degrees as `50 30.0`, and a spotlight of 45 and
//! 50 degrees as `50 45.0`, `51 50.0`.

use acadrust::entities::{EntityType, Light, Point};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DwgReader, DwgWriter, DxfReader, DxfWriter, Handle};
use std::io::Cursor;

fn pairs(bytes: &[u8]) -> Vec<(String, String)> {
    let text = String::from_utf8_lossy(bytes);
    let lines: Vec<&str> = text.lines().map(str::trim).collect();
    lines
        .as_chunks::<2>().0.iter()
        .map(|c| (c[0].to_string(), c[1].to_string()))
        .collect()
}

/// The groups of the first record of this kind.
fn record(bytes: &[u8], kind: &str) -> Vec<(String, String)> {
    let all = pairs(bytes);
    let start = all
        .iter()
        .position(|p| p.0 == "0" && p.1 == kind)
        .expect("the record is written");
    let rest = &all[start + 1..];
    let end = rest.iter().position(|p| p.0 == "0").unwrap_or(rest.len());
    rest[..end].to_vec()
}

fn values(record: &[(String, String)], code: &str) -> Vec<f64> {
    record
        .iter()
        .filter(|p| p.0 == code)
        .map(|p| p.1.parse().expect("a number"))
        .collect()
}

fn read(bytes: Vec<u8>) -> CadDocument {
    DxfReader::from_reader(Cursor::new(bytes))
        .unwrap()
        .read()
        .unwrap()
}

fn near(a: f64, b: f64) -> bool {
    (a - b).abs() < 1e-9
}

fn turned_point() -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut point = Point::new();
    point.location = Vector3::new(1.0, 2.0, 0.0);
    point.x_axis_angle = 30f64.to_radians();
    let handle = doc.add_entity(EntityType::Point(point)).unwrap();
    (doc, handle)
}

fn spot() -> (CadDocument, Handle) {
    let mut doc = CadDocument::with_version(DxfVersion::AC1032);
    let mut light = Light::new();
    light.hotspot_angle = 45f64.to_radians();
    light.falloff_angle = 50f64.to_radians();
    let handle = doc.add_entity(EntityType::Light(Box::new(light))).unwrap();
    (doc, handle)
}

fn point_angle(doc: &CadDocument, handle: Handle) -> f64 {
    match doc.get_entity(handle) {
        Some(EntityType::Point(p)) => p.x_axis_angle,
        other => panic!("POINT lost, read {other:?}"),
    }
}

fn cone(doc: &CadDocument, handle: Handle) -> (f64, f64) {
    match doc.get_entity(handle) {
        Some(EntityType::Light(l)) => (l.hotspot_angle, l.falloff_angle),
        other => panic!("LIGHT lost, read {other:?}"),
    }
}

#[test]
fn a_points_turn_is_written_in_degrees() {
    let (doc, _) = turned_point();
    let point = record(&DxfWriter::new(&doc).write_to_vec().unwrap(), "POINT");
    let turn = values(&point, "50")[0];
    assert!(near(turn, 30.0), "group 50 is {turn}, not 30");
}

#[test]
fn a_lights_cone_is_written_in_degrees() {
    let (doc, _) = spot();
    let light = record(&DxfWriter::new(&doc).write_to_vec().unwrap(), "LIGHT");
    let (hot, fall) = (values(&light, "50")[0], values(&light, "51")[0]);
    assert!(near(hot, 45.0), "group 50 is {hot}, not 45");
    assert!(near(fall, 50.0), "group 51 is {fall}, not 50");
}

/// A DXF as AutoCAD writes it, saved as a DWG: the turn there is in radians.
#[test]
fn a_dxf_in_degrees_becomes_a_dwg_in_radians() {
    let (doc, handle) = turned_point();
    let text = String::from_utf8(DxfWriter::new(&doc).write_to_vec().unwrap()).unwrap();
    let mut lines: Vec<&str> = text.lines().collect();
    let point = lines
        .iter()
        .position(|l| *l == "AcDbPoint")
        .expect("the point's section");
    let turn = lines[point..]
        .iter()
        .position(|l| l.trim() == "50")
        .expect("group 50");
    lines[point + turn + 1] = "30.0";

    let read_back = read(lines.join("\n").into_bytes());
    let angle = point_angle(&read_back, handle);
    assert!(near(angle, 30f64.to_radians()), "read {angle} radians");

    let dwg = DwgWriter::write_to_vec(&read_back).unwrap();
    let dwg = DwgReader::from_stream(Cursor::new(dwg)).read().unwrap();
    let angle = point_angle(&dwg, handle);
    assert!(near(angle, 30f64.to_radians()), "the DWG has {angle}");
}

#[test]
fn both_come_back_from_a_dxf_as_they_were() {
    let (doc, handle) = turned_point();
    let back = read(DxfWriter::new(&doc).write_to_vec().unwrap());
    assert!(near(point_angle(&back, handle), 30f64.to_radians()));

    let (doc, handle) = spot();
    let back = read(DxfWriter::new(&doc).write_to_vec().unwrap());
    let (hot, fall) = cone(&back, handle);
    assert!(near(hot, 45f64.to_radians()) && near(fall, 50f64.to_radians()));
}
