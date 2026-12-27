//! A built corridor's record field by field, described once for reading and
//! for writing: a [`Stream`] either fills each field from the record or puts
//! it into one, so what is read is written the same way. The layout is the
//! one [`super::super::corridor`] documents (see its `walk`, `station`,
//! `body` and `region`).

use super::super::alignment::KeyValue;
use super::super::bits::Bits;
use super::super::corridor::{CorridorDefinition, TargetKind};
use super::support::{invalid, put_entity, Ref};
use crate::classes::aec::decode::{entity_body, Body};
use crate::classes::ToolsetEntity;
use crate::entities::EntityCommon;
use crate::error::DxfError;
use crate::io::dwg::dwg_reference_type::DwgReferenceType;
use crate::io::dwg::dwg_stream_readers::bit_reader::TextList;
use crate::io::dwg::dwg_stream_writers::DwgMergedWriter;
use crate::types::Handle;
use crate::CadDocument;

pub(super) type Guid = [u8; 16];

/// Reads or writes the record's three streams: its fields, its texts and
/// its references.
pub(super) trait Stream {
    fn long(&mut self, v: &mut i32) -> Option<()>;
    fn double(&mut self, v: &mut f64) -> Option<()>;
    fn bit(&mut self, v: &mut bool) -> Option<()>;
    fn byte(&mut self, v: &mut u8) -> Option<()>;
    /// `count` bits (up to 8) as a number.
    fn few(&mut self, v: &mut u8, count: usize) -> Option<()>;
    fn raw_long(&mut self, v: &mut i32) -> Option<()>;
    fn text(&mut self, v: &mut String) -> Option<()>;
    fn reference(&mut self, v: &mut Reference) -> Option<()>;
    /// The references left.
    fn other_references(&mut self, v: &mut Vec<Reference>) -> Option<()>;
    /// Bits kept as they are: `probe` says where they end.
    fn span(&mut self, v: &mut Vec<bool>, probe: fn(&mut Bits<'_>) -> Option<()>) -> Option<()>;
    /// The built stations are passed over, not kept.
    fn skips_stations(&self) -> bool {
        false
    }
    /// Texts are passed over from here on, or read again.
    fn skip_texts(&mut self, _: bool) {}

    fn guid(&mut self, v: &mut Guid) -> Option<()> {
        v.iter_mut().try_for_each(|b| self.byte(b))
    }
    /// A field with one value.
    fn fixed(&mut self, want: i32) -> Option<()> {
        let mut v = want;
        self.long(&mut v)?;
        (v == want).then_some(())
    }
}

/// A reference and its kind's code.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub(super) struct Reference(pub u64, pub u8);

pub(super) struct Reader<'a> {
    bits: Bits<'a>,
    data: &'a [u8],
    texts: TextList,
    /// The text to read next.
    text: usize,
    refs: std::vec::IntoIter<(u64, u8)>,
    /// Built stations, nearly the whole of a record, are passed over.
    skips_stations: bool,
    skip_texts: bool,
}

impl<'a> Reader<'a> {
    fn new(body: Body<'a>, at: usize, first_text: usize, first_reference: usize) -> Option<Self> {
        let mut refs = body.refs.into_iter();
        if first_reference > 0 {
            refs.nth(first_reference - 1)?;
        }
        (first_text <= body.texts.len()).then_some(())?;
        Some(Reader { bits: Bits::new(body.data, at, body.end), data: body.data, texts: body.texts, text: first_text, refs, skips_stations: false, skip_texts: false })
    }
}

impl Stream for Reader<'_> {
    fn long(&mut self, v: &mut i32) -> Option<()> {
        *v = self.bits.bit_long()?;
        Some(())
    }
    fn double(&mut self, v: &mut f64) -> Option<()> {
        *v = self.bits.bit_double()?;
        Some(())
    }
    fn bit(&mut self, v: &mut bool) -> Option<()> {
        *v = self.bits.bit()?;
        Some(())
    }
    fn byte(&mut self, v: &mut u8) -> Option<()> {
        *v = self.bits.raw_short_byte()?;
        Some(())
    }
    fn few(&mut self, v: &mut u8, count: usize) -> Option<()> {
        *v = self.bits.bits_value(count)?;
        Some(())
    }
    fn raw_long(&mut self, v: &mut i32) -> Option<()> {
        *v = self.bits.raw_long()?;
        Some(())
    }
    fn text(&mut self, v: &mut String) -> Option<()> {
        if self.skip_texts {
            (self.text < self.texts.len()).then_some(())?;
        } else {
            *v = self.texts.get(self.text)?;
        }
        self.text += 1;
        Some(())
    }
    fn reference(&mut self, v: &mut Reference) -> Option<()> {
        let (handle, kind) = self.refs.next()?;
        *v = Reference(handle, kind);
        Some(())
    }
    fn other_references(&mut self, v: &mut Vec<Reference>) -> Option<()> {
        *v = self.refs.by_ref().map(|(handle, kind)| Reference(handle, kind)).collect();
        Some(())
    }
    fn span(&mut self, v: &mut Vec<bool>, probe: fn(&mut Bits<'_>) -> Option<()>) -> Option<()> {
        let from = self.bits.pos;
        probe(&mut self.bits)?;
        *v = (from..self.bits.pos).map(|i| self.data[i / 8] >> (7 - i % 8) & 1 == 1).collect();
        Some(())
    }
    fn skips_stations(&self) -> bool {
        self.skips_stations
    }
    fn skip_texts(&mut self, skip: bool) {
        self.skip_texts = skip;
    }
}

/// Puts the fields into a record writer.
struct Writer<'a> {
    fields: &'a mut DwgMergedWriter,
}

impl Stream for Writer<'_> {
    fn long(&mut self, v: &mut i32) -> Option<()> {
        self.fields.write_bit_long(*v);
        Some(())
    }
    fn double(&mut self, v: &mut f64) -> Option<()> {
        self.fields.write_bit_double(*v);
        Some(())
    }
    fn bit(&mut self, v: &mut bool) -> Option<()> {
        self.fields.write_bit(*v);
        Some(())
    }
    fn byte(&mut self, v: &mut u8) -> Option<()> {
        self.fields.write_byte(*v);
        Some(())
    }
    fn few(&mut self, v: &mut u8, count: usize) -> Option<()> {
        (0..count).rev().for_each(|i| self.fields.write_bit(*v >> i & 1 == 1));
        Some(())
    }
    fn raw_long(&mut self, v: &mut i32) -> Option<()> {
        self.fields.write_bytes(&v.to_le_bytes());
        Some(())
    }
    fn text(&mut self, _: &mut String) -> Option<()> {
        Some(())
    }
    fn reference(&mut self, _: &mut Reference) -> Option<()> {
        Some(())
    }
    fn other_references(&mut self, _: &mut Vec<Reference>) -> Option<()> {
        Some(())
    }
    fn span(&mut self, v: &mut Vec<bool>, _: fn(&mut Bits<'_>) -> Option<()>) -> Option<()> {
        v.iter().for_each(|b| self.fields.write_bit(*b));
        Some(())
    }
}

/// Lists the texts and the references.
struct Lister(super::support::Body);

fn kind(code: u8) -> Option<DwgReferenceType> {
    [DwgReferenceType::SoftOwnership, DwgReferenceType::HardOwnership, DwgReferenceType::SoftPointer, DwgReferenceType::HardPointer].into_iter().find(|k| k.code() == code)
}

/// A reference by its kind's code.
pub(super) fn reference(handle: u64, code: u8) -> Option<Ref> {
    Some(Ref(kind(code)?, handle))
}

impl Stream for Lister {
    fn long(&mut self, _: &mut i32) -> Option<()> {
        Some(())
    }
    fn double(&mut self, _: &mut f64) -> Option<()> {
        Some(())
    }
    fn bit(&mut self, _: &mut bool) -> Option<()> {
        Some(())
    }
    fn byte(&mut self, _: &mut u8) -> Option<()> {
        Some(())
    }
    fn few(&mut self, _: &mut u8, _: usize) -> Option<()> {
        Some(())
    }
    fn raw_long(&mut self, _: &mut i32) -> Option<()> {
        Some(())
    }
    fn text(&mut self, v: &mut String) -> Option<()> {
        self.0.strings.push(v.clone());
        Some(())
    }
    fn reference(&mut self, v: &mut Reference) -> Option<()> {
        self.0.refs.push(reference(v.0, v.1)?);
        Some(())
    }
    fn other_references(&mut self, v: &mut Vec<Reference>) -> Option<()> {
        v.iter_mut().try_for_each(|r| self.reference(r))
    }
    fn span(&mut self, _: &mut Vec<bool>, _: fn(&mut Bits<'_>) -> Option<()>) -> Option<()> {
        Some(())
    }
}

/// A count and its items.
fn list<S: Stream, T: Default + Clone>(s: &mut S, v: &mut Vec<T>, mut item: impl FnMut(&mut S, &mut T) -> Option<()>) -> Option<()> {
    let mut n = i32::try_from(v.len()).ok()?;
    s.long(&mut n)?;
    let n = usize::try_from(n).ok().filter(|n| *n <= 1_000_000)?;
    // The items are made as they are read: a count can be wrong.
    for i in 0..n {
        if i == v.len() {
            v.push(T::default());
        }
        item(s, &mut v[i])?;
    }
    Some(())
}

fn object<S: Stream>(s: &mut S) -> Option<()> {
    s.fixed(80)?;
    s.fixed(80)?;
    s.fixed(0x04BE_0000)
}

/// A nested object with its text and its reference.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Object {
    pub text: String,
    pub reference: Reference,
}

fn held<S: Stream>(s: &mut S, v: &mut Object) -> Option<()> {
    object(s)?;
    s.text(&mut v.text)?;
    s.reference(&mut v.reference)
}

/// A subassembly of an assembly: what it is, what it hangs from and the
/// index of the point there.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Node {
    pub subassembly: Object,
    pub parent: Object,
    pub point: i32,
    pub offset: f64,
    pub elevation: f64,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Group {
    pub name: String,
    pub text: String,
    pub nodes: Vec<Node>,
}

/// `BL, BL, BL n, n x {BL k, k x node}, BL`.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Groups {
    pub before: [i32; 2],
    pub groups: Vec<Group>,
    pub after: i32,
}

fn groups<S: Stream>(s: &mut S, v: &mut Groups) -> Option<()> {
    v.before.iter_mut().try_for_each(|x| s.long(x))?;
    list(s, &mut v.groups, |s, g: &mut Group| {
        s.text(&mut g.name)?;
        s.text(&mut g.text)?;
        list(s, &mut g.nodes, |s, n: &mut Node| {
            held(s, &mut n.subassembly)?;
            held(s, &mut n.parent)?;
            s.long(&mut n.point)?;
            s.double(&mut n.offset)?;
            s.double(&mut n.elevation)
        })
    })?;
    s.long(&mut v.after)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Point {
    pub codes: Vec<String>,
    pub number: i32,
    pub at: [f64; 3],
}

/// A link (its members are points) or a shape (its members are links).
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Joined {
    pub codes: Vec<String>,
    pub flags: [bool; 2],
    pub members: Vec<i32>,
    /// Shapes only.
    pub material: i32,
}

fn joined<S: Stream>(s: &mut S, v: &mut Joined, shape: bool) -> Option<()> {
    list(s, &mut v.codes, S::text)?;
    v.flags.iter_mut().try_for_each(|b| s.bit(b))?;
    list(s, &mut v.members, S::raw_long)?;
    if shape {
        s.long(&mut v.material)?;
    }
    Some(())
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Parameter {
    pub class: i32,
    pub kind: i32,
    pub integer: i32,
    pub double: f64,
    pub value: String,
    pub flag: bool,
    /// `None` without the choices' count.
    pub choices: Option<Vec<(i32, String, String)>>,
    pub index: i32,
    pub texts: [String; 4],
}

fn parameters<S: Stream>(s: &mut S, v: &mut [Vec<Parameter>; 3]) -> Option<()> {
    s.fixed(0)?;
    s.fixed(0)?;
    let mut six = 0b01_1010;
    s.few(&mut six, 6)?;
    (six == 0b01_1010).then_some(())?;
    for (which, set) in v.iter_mut().enumerate() {
        list(s, set, |s, p: &mut Parameter| {
            s.long(&mut p.class)?;
            s.long(&mut p.kind)?;
            match which {
                0 => s.long(&mut p.integer)?,
                1 => s.double(&mut p.double)?,
                _ => {}
            }
            s.bit(&mut p.flag)?;
            choices(s, &mut p.choices, |s, c| s.long(&mut c.0))?;
            s.long(&mut p.index)?;
            p.texts.iter_mut().try_for_each(|t| s.text(t))?;
            for c in p.choices.iter_mut().flatten() {
                s.text(&mut c.1)?;
                s.text(&mut c.2)?;
            }
            if which == 2 {
                s.text(&mut p.value)?;
            }
            Some(())
        })?;
    }
    Some(())
}

/// `B`, and with it set a count and its items.
fn choices<S: Stream, T: Default + Clone>(s: &mut S, v: &mut Option<Vec<T>>, item: impl FnMut(&mut S, &mut T) -> Option<()>) -> Option<()> {
    let mut has = v.is_some();
    s.bit(&mut has)?;
    if has {
        list(s, v.get_or_insert_with(Vec::new), item)?;
    }
    Some(())
}

/// A target parameter's item.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Target {
    pub class: i32,
    pub integer: i32,
    pub double: f64,
    pub objects: Vec<Object>,
    pub farthest: i32,
    pub flag: bool,
    pub choices: Option<Vec<i32>>,
    pub index: i32,
    pub texts: [String; 4],
}

fn target<S: Stream>(s: &mut S, v: &mut Target) -> Option<()> {
    s.long(&mut v.class)?;
    s.fixed(0)?;
    v.texts.iter_mut().try_for_each(|t| s.text(t))?;
    match v.class & 0xDF {
        0x12 => s.long(&mut v.integer)?,
        0x13 => s.double(&mut v.double)?,
        0x14 => {}
        0x15 => {
            if v.objects.is_empty() {
                v.objects.push(Object::default());
            }
            held(s, &mut v.objects[0])?;
        }
        0x17 => {
            list(s, &mut v.objects, held)?;
            s.long(&mut v.farthest)?;
        }
        _ => return None,
    }
    s.bit(&mut v.flag)?;
    choices(s, &mut v.choices, S::long)?;
    s.long(&mut v.index)
}

/// A word of an applied subassembly: its target items, or a value without
/// items.
#[derive(Debug, Clone, PartialEq)]
pub(super) enum Word {
    Items(Vec<Target>),
    Value(i32),
}

impl Default for Word {
    fn default() -> Self {
        Word::Items(Vec::new())
    }
}

pub(super) const WORDS: usize = 18;

/// A subassembly applied at a station.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Applied {
    pub subassembly: [Object; 2],
    pub points: Vec<Point>,
    pub links: Vec<Joined>,
    pub shapes: Vec<Joined>,
    pub parameters: [Vec<Parameter>; 3],
    pub words: Vec<Word>,
    /// -1, 0 for an empty one, 3 in some records.
    pub end: i32,
}

fn applied<S: Stream>(s: &mut S, v: &mut Applied) -> Option<()> {
    held(s, &mut v.subassembly[0])?;
    s.fixed(8)?;
    held(s, &mut v.subassembly[1])?;
    list(s, &mut v.points, |s, p: &mut Point| {
        list(s, &mut p.codes, S::text)?;
        s.long(&mut p.number)?;
        p.at.iter_mut().try_for_each(|x| s.double(x))
    })?;
    list(s, &mut v.links, |s, l| joined(s, l, false))?;
    list(s, &mut v.shapes, |s, l| joined(s, l, true))?;
    parameters(s, &mut v.parameters)?;
    v.words.resize_with(WORDS, Word::default);
    for word in &mut v.words {
        let mut n = match word {
            Word::Items(items) => i32::try_from(items.len()).ok()?,
            Word::Value(value) => *value,
        };
        s.long(&mut n)?;
        if n < 0 {
            (n as u32 >> 16 == 0x8004).then_some(())?;
            *word = Word::Value(n);
        } else if let Word::Items(items) = word {
            items.resize_with(usize::try_from(n).ok().filter(|n| *n < 10_000)?, Target::default);
            items.iter_mut().try_for_each(|t| target(s, t))?;
        }
    }
    s.long(&mut v.end)?;
    matches!(v.end, -1 | 0 | 3).then_some(())
}

/// A built station.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Station {
    /// The bit before every station of a region but the first.
    pub lead: bool,
    pub station: f64,
    pub guid: Guid,
    pub text: String,
    pub groups: Groups,
    pub applied: Vec<Applied>,
}

fn station<S: Stream>(s: &mut S, v: &mut Station, first: bool) -> Option<()> {
    if !first {
        s.bit(&mut v.lead)?;
    }
    s.double(&mut v.station)?;
    s.guid(&mut v.guid)?;
    s.text(&mut v.text)?;
    groups(s, &mut v.groups)?;
    list(s, &mut v.applied, applied)?;
    s.fixed(19)
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct TargetEntry {
    pub subassembly: Reference,
    pub lists: Vec<Vec<Target>>,
}

/// The lists of a target entry.
pub(super) const LISTS: usize = 10;

/// A region: its stations and its block.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Region {
    pub stations: Vec<Station>,
    pub lead: bool,
    pub guid: Guid,
    pub text: String,
    pub assembly: Reference,
    pub groups: Groups,
    pub assembly_texts: [String; 2],
    /// The alignment anchors of the ends, in a corridor locked to geometry.
    pub locks: [Guid; 2],
    pub ends: [f64; 2],
    pub two: u8,
    pub tangents: f64,
    pub curves: f64,
    pub flags: i32,
    pub zero: f64,
    pub spirals: f64,
    pub profile_curves: f64,
    pub id: Guid,
    pub target_flags: i32,
    pub words: [i32; 2],
    pub entries: Vec<TargetEntry>,
    pub extra_stations: Vec<f64>,
    pub three: u8,
    /// Unbuilt only: the word after it, where a built one has the count of
    /// the next region's stations.
    pub next: i32,
    pub name: String,
}

fn region<S: Stream>(s: &mut S, v: &mut Region, count: usize, locked: bool) -> Option<()> {
    if s.skips_stations() {
        s.skip_texts(true);
        let mut passed = Station::default();
        (0..count).try_for_each(|i| station(s, &mut passed, i == 0))?;
        s.skip_texts(false);
    } else {
        v.stations.resize_with(count, Station::default);
        for (i, x) in v.stations.iter_mut().enumerate() {
            station(s, x, i == 0)?;
        }
    }
    if count > 0 {
        s.bit(&mut v.lead)?;
    }
    s.guid(&mut v.guid)?;
    s.text(&mut v.text)?;
    s.reference(&mut v.assembly)?;
    groups(s, &mut v.groups)?;
    v.assembly_texts.iter_mut().try_for_each(|t| s.text(t))?;
    for (id, end) in v.locks.iter_mut().zip(&mut v.ends) {
        if locked {
            s.guid(id)?;
        }
        s.double(end)?;
    }
    s.few(&mut v.two, 2)?;
    s.double(&mut v.tangents)?;
    s.double(&mut v.curves)?;
    s.long(&mut v.flags)?;
    s.double(&mut v.zero)?;
    s.double(&mut v.spirals)?;
    s.double(&mut v.profile_curves)?;
    s.guid(&mut v.id)?;
    s.long(&mut v.target_flags)?;
    v.words.iter_mut().try_for_each(|x| s.long(x))?;
    list(s, &mut v.entries, |s, e: &mut TargetEntry| {
        s.reference(&mut e.subassembly)?;
        e.lists.resize_with(LISTS, Vec::new);
        e.lists.iter_mut().try_for_each(|items| list(s, items, target))
    })?;
    list(s, &mut v.extra_stations, S::double)?;
    s.few(&mut v.three, 3)?;
    s.text(&mut v.name)
}

/// A point of a feature line, and whether its piece ends there.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct LinePoint {
    pub station: f64,
    pub at: [f64; 3],
    pub last: bool,
}

/// The feature lines of a point code along a baseline.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Lines {
    pub code: String,
    pub runs: Vec<Vec<LinePoint>>,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Baseline {
    pub feature_line: Reference,
    pub alignment: Reference,
    pub profile: Reference,
    pub regions: Vec<Region>,
    /// Built only: the assembly of its last region.
    pub lead: bool,
    pub guid: Guid,
    pub lines: Vec<Lines>,
    /// `B 1, BL, B` before its identifier: 0 and 0 built, 2 and 1 unbuilt.
    pub form: (bool, i32, bool),
    pub id: Guid,
    pub name: String,
    pub stations: Vec<Added>,
}

/// A station added by hand.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Added {
    /// Its anchor, in a built corridor locked to geometry.
    pub lock: Guid,
    pub station: f64,
    pub description: String,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Surface {
    pub guid: Guid,
    pub flags: [bool; 3],
    pub name: String,
    pub link_codes: Vec<(bool, String)>,
    pub zero: i32,
    pub line_codes: Vec<(bool, String)>,
    pub overhang: i32,
    pub refs: [Reference; 4],
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Component {
    pub first: i32,
    pub line: i32,
    pub reversed: bool,
    pub ends: [f64; 2],
    pub three: u8,
    pub guid: Guid,
    pub reference: Reference,
}

#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Boundary {
    pub kind: i32,
    pub name: String,
    pub description: String,
    pub corners: Vec<[f64; 3]>,
    pub components: Vec<Component>,
    pub reference: Reference,
}

/// The settings of a feature line code: two bits, a word and its style.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Code {
    pub two: u8,
    pub word: i32,
    pub text: String,
    pub style: Reference,
}

/// The whole record.
#[derive(Debug, Clone, Default, PartialEq)]
pub(super) struct Record {
    /// The class word: it differs from save to save.
    pub word: i32,
    pub four: u8,
    pub keys: Vec<(u32, KeyValue)>,
    /// The two bits before and after a GUID, zero in newer files.
    pub around: [u8; 2],
    pub guid: Guid,
    /// The class name, "", the name and the description, then a text per
    /// text key.
    pub texts: Vec<String>,
    pub head_refs: [Reference; 3],
    pub codes: Vec<Code>,
    pub surfaces: Vec<Surface>,
    pub maximum_side: f64,
    pub outlines: Vec<(String, Vec<Boundary>)>,
    pub rebuild: [bool; 2],
    pub layout: u8,
    /// The low three bits of the baselines' count and the bit after it.
    pub count_bits: (u8, bool),
    pub baselines: Vec<Baseline>,
    /// The box around it: its lowest and its highest corner, zero in an
    /// unbuilt corridor.
    pub extents: [f64; 6],
    /// What closes the record, and the references it holds.
    pub tail: Vec<bool>,
    pub tail_refs: Vec<Reference>,
}

/// The keys a corridor holds (see [`super::super::alignment::read_key`]);
/// those that take a reference are not read.
fn key<S: Stream>(s: &mut S, (id, value): &mut (u32, KeyValue)) -> Option<()> {
    let mut word = *id as i32;
    s.long(&mut word)?;
    *id = word as u32;
    if KeyValue::has_reference(*id) {
        return None;
    }
    match *id >> 24 {
        0x04 => Some(()),
        0x01 | 0x0A | 0x0D => {
            let mut v = if let KeyValue::Long(v) = value { *v } else { 0 };
            s.long(&mut v)?;
            *value = KeyValue::Long(v);
            Some(())
        }
        0x02 => {
            let mut v = if let KeyValue::Double(v) = value { *v } else { 0.0 };
            s.double(&mut v)?;
            *value = KeyValue::Double(v);
            Some(())
        }
        0x0B | 0x19 => {
            let mut v = if let KeyValue::Longs(v) = value { std::mem::take(v) } else { Vec::new() };
            list(s, &mut v, S::long)?;
            *value = KeyValue::Longs(v);
            Some(())
        }
        0x0C => {
            let mut v = if let KeyValue::Doubles(v) = value { std::mem::take(v) } else { Vec::new() };
            list(s, &mut v, S::double)?;
            *value = KeyValue::Doubles(v);
            Some(())
        }
        0x13 | 0x16 => {
            let v = if let KeyValue::Raw(v) = value { *v } else { 0 };
            let (mut low, mut high) = (v as u32 as i32, (v >> 32) as i32);
            s.raw_long(&mut low)?;
            s.raw_long(&mut high)?;
            *value = KeyValue::Raw(u64::from(high as u32) << 32 | u64::from(low as u32));
            Some(())
        }
        _ => None,
    }
}

fn rest(b: &mut Bits<'_>) -> Option<()> {
    b.skip(b.remaining())
}

pub(super) fn record<S: Stream>(s: &mut S, v: &mut Record) -> Option<()> {
    for want in [80, 0, 80, 80, 0, 0x1002_5F04] {
        s.fixed(want)?;
    }
    s.long(&mut v.word)?;
    s.few(&mut v.four, 4)?;
    let mut n = u8::try_from(v.keys.len()).ok()?;
    s.byte(&mut n)?;
    v.keys.resize(usize::from(n), (0, KeyValue::None));
    v.keys.iter_mut().try_for_each(|k| key(s, k))?;
    s.few(&mut v.around[0], 2)?;
    s.guid(&mut v.guid)?;
    s.few(&mut v.around[1], 2)?;
    let mut eighty_two = 82;
    s.byte(&mut eighty_two)?;
    (eighty_two == 82).then_some(())?;
    v.texts.resize(4 + v.keys.iter().filter(|k| k.0 >> 24 == 0x04).count(), String::new());
    v.texts.iter_mut().try_for_each(|t| s.text(t))?;
    v.head_refs.iter_mut().try_for_each(|r| s.reference(r))?;
    list(s, &mut v.codes, |s, c: &mut Code| {
        s.few(&mut c.two, 2)?;
        s.long(&mut c.word)?;
        s.text(&mut c.text)?;
        s.reference(&mut c.style)
    })?;
    list(s, &mut v.surfaces, |s, x: &mut Surface| {
        s.guid(&mut x.guid)?;
        x.flags.iter_mut().try_for_each(|b| s.bit(b))?;
        s.text(&mut x.name)?;
        let code = |s: &mut S, c: &mut (bool, String)| {
            s.bit(&mut c.0)?;
            s.text(&mut c.1)
        };
        list(s, &mut x.link_codes, code)?;
        s.long(&mut x.zero)?;
        list(s, &mut x.line_codes, code)?;
        s.long(&mut x.overhang)?;
        x.refs.iter_mut().try_for_each(|r| s.reference(r))
    })?;
    s.double(&mut v.maximum_side)?;
    list(s, &mut v.outlines, |s, (surface, boundaries): &mut (String, Vec<Boundary>)| {
        s.text(surface)?;
        list(s, boundaries, |s, b: &mut Boundary| {
            s.long(&mut b.kind)?;
            s.text(&mut b.name)?;
            s.text(&mut b.description)?;
            s.reference(&mut b.reference)?;
            if (b.kind as u32) < 0x1_0000 {
                return list(s, &mut b.components, |s, c: &mut Component| {
                    s.long(&mut c.first)?;
                    s.long(&mut c.line)?;
                    s.bit(&mut c.reversed)?;
                    c.ends.iter_mut().try_for_each(|x| s.double(x))?;
                    s.few(&mut c.three, 3)?;
                    s.guid(&mut c.guid)?;
                    s.reference(&mut c.reference)
                });
            }
            list(s, &mut b.corners, |s, c: &mut [f64; 3]| c.iter_mut().try_for_each(|x| s.double(x)))
        })
    })?;
    s.fixed(0)?;
    v.rebuild.iter_mut().try_for_each(|b| s.bit(b))?;
    let mut thirty_two = 32;
    s.byte(&mut thirty_two)?;
    (thirty_two == 32).then_some(())?;
    s.byte(&mut v.layout)?;
    let locked = match v.layout {
        0x28 => true,
        0x48 => false,
        _ => return None,
    };
    let mut count = u8::try_from(v.baselines.len()).ok().filter(|n| *n < 32)? << 3 | v.count_bits.0;
    s.byte(&mut count)?;
    v.count_bits.0 = count & 7;
    s.bit(&mut v.count_bits.1)?;
    let last = usize::from(count >> 3).checked_sub(1)?;
    v.baselines.resize_with(last + 1, Baseline::default);
    let mut regions = u8::try_from(v.baselines[0].regions.len()).ok().filter(|n| *n < 64)?;
    s.few(&mut regions, 6)?;
    let mut regions = i32::from(regions);
    // Each region's count of stations is before it: 0 in an unbuilt
    // corridor.
    let count = |r: Option<&Region>| r.map_or(Some(0), |r| i32::try_from(r.stations.len()).ok());
    let mut built = None;
    for (b, line) in v.baselines.iter_mut().enumerate() {
        if b > 0 {
            regions = i32::try_from(line.regions.len()).ok()?;
            s.long(&mut regions)?;
        }
        s.reference(&mut line.feature_line)?;
        s.reference(&mut line.alignment)?;
        s.reference(&mut line.profile)?;
        line.regions.resize_with(usize::try_from(regions).ok().filter(|n| (1..10_000).contains(n))?, Region::default);
        let mut stations = count(line.regions.first())?;
        s.long(&mut stations)?;
        let built = *built.get_or_insert(stations > 0);
        for r in 0..line.regions.len() {
            ((stations > 0) == built).then_some(())?;
            region(s, &mut line.regions[r], usize::try_from(stations).ok().filter(|n| *n < 1_000_000)?, locked)?;
            stations = match line.regions.get(r + 1) {
                Some(next) if built => count(Some(next))?,
                None if built => 1,
                _ => line.regions[r].next,
            };
            s.long(&mut stations)?;
            if !built {
                line.regions[r].next = std::mem::take(&mut stations);
            }
        }
        if built {
            (stations == 1).then_some(())?;
            s.bit(&mut line.lead)?;
            s.guid(&mut line.guid)?;
            list(s, &mut line.lines, |s, l: &mut Lines| {
                s.text(&mut l.code)?;
                list(s, &mut l.runs, |s, run: &mut Vec<LinePoint>| {
                    list(s, run, |s, p: &mut LinePoint| {
                        s.double(&mut p.station)?;
                        p.at.iter_mut().try_for_each(|x| s.double(x))?;
                        s.bit(&mut p.last)
                    })
                })
            })?;
        }
        s.bit(&mut line.form.0)?;
        s.long(&mut line.form.1)?;
        s.bit(&mut line.form.2)?;
        s.guid(&mut line.id)?;
        s.text(&mut line.name)?;
        list(s, &mut line.stations, |s, x: &mut Added| {
            if locked && built {
                s.guid(&mut x.lock)?;
            }
            s.double(&mut x.station)?;
            s.text(&mut x.description)
        })?;
    }
    v.extents.iter_mut().try_for_each(|x| s.double(x))?;
    s.span(&mut v.tail, rest)?;
    s.other_references(&mut v.tail_refs)
}

/// The parameters a subassembly stores, with what
/// [`subassembly_parameters`](ToolsetEntity::subassembly_parameters) leaves
/// out.
pub(super) fn stored_parameters(a: &ToolsetEntity) -> Option<[Vec<Parameter>; 3]> {
    let body = entity_body(a)?;
    let (at, first) = super::super::subassembly::parameters_at(body.data, body.start, body.end, &body.texts.all())?;
    let mut s = Reader::new(body, at, first, 0)?;
    let mut v = Default::default();
    parameters(&mut s, &mut v)?;
    Some(v)
}

/// The node groups in the record of an assembly: from the bit, the text and
/// the reference they start at.
pub(super) fn stored_groups(a: &ToolsetEntity, at: usize, first_text: usize, first_reference: usize) -> Option<Groups> {
    let mut v = Groups::default();
    groups(&mut Reader::new(entity_body(a)?, at, first_text, first_reference)?, &mut v)?;
    Some(v)
}

/// The corridor record of `a`, `None` when it is not laid out as described.
pub(super) fn read(a: &ToolsetEntity) -> Option<Record> {
    read_body(entity_body(a)?, false)
}

fn read_body(body: Body<'_>, skips_stations: bool) -> Option<Record> {
    let start = body.start;
    let mut s = Reader::new(body, start, 0, 0)?;
    s.skips_stations = skips_stations;
    let mut v = Record::default();
    record(&mut s, &mut v)?;
    (s.text == s.texts.len() && s.refs.len() == 0).then_some(v)
}

/// Fills the names in the definition of a built corridor from its record's
/// body; they stay empty for a record that is not laid out as described.
pub(in crate::classes::aec::civil) fn name_built(body: Body<'_>, def: &mut CorridorDefinition) {
    let Some(v) = read_body(body, true) else { return };
    let boundaries: Vec<(&String, &Boundary)> = v.outlines.iter().flat_map(|(s, list)| list.iter().map(move |b| (s, b))).collect();
    let regions = |b: usize| def.baselines[b].regions.len();
    if v.surfaces.len() != def.surfaces.len() || boundaries.len() != def.boundaries.len() || v.baselines.len() != def.baselines.len() || v.baselines.iter().enumerate().any(|(b, l)| l.regions.len() != regions(b)) {
        return;
    }
    (def.name, def.description) = (v.texts[2].clone(), v.texts[3].clone());
    for (to, from) in def.surfaces.iter_mut().zip(&v.surfaces) {
        let codes = |list: &[(bool, String)]| list.iter().map(|(on, code)| (code.clone(), *on)).collect();
        to.name.clone_from(&from.name);
        (to.link_codes, to.feature_line_codes) = (codes(&from.link_codes), codes(&from.line_codes));
    }
    for (to, (surface, from)) in def.boundaries.iter_mut().zip(boundaries) {
        (to.surface, to.name, to.description) = (surface.clone(), from.name.clone(), from.description.clone());
    }
    for (to, from) in def.baselines.iter_mut().zip(&v.baselines) {
        to.name.clone_from(&from.name);
        to.stations = from.stations.iter().map(|s| (s.station, s.description.clone())).collect();
        for (to, from) in to.regions.iter_mut().zip(&from.regions) {
            to.name.clone_from(&from.name);
            let mut names = from.entries.iter().flat_map(|e| e.lists.iter().enumerate()).filter(|(l, _)| TargetKind::of_list(*l).is_some()).flat_map(|(_, items)| items).filter(|t| t.class & 0xDF == 0x15 || !t.objects.is_empty()).map(|t| &t.texts[0]);
            for t in &mut to.targets {
                if let Some(name) = names.next() {
                    t.name.clone_from(name);
                }
            }
        }
    }
}

/// Writes `v` as the corridor record `common` (in place of the entity with
/// its handle).
pub(super) fn write(doc: &mut CadDocument, common: EntityCommon, v: &Record) -> Result<Handle, DxfError> {
    // The texts and the references are listed first: they are handed over
    // before the fields are written.
    let mut v = v.clone();
    let mut listed = Lister(super::support::Body { refs: Vec::new(), strings: Vec::new() });
    record(&mut listed, &mut v).ok_or_else(|| invalid("the corridor is not one this crate writes"))?;
    put_entity(
        doc,
        "AECC_CORRIDOR",
        common,
        |w| {
            record(&mut Writer { fields: w }, &mut v);
        },
        listed.0,
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::entities::{EntityType, ExtendedEntityData};
    use crate::io::dwg::DwgReader;

    fn arch(doc: &CadDocument, h: Handle) -> Option<(&EntityCommon, &ToolsetEntity)> {
        match doc.get_entity(h)? {
            EntityType::Extended(x) => match &x.data {
                ExtendedEntityData::Civil(a) => Some((&x.common, a)),
                _ => None,
            },
            _ => None,
        }
    }

    fn bits_of(a: &ToolsetEntity) -> Vec<bool> {
        let (data, from, to) = a.main_stream().unwrap();
        (from..to).map(|i| data[i / 8] >> (7 - i % 8) & 1 == 1).collect()
    }

    /// Every built corridor of the drawings in ACADRUST_CORRIDORS is read
    /// whole and written again with the same fields, texts and references.
    #[test]
    #[ignore = "needs drawings: folders in ACADRUST_CORRIDORS, separated by ;"]
    fn built_corridors_are_written_as_they_were() {
        let folders = std::env::var("ACADRUST_CORRIDORS").unwrap();
        let files: Vec<_> = folders.split(';').flat_map(|f| std::fs::read_dir(f).unwrap()).map(|f| f.unwrap().path()).collect();
        let next = std::sync::atomic::AtomicUsize::new(0);
        let done = std::sync::atomic::AtomicUsize::new(0);
        std::thread::scope(|scope| {
            for _ in 0..6 {
                scope.spawn(|| {
                    while let Some(path) = files.get(next.fetch_add(1, std::sync::atomic::Ordering::Relaxed)) {
                        let mut doc = DwgReader::from_file(path).unwrap().read().unwrap();
                        let built: Vec<Handle> = doc.entities().map(|e| e.common().handle).filter(|h| arch(&doc, *h).is_some_and(|(_, a)| a.dxf_name == "AECC_CORRIDOR" && a.corridor_baselines().iter().any(|b| !b.is_empty()))).collect();
                        for h in built {
                            let (common, was) = arch(&doc, h).map(|(c, a)| (c.clone(), a.clone())).unwrap();
                            let v = read(&was).unwrap_or_else(|| panic!("{path:?} {h:?} is not read whole"));
                            write(&mut doc, common, &v).unwrap();
                            let now = arch(&doc, h).unwrap().1;
                            assert!(bits_of(&was) == bits_of(now), "{path:?} {h:?} fields");
                            assert!(was.decode().strings == now.decode().strings, "{path:?} {h:?} texts");
                            assert!(was.typed_handles() == now.typed_handles(), "{path:?} {h:?} references");
                            done.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
                        }
                    }
                });
            }
        });
        assert!(done.into_inner() > 0, "no built corridor in the folders");
    }
}
