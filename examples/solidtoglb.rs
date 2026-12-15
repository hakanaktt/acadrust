//! solidtoglb <Main folder>... <out dir> [--close-gaps <mm>] [--split-rules <file>]
//!
//! ```text
//! cargo run --features export --example solidtoglb -- \
//!   "<library>/Rails/Mains/<product>" <out dir> \
//!   --split-rules <rules.json>
//! ```
//!
//! `--close-gaps` defaults to 2 mm (0 turns it off). `--split-rules` names a
//! JSON file of products whose part drawings hold several moving members
//! fused into one solid: those parts' largest solid is cut into members
//! (`io::export::gltf::split`) and each member becomes its own solid node
//! `<part>#<member>`; the part's other solids keep one node each, named by
//! the rule (`<part>#unit`) instead of their handle. Every other product is
//! written exactly as without the option.
//!
//! The rules file, keyed by the Main folder's name:
//!
//! ```text
//! { "schemaVersion": 1, "products": { "<product>": {
//!     "members": ["a", "b"], "others": "unit", "default": "b",
//!     "tolerance": 1e-5, "heal": 0.05,
//!     "planes": [{ "axis": "z", "at": 10.5 }, { "axis": "y", "at": "end" }],
//!     "assign": [{ "member": "a", "min": [x, y, z], "max": [x, y, z] }],
//!     "parts": { "<part drawing>": { "vars": { "end": 250.0 } } } } } }
//! ```
//!
//! The fused solid is cut by the planes; each piece goes to the first
//! `assign` box holding its centre, else to `default`. A number may name
//! one of the part's `vars`. Only the parts listed are split.
//!
//! One GLB per product variant of a hardware library, assembled from it:
//! Main/.json -> Sub folders -> part drawings, each at its insertion point.
//! Node tree per variant:
//!
//!   <variant>                      extras: family, main, depth, ...
//!     carcass                      parts that stay with the cabinet
//!       <part>                     translation = insertion point
//!         <part>#<handle>          one node per solid
//!     drawer | door                parts that move (isFixed false / followDoor)
//!       ...
#![expect(clippy::print_stdout, reason = "a command-line program")]

use acadrust::io::export::gltf::{
    assemble_glb, export_document_by_entity, gltf_translation, AssemblyNode, GlbOptions,
};
use acadrust::types::Vector3;
use serde_json::{json, Value};
use std::path::{Path, PathBuf};

fn read_json(path: &Path) -> Result<Value, String> {
    let text = std::fs::read_to_string(path).map_err(|e| format!("{}: {e}", path.display()))?;
    serde_json::from_str(text.trim_start_matches('\u{feff}'))
        .map_err(|e| format!("{}: {e}", path.display()))
}

fn point(value: &Value) -> Vector3 {
    let text = value.as_str().unwrap_or("0,0,0");
    let v: Vec<f64> = text
        .split(',')
        .map(|s| s.trim().parse().unwrap_or(0.0))
        .collect();
    Vector3::new(
        *v.first().unwrap_or(&0.0),
        *v.get(1).unwrap_or(&0.0),
        *v.get(2).unwrap_or(&0.0),
    )
}

struct Ctx {
    subs: PathBuf,
    options: GlbOptions,
    log: Vec<String>,
    /// This product's member split rule (`--split-rules`), if any.
    split: Option<SplitRule>,
}

/// How to split the fused solid of a product's part drawings into members
/// (the rules file format is in the module docs).
struct SplitRule {
    members: Vec<String>,
    /// Name given to the part's other solids, which are written whole.
    others: String,
    tolerance: f64,
    /// Seam corners within this distance go into the neighbour's edge.
    heal: f64,
    planes: Vec<(usize, Value)>,
    /// (member, min, max): a piece goes to the first box holding its centre.
    assign: Vec<(usize, [Value; 3], [Value; 3])>,
    default_member: usize,
    /// Part drawing name -> `{ "vars": { name: number } }`.
    parts: serde_json::Map<String, Value>,
}

fn axis_of(name: &str) -> usize {
    match name {
        "x" => 0,
        "y" => 1,
        "z" => 2,
        other => panic!("split rules: axis {other:?}"),
    }
}

fn split_rule(rules: &Value, main_name: &str) -> Option<SplitRule> {
    let product = rules["products"].get(main_name)?;
    let members: Vec<String> = product["members"]
        .as_array()
        .expect("split rules: members")
        .iter()
        .map(|m| m.as_str().unwrap().to_string())
        .collect();
    let member = |v: &Value| {
        let name = v.as_str().expect("split rules: member name");
        members
            .iter()
            .position(|m| m == name)
            .unwrap_or_else(|| panic!("split rules: no member {name:?}"))
    };
    let triple = |v: &Value| -> [Value; 3] {
        let a = v.as_array().expect("split rules: [x, y, z]");
        [a[0].clone(), a[1].clone(), a[2].clone()]
    };
    let planes = product["planes"]
        .as_array()
        .expect("split rules: planes")
        .iter()
        .map(|p| (axis_of(p["axis"].as_str().unwrap()), p["at"].clone()))
        .collect();
    let assign = product["assign"]
        .as_array()
        .expect("split rules: assign")
        .iter()
        .map(|a| (member(&a["member"]), triple(&a["min"]), triple(&a["max"])))
        .collect();
    let default_member = member(&product["default"]);
    Some(SplitRule {
        others: product["others"].as_str().unwrap_or("unit").to_string(),
        tolerance: product["tolerance"].as_f64().unwrap_or(1e-6),
        heal: product["heal"].as_f64().unwrap_or(0.0),
        planes,
        assign,
        default_member,
        parts: product["parts"].as_object().cloned().unwrap_or_default(),
        members,
    })
}

/// A rule number: a literal, or the name of one of the part's `vars`.
fn number(value: &Value, vars: &Value) -> f64 {
    match value {
        Value::Number(n) => n.as_f64().unwrap(),
        Value::String(name) => vars[name.as_str()]
            .as_f64()
            .unwrap_or_else(|| panic!("split rules: no number {name:?} for this part")),
        other => panic!("split rules: {other} is not a number"),
    }
}

type Named = (String, acadrust::io::export::gltf::GlbExport);

/// The part's largest solid split into members (`<member>`), its other
/// solids whole (`<others>`, numbered from the second on). `None` when the
/// product has no rule or the rule does not list this part.
fn split_part(ctx: &mut Ctx, doc: &acadrust::CadDocument, label: &str) -> Option<Vec<Named>> {
    use acadrust::io::export::gltf::split::{check_mesh, heal_cracks, open_edges, split_into_members, AxisPlane, MeshPiece};
    use acadrust::io::export::gltf::{export_compile_options, insunits_metres, scene_to_glb, SceneGlbOptions};
    let rule = ctx.split.as_ref()?;
    let vars = rule.parts.get(label)?.get("vars").cloned().unwrap_or(json!({}));
    let scene = acadrust::render::compile(doc, &export_compile_options(&ctx.options));
    let solids = export_document_by_entity(doc, &ctx.options);
    let fused = solids.iter().max_by_key(|(_, e)| e.report.triangle_count).map(|(h, _)| *h)?;
    let fills: Vec<&acadrust::render::Fill> = scene
        .fills
        .iter()
        .filter(|f| f.source.selection_handle() == fused && !f.normals.is_empty())
        .collect();
    assert_eq!(fills.len(), 1, "{label}: the fused solid should be one fill");
    let fill = fills[0];
    let planes: Vec<AxisPlane> = rule
        .planes
        .iter()
        .map(|(axis, at)| AxisPlane { axis: *axis, at: number(at, &vars) })
        .collect();
    let boxes: Vec<(usize, [f64; 3], [f64; 3])> = rule
        .assign
        .iter()
        .map(|(m, lo, hi)| (*m, [0, 1, 2].map(|k| number(&lo[k], &vars)), [0, 1, 2].map(|k| number(&hi[k], &vars))))
        .collect();
    let default_member = rule.default_member;
    let mut fell_through = Vec::new();
    let mut assign = |piece: &MeshPiece| {
        let c = piece.centre();
        boxes
            .iter()
            .find(|(_, lo, hi)| (0..3).all(|k| lo[k] <= c[k] && c[k] <= hi[k]))
            .map(|(m, _, _)| *m)
            .unwrap_or_else(|| {
                fell_through.push(piece.clone());
                default_member
            })
    };
    // The faces are faceted one by one, so seams between them may not share
    // corners: put such corners into the neighbour's edge first.
    let raw_check = check_mesh(&fill.triangles);
    let (healed, healed_normals, inserted) = heal_cracks(&fill.triangles, &fill.normals, rule.heal);
    let fused_check = check_mesh(&healed);
    if let Ok(dir) = std::env::var("SOLIDTOGLB_DUMP") {
        let dump = |name: &str, tris: &[acadrust::types::Vector3]| {
            let text: String = open_edges(tris)
                .iter()
                .map(|(a, b)| format!("{} {} {} {} {} {}\n", a.x, a.y, a.z, b.x, b.y, b.z))
                .collect();
            std::fs::write(Path::new(&dir).join(format!("{label}-{name}.txt")), text).unwrap();
        };
        dump("open-raw", &fill.triangles);
        dump("open-healed", &healed);
    }
    let split = split_into_members(
        &healed,
        &healed_normals,
        &planes,
        rule.members.len(),
        rule.tolerance,
        &mut assign,
    );
    let rule = ctx.split.as_ref().unwrap();
    if let Ok(dir) = std::env::var("SOLIDTOGLB_DUMP") {
        let text: String = split
            .pieces
            .iter()
            .map(|(p, m)| {
                format!(
                    "{} x {:.3}..{:.3} y {:.3}..{:.3} z {:.3}..{:.3} t {} v {:.3}\n",
                    rule.members[*m], p.min[0], p.max[0], p.min[1], p.max[1], p.min[2], p.max[2], p.triangles, p.volume
                )
            })
            .collect();
        std::fs::write(Path::new(&dir).join(format!("{label}-pieces.txt")), text).unwrap();
        for (name, (tris, _)) in rule.members.iter().zip(&split.members) {
            let text: String = open_edges(tris)
                .iter()
                .map(|(a, b)| format!("{} {} {} {} {} {}\n", a.x, a.y, a.z, b.x, b.y, b.z))
                .collect();
            std::fs::write(Path::new(&dir).join(format!("{label}-open-{name}.txt")), text).unwrap();
        }
    }
    let mut log = vec![format!(
        "  {label} solid #{:X} split: {} triangles, open {} / non-manifold {} edges as faceted; {inserted} seam corners put in -> open {} / non-manifold {} / flipped {} edges, volume {:.3} mm3; {} pieces, {} cap pairs rejoined, {} failed caps",
        fused.value(),
        raw_check.triangles,
        raw_check.open_edges,
        raw_check.nonmanifold_edges,
        fused_check.open_edges,
        fused_check.nonmanifold_edges,
        fused_check.inconsistent_edges,
        fused_check.volume,
        split.pieces.len(),
        split.cancelled_pairs,
        split.failed_caps
    )];
    for piece in &fell_through {
        log.push(format!(
            "    piece to default {}: x {:.2}..{:.2} y {:.2}..{:.2} z {:.2}..{:.2}, {} triangles",
            rule.members[default_member],
            piece.min[0],
            piece.max[0],
            piece.min[1],
            piece.max[1],
            piece.min[2],
            piece.max[2],
            piece.triangles
        ));
    }
    let code = ctx.options.unit_override.unwrap_or(doc.header.insertion_units);
    let (metres_per_unit, unit) = insunits_metres(code).unwrap_or((0.001, "millimeters"));
    let scene_options = SceneGlbOptions {
        metres_per_unit,
        source_unit: unit.to_string(),
        insunits: code,
        base_point: doc.header.model_space_insertion_base,
        chord_tolerance: ctx.options.chord_tolerance,
        close_gaps: ctx.options.close_gaps,
        ..SceneGlbOptions::default()
    };
    // Every written solid is healed once more: needle triangles from the cut
    // fans (and the drawing's own) go, their T-junctions close. The GLB
    // writer would drop the needles and leave the crack.
    let finish = |triangles: &[acadrust::types::Vector3], normals: &[acadrust::types::Vector3]| {
        let (t, n, _) = heal_cracks(triangles, normals, 1e-4);
        (t, n)
    };
    let mut sum = 0.0;
    let mut out = Vec::new();
    let mut solids_out: Vec<(String, Vec<acadrust::types::Vector3>, Vec<acadrust::types::Vector3>, &acadrust::render::Fill)> = rule
        .members
        .iter()
        .zip(split.members)
        .map(|(name, (t, n))| (name.clone(), t, n, fill))
        .collect();
    let members_count = solids_out.len();
    let mut extra = 0;
    for (handle, _) in &solids {
        if *handle == fused {
            continue;
        }
        extra += 1;
        let name = if extra == 1 { rule.others.clone() } else { format!("{}{extra}", rule.others) };
        let other = scene
            .fills
            .iter()
            .find(|f| f.source.selection_handle() == *handle && !f.normals.is_empty())
            .expect("other solid's fill");
        log.push(format!("    {name} = solid #{:X}, not split", handle.value()));
        solids_out.push((name, other.triangles.clone(), other.normals.clone(), other));
    }
    for (i, (name, raw, raw_normals, source)) in solids_out.into_iter().enumerate() {
        let (triangles, normals) = finish(&raw, &raw_normals);
        let check = check_mesh(&triangles);
        if i < members_count {
            sum += check.volume;
        }
        log.push(format!(
            "    {name}: {} triangles, open {} / non-manifold {} / flipped {} edges, volume {:.3} mm3, x {:.2}..{:.2} y {:.2}..{:.2} z {:.2}..{:.2}",
            check.triangles,
            check.open_edges,
            check.nonmanifold_edges,
            check.inconsistent_edges,
            check.volume,
            check.min[0],
            check.max[0],
            check.min[1],
            check.max[1],
            check.min[2],
            check.max[2]
        ));
        if triangles.is_empty() {
            continue;
        }
        let mut part = source.clone();
        part.triangles = triangles;
        part.normals = normals;
        part.analytic = None;
        let mut one = scene.clone();
        one.fills = vec![part];
        out.push((name.clone(), scene_to_glb(&one, &scene_options)));
    }
    log.push(format!("    members sum {sum:.3} mm3 (fused {:.3})", fused_check.volume));
    ctx.log.extend(log);
    Some(out)
}

fn part(ctx: &mut Ctx, name: &str, at: Vector3, extras: Value) -> Option<AssemblyNode> {
    part_split(ctx, name, at, extras).map(|(node, _)| node)
}

type Box3 = ([f64; 3], [f64; 3]);

/// One part drawing as a node with one child per solid, and each solid's
/// bounding box in the product frame (mm).
fn part_split(ctx: &mut Ctx, name: &str, at: Vector3, extras: Value) -> Option<(AssemblyNode, Vec<Box3>)> {
    let label = name.trim_end_matches(".dwg");
    let dwg = ctx.subs.join(label).join(".dwg");
    let doc = match acadrust::DwgReader::from_file(&dwg).and_then(|mut r| r.read()) {
        Ok(doc) => doc,
        Err(e) => {
            ctx.log.push(format!("  {name}: cannot read {}: {e}", dwg.display()));
            return None;
        }
    };
    // Named solids: split members, or one per entity (`#<handle>`) as before.
    let solids: Vec<(String, acadrust::io::export::gltf::GlbExport)> = match split_part(ctx, &doc, label) {
        Some(parts) => parts,
        None => export_document_by_entity(&doc, &ctx.options)
            .into_iter()
            .map(|(handle, export)| (format!("{:X}", handle.value()), export))
            .collect(),
    };
    let triangles: usize = solids.iter().map(|(_, p)| p.report.triangle_count).sum();
    ctx.log.push(format!(
        "  {label} at ({}, {}, {}): {} solids, {triangles} triangles",
        at.x,
        at.y,
        at.z,
        solids.len()
    ));
    let boxes: Vec<Box3> = solids
        .iter()
        .map(|(_, e)| {
            let (lo, hi) = e.report.bbox_mm.unwrap_or(([0.0; 3], [0.0; 3]));
            let shift = [at.x, at.y, at.z];
            ([0, 1, 2].map(|k| lo[k] + shift[k]), [0, 1, 2].map(|k| hi[k] + shift[k]))
        })
        .collect();
    let node = AssemblyNode {
        name: label.to_string(),
        translation: gltf_translation(at, 0.001),
        extras: Some(extras),
        children: solids
            .into_iter()
            .map(|(suffix, export)| AssemblyNode {
                name: format!("{label}#{suffix}"),
                glb: Some(export.glb),
                ..AssemblyNode::default()
            })
            .collect(),
        ..AssemblyNode::default()
    };
    Some((node, boxes))
}

fn group(name: &str, children: Vec<AssemblyNode>) -> AssemblyNode {
    AssemblyNode {
        name: name.to_string(),
        children,
        ..AssemblyNode::default()
    }
}

struct Variant {
    name: String,
    extras: Value,
    fixed: Vec<AssemblyNode>,
    moving: Vec<AssemblyNode>,
    moving_group: &'static str,
    /// The product's own motion, when its parts tell it.
    motion: Option<Motion>,
}

/// How the moving group opens, in drawing millimetres and Z-up axes. A
/// tryout guess: the drawings carry no pivots or travel.
#[derive(Clone, Copy)]
enum Motion {
    /// Slide along `direction` by `travel` mm.
    Slide { direction: Vector3, travel: f64 },
    /// Turn by `angle` degrees about `axis` through `pivot`.
    Turn { pivot: Vector3, axis: Vector3, angle: f64 },
}

const DOOR_THICKNESS: f64 = 18.0;

fn motion(variant: &Variant) -> Motion {
    if let Some(motion) = variant.motion {
        return motion;
    }
    match variant.extras["family"].as_str() {
        Some("rail") => Motion::Slide {
            direction: Vector3::new(0.0, -1.0, 0.0),
            travel: variant.extras["depth_mm"].as_f64().unwrap_or(400.0),
        },
        // Plate on the side panel (x = 0), cup in the door behind y = 0:
        // the door swings out about a vertical axis at its outer face.
        Some("hinge") => Motion::Turn {
            pivot: Vector3::new(0.0, -DOOR_THICKNESS, 0.0),
            axis: Vector3::new(0.0, 0.0, 1.0),
            angle: -100.0,
        },
        // Lift-up: the door turns up and out about the top front edge.
        _ => Motion::Turn {
            pivot: Vector3::new(0.0, 0.0, 0.0),
            axis: Vector3::new(1.0, 0.0, 0.0),
            angle: -100.0,
        },
    }
}

/// The moving group with its motion: a drawer node that slides, or a pivot
/// node (at the pivot) holding the door group (offset back), which turns.
/// Returns the node and the animation to add for it.
fn moving_group(name: &'static str, parts: Vec<AssemblyNode>, motion: &Motion) -> (AssemblyNode, Clip) {
    let to_gltf = |v: Vector3| gltf_translation(v, 0.001);
    match *motion {
        Motion::Slide { direction, travel } => {
            let end = to_gltf(direction * travel);
            let node = AssemblyNode {
                name: name.to_string(),
                extras: Some(json!({
                    "motion": "slide",
                    "direction_gltf": to_gltf(direction * 1000.0),
                    "travel_mm": travel,
                    "tryout": "travel and direction are guesses; the drawings carry none",
                })),
                children: parts,
                ..AssemblyNode::default()
            };
            (node, Clip { node: name.to_string(), translation: Some(end), rotation: None })
        }
        Motion::Turn { pivot, axis, angle } => {
            let axis_gltf = to_gltf(axis * 1000.0);
            let half = angle.to_radians() / 2.0;
            let quaternion = [axis_gltf[0] * half.sin(), axis_gltf[1] * half.sin(), axis_gltf[2] * half.sin(), half.cos()];
            let pivot_name = format!("{name}_pivot");
            let node = AssemblyNode {
                name: pivot_name.clone(),
                translation: to_gltf(pivot),
                extras: Some(json!({
                    "motion": "turn",
                    "pivot_mm": [pivot.x, pivot.y, pivot.z],
                    "axis_gltf": axis_gltf,
                    "angle_deg": angle,
                    "tryout": "pivot, axis and angle are guesses; the drawings carry none",
                })),
                children: vec![AssemblyNode {
                    name: name.to_string(),
                    translation: to_gltf(pivot * -1.0),
                    children: parts,
                    ..AssemblyNode::default()
                }],
                ..AssemblyNode::default()
            };
            (node, Clip { node: pivot_name, translation: None, rotation: Some(quaternion) })
        }
    }
}

/// An "open" clip, 0 s closed to 1 s open, on one node.
struct Clip {
    node: String,
    translation: Option<[f64; 3]>,
    rotation: Option<[f64; 4]>,
}

fn u32_at(b: &[u8], o: usize) -> usize {
    u32::from_le_bytes(b[o..o + 4].try_into().unwrap()) as usize
}

/// Add `clip` to a GLB: keyframes appended to the BIN chunk.
fn add_clip(glb: &[u8], clip: &Clip) -> Vec<u8> {
    let json_len = u32_at(glb, 12);
    let mut json: Value = serde_json::from_slice(&glb[20..20 + json_len]).unwrap();
    // Nothing to animate (no parts read): leave the GLB as it is.
    if json.get("bufferViews").is_none() {
        return glb.to_vec();
    }
    let mut bin = if 20 + json_len < glb.len() { glb[20 + json_len + 8..].to_vec() } else { Vec::new() };
    let node = json["nodes"].as_array().unwrap().iter().position(|n| n["name"] == clip.node.as_str()).expect("clip node");
    let mut push = |json: &mut Value, values: &[f32], kind: &str, bounds: bool| -> usize {
        while bin.len() % 4 != 0 {
            bin.push(0);
        }
        let offset = bin.len();
        for v in values {
            bin.extend(v.to_le_bytes());
        }
        let views = json["bufferViews"].as_array_mut().unwrap();
        views.push(json!({ "buffer": 0, "byteOffset": offset, "byteLength": values.len() * 4 }));
        let view = views.len() - 1;
        let width = match kind { "SCALAR" => 1, "VEC3" => 3, _ => 4 };
        let mut accessor = json!({ "bufferView": view, "componentType": 5126, "count": values.len() / width, "type": kind });
        if bounds {
            let (lo, hi) = values.iter().fold((f32::MAX, f32::MIN), |(l, h), v| (l.min(*v), h.max(*v)));
            accessor["min"] = json!([lo]);
            accessor["max"] = json!([hi]);
        }
        let accessors = json["accessors"].as_array_mut().unwrap();
        accessors.push(accessor);
        accessors.len() - 1
    };
    let times = push(&mut json, &[0.0, 1.0], "SCALAR", true);
    let (path, output) = match (clip.translation, clip.rotation) {
        (Some(t), _) => ("translation", push(&mut json, &[0.0, 0.0, 0.0, t[0] as f32, t[1] as f32, t[2] as f32], "VEC3", false)),
        (_, Some(q)) => ("rotation", push(&mut json, &[0.0, 0.0, 0.0, 1.0, q[0] as f32, q[1] as f32, q[2] as f32, q[3] as f32], "VEC4", false)),
        #[expect(clippy::unreachable, reason = "every clip moves or turns its part")]
        _ => unreachable!(),
    };
    json["animations"] = json!([{
        "name": "open",
        "samplers": [{ "input": times, "output": output, "interpolation": "LINEAR" }],
        "channels": [{ "sampler": 0, "target": { "node": node, "path": path } }],
    }]);
    json["buffers"] = json!([{ "byteLength": bin.len() }]);
    let mut json_bytes = serde_json::to_vec(&json).unwrap();
    while json_bytes.len() % 4 != 0 {
        json_bytes.push(b' ');
    }
    while bin.len() % 4 != 0 {
        bin.push(0);
    }
    let mut out = Vec::new();
    out.extend(0x4654_6C67u32.to_le_bytes());
    out.extend(2u32.to_le_bytes());
    out.extend(((12 + 8 + json_bytes.len() + 8 + bin.len()) as u32).to_le_bytes());
    out.extend((json_bytes.len() as u32).to_le_bytes());
    out.extend(0x4E4F_534Au32.to_le_bytes());
    out.extend(&json_bytes);
    out.extend((bin.len() as u32).to_le_bytes());
    out.extend(0x004E_4942u32.to_le_bytes());
    out.extend(&bin);
    out
}

/// Parts listed in a Sub's nested arrays (`subrails` or `items`).
fn sub_parts(ctx: &mut Ctx, sub: &Value, key: &str, base: Vector3) -> (Vec<AssemblyNode>, Vec<AssemblyNode>) {
    let (mut fixed, mut moving) = (Vec::new(), Vec::new());
    let items: Vec<Value> = sub[key]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g.as_array().cloned().unwrap_or_default())
        .collect();
    for item in items {
        if item["enabled"] == false {
            continue;
        }
        let is_fixed = item["isFixed"] == true;
        let at = base + point(&item["insertionPoint"]);
        let name = item["name"].as_str().unwrap_or("").to_string();
        let Some(node) = part(ctx, &name, at, json!({ "isFixed": is_fixed })) else {
            continue;
        };
        if is_fixed {
            fixed.push(node);
        } else {
            moving.push(node);
        }
    }
    (fixed, moving)
}

/// A hinge's parts split by its own frame, and its door motion.
///
/// The drawings do not share a frame (right-hand hinges are the left-hand ones turned
/// 90°), and the isFixed flags disagree between families. So the frame is
/// read from the hardware: the mounting plate (every part but the boss)
/// lies on the side panel, its thin horizontal axis is the panel normal and
/// the other horizontal axis points to the front; the cup (the boss solid
/// with the tallest flange) is on the front side. Boss solids beyond the
/// plate on that side are in the door and turn with it; the rest of the
/// boss (arm, links) and the plate stay on the cabinet. The door turns
/// 100° about a vertical axis at its outer face, away from the cabinet.
fn hinge_parts(
    ctx: &mut Ctx,
    sub: &Value,
    base: Vector3,
) -> (Vec<AssemblyNode>, Vec<AssemblyNode>, Option<Motion>) {
    let items: Vec<Value> = sub["items"]
        .as_array()
        .into_iter()
        .flatten()
        .flat_map(|g| g.as_array().cloned().unwrap_or_default())
        .filter(|item| item["enabled"] != false)
        .collect();
    let mut parts = Vec::new();
    for item in items {
        let is_fixed = item["isFixed"] == true;
        let name = item["name"].as_str().unwrap_or("").to_string();
        let at = base + point(&item["insertionPoint"]);
        if let Some((node, boxes)) = part_split(ctx, &name, at, json!({ "isFixed": is_fixed })) {
            parts.push((name.to_uppercase().contains("BOSS"), is_fixed, node, boxes));
        }
    }
    let union = |boxes: &mut dyn Iterator<Item = &Box3>| {
        boxes.fold(None, |acc: Option<Box3>, (lo, hi)| {
            Some(match acc {
                None => (*lo, *hi),
                Some((a, b)) => ([0, 1, 2].map(|k| a[k].min(lo[k])), [0, 1, 2].map(|k| b[k].max(hi[k]))),
            })
        })
    };
    // Separate arm parts stay on the cabinet but are not the plate.
    let plate = union(
        &mut parts
            .iter()
            .filter(|p| !p.0 && !p.2.name.to_uppercase().contains("ARM"))
            .flat_map(|p| p.3.iter()),
    );
    let cup = parts
        .iter()
        .filter(|p| p.0)
        .flat_map(|p| p.3.iter())
        .max_by(|a, b| (a.1[2] - a.0[2]).total_cmp(&(b.1[2] - b.0[2])))
        .copied();
    let (Some((pl, ph)), Some((cl, ch))) = (plate, cup) else {
        // Not a boss-and-plate hinge: follow the flags.
        let (mut fixed, mut moving) = (Vec::new(), Vec::new());
        for (_, is_fixed, node, _) in parts {
            if is_fixed { fixed.push(node) } else { moving.push(node) }
        }
        return (fixed, moving, None);
    };
    let side = if ph[0] - pl[0] <= ph[1] - pl[1] { 0 } else { 1 };
    let front = 1 - side;
    let side_sign = if (pl[side] + ph[side]) / 2.0 < 0.0 { -1.0 } else { 1.0 };
    let front_sign = if (cl[front] + ch[front]) / 2.0 < (pl[front] + ph[front]) / 2.0 { -1.0 } else { 1.0 };
    let in_door = |(lo, hi): &Box3| {
        let centre = (lo[front] + hi[front]) / 2.0;
        if front_sign < 0.0 { centre < pl[front] } else { centre > ph[front] }
    };
    let (mut fixed, mut moving) = (Vec::new(), Vec::new());
    for (boss, is_fixed, mut node, boxes) in parts {
        if !boss {
            fixed.push(node);
            continue;
        }
        let children = std::mem::take(&mut node.children);
        let (door, stay): (Vec<_>, Vec<_>) = children.into_iter().zip(boxes).partition(|(_, b)| in_door(b));
        if !stay.is_empty() {
            fixed.push(AssemblyNode {
                name: if door.is_empty() { node.name.clone() } else { format!("{}_arm", node.name) },
                translation: node.translation,
                extras: Some(json!({ "isFixed": is_fixed, "stays": "arm and links stay on the plate (tryout: no hinge linkage)" })),
                children: stay.into_iter().map(|(n, _)| n).collect(),
                ..AssemblyNode::default()
            });
        }
        node.children = door.into_iter().map(|(n, _)| n).collect();
        if !node.children.is_empty() {
            moving.push(node);
        }
    }
    // Swing the side direction (into the cabinet) toward the front.
    let mut side_dir = [0.0; 2];
    side_dir[side] = side_sign;
    let mut front_dir = [0.0; 2];
    front_dir[front] = front_sign;
    let turn = side_dir[0] * front_dir[1] - side_dir[1] * front_dir[0];
    let mut pivot = [0.0; 3];
    pivot[front] = front_sign * DOOR_THICKNESS;
    let motion = Motion::Turn {
        pivot: Vector3::new(pivot[0], pivot[1], pivot[2]),
        axis: Vector3::new(0.0, 0.0, 1.0),
        angle: 100.0 * turn.signum(),
    };
    (fixed, moving, Some(motion))
}

fn rails(ctx: &mut Ctx, main_name: &str, main: &Value) -> Vec<Variant> {
    let mut out = Vec::new();
    for block in main["sideBlocks"].as_array().into_iter().flatten() {
        let name = block["name"].as_str().unwrap_or("");
        if name.is_empty() {
            continue;
        }
        ctx.log.push(format!(" {name}"));
        let Ok(sub) = read_json(&ctx.subs.join(name).join(".json")) else {
            ctx.log.push("  no sub json".into());
            continue;
        };
        let (fixed, moving) = sub_parts(ctx, &sub, "subrails", point(&block["insertionPoint"]));
        out.push(Variant {
            name: name.to_string(),
            extras: json!({
                "family": "rail",
                "main": main_name,
                "depth_mm": block["depth"].as_str().and_then(|d| d.parse::<f64>().ok()),
                "default": block["enabled"] == true,
            }),
            fixed,
            moving,
            moving_group: "drawer",
            motion: None,
        });
    }
    out
}

fn hinges(ctx: &mut Ctx, main_name: &str, main: &Value) -> Vec<Variant> {
    let mut out = Vec::new();
    for item in main["items"].as_array().into_iter().flatten() {
        let name = item["name"].as_str().unwrap_or("");
        if name.is_empty() || item["enabled"] == false {
            continue;
        }
        ctx.log.push(format!(" {name}"));
        let Ok(sub) = read_json(&ctx.subs.join(name).join(".json")) else {
            ctx.log.push("  no sub json".into());
            continue;
        };
        let (fixed, moving, motion) = hinge_parts(ctx, &sub, point(&item["insertionPoint"]));
        out.push(Variant {
            name: name.to_string(),
            extras: json!({ "family": "hinge", "main": main_name, "parameters": main["parameters"] }),
            fixed,
            moving,
            moving_group: "door",
            motion,
        });
    }
    out
}

fn lifts(ctx: &mut Ctx, main_name: &str, main: &Value) -> Vec<Variant> {
    let (mut fixed, mut moving) = (Vec::new(), Vec::new());
    let mut blocks: Vec<(Value, &str)> = main["sideBlocks"]
        .as_array()
        .cloned()
        .unwrap_or_default()
        .into_iter()
        .map(|b| (b, "sideBlock"))
        .collect();
    blocks.push((main["stabilizer"].clone(), "stabilizer"));
    for (block, role) in blocks {
        let name = block["name"].as_str().unwrap_or("").to_string();
        if name.is_empty() {
            continue;
        }
        let follow = block["followDoor"] == true;
        let extras = json!({
            "role": role,
            "followDoor": follow,
            "isFixed": block["isFixed"],
            "useOriginal": block["useOriginal"],
            "useMirrored": block["useMirrored"],
        });
        if let Some(node) = part(ctx, &name, point(&block["insertionPoint"]), extras) {
            if follow {
                moving.push(node)
            } else {
                fixed.push(node)
            }
        }
    }
    vec![Variant {
        name: main_name.to_string(),
        extras: json!({ "family": "lift", "main": main_name, "doorLayout": main["doorLayout"] }),
        fixed,
        moving,
        moving_group: "door",
        motion: None,
    }]
}

fn main() {
    let mut args: Vec<String> = std::env::args().skip(1).collect();
    let mut close_gaps = Some(2.0);
    if let Some(i) = args.iter().position(|a| a == "--close-gaps") {
        close_gaps = args
            .get(i + 1)
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| *v > 0.0);
        args.drain(i..(i + 2).min(args.len()));
    }
    let mut chord_tolerance = None;
    if let Some(i) = args.iter().position(|a| a == "--tolerance") {
        chord_tolerance = args
            .get(i + 1)
            .and_then(|v| v.parse().ok())
            .filter(|v: &f64| v.is_finite() && *v > 0.0);
        args.drain(i..(i + 2).min(args.len()));
    }
    let mut rules = Value::Null;
    if let Some(i) = args.iter().position(|a| a == "--split-rules") {
        let path = PathBuf::from(args.get(i + 1).expect("--split-rules <file>"));
        rules = read_json(&path).unwrap_or_else(|e| panic!("{e}"));
        args.drain(i..i + 2);
    }
    let out_dir = PathBuf::from(args.pop().expect("usage: solidtoglb <Main folder>... <out dir>"));
    std::fs::create_dir_all(&out_dir).unwrap();
    for main_dir in args.iter().map(PathBuf::from) {
        let main_name = main_dir.file_name().unwrap().to_string_lossy().to_string();
        let family_dir = main_dir
            .parent()
            .and_then(Path::parent)
            .expect("<family>/Mains/<name>");
        let family = family_dir.file_name().unwrap().to_string_lossy().to_string();
        let mut ctx = Ctx {
            subs: family_dir.join("Subs"),
            options: GlbOptions {
                chord_tolerance,
                close_gaps,
                ..GlbOptions::default()
            },
            log: vec![format!("{family}/{main_name}")],
            split: split_rule(&rules, &main_name),
        };
        let main = match read_json(&main_dir.join(".json")) {
            Ok(v) => v,
            Err(e) => {
                println!("{e}");
                continue;
            }
        };
        let variants = match family.as_str() {
            "Rails" => rails(&mut ctx, &main_name, &main),
            "Hinges" => hinges(&mut ctx, &main_name, &main),
            "LiftSystems" => lifts(&mut ctx, &main_name, &main),
            other => {
                println!("{other}: unsupported family");
                continue;
            }
        };
        let dir = out_dir.join(&family);
        std::fs::create_dir_all(&dir).unwrap();
        for mut variant in variants {
            let (nf, nm) = (variant.fixed.len(), variant.moving.len());
            let how = motion(&variant);
            let moving = std::mem::take(&mut variant.moving);
            let (moving, clip) = moving_group(variant.moving_group, moving, &how);
            let root = AssemblyNode {
                name: variant.name.clone(),
                extras: Some(variant.extras),
                children: vec![group("carcass", std::mem::take(&mut variant.fixed)), moving],
                ..AssemblyNode::default()
            };
            match assemble_glb(&root).map(|bytes| add_clip(&bytes, &clip)) {
                Ok(bytes) => {
                    let path = dir.join(format!("{}.glb", variant.name));
                    std::fs::write(&path, &bytes).unwrap();
                    ctx.log.push(format!(
                        " -> {} ({} KB, {nf} fixed / {nm} {} parts)",
                        path.display(),
                        bytes.len() / 1024,
                        variant.moving_group
                    ));
                }
                Err(e) => ctx.log.push(format!(" !! {}: {e}", variant.name)),
            }
        }
        println!("{}", ctx.log.join("\n"));
    }
}
