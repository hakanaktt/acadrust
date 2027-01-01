//! Built corridors: writes the sections a rebuild gives into a corridor's
//! record, with a new definition or its own (see [`corridor_record`] for
//! the record).
//!
//! What a rebuild does not work out stays as the record has it: an applied
//! subassembly keeps the parameters and words of the nearest station it was
//! applied at before, or takes those of the subassembly itself.
//!
//! Rules the application's records follow (45 corridors of 37 drawings):
//!
//! * a region's stations carry its assembly's identifier and node groups,
//!   and the region's block lists the stations again;
//! * the codes of all points, sorted, are the corridor's feature line codes
//!   and each baseline's groups; a code's style is the feature line style
//!   its code set gives the code, or gives the codes it does not list;
//! * a feature line's point is marked where the next station lacks the
//!   line, not at the baseline's end;
//! * the record ends with the box around the corridor.
//!
//! [`corridor_record`]: super::corridor_record

use super::super::alignment::KeyValue;
use super::super::corridor::{CorridorBaseline, CorridorBoundary, CorridorDefinition, CorridorRegion, CorridorSection, KEY_ALONG_TARGET_CURVES, KEY_CURVE_MID_ORDINATE, KEY_TARGET_CURVE_MID_ORDINATE};
use super::corridor::{arch, assembly_nodes, boundary_lists, check_definition, record_styles, region_flags, target_entries, Assembly, Styles};
use super::corridor_record::{read, stored_parameters, write, Added, Applied, Baseline, Boundary, Code, Groups, Guid, Joined, LinePoint, Lines, Object, Parameter, Point, Record, Reference, Region, Station, Surface, Target, TargetEntry, Word, LISTS, WORDS};
use super::profile::new_identifier;
use super::support::invalid;
use crate::entities::{EntityCommon, EntityType};
use crate::error::DxfError;
use crate::objects::ObjectType;
use crate::types::{Handle, Vector3};
use crate::CadDocument;
use std::collections::{BTreeMap, BTreeSet};

/// A line along a corridor through the points of one code.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorLine {
    /// Index of the baseline in the corridor.
    pub baseline: usize,
    pub code: String,
    /// Station and place of each point, at consecutive stations.
    pub points: Vec<(f64, Vector3)>,
}

/// What a rebuild makes of a corridor.
#[derive(Debug, Clone, PartialEq, Default)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct CorridorBuild {
    /// The stations of every region, in region and station order.
    pub sections: Vec<CorridorSection>,
    /// A line a region ends and the next one takes up at the same place is
    /// written as one.
    pub lines: Vec<CorridorLine>,
    /// The lowest and the highest corner of the box around all points.
    pub extents: [Vector3; 2],
}

/// The closing run of a built corridor after its box: BL 0, a count of 1, and
/// for that one the references [`closing_references`] gives.
const BUILT_END: &str = "10010000000110100001011111000000100";
/// The word 16 of an applied subassembly, without items.
const NO_ITEMS: i32 = 0x8004_0000_u32 as i32;
const SOFT: u8 = 4;
const HARD: u8 = 5;

/// Writes the corridor `corridor` again with the definition `def` and the
/// sections and lines `build` gives, both for a corridor that was built and
/// for one that was not. The corridor keeps its handle, its styles and its
/// identifiers.
///
/// Refused, with the drawing as it was: a record this crate does not read
/// whole, a definition [`add_corridor_with`] refuses, a change of the
/// geometry lock, a region without sections, and sections that do not fit
/// the assemblies' subassemblies.
///
/// In a corridor locked to its alignments' geometry a region's end that
/// moves gets a new anchor in the alignment; the rest of the alignment's
/// record stays as it is.
///
/// [`add_corridor_with`]: super::add_corridor_with
pub fn set_built_corridor(doc: &mut CadDocument, corridor: Handle, def: &CorridorDefinition, build: &CorridorBuild) -> Result<(), DxfError> {
    rewrite(doc, corridor, def, Some(build))
}

/// Writes the definition `def` into the corridor `corridor`, which holds no
/// built stations and stays out of date. Whatever `def` does not change
/// stays as the record has it: the corridor's styles and codes, its
/// surfaces' records and styles, its boundaries and the identifiers.
/// Refused as [`set_built_corridor`] refuses a definition, and for a
/// corridor that is built (its stations would no longer be the
/// definition's).
pub fn set_corridor_definition(doc: &mut CadDocument, corridor: Handle, def: &CorridorDefinition) -> Result<(), DxfError> {
    rewrite(doc, corridor, def, None)
}

fn rewrite(doc: &mut CadDocument, corridor: Handle, def: &CorridorDefinition, build: Option<&CorridorBuild>) -> Result<(), DxfError> {
    let a = arch(doc, corridor).filter(|a| a.dxf_name == "AECC_CORRIDOR").ok_or_else(|| invalid("corridor not found"))?;
    let was = a.corridor_definition().ok_or_else(unread)?;
    let mut v = read(a).ok_or_else(unread)?;
    if build.is_none() && v.baselines.iter().any(|b| b.lead) {
        return Err(invalid("the corridor is built: its new definition needs its sections"));
    }
    let common: EntityCommon = doc.get_entity(corridor).map(|e| e.common().clone()).ok_or_else(|| invalid("corridor not found"))?;
    let mut anchors = Vec::new();
    let mut retargeted = BTreeSet::new();
    if *def != was {
        check_definition(doc, def)?;
        if !def.surfaces.is_empty() && super::tin::default_style(doc).is_none() {
            // The style the first surface needs stays only with the corridor.
            let mut with = doc.clone();
            super::tree::ensure_surface_tree(&mut with)?;
            if super::tin::default_style(&with).is_none() {
                return Err(invalid("drawing has no surface styles"));
            }
            rewrite(&mut with, corridor, def, build)?;
            *doc = with;
            return Ok(());
        }
        let mut change = Change { doc, seed: corridor.value(), next: 0, anchors: Vec::new(), retargeted: BTreeSet::new() };
        change.definition(&mut v, &was, def)?;
        (anchors, retargeted) = (change.anchors, change.retargeted);
    }
    if let Some(build) = build {
        sections(doc, &mut v, build, &retargeted)?;
        lines(doc, &mut v, build)?;
    }
    // The alignments first: a corridor is not written with anchors they do
    // not hold.
    let before: Vec<(Handle, Option<EntityType>)> = anchors.iter().map(|(al, _)| (*al, doc.get_entity(*al).cloned())).collect();
    let written = anchors.iter().try_for_each(|(al, list)| super::alignment::insert_anchors(doc, *al, super::alignment::LOCK_ANCHOR, list)).and_then(|()| write(doc, common, &v).map(|_| ()));
    if written.is_err() {
        for (handle, entity) in before {
            if let Some((slot, entity)) = doc.get_entity_mut(handle).zip(entity) {
                *slot = entity;
            }
        }
    }
    written
}

fn unread() -> DxfError {
    invalid("the corridor holds data this crate does not write")
}

/// A changed definition put into a record.
struct Change<'a> {
    doc: &'a CadDocument,
    seed: u64,
    next: u64,
    /// The anchors to add, by alignment.
    anchors: Vec<(Handle, Vec<(Guid, f64)>)>,
    /// The regions, across the baselines, whose targets are others.
    retargeted: BTreeSet<usize>,
}

impl Change<'_> {
    fn identifier(&mut self) -> Guid {
        self.next += 1;
        new_identifier(self.seed ^ self.next << 32)
    }

    fn definition(&mut self, v: &mut Record, was: &CorridorDefinition, def: &CorridorDefinition) -> Result<(), DxfError> {
        if def.geometry_lock != was.geometry_lock || def.baselines.is_empty() {
            return Err(invalid("a corridor keeps its geometry lock and at least one baseline"));
        }
        [v.texts[2], v.texts[3]] = [def.name.clone(), def.description.clone()];
        v.rebuild[0] = def.rebuild_automatic;
        v.maximum_side = def.maximum_triangle_side;
        if (&def.surfaces, &def.boundaries) != (&was.surfaces, &was.boundaries) {
            self.surfaces(v, was, def)?;
        }
        let mut old: Vec<(Option<Baseline>, &CorridorBaseline)> = std::mem::take(&mut v.baselines).into_iter().map(Some).zip(&was.baselines).collect();
        // Where each region was, for the keys that hold a value per region.
        let mut came = Vec::new();
        for line in &def.baselines {
            // The baseline of the same name goes on, or a renamed one.
            let named = |o: &(Option<Baseline>, &CorridorBaseline)| o.0.is_some() && o.1.name == line.name;
            let renamed = |o: &(Option<Baseline>, &CorridorBaseline)| o.0.is_some() && (o.1.alignment, o.1.profile) == (line.alignment, line.profile) && def.baselines.iter().all(|b| b.name != o.1.name);
            let found = old.iter().position(named).or_else(|| old.iter().position(renamed)).map(|at| &mut old[at]);
            let (mut to, from) = found.and_then(|(b, d)| Some((b.take()?, Some(*d)))).unwrap_or_default();
            if from.is_none() {
                to.id = self.identifier();
                // Not built, until it gets its sections.
                to.form = (true, 2, true);
            }
            let hard = |h: u64| Reference(h, HARD);
            [to.feature_line, to.alignment, to.profile] = [hard(line.feature_line), hard(line.alignment), hard(line.profile)];
            to.name.clone_from(&line.name);
            if from.is_none_or(|f| f.stations != line.stations) {
                if def.geometry_lock && !line.stations.is_empty() {
                    return Err(invalid("stations are not added to a corridor locked to geometry"));
                }
                let mut stations = line.stations.clone();
                stations.sort_by(|a, b| a.0.total_cmp(&b.0));
                to.stations = stations.into_iter().map(|(station, description)| Added { lock: [0; 16], station, description }).collect();
            }
            let base = from.and_then(|f| was.baselines.iter().position(|b| std::ptr::eq(b, f))).map(|b| was.baselines[..b].iter().map(|b| b.regions.len()).sum::<usize>());
            let mut regions: Vec<Option<Region>> = std::mem::take(&mut to.regions).into_iter().map(Some).collect();
            let turned = from.is_some_and(|f| f.alignment != line.alignment);
            for region in &line.regions {
                let at = from.and_then(|f| {
                    let mut left = (0..regions.len()).filter(|i| regions[*i].is_some());
                    let renamed = |i: &usize| (f.regions[*i].start, f.regions[*i].end) == (region.start, region.end) && line.regions.iter().all(|r| r.name != f.regions[*i].name);
                    left.clone().find(|i| f.regions[*i].name == region.name).or_else(|| left.find(renamed))
                });
                came.push(at.zip(base).map(|(at, base)| base + at));
                let own = at.and_then(|at| Some((regions[at].take()?, &from?.regions[at])));
                if own.as_ref().is_none_or(|o| o.1.targets != region.targets || o.1.assembly != region.assembly) {
                    self.retargeted.insert(came.len() - 1);
                }
                let region = self.region(own, region, turned, line.alignment, def.geometry_lock)?;
                to.regions.push(region);
            }
            v.baselines.push(to);
        }
        keys(v, &came, def);
        Ok(())
    }

    /// A region with the definition `def`, from the one it was.
    fn region(&mut self, was: Option<(Region, &CorridorRegion)>, def: &CorridorRegion, turned: bool, alignment: u64, locked: bool) -> Result<Region, DxfError> {
        let (mut to, from) = match was {
            Some((region, from)) => (region, Some(from)),
            None => (Region { id: self.identifier(), three: 0b110, ..Region::default() }, None),
        };
        let asm: Assembly = arch(self.doc, Handle::new(def.assembly)).and_then(super::corridor::read_assembly).ok_or_else(|| invalid("a region's assembly is not one this crate reads"))?;
        if from.is_none_or(|f| f.assembly != def.assembly) {
            let groups: Groups = arch(self.doc, Handle::new(def.assembly)).and_then(assembly_nodes).ok_or_else(|| invalid("a region's assembly is not one this crate reads"))?;
            to.guid = asm.identifier;
            to.assembly = Reference(def.assembly, HARD);
            to.groups = groups;
            to.assembly_texts = [asm.name.clone(), String::new()];
        }
        to.name.clone_from(&def.name);
        for (i, station) in [def.start, def.end].into_iter().enumerate() {
            if locked && (turned || from.is_none_or(|f| [f.start, f.end][i] != station)) {
                to.locks[i] = self.identifier();
                let al = Handle::new(alignment);
                let at = self.anchors.iter().position(|a| a.0 == al).unwrap_or_else(|| {
                    self.anchors.push((al, Vec::new()));
                    self.anchors.len() - 1
                });
                self.anchors[at].1.push((to.locks[i], station));
            }
            to.ends[i] = station;
        }
        let f = &def.frequency;
        let (flags, target_flags) = region_flags(f);
        if from.is_none_or(|w| region_flags(&w.frequency) != (flags, target_flags)) {
            (to.flags, to.target_flags) = (flags, target_flags);
        }
        [to.tangents, to.curves, to.spirals, to.profile_curves] = [f.along_tangents, f.along_curves, f.along_spirals, f.along_profile_curves];
        if from.is_none_or(|w| w.targets != def.targets || w.assembly != def.assembly) {
            // The application keeps targets of subassemblies the assembly
            // has no more; they go.
            let mut def = def.clone();
            let gone = |s: u64| !asm.subassemblies.iter().any(|a| a.0 == s);
            def.targets.retain(|t| !(gone(t.subassembly) && from.is_some_and(|f| f.targets.contains(t))));
            to.entries = target_entries(&def, &asm)?
                .into_iter()
                .map(|lists| TargetEntry {
                    subassembly: Reference(lists.iter().flatten().next().map_or(0, |t| t.subassembly), HARD),
                    lists: lists.iter().map(|list| list.iter().map(|t| target(t)).collect()).collect(),
                })
                .collect();
        }
        Ok(to)
    }

    fn surfaces(&mut self, v: &mut Record, was: &CorridorDefinition, def: &CorridorDefinition) -> Result<(), DxfError> {
        let Styles { surface, material, .. } = record_styles(self.doc, !def.surfaces.is_empty())?;
        let mut old: Vec<Option<Surface>> = std::mem::take(&mut v.surfaces).into_iter().map(Some).collect();
        for s in &def.surfaces {
            let mut to = match was.surfaces.iter().position(|w| w.name == s.name).and_then(|at| old.get_mut(at)?.take()) {
                Some(own) => own,
                None => Surface {
                    guid: self.identifier(),
                    flags: [false, s.build, true],
                    refs: [Reference(0, SOFT), Reference(surface, HARD), Reference(0, HARD), Reference(material, HARD)],
                    ..Surface::default()
                },
            };
            let codes = |list: &[(String, bool)]| {
                let mut list: Vec<(bool, String)> = list.iter().map(|(code, on)| (*on, code.clone())).collect();
                list.sort_by(|a, b| a.1.cmp(&b.1));
                list
            };
            to.name.clone_from(&s.name);
            to.flags[1] = s.build;
            (to.link_codes, to.line_codes, to.overhang) = (codes(&s.link_codes), codes(&s.feature_line_codes), s.overhang_correction);
            v.surfaces.push(to);
        }
        let mut old: Vec<Boundary> = std::mem::take(&mut v.outlines).into_iter().flat_map(|o| o.1).collect();
        // The record lists them as its definition does.
        let mut had: Vec<&CorridorBoundary> = was.boundaries.iter().collect();
        if old.len() != had.len() {
            return Err(unread());
        }
        for list in boundary_lists(def) {
            let mut to = Vec::new();
            for b in &list {
                if let Some(at) = had.iter().position(|h| h == b) {
                    had.remove(at);
                    to.push(old.remove(at));
                    continue;
                }
                if b.components > 0 {
                    return Err(invalid("a boundary along feature lines is not written"));
                }
                let mut corners: Vec<[f64; 3]> = b.corners.iter().map(|c| [c.x, c.y, c.z]).collect();
                if corners.first() != corners.last() {
                    corners.extend(corners.first().copied());
                }
                to.push(Boundary { kind: b.kind as i32, name: b.name.clone(), description: b.description.clone(), corners, components: Vec::new(), reference: Reference(0, HARD) });
            }
            v.outlines.push((list[0].surface.clone(), to));
        }
        Ok(())
    }
}

fn target(t: &super::super::corridor::RegionTarget) -> Target {
    let surface = t.kind == super::super::corridor::TargetKind::Surface;
    Target {
        class: if surface { 0x1015 } else if t.farthest { 0x1117 } else { 0x1017 },
        objects: t.objects.iter().map(|h| Object { text: String::new(), reference: Reference(*h, SOFT) }).collect(),
        farthest: i32::from(t.farthest && !surface),
        texts: [t.name.clone(), t.name.clone(), String::new(), String::new()],
        ..Target::default()
    }
}

/// The keys that hold a value per region follow the regions, which were at
/// `came` before.
fn keys(v: &mut Record, came: &[Option<usize>], def: &CorridorDefinition) {
    let before = came.iter().flatten().max().map_or(0, |m| m + 1);
    let regions: Vec<&CorridorRegion> = def.baselines.iter().flat_map(|b| &b.regions).collect();
    for (id, value) in &mut v.keys {
        let KeyValue::Doubles(values) = value else { continue };
        let of = |r: &CorridorRegion| match *id {
            KEY_ALONG_TARGET_CURVES => Some(r.frequency.along_target_curves),
            KEY_CURVE_MID_ORDINATE => Some(r.frequency.curve_mid_ordinate),
            KEY_TARGET_CURVE_MID_ORDINATE => Some(r.frequency.target_curve_mid_ordinate),
            _ => None,
        };
        if regions.first().is_some_and(|r| of(r).is_some()) {
            *values = regions.iter().filter_map(|r| of(r)).collect();
        } else if values.len() >= before && values.len() > 1 {
            *values = came.iter().map(|at| at.and_then(|at| values.get(at)).copied().unwrap_or(0.0)).collect();
        }
    }
    // Written once a region differs from what they are without them.
    let without = super::super::corridor::RegionFrequency::default();
    type Of = fn(&super::super::corridor::RegionFrequency) -> f64;
    let kept: [(u32, Of); 3] = [
        (KEY_ALONG_TARGET_CURVES, |f| f.along_target_curves),
        (KEY_CURVE_MID_ORDINATE, |f| f.curve_mid_ordinate),
        (KEY_TARGET_CURVE_MID_ORDINATE, |f| f.target_curve_mid_ordinate),
    ];
    for (id, of) in kept {
        if v.keys.iter().all(|k| k.0 != id) && regions.iter().any(|r| of(&r.frequency) != of(&without)) {
            v.keys.push((id, KeyValue::Doubles(regions.iter().map(|r| of(&r.frequency)).collect())));
        }
    }
}

/// Puts the build's sections into the regions.
fn sections(doc: &CadDocument, v: &mut Record, build: &CorridorBuild, retargeted: &BTreeSet<usize>) -> Result<(), DxfError> {
    // The subassemblies as they were applied: by subassembly, with the
    // region and the station.
    let mut before: BTreeMap<u64, Vec<(usize, f64, Applied)>> = BTreeMap::new();
    let regions = v.baselines.iter_mut().flat_map(|b| &mut b.regions);
    for (r, region) in regions.enumerate() {
        for s in std::mem::take(&mut region.stations) {
            for a in s.applied {
                before.entry(a.subassembly[0].reference.0).or_default().push((r, s.station, a));
            }
        }
    }
    let mut fresh: BTreeMap<u64, Applied> = BTreeMap::new();
    let mut left = build.sections.iter().peekable();
    let mut r = 0;
    for (b, line) in v.baselines.iter_mut().enumerate() {
        for region in &mut line.regions {
            while let Some(s) = left.next_if(|s| s.region == r && s.baseline == b) {
                if region.stations.last().is_some_and(|l| l.station >= s.station) || !s.station.is_finite() {
                    return Err(invalid("a region's sections are not in station order"));
                }
                let mut station = Station { station: s.station, guid: region.guid, groups: region.groups.clone(), ..Station::default() };
                for part in &s.subassemblies {
                    let mut near: Option<&(usize, f64, Applied)> = None;
                    for a in before.get(&part.subassembly).into_iter().flatten() {
                        let far = |a: &(usize, f64, Applied)| (a.0 != r, (a.1 - s.station).abs());
                        if near.is_none_or(|n| far(a) < far(n)) {
                            near = Some(a);
                        }
                    }
                    let mut applied = match near {
                        Some(near) => near.2.clone(),
                        None => match fresh.entry(part.subassembly) {
                            std::collections::btree_map::Entry::Occupied(e) => e.get().clone(),
                            std::collections::btree_map::Entry::Vacant(e) => e.insert(unapplied(doc, part.subassembly)?).clone(),
                        },
                    };
                    place(&mut applied, s, part, region)?;
                    if near.is_none() || retargeted.contains(&r) {
                        take_targets(&mut applied, region);
                    }
                    station.applied.push(applied);
                }
                region.stations.push(station);
            }
            if region.stations.is_empty() {
                return Err(invalid("a region has no sections"));
            }
            region.extra_stations = region.stations.iter().map(|s| s.station).collect();
            region.lead = false;
            region.next = 0;
            r += 1;
        }
        line.form = (true, 0, false);
        line.lead = true;
        line.guid = line.regions.last().map_or([0; 16], |r| r.guid);
    }
    left.next().is_none().then_some(()).ok_or_else(|| invalid("a section is of no region, or out of the regions' order"))
}

/// The subassembly `handle` as it is applied where it never was: with its
/// own parameters.
fn unapplied(doc: &CadDocument, handle: u64) -> Result<Applied, DxfError> {
    let parameters: [Vec<Parameter>; 3] = arch(doc, Handle::new(handle)).filter(|a| a.dxf_name == "AECC_SUBASSEMBLY").and_then(stored_parameters).ok_or_else(|| invalid("a subassembly's parameters cannot be read"))?;
    let mut words = vec![Word::default(); WORDS];
    words[16] = Word::Value(NO_ITEMS);
    let own = || Object { text: String::new(), reference: Reference(handle, SOFT) };
    Ok(Applied { subassembly: [own(), own()], parameters, words, end: -1, ..Applied::default() })
}

/// The shape of `part` at the station `s`, its points counted from where it
/// hangs.
fn place(applied: &mut Applied, s: &CorridorSection, part: &super::super::corridor::AppliedSubassembly, region: &Region) -> Result<(), DxfError> {
    let hangs = region.groups.groups.iter().flat_map(|g| &g.nodes).any(|n| {
        n.subassembly.reference.0 == part.subassembly && n.parent.reference.0 == part.parent && usize::try_from(n.point) == Ok(part.parent_point)
    });
    let parent = match part.parent {
        0 => Some((0.0, 0.0)),
        p => s.subassemblies.iter().find(|a| a.subassembly == p).and_then(|a| a.points.get(part.parent_point)).map(|p| (p.offset, p.elevation)),
    };
    let ((offset, elevation), true) = (parent.ok_or_else(|| invalid("a subassembly hangs from one its section does not hold"))?, hangs) else {
        return Err(invalid("a section's subassembly is not placed as its region's assembly places it"));
    };
    let member = |i: &usize, within: usize| i32::try_from(*i).ok().filter(|_| *i < within).ok_or_else(|| invalid("a link or a shape names a member its subassembly does not hold"));
    applied.points = part.points.iter().map(|p| Point { codes: p.codes.clone(), number: 0, at: [s.station, p.offset - offset, p.elevation - elevation] }).collect();
    let joined = |codes: &[String], members: &[usize], within: usize| -> Result<Joined, DxfError> {
        Ok(Joined { codes: codes.to_vec(), flags: [true, false], members: members.iter().map(|i| member(i, within)).collect::<Result<_, _>>()?, material: 0 })
    };
    applied.links = part.links.iter().map(|l| joined(&l.codes, &l.points, part.points.len())).collect::<Result<_, _>>()?;
    applied.shapes = part.shapes.iter().map(|l| joined(&l.codes, &l.links, part.links.len())).collect::<Result<_, _>>()?;
    Ok(())
}

/// The words of an applied subassembly with its region's targets: the list
/// `n + 4` of a region's target entry is the word `n`. Of several objects
/// the application names the one a station reaches; which one that was is
/// not told here, and the first stands for them.
fn take_targets(applied: &mut Applied, region: &Region) {
    let handle = applied.subassembly[0].reference.0;
    let entry = region.entries.iter().find(|e| e.subassembly.0 == handle);
    for (which, word) in applied.words.iter_mut().take(LISTS - 4).enumerate() {
        let list = entry.and_then(|e| e.lists.get(which + 4));
        *word = Word::Items(list.into_iter().flatten().map(applied_target).collect());
    }
}

fn applied_target(t: &Target) -> Target {
    let mut t = t.clone();
    if t.class & 0xDF == 0x17 {
        t.class = 0x1017;
        t.farthest = 0;
        t.objects.truncate(1);
    }
    t
}

/// Puts the build's lines and codes into the record.
fn lines(doc: &CadDocument, v: &mut Record, build: &CorridorBuild) -> Result<(), DxfError> {
    let mut codes: BTreeSet<String> = BTreeSet::new();
    for (b, line) in v.baselines.iter_mut().enumerate() {
        let stations: Vec<f64> = line.regions.iter().flat_map(|r| r.stations.iter().map(|s| s.station)).collect();
        let points = line.regions.iter().flat_map(|r| &r.stations).flat_map(|s| &s.applied).flat_map(|a| &a.points);
        let own: BTreeSet<&str> = points.flat_map(|p| p.codes.iter().map(String::as_str)).collect();
        let mut runs: BTreeMap<&str, Vec<Vec<(f64, Vector3)>>> = own.iter().map(|c| (*c, Vec::new())).collect();
        codes.extend(own.into_iter().map(String::from));
        for l in build.lines.iter().filter(|l| l.baseline == b) {
            let runs = runs.get_mut(l.code.as_str()).ok_or_else(|| invalid("a line's code is none of its baseline's points"))?;
            if l.points.is_empty() || l.points.windows(2).any(|w| w[0].0 >= w[1].0) {
                return Err(invalid("a line needs points in station order"));
            }
            match runs.iter_mut().find(|r| r.last() == l.points.first()) {
                Some(run) => run.extend(&l.points[1..]),
                None => runs.push(l.points.clone()),
            }
        }
        line.lines = runs
            .into_iter()
            .filter(|(_, runs)| !runs.is_empty())
            .map(|(code, runs)| Lines {
                code: code.into(),
                runs: runs
                    .into_iter()
                    .map(|run| {
                        let end = run.len() - 1;
                        let point = |(i, (station, p)): (usize, (f64, Vector3))| LinePoint { station, at: [p.x, p.y, p.z], last: i == end && stations.last().is_some_and(|l| station < *l) };
                        run.into_iter().enumerate().map(point).collect()
                    })
                    .collect(),
            })
            .collect();
    }
    if build.lines.iter().any(|l| l.baseline >= v.baselines.len()) {
        return Err(invalid("a line is of no baseline"));
    }
    let styles = code_styles(doc, v.head_refs[2].0);
    let style = |code: &str| styles.as_ref().map_or(0, |(others, own)| own.get(code).copied().filter(|h| *h != 0).unwrap_or(*others));
    let old: BTreeMap<&str, &Code> = v.codes.iter().map(|c| (c.text.as_str(), c)).collect();
    let some = v.codes.first().map_or(0, |c| c.style.0);
    let codes: Vec<Code> = codes
        .into_iter()
        .map(|code| match old.get(code.as_str()) {
            Some(own) => (*own).clone(),
            None => Code { two: 0b11, word: 0, style: Reference(Some(style(&code)).filter(|h| *h != 0).unwrap_or(some), HARD), text: code },
        })
        .collect();
    v.codes = codes;
    let [low, high] = build.extents;
    v.extents = [low.x, low.y, low.z, high.x, high.y, high.z];
    if v.extents.iter().any(|x| !x.is_finite()) {
        return Err(invalid("the box around the corridor is not finite"));
    }
    v.tail = BUILT_END.bytes().map(|b| b == b'1').collect();
    closing_references(v);
    Ok(())
}

/// The references the closing run counts: a hard and a soft one to the
/// alignment of the baseline (24 of 24 corridors the application built). The
/// application does not open a drawing whose record lacks them (#2031).
// ponytail: all 24 have one baseline. What a corridor of several counts is not
// measured: the references the application gave it stay, a new one gets those
// of its first baseline, for the count of 1 it is written with.
fn closing_references(v: &mut Record) {
    if v.tail_refs.is_empty() || v.baselines.len() == 1 {
        let line = &v.baselines[0];
        let along = if line.alignment.0 != 0 { line.alignment.0 } else { line.feature_line.0 };
        v.tail_refs = vec![Reference(along, HARD), Reference(along, SOFT)];
    }
}

/// The feature line styles a code set gives: for the codes it does not
/// list, and by code.
fn code_styles(doc: &CadDocument, set: u64) -> Option<(u64, BTreeMap<String, u64>)> {
    let Some(ObjectType::Civil(set)) = doc.objects.get(&Handle::new(set)) else { return None };
    set.code_set_feature_line_styles()
}

#[cfg(test)]
mod tests;
