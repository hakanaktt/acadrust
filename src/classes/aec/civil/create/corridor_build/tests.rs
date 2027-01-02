use super::*;
use super::super::super::corridor::{AppliedSubassembly, CorridorLink, CorridorPoint, CorridorSurfaceDefinition, RegionFrequency, RegionTarget, TargetKind};
use super::super::{add_alignment, add_assembly, add_corridor_with, add_pkt_subassembly, add_profile, PktSource};
use crate::classes::aec::civil::pkt::PktSide;
use crate::classes::ToolsetEntity;
use crate::io::dwg::{DwgReader, DwgWriter};
use crate::types::{DxfVersion, Vector2};

fn files() -> Vec<std::path::PathBuf> {
    std::env::var("ACADRUST_CORRIDORS").unwrap().split(';').flat_map(|f| std::fs::read_dir(f).unwrap()).map(|f| f.unwrap().path()).collect()
}

fn built(doc: &CadDocument) -> Vec<Handle> {
    doc.entities().map(|e| e.common().handle).filter(|h| arch(doc, *h).is_some_and(|a| a.dxf_name == "AECC_CORRIDOR" && !a.corridor_sections().is_empty())).collect()
}

/// What the application built, as a rebuild gives it.
fn build_of(a: &ToolsetEntity) -> CorridorBuild {
    let v = read(a).unwrap();
    let mut lines = Vec::new();
    for (baseline, line) in v.baselines.iter().enumerate() {
        for l in &line.lines {
            for run in &l.runs {
                for piece in run.split_inclusive(|p| p.last) {
                    let points = piece.iter().map(|p| (p.station, Vector3::new(p.at[0], p.at[1], p.at[2]))).collect();
                    lines.push(CorridorLine { baseline, code: l.code.clone(), points });
                }
            }
        }
    }
    let [a0, a1, a2, b0, b1, b2] = v.extents;
    CorridorBuild { sections: a.corridor_sections(), lines, extents: [Vector3::new(a0, a1, a2), Vector3::new(b0, b1, b2)] }
}

/// Where two records differ.
fn differences(was: &Record, now: &Record) -> BTreeMap<String, usize> {
    let mut n = BTreeMap::new();
    let mut note = |what: &str, differs: bool| if differs { *n.entry(what.to_string()).or_insert(0) += 1 };
    note("word", was.word != now.word);
    note("keys", was.keys != now.keys);
    note("texts", was.texts != now.texts);
    note("head refs", was.head_refs != now.head_refs);
    note("codes", was.codes.iter().map(|c| &c.text).ne(now.codes.iter().map(|c| &c.text)));
    note("code styles", was.codes != now.codes);
    note("surfaces", was.surfaces != now.surfaces);
    note("outlines", was.outlines != now.outlines);
    note("around", (was.maximum_side, was.rebuild, was.layout, was.count_bits, was.around, was.guid, was.four) != (now.maximum_side, now.rebuild, now.layout, now.count_bits, now.around, now.guid, now.four));
    note("extents", was.extents != now.extents);
    note("tail", was.tail != now.tail || was.tail_refs != now.tail_refs);
    for (b, c) in was.baselines.iter().zip(&now.baselines) {
        note("baseline", (b.feature_line, b.alignment, b.profile, b.lead, b.form, b.guid, &b.name, &b.stations) != (c.feature_line, c.alignment, c.profile, c.lead, c.form, c.guid, &c.name, &c.stations));
        note("baseline id", b.id != c.id);
        for (l, m) in b.lines.iter().zip(&c.lines) {
            let sorted = |l: &Lines| {
                let mut all: Vec<String> = l.runs.iter().flatten().map(|p| format!("{p:?}")).collect();
                all.sort();
                all
            };
            note("line code", l.code != m.code);
            note("line runs", l.runs.len() != m.runs.len());
            note("line points", sorted(l) != sorted(m));
        }
        for (r, s) in b.regions.iter().zip(&c.regions) {
            let head = |r: &Region| Region { stations: Vec::new(), id: [0; 16], locks: [[0; 16]; 2], entries: Vec::new(), ..r.clone() };
            note("region", head(r) != head(s));
            note("region id", r.id != s.id || r.locks != s.locks);
            note("region targets", r.entries != s.entries);
            note("stations", r.stations.len() != s.stations.len());
            for (p, q) in r.stations.iter().zip(&s.stations) {
                let head = |s: &Station| Station { applied: Vec::new(), ..s.clone() };
                note("station", head(p) != head(q));
                note("applied", p.applied.len() != q.applied.len());
                for (a, b) in p.applied.iter().zip(&q.applied) {
                    note("applied to", a.subassembly != b.subassembly || a.end != b.end);
                    let near = |a: &Point, b: &Point| a.codes == b.codes && a.number == b.number && a.at.iter().zip(&b.at).all(|(x, y)| (x - y).abs() < 1e-6);
                    note("points", a.points.len() != b.points.len() || !a.points.iter().zip(&b.points).all(|(a, b)| near(a, b)));
                    note("links", a.links != b.links);
                    note("shapes", a.shapes != b.shapes);
                    note("parameters", a.parameters != b.parameters);
                    note("words", a.words != b.words);
                }
            }
        }
    }
    n
}

/// The same sections, points to a micrometre.
fn near(a: &[CorridorSection], b: &[CorridorSection]) -> bool {
    a.len() == b.len()
        && a.iter().zip(b).all(|(a, b)| {
            (a.baseline, a.region, a.station, a.subassemblies.len()) == (b.baseline, b.region, b.station, b.subassemblies.len())
                && a.subassemblies.iter().zip(&b.subassemblies).all(|(a, b)| {
                    (a.subassembly, a.parent, a.parent_point, &a.links, &a.shapes, a.points.len()) == (b.subassembly, b.parent, b.parent_point, &b.links, &b.shapes, b.points.len())
                        && a.points.iter().zip(&b.points).all(|(a, b)| a.codes == b.codes && [a.station - b.station, a.offset - b.offset, a.elevation - b.elevation].iter().all(|d| d.abs() < 1e-6))
                })
        })
}

/// The regions' targets of subassemblies their assemblies still hold.
fn held_targets(doc: &CadDocument, def: &CorridorDefinition) -> CorridorDefinition {
    let mut def = def.clone();
    for r in def.baselines.iter_mut().flat_map(|b| &mut b.regions) {
        let held = super::super::corridor::read_assembly(arch(doc, Handle::new(r.assembly)).unwrap()).unwrap().subassemblies;
        r.targets.retain(|t| held.iter().any(|n| n.0 == t.subassembly));
    }
    def
}

/// Runs `check` on each built corridor of the drawings, each with a copy of
/// its drawing.
fn each_built(check: impl Fn(&std::path::Path, &mut CadDocument, Handle) + Sync) {
    let next = std::sync::atomic::AtomicUsize::new(0);
    let files = files();
    std::thread::scope(|scope| {
        for _ in 0..5 {
            scope.spawn(|| {
                while let Some(path) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                    let doc = DwgReader::from_file(path).unwrap().read().unwrap();
                    let (built, at) = (built(&doc), std::sync::atomic::AtomicUsize::new(0));
                    std::thread::scope(|scope| {
                        for _ in 0..built.len().min(3) {
                            scope.spawn(|| {
                                let mut doc = doc.clone();
                                while let Some(h) = built.get(at.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                                    check(path, &mut doc, *h);
                                }
                            });
                        }
                    });
                }
            });
        }
    });
}

/// The application's built corridors are written again from their own
/// sections, with their definition and with changed ones.
#[test]
#[ignore = "needs drawings: folders in ACADRUST_CORRIDORS, separated by ;"]
fn sections_of_drawings_are_written() {
    each_built(|path, doc, h| {
        let a = arch(doc, h).unwrap().clone();
        let (def, was, build) = (a.corridor_definition().unwrap(), read(&a).unwrap(), build_of(&a));
        let differ = |doc: &CadDocument, h: Handle| differences(&was, &read(arch(doc, h).unwrap()).unwrap());
        let is = |doc: &CadDocument, h: Handle, def: &CorridorDefinition, sections: &[CorridorSection]| {
            let a = arch(doc, h).unwrap();
            assert!(a.corridor_definition().as_ref() == Some(def), "{path:?} {h:?} definition");
            assert!(near(&a.corridor_sections(), sections), "{path:?} {h:?} sections");
        };
        set_built_corridor(doc, h, &def, &build).unwrap();
        is(doc, h, &def, &build.sections);
        // Pieces of a line the application keeps in one run.
        let found = differ(doc, h);
        assert!(found.keys().all(|k| k == "line runs"), "{path:?} {h:?} {found:?}");

        // The surfaces it made, from the triangles they hold.
        for surface in def.surfaces.iter().map(|s| Handle::new(s.surface)).filter(|s| !s.is_null()) {
            if arch(doc, surface).is_none() {
                continue;
            }
            let read = |doc: &CadDocument| {
                let a = arch(doc, surface).unwrap();
                let (data, start, end) = a.main_stream().unwrap();
                let bit = |p: usize| data[p / 8] >> (7 - p % 8) & 1 == 1;
                let (from, to) = crate::classes::aec::civil::tin::triangulation_span(data, start, end).unwrap_or_else(|| panic!("{path:?} {surface:?} is not read"));
                let around: Vec<bool> = (start..from).chain(to..end).map(bit).collect();
                (a.decode().strings, (a.tin_definitions().unwrap(), a.typed_handles(), around), a.tin_surface().unwrap())
            };
            let (name, definitions, tin) = read(doc);
            super::super::set_tin_surface_stored_triangles(doc, surface, &tin).unwrap();
            let now = read(doc);
            assert!((&now.0, &now.1) == (&name, &definitions), "{path:?} {surface:?}");
            assert!(now.2.visible_triangles().eq(tin.visible_triangles()), "{path:?} {surface:?} triangles");
        }

        // Everything but the regions' ranges.
        let def = held_targets(doc, &def);
        let mut new = def.clone();
        new.name.push_str(" 2");
        new.rebuild_automatic = !def.rebuild_automatic;
        for region in new.baselines.iter_mut().flat_map(|b| &mut b.regions) {
            region.name.push_str(" 2");
            region.frequency.along_tangents += 1.0;
            region.targets.pop();
        }
        set_built_corridor(doc, h, &new, &build).unwrap();
        is(doc, h, &new, &build.sections);

        // The first region in two.
        let mut new = def.clone();
        let at = build.sections.iter().filter(|s| s.region == 0).nth(1).unwrap().station;
        let mut second = new.baselines[0].regions[0].clone();
        (second.start, second.name) = (at, "Another".into());
        new.baselines[0].regions[0].end = at;
        new.baselines[0].regions.insert(1, second);
        let mut split = build.clone();
        for s in &mut split.sections {
            s.region += usize::from(s.region > 0 || s.station >= at);
        }
        set_built_corridor(doc, h, &new, &split).unwrap_or_else(|e| panic!("{path:?} {h:?} {e}"));
        is(doc, h, &new, &split.sections);

        // A new corridor of the same definition.
        let new = CorridorDefinition { name: "Another".into(), geometry_lock: false, boundaries: Vec::new(), ..def };
        let h = add_corridor_with(doc, &new, None).unwrap();
        let mut new = arch(doc, h).unwrap().corridor_definition().unwrap();
        set_built_corridor(doc, h, &new, &build).unwrap();
        new.baselines.iter_mut().for_each(|b| b.built = true);
        is(doc, h, &new, &build.sections);
        let found = differ(doc, h);
        for same in ["codes", "station", "stations", "applied", "applied to", "points", "links", "shapes", "line code", "line points", "extents"] {
            assert!(!found.contains_key(same), "{path:?} {h:?} {same} {found:?}");
        }
        doc.remove_entity(h);
    });
}

/// A road of 100 with two lanes and the corridor of `regions` (name, start,
/// end) over it, not built.
fn road(version: DxfVersion, locked: bool, regions: &[(&str, f64, f64)]) -> (CadDocument, Handle) {
    let v = Vector2::new;
    let mut doc = CadDocument::new();
    doc.version = version;
    let al = add_alignment(&mut doc, "AL1", &[v(0.0, 0.0), v(100.0, 0.0)], None).unwrap();
    let p = add_profile(&mut doc, al, "P1", &[v(0.0, 10.0), v(100.0, 15.0)], &[], None).unwrap();
    let asm = add_assembly(&mut doc, "ASM1", Vector3::new(20.0, -60.0, 0.0), None).unwrap();
    let source = PktSource { library: "[ \"lane.pkt\" ]".into(), path: "lane.pkt".into() };
    for (name, side) in [("LaneR", PktSide::Right), ("LaneL", PktSide::Left)] {
        add_pkt_subassembly(&mut doc, asm, name, &source, &crate::classes::aec::civil::pkt::tests::lane(), side, &[], None).unwrap();
    }
    let regions = regions.iter().map(|(name, start, end)| region(name, asm.value(), *start, *end)).collect();
    let line = CorridorBaseline { name: "BL1".into(), feature_line: 0, alignment: al.value(), profile: p.value(), regions, stations: vec![], built: false };
    let h = add_corridor_with(&mut doc, &CorridorDefinition { name: "COR1".into(), geometry_lock: locked, baselines: vec![line], ..CorridorDefinition::default() }, None).unwrap();
    (doc, h)
}

fn region(name: &str, assembly: u64, start: f64, end: f64) -> CorridorRegion {
    CorridorRegion { name: name.into(), assembly, start, end, frequency: RegionFrequency::default(), targets: vec![] }
}

fn definition(doc: &CadDocument, h: Handle) -> CorridorDefinition {
    arch(doc, h).unwrap().corridor_definition().unwrap()
}

fn lanes(doc: &CadDocument, def: &CorridorDefinition) -> Vec<u64> {
    let asm = arch(doc, Handle::new(def.baselines[0].regions[0].assembly)).unwrap();
    super::super::corridor::read_assembly(asm).unwrap().subassemblies.iter().map(|s| s.0).collect()
}

/// Sections every 10 of each region, both lanes 4 wide, with the lines
/// through them.
fn built_as(doc: &CadDocument, def: &CorridorDefinition) -> CorridorBuild {
    let lanes = lanes(doc, def);
    let mut build = CorridorBuild { extents: [Vector3::new(0.0, -4.0, 9.0), Vector3::new(100.0, 4.0, 15.0)], ..CorridorBuild::default() };
    let mut r = 0;
    for (baseline, line) in def.baselines.iter().enumerate() {
        for region in &line.regions {
            let steps = ((region.end - region.start) / 10.0).round() as usize;
            let stations: Vec<f64> = (0..=steps).map(|i| region.start + 10.0 * i as f64).collect();
            for station in &stations {
                let subassemblies = lanes.iter().zip([4.0, -4.0]).map(|(subassembly, width)| {
                    let point = |code: &str, offset: f64, elevation| CorridorPoint { codes: vec![code.into()], station: *station, offset, elevation };
                    let points = vec![point("Crown", 0.0, 0.0), point("ETW", width, -0.1)];
                    AppliedSubassembly { subassembly: *subassembly, points, links: vec![CorridorLink { codes: vec!["Top".into()], points: vec![0, 1] }], ..AppliedSubassembly::default() }
                });
                build.sections.push(CorridorSection { baseline, region: r, station: *station, subassemblies: subassemblies.collect() });
            }
            for (code, y) in [("Crown", 0.0), ("ETW", 4.0), ("ETW", -4.0)] {
                build.lines.push(CorridorLine { baseline, code: code.into(), points: stations.iter().map(|s| (*s, Vector3::new(*s, y, 10.0 + s / 20.0))).collect() });
            }
            r += 1;
        }
    }
    build
}

/// Writes the corridor with `def`, saves and opens the drawing and checks
/// that it holds what was written.
fn holds(doc: &mut CadDocument, h: Handle, def: &CorridorDefinition) {
    let build = built_as(doc, def);
    set_built_corridor(doc, h, def, &build).unwrap();
    let mut want = def.clone();
    want.baselines.iter_mut().for_each(|b| b.built = true);
    let bytes = DwgWriter::write_to_vec(doc).unwrap();
    let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
    for doc in [&*doc, &back] {
        assert_eq!(definition(doc, h), want);
        assert!(near(&arch(doc, h).unwrap().corridor_sections(), &build.sections));
    }
}

#[test]
fn a_corridor_is_built_and_built_again() {
    for version in [DxfVersion::AC1024, DxfVersion::AC1027, DxfVersion::AC1032] {
        let (mut doc, h) = road(version, false, &[("RG1", 0.0, 40.0), ("RG2", 40.0, 90.0)]);
        let mut def = definition(&doc, h);
        holds(&mut doc, h, &def);
        // One line where the regions meet, its codes those of the points.
        let v = read(arch(&doc, h).unwrap()).unwrap();
        assert_eq!(v.codes.iter().map(|c| c.text.as_str()).collect::<Vec<_>>(), ["Crown", "ETW"]);
        // The closing run counts one alignment, and the record names it (#2031).
        let along = def.baselines[0].alignment;
        assert_eq!(v.tail_refs, [Reference(along, HARD), Reference(along, SOFT)]);
        assert!(arch(&doc, h).unwrap().typed_handles().ends_with(&[(along, HARD), (along, SOFT)]));
        // The regions share the station 40.
        assert_eq!(v.baselines[0].lines.iter().map(|l| l.runs.iter().map(Vec::len).collect::<Vec<_>>()).collect::<Vec<_>>(), [vec![10], vec![10, 10]]);
        let ids = [v.baselines[0].id, v.baselines[0].regions[0].id];

        // Names, settings, ranges, a hand-added station and a surface.
        def.name = "COR2".into();
        def.description = "road".into();
        def.rebuild_automatic = true;
        def.baselines[0].regions[0].end = 30.0;
        def.baselines[0].regions[1].name = "End".into();
        def.baselines[0].regions[1].frequency.curve_mid_ordinate = 0.5;
        def.baselines[0].stations = vec![(12.5, "pipe".into())];
        holds(&mut doc, h, &def);
        // A region between them, and the first one gone.
        let asm = def.baselines[0].regions[0].assembly;
        def.baselines[0].regions.insert(1, region("Middle", asm, 30.0, 40.0));
        holds(&mut doc, h, &def);
        def.baselines[0].regions.remove(0);
        holds(&mut doc, h, &def);
        let v = read(arch(&doc, h).unwrap()).unwrap();
        assert_eq!(v.baselines[0].id, ids[0]);
        assert!(v.baselines[0].regions.iter().all(|r| r.id != ids[1]));
    }
}

/// A changed definition gives the record a new corridor of it has, but for
/// what the corridor had already.
/// The closing run counts the baselines, each with a BL 0 and the pair of
/// references to its alignment (#2031).
#[test]
fn a_corridor_of_two_baselines_closes_with_both_alignments() {
    let (mut doc, h) = road(DxfVersion::AC1032, false, &[("RG1", 0.0, 40.0)]);
    let v = |x, y| Vector2::new(x, y);
    let al = add_alignment(&mut doc, "AL2", &[v(0.0, 50.0), v(100.0, 50.0)], None).unwrap();
    let p = add_profile(&mut doc, al, "P2", &[v(0.0, 10.0), v(100.0, 15.0)], &[], None).unwrap();
    let mut def = definition(&doc, h);
    let mut line = def.baselines[0].clone();
    (line.name, line.alignment, line.profile) = ("BL2".into(), al.value(), p.value());
    def.baselines.push(line);
    // Built, and built again from its own record.
    for _ in 0..2 {
        holds(&mut doc, h, &def);
        let v = read(arch(&doc, h).unwrap()).unwrap();
        let along = [def.baselines[0].alignment, al.value()];
        assert_eq!(v.tail_refs, along.map(|a| [Reference(a, HARD), Reference(a, SOFT)]).concat());
        let tail: String = v.tail.iter().map(|b| if *b { '1' } else { '0' }).collect();
        assert!(tail.starts_with("10010000001010101"), "BL 0, BL 2, two BL 0: {tail}");
    }
}

#[test]
fn an_unbuilt_corridor_takes_a_definition() {
    for locked in [false, true] {
        let (mut doc, h) = road(DxfVersion::AC1032, locked, &[("RG1", 0.0, 40.0), ("RG2", 40.0, 90.0)]);
        let mut def = definition(&doc, h);
        def.surfaces = vec![CorridorSurfaceDefinition { name: "Top".into(), build: true, link_codes: vec![("Top".into(), true)], feature_line_codes: vec![], overhang_correction: 0, surface: 0, style: 0, render_material: 0 }];
        set_corridor_definition(&mut doc, h, &def).unwrap();
        // What the application adds to the surface: its record and a style.
        let mut v = read(arch(&doc, h).unwrap()).unwrap();
        v.surfaces[0].refs[0].0 = 0x77;
        v.surfaces[0].refs[1].0 = 0x78;
        let common = doc.get_entity(h).unwrap().common().clone();
        write(&mut doc, common, &v).unwrap();
        let mut def = definition(&doc, h);
        assert_eq!((def.surfaces[0].surface, def.surfaces[0].style), (0x77, 0x78));

        let asm = def.baselines[0].regions[0].assembly;
        def.name = "COR2".into();
        def.baselines[0].regions[0].end = 30.0;
        def.baselines[0].regions[1].frequency.along_tangents = 5.0;
        def.baselines[0].regions.push(region("RG3", asm, 90.0, 100.0));
        set_corridor_definition(&mut doc, h, &def).unwrap();
        let bytes = DwgWriter::write_to_vec(&doc).unwrap();
        let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
        assert_eq!(definition(&doc, h), def);
        assert_eq!(definition(&back, h), def);
        let now = read(arch(&doc, h).unwrap()).unwrap();
        assert_eq!((&now.surfaces, now.head_refs, now.baselines[0].id), (&v.surfaces, v.head_refs, v.baselines[0].id));

        // A corridor made with it has the same record otherwise.
        let new = add_corridor_with(&mut doc, &def, None).unwrap();
        let new = read(arch(&doc, new).unwrap()).unwrap();
        let differ = differences(&now, &new);
        let own = ["surfaces", "baseline id", "region id", "keys", "word"];
        assert!(differ.keys().all(|k| own.contains(&k.as_str())), "{differ:?}");
        // Built, it needs its sections.
        let build = built_as(&doc, &def);
        set_built_corridor(&mut doc, h, &def, &build).unwrap();
        let def = definition(&doc, h);
        set_corridor_definition(&mut doc, h, &def).unwrap_err();
    }
}

#[test]
fn a_built_corridor_takes_targets_and_surfaces() {
    let (mut doc, h) = road(DxfVersion::AC1032, false, &[("RG1", 0.0, 90.0)]);
    let mut def = definition(&doc, h);
    holds(&mut doc, h, &def);
    let (al, lane) = (def.baselines[0].alignment, lanes(&doc, &def)[1]);
    def.baselines[0].regions[0].targets = vec![RegionTarget { subassembly: lane, name: "OffsetTarget2".into(), kind: TargetKind::Offset, objects: vec![al], farthest: true }];
    def.surfaces = vec![CorridorSurfaceDefinition { name: "Top".into(), build: true, link_codes: vec![("Top".into(), true)], feature_line_codes: vec![], overhang_correction: 0, surface: 0, style: 0, render_material: 0 }];
    let build = built_as(&doc, &def);
    set_built_corridor(&mut doc, h, &def, &build).unwrap();
    let now = definition(&doc, h);
    assert_eq!(now.baselines[0].regions, def.baselines[0].regions);
    assert_eq!((now.surfaces[0].name.as_str(), now.surfaces[0].build, &now.surfaces[0].link_codes), ("Top", true, &def.surfaces[0].link_codes));
    // The station names the target on the lane that has it.
    let v = read(arch(&doc, h).unwrap()).unwrap();
    let named = |a: &Applied| a.words.iter().any(|w| matches!(w, Word::Items(i) if i.iter().any(|t| t.objects.iter().any(|o| o.reference.0 == al))));
    assert!(v.baselines[0].regions[0].stations.iter().flat_map(|s| &s.applied).all(|a| named(a) == (a.subassembly[0].reference.0 == lane)));
    // And lets go of both.
    let mut def = now;
    def.surfaces.clear();
    def.baselines[0].regions[0].targets.clear();
    holds(&mut doc, h, &def);
    let v = read(arch(&doc, h).unwrap()).unwrap();
    assert!(!v.baselines[0].regions[0].stations.iter().flat_map(|s| &s.applied).any(named));
}

#[test]
fn a_locked_corridors_moved_end_gets_an_anchor() {
    let (mut doc, h) = road(DxfVersion::AC1032, true, &[("RG1", 0.0, 40.0), ("RG2", 40.0, 90.0)]);
    let mut def = definition(&doc, h);
    let al = Handle::new(def.baselines[0].alignment);
    let anchors = |doc: &CadDocument| arch(doc, al).unwrap().alignment_anchors().unwrap();
    let before = anchors(&doc);
    holds(&mut doc, h, &def);
    assert_eq!(anchors(&doc), before);
    def.baselines[0].regions[0].end = 30.0;
    holds(&mut doc, h, &def);
    let after = anchors(&doc);
    assert_eq!((after.len(), &after[..before.len()]), (before.len() + 1, &before[..]));
    assert_eq!(after.last().unwrap().station, 30.0);
    let v = read(arch(&doc, h).unwrap()).unwrap();
    assert_eq!(v.baselines[0].regions[0].locks[1], after.last().unwrap().id);
    // The alignment reads as it did.
    assert_eq!(arch(&doc, al).unwrap().alignment_elements().unwrap().len(), 1);
}

#[test]
fn a_build_that_does_not_fit_leaves_the_drawing_as_it_was() {
    let (mut doc, h) = road(DxfVersion::AC1032, true, &[("RG1", 0.0, 40.0), ("RG2", 40.0, 90.0)]);
    let def = definition(&doc, h);
    let good = built_as(&doc, &def);
    let was = doc.clone();
    let refuses = |doc: &mut CadDocument, h: Handle, def: &CorridorDefinition, build: &CorridorBuild| {
        set_built_corridor(doc, h, def, build).unwrap_err();
        assert!(*doc == was);
    };
    let builds: [fn(&mut CorridorBuild); 9] = [
        |b| b.sections.retain(|s| s.region == 0),
        |b| b.sections.swap(0, 1),
        |b| b.sections[3].region = 7,
        |b| b.sections[3].baseline = 1,
        |b| b.sections[3].subassemblies[0].subassembly = 1,
        |b| b.sections[3].subassemblies[0].links[0].points.push(9),
        |b| b.lines[0].code = "None".into(),
        |b| b.lines[0].baseline = 1,
        |b| b.extents[0].x = f64::NAN,
    ];
    for spoil in builds {
        let mut build = good.clone();
        spoil(&mut build);
        refuses(&mut doc, h, &def, &build);
    }
    let defs: [fn(&mut CorridorDefinition); 5] = [
        |d| d.name.clear(),
        |d| d.geometry_lock = false,
        |d| d.baselines.clear(),
        |d| d.baselines[0].regions[1].end = 900.0,
        |d| d.baselines[0].stations = vec![(5.0, String::new())],
    ];
    for spoil in defs {
        let mut def = def.clone();
        spoil(&mut def);
        refuses(&mut doc, h, &def, &good);
    }
    refuses(&mut doc, Handle::new(1), &def, &good);
    refuses(&mut doc, Handle::new(def.baselines[0].alignment), &def, &good);
}

#[test]
fn a_surface_takes_the_triangles_worked_out_for_it() {
    use super::super::{add_empty_tin_surface, add_tin_surface_from_triangles, set_tin_surface_stored_triangles};
    let v = Vector3::new;
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1032;
    let corners = [v(0.0, 0.0, 1.0), v(10.0, 0.0, 2.0), v(10.0, 10.0, 3.0), v(0.0, 10.0, 4.0)];
    let from = add_tin_surface_from_triangles(&mut doc, "Worked out", &corners, &[[0, 1, 2], [0, 2, 3]], &[false, false], None).unwrap();
    let to = add_empty_tin_surface(&mut doc, "Top", None).unwrap();
    let tin = arch(&doc, from).unwrap().tin_surface().unwrap();
    // One that holds a snapshot starts from it.
    set_tin_surface_stored_triangles(&mut doc, from, &tin).unwrap_err();
    set_tin_surface_stored_triangles(&mut doc, to, &crate::classes::aec::civil::TinSurface { triangles: vec![], ..tin.clone() }).unwrap_err();
    assert_eq!(arch(&doc, to).unwrap().tin_surface().unwrap().visible_triangles().count(), 0);
    set_tin_surface_stored_triangles(&mut doc, to, &tin).unwrap();
    let bytes = DwgWriter::write_to_vec(&doc).unwrap();
    let back = DwgReader::from_stream(std::io::Cursor::new(bytes)).read().unwrap();
    let now = arch(&back, to).unwrap();
    assert_eq!(now.surface_name().as_deref(), Some("Top"));
    assert!(now.tin_surface().unwrap().visible_triangles().eq(tin.visible_triangles()));
    assert!(now.tin_definitions().unwrap().0.is_empty());
}

/// What the application puts between a surface's definitions and its
/// triangles in the drawings at hand: eight bytes more in a 2010 drawing,
/// and a number past 0 in some.
#[test]
fn a_surface_is_read_past_every_form_of_its_marker() {
    use super::super::{add_tin_surface, set_tin_surface_stored_triangles};
    let v = Vector3::new;
    let mut doc = CadDocument::new();
    doc.version = DxfVersion::AC1024;
    let h = add_tin_surface(&mut doc, "Top", &[v(0.0, 0.0, 1.0), v(10.0, 0.0, 2.0), v(10.0, 10.0, 3.0), v(0.0, 10.0, 4.0)], None).unwrap();
    let bits_of = |bytes: &[u8]| -> String { bytes.iter().map(|b| format!("{b:08b}")).collect() };
    let stream = |doc: &CadDocument| -> String {
        let (data, start, end) = arch(doc, h).unwrap().main_stream().unwrap();
        bits_of(data)[start..end].to_string()
    };
    let (old, tin) = (stream(&doc), arch(&doc, h).unwrap().tin_surface().unwrap());
    let written = bits_of(b"\xA2\x04\x02\x00\x00\x3C\x2AMMS01");
    assert_eq!(old.matches(&written).count(), 1);
    let older = bits_of(b"\xA2\x05\x02\x00\x00\x3C\x00\x00\x00\x00\x00\x00\x03\x44\x0AMMS01");
    // BL 0, BL 227, 4 bits.
    let numbered = format!("1001111000110010{}", bits_of(b"\x05\x02\x00\x00\x3C\x2AMMS01"));
    for form in [older, numbered] {
        let new = old.replace(&written, &form);
        let a = arch(&doc, h).unwrap();
        let body = super::super::support::Body { refs: a.typed_handles().into_iter().map(super::super::network::typed).collect(), strings: a.decode().strings };
        let common = doc.get_entity(h).unwrap().common().clone();
        super::super::support::put_entity(&mut doc, "AECC_TIN_SURFACE", common, |w| new.bytes().for_each(|b| w.write_bit(b == b'1')), body).unwrap();
        let a = arch(&doc, h).unwrap();
        assert_eq!(a.tin_surface(), Some(tin.clone()));
        assert_eq!(a.tin_definitions().unwrap().0.len(), 1);
        // Its triangles written again leave the marker as it is.
        set_tin_surface_stored_triangles(&mut doc, h, &tin).unwrap();
        assert_eq!(stream(&doc), new);
    }
}
