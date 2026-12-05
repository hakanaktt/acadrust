//! The DXF groups of the multileader and feature-control-frame annotation
//! contexts (`ACDB_MLEADEROBJECTCONTEXTDATA_CLASS`,
//! `ACDB_FCFOBJECTCONTEXTDATA_CLASS`).
//!
//! Like the MText, Text, BlkRef and Leader contexts, these objects carry their
//! own fields straight after the `AcDbAnnotScaleObjectContextData` groups,
//! with no subclass marker of their own. The multileader context's fields are
//! not wrapped in the `300 CONTEXT_DATA{` / `301 }` pair either: that pair
//! delimits the context inside the MULTILEADER entity's own groups. The older
//! layout (marker, brackets) must still read.

use std::io::Cursor;

use acadrust::entities::multileader::{LeaderLine, LeaderRoot, MultiLeaderAnnotContext};
use acadrust::objects::{ObjectContextData, ObjectContextKind, ObjectType, Scale};
use acadrust::types::{DxfVersion, Vector3};
use acadrust::{CadDocument, DxfReader, DxfWriter};

const MLEADER: &str = "ACDB_MLEADEROBJECTCONTEXTDATA_CLASS";
const FCF: &str = "ACDB_FCFOBJECTCONTEXTDATA_CLASS";
const MLEADER_MARKER: &str = "AcDbMLeaderObjectContextData";
const FCF_MARKER: &str = "AcDbFcfObjectContextData";

fn mleader() -> ObjectContextKind {
    let mut context = MultiLeaderAnnotContext::new();
    context.scale_factor = 2.0;
    context.content_base_point = Vector3::new(10.0, 20.0, 0.0);
    context.text_height = 0.36;
    context.has_text_contents = true;
    context.text_string = "NOTE".to_string();
    let mut root = LeaderRoot::new(0);
    root.connection_point = Vector3::new(10.0, 20.0, 0.0);
    root.lines.push(LeaderLine::from_points(
        0,
        vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(5.0, 5.0, 0.0)],
    ));
    context.leader_roots.push(root);
    ObjectContextKind::MLeader(context)
}

fn fcf() -> ObjectContextKind {
    ObjectContextKind::Fcf {
        location: Vector3::new(3.0, 4.0, 0.0),
        horizontal_direction: Vector3::new(0.0, 1.0, 0.0),
    }
}

fn dxf_with(kind: ObjectContextKind) -> Vec<u8> {
    let mut doc = CadDocument::with_version(DxfVersion::AC1027);
    let scale = doc.allocate_handle();
    let mut leaf_scale = Scale::new("1:2", 1.0, 2.0);
    leaf_scale.handle = scale;
    doc.objects.insert(scale, ObjectType::Scale(leaf_scale));
    let owner = doc.allocate_handle();
    let handle = doc.allocate_handle();
    doc.objects.insert(
        handle,
        ObjectType::ObjectContextData(Box::new(ObjectContextData {
            handle,
            owner_handle: owner,
            reactors: vec![owner],
            xdictionary_handle: None,
            class_version: 4,
            has_file_to_extension_dictionary: true,
            uses_legacy_mleader_context_base: false,
            is_default: true,
            scale,
            kind,
        })),
    );
    DxfWriter::new(&doc).write_to_vec().expect("DXF write")
}

fn dxf_lines(bytes: &[u8]) -> Vec<String> {
    String::from_utf8_lossy(bytes)
        .lines()
        .map(|line| line.trim().to_string())
        .collect()
}

/// The (code, value) pairs of the one `class` object, from its group 0 up to
/// the next group 0.
fn object_pairs(lines: &[String], class: &str) -> Vec<(String, String)> {
    let start = (1..lines.len())
        .find(|&at| lines[at] == class && lines[at - 1] == "0")
        .unwrap_or_else(|| panic!("no {class} object in the DXF"));
    (start + 1..lines.len() - 1)
        .step_by(2)
        .map(|code| (lines[code].clone(), lines[code + 1].clone()))
        .take_while(|(code, _)| code != "0")
        .collect()
}

fn read(lines: &[String]) -> ObjectContextKind {
    let doc = DxfReader::from_reader(Cursor::new(lines.join("\n").into_bytes()))
        .expect("DXF reader init")
        .read()
        .expect("DXF read");
    doc.objects
        .values()
        .find_map(|object| match object {
            ObjectType::ObjectContextData(context) => Some(context.kind.clone()),
            _ => None,
        })
        .expect("the context reads back")
}

/// The code of the group that follows the context's scale handle (340).
fn code_after_scale(pairs: &[(String, String)]) -> String {
    let scale = pairs
        .iter()
        .position(|(code, _)| code == "340")
        .expect("the context has a scale handle");
    pairs[scale + 1].0.clone()
}

/// The line range `[start, end)` of the one `class` object: its group 0 code
/// line up to the next group 0 code line.
fn object_range(lines: &[String], class: &str) -> (usize, usize) {
    let start = (1..lines.len())
        .find(|&at| lines[at] == class && lines[at - 1] == "0")
        .unwrap_or_else(|| panic!("no {class} object in the DXF"));
    let end = (start + 1..lines.len())
        .step_by(2)
        .find(|&code| lines[code] == "0")
        .expect("the next record");
    (start - 1, end)
}

/// `lines` with the `class` object in the layout with no marker and no
/// brackets: its fields straight after the scale handle.
fn without_marker(lines: &[String], class: &str, marker: &str) -> Vec<String> {
    let (start, end) = object_range(lines, class);
    let mut out = lines[..start + 2].to_vec();
    for code in (start + 2..end).step_by(2) {
        let (group, value) = (lines[code].as_str(), lines[code + 1].as_str());
        let dropped = (group == "100" && value == marker)
            || (class == MLEADER && group == "300" && value == "CONTEXT_DATA{")
            || (class == MLEADER && group == "301" && value == "}");
        if !dropped {
            out.extend([lines[code].clone(), lines[code + 1].clone()]);
        }
    }
    out.extend_from_slice(&lines[end..]);
    out
}

/// `lines` with the `class` object in the layout earlier versions of this
/// library wrote: a subclass marker after the scale handle and, for the
/// multileader context, its fields inside `300 CONTEXT_DATA{` / `301 }`.
fn with_marker(lines: &[String], class: &str, marker: &str) -> Vec<String> {
    let lines = without_marker(lines, class, marker);
    let (start, end) = object_range(&lines, class);
    let scale = (start + 2..end)
        .step_by(2)
        .find(|&code| lines[code] == "340")
        .expect("the scale handle");
    let mut out = lines[..scale + 2].to_vec();
    out.extend(["100".to_string(), marker.to_string()]);
    if class == MLEADER {
        out.extend(["300".to_string(), "CONTEXT_DATA{".to_string()]);
    }
    out.extend_from_slice(&lines[scale + 2..end]);
    if class == MLEADER {
        out.extend(["301".to_string(), "}".to_string()]);
    }
    out.extend_from_slice(&lines[end..]);
    out
}

#[test]
fn an_mleader_context_writes_its_fields_after_the_scale() {
    let lines = dxf_lines(&dxf_with(mleader()));
    let pairs = object_pairs(&lines, MLEADER);
    assert!(
        !pairs
            .iter()
            .any(|(code, value)| code == "100" && value == MLEADER_MARKER),
        "no AcDbMLeaderObjectContextData marker: {pairs:?}"
    );
    assert!(
        !pairs
            .iter()
            .any(|(code, value)| code == "300" && value == "CONTEXT_DATA{"),
        "no CONTEXT_DATA{{ group: {pairs:?}"
    );
    assert!(
        !pairs
            .iter()
            .any(|(code, value)| code == "301" && value == "}"),
        "no closing 301 group: {pairs:?}"
    );
    assert_eq!(
        code_after_scale(&pairs),
        "40",
        "the scale factor follows the scale"
    );
}

#[test]
fn an_mleader_context_writes_null_leader_line_handles() {
    let lines = dxf_lines(&dxf_with(mleader()));
    let pairs = object_pairs(&lines, MLEADER);
    let start = pairs
        .iter()
        .position(|(code, value)| code == "304" && value == "LEADER_LINE{")
        .expect("a leader line");
    let end = start
        + pairs[start..]
            .iter()
            .position(|(code, _)| code == "305")
            .expect("the leader line ends");
    let line = &pairs[start..end];
    // As in the MULTILEADER entity: the line type (340) and arrowhead (341)
    // are always present, 0 when the line has none.
    assert!(
        line.contains(&("340".to_string(), "0".to_string())),
        "{line:?}"
    );
    assert!(
        line.contains(&("341".to_string(), "0".to_string())),
        "{line:?}"
    );
}

#[test]
fn an_mleader_context_reads_without_marker_or_brackets() {
    let lines = dxf_lines(&dxf_with(mleader()));
    check_mleader(read(&without_marker(&lines, MLEADER, MLEADER_MARKER)));
}

#[test]
fn an_mleader_context_with_marker_and_brackets_still_reads() {
    let lines = dxf_lines(&dxf_with(mleader()));
    check_mleader(read(&with_marker(&lines, MLEADER, MLEADER_MARKER)));
}

fn check_mleader(kind: ObjectContextKind) {
    let ObjectContextKind::MLeader(context) = kind else {
        panic!("not an MLeader context: {kind:?}");
    };
    assert_eq!(context.scale_factor, 2.0);
    assert_eq!(context.content_base_point, Vector3::new(10.0, 20.0, 0.0));
    assert_eq!(context.text_string, "NOTE");
    assert_eq!(context.leader_roots.len(), 1);
    assert_eq!(context.leader_roots[0].lines.len(), 1);
    assert_eq!(
        context.leader_roots[0].lines[0].points,
        vec![Vector3::new(0.0, 0.0, 0.0), Vector3::new(5.0, 5.0, 0.0)]
    );
}

#[test]
fn an_fcf_context_writes_its_fields_after_the_scale() {
    let lines = dxf_lines(&dxf_with(fcf()));
    let pairs = object_pairs(&lines, FCF);
    assert!(
        !pairs
            .iter()
            .any(|(code, value)| code == "100" && value == FCF_MARKER),
        "no AcDbFcfObjectContextData marker: {pairs:?}"
    );
    assert_eq!(
        code_after_scale(&pairs),
        "10",
        "the location follows the scale"
    );
}

#[test]
fn an_fcf_context_reads_without_a_marker() {
    let lines = dxf_lines(&dxf_with(fcf()));
    check_fcf(read(&without_marker(&lines, FCF, FCF_MARKER)));
}

#[test]
fn an_fcf_context_with_a_marker_still_reads() {
    let lines = dxf_lines(&dxf_with(fcf()));
    check_fcf(read(&with_marker(&lines, FCF, FCF_MARKER)));
}

fn check_fcf(kind: ObjectContextKind) {
    assert_eq!(
        kind,
        ObjectContextKind::Fcf {
            location: Vector3::new(3.0, 4.0, 0.0),
            horizontal_direction: Vector3::new(0.0, 1.0, 0.0),
        }
    );
}
