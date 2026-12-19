//! The inverted clip (XCLIP, Invert) of a block reference.
//!
//! A SPATIAL_FILTER has no field that says its clip is inverted. This module
//! reads and writes the one record that does, as it was found in a DXF file
//! of an underlay whose clip is inverted (a clipped underlay keeps the record
//! in its own extension dictionary) and as it is assumed to be for the clip
//! of a block reference, which no real drawing at hand has confirmed.
//!
//! # The stored form
//!
//! The filter's boundary is the polygon that stays: the frame around the
//! block with the hole in it, the two joined by a hairline slit, so that a
//! program that knows nothing of inverted clips still shows the right
//! picture. The filter's extension dictionary holds an XRECORD named
//! `ACAD_XREC_ROUNDTRIP`, and in it two lists of group 10 points, each
//! behind a group 102 string that names it:
//!
//! | group 102 string | the points that follow |
//! |---|---|
//! | `ACAD_INVERTEDCLIP_ROUNDTRIP` | the boundary the clip was drawn with, in the coordinates of the filter's boundary |
//! | `ACAD_INVERTEDCLIP_ROUNDTRIP_COMPARE` | a copy of the filter's boundary (the slit polygon) as it was when the record was written |
//!
//! The record speaks for the filter only while the second list is the
//! filter's boundary. A program that does not know the record and changes
//! the clip leaves the record behind; the lists then differ, and the clip is
//! what the boundary says.
//!
//! The record is a shared one: other features may keep data of their own in
//! it. Whatever is not one of the two lists is left where it is.

use super::CadDocument;
use crate::objects::{ObjectType, XRecordEntry, XRecordValue};
use crate::types::{Handle, Vector2};

/// Name of the XRECORD in the filter's extension dictionary.
const ROUND_TRIP_RECORD: &str = "ACAD_XREC_ROUNDTRIP";
/// Group of the string that names a list.
const LIST_NAME_GROUP: i32 = 102;
/// Group of a point of a list.
const POINT_GROUP: i32 = 10;

/// The two lists of the record.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum List {
    /// The boundary the clip was drawn with.
    Drawn,
    /// The copy of the filter's boundary.
    Compare,
}

impl List {
    const BOTH: [List; 2] = [List::Drawn, List::Compare];

    /// The group 102 string the list stands behind.
    fn name(self) -> &'static str {
        match self {
            List::Drawn => "ACAD_INVERTEDCLIP_ROUNDTRIP",
            List::Compare => "ACAD_INVERTEDCLIP_ROUNDTRIP_COMPARE",
        }
    }

    /// The list `entry` names, when it is the name of one.
    fn named_by(entry: &XRecordEntry) -> Option<List> {
        let XRecordValue::String(text) = &entry.value else {
            return None;
        };
        if entry.code != LIST_NAME_GROUP {
            return None;
        }
        List::BOTH
            .into_iter()
            .find(|list| list.name() == text.trim())
    }

    /// The entries that store `points` as this list.
    fn entries(self, points: &[Vector2]) -> impl Iterator<Item = XRecordEntry> + '_ {
        std::iter::once(XRecordEntry::string(LIST_NAME_GROUP, self.name())).chain(
            points
                .iter()
                .map(|point| XRecordEntry::point3d(POINT_GROUP, point.x, point.y, 0.0)),
        )
    }
}

/// The point of a group 10 entry.
fn point_of(entry: &XRecordEntry) -> Option<Vector2> {
    match entry.value {
        XRecordValue::Point3D(x, y, _) if entry.code == POINT_GROUP => Some(Vector2::new(x, y)),
        _ => None,
    }
}

/// The entries of a round-trip record, told apart: the two lists of the
/// inverted clip, and everything else in the order it stands in.
#[derive(Default)]
struct Sorted {
    drawn: Option<Vec<Vector2>>,
    compare: Option<Vec<Vector2>>,
    /// What belongs to neither list.
    others: Vec<XRecordEntry>,
    /// Where in `others` the first list stood: where the lists go back in.
    slot: Option<usize>,
}

impl Sorted {
    /// A list is its name and the points right behind it; it ends at the
    /// first entry that is not a point. A list named twice counts once, the
    /// first time.
    fn of(entries: &[XRecordEntry]) -> Self {
        let mut sorted = Sorted::default();
        let mut entries = entries.iter().peekable();
        while let Some(entry) = entries.next() {
            let Some(list) = List::named_by(entry) else {
                sorted.others.push(entry.clone());
                continue;
            };
            let mut points = Vec::new();
            while let Some(point) = entries.peek().and_then(|next| point_of(next)) {
                points.push(point);
                entries.next();
            }
            sorted.slot.get_or_insert(sorted.others.len());
            let held = match list {
                List::Drawn => &mut sorted.drawn,
                List::Compare => &mut sorted.compare,
            };
            held.get_or_insert(points);
        }
        sorted
    }

    /// The record's entries again, with `lists` where the old ones stood,
    /// or at the end when there were none.
    fn with(mut self, lists: Vec<XRecordEntry>) -> Vec<XRecordEntry> {
        let at = self
            .slot
            .unwrap_or(self.others.len())
            .min(self.others.len());
        self.others.splice(at..at, lists);
        self.others
    }
}

/// Whether two boundaries are the same points. They went through a file
/// between the two places that keep them, so a coordinate may differ in its
/// last digits: by a billionth of the largest coordinate at most.
fn same_boundary(a: &[Vector2], b: &[Vector2]) -> bool {
    if a.len() != b.len() {
        return false;
    }
    let largest = a
        .iter()
        .chain(b)
        .flat_map(|point| [point.x.abs(), point.y.abs()])
        .fold(1.0_f64, f64::max);
    let slack = largest * 1e-9;
    a.iter()
        .zip(b)
        .all(|(p, q)| (p.x - q.x).abs() <= slack && (p.y - q.y).abs() <= slack)
}

/// An inverted clip: what lies inside [`boundary`](Self::boundary) is
/// hidden and the rest of the block is shown.
///
/// Read from the `ACAD_XREC_ROUNDTRIP` record of the filter's extension
/// dictionary. The form of that record is the one found in a DXF file of an
/// underlay with an inverted clip; that AutoCAD writes the same for the clip
/// of a block reference is assumed, not confirmed by a drawing.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct InvertedClip {
    /// The boundary the clip was drawn with, in the coordinates of the
    /// filter's own boundary points: two points for a rectangle (opposite
    /// corners), three or more for a polygon.
    pub boundary: Vec<Vector2>,
    /// The copy of the filter's stored boundary (the frame joined to the
    /// hole by a slit) the record keeps for comparison: the filter's
    /// boundary, or the clip would not have been read as inverted.
    pub stored: Vec<Vector2>,
}

impl CadDocument {
    /// The inverted clip of the SPATIAL_FILTER `filter`.
    ///
    /// `None` when the filter's extension dictionary has no
    /// `ACAD_XREC_ROUNDTRIP` record with both lists of an inverted clip (the
    /// boundary it was drawn with, of two points at least, and the copy of
    /// the stored boundary), and when that copy is not the filter's
    /// boundary any more: the clip was changed since by a program that does
    /// not keep the record, and is what the boundary says.
    ///
    /// The record is read as it was found for an underlay with an inverted
    /// clip; for a block reference its form is assumed (see
    /// [`InvertedClip`]).
    pub fn inverted_clip(&self, filter: Handle) -> Option<InvertedClip> {
        let Some(ObjectType::SpatialFilter(spatial)) = self.objects.get(&filter) else {
            return None;
        };
        let sorted = Sorted::of(&self.xrecord(filter, ROUND_TRIP_RECORD)?.entries);
        let (boundary, stored) = (sorted.drawn?, sorted.compare?);
        (boundary.len() >= 2 && same_boundary(&stored, &spatial.boundary_points))
            .then_some(InvertedClip { boundary, stored })
    }

    /// Marks the clip of the SPATIAL_FILTER `filter` as inverted: stores
    /// `boundary` (the boundary the clip was drawn with, in the coordinates
    /// of the filter's boundary points) and a copy of the filter's boundary
    /// as it stands, which the caller has set to the polygon that stays, as
    /// the two lists of the `ACAD_XREC_ROUNDTRIP` record. The lists replace
    /// the ones the record had; whatever else it holds stays. `None`, and
    /// nothing done, when `filter` is not a SPATIAL_FILTER of the drawing or
    /// `boundary` has fewer than two points.
    pub fn set_inverted_clip(&mut self, filter: Handle, boundary: &[Vector2]) -> Option<()> {
        let Some(ObjectType::SpatialFilter(spatial)) = self.objects.get(&filter) else {
            return None;
        };
        if boundary.len() < 2 {
            return None;
        }
        let lists: Vec<XRecordEntry> = List::Drawn
            .entries(boundary)
            .chain(List::Compare.entries(&spatial.boundary_points))
            .collect();
        self.ensure_xrecord(filter, ROUND_TRIP_RECORD);
        let record = self.xrecord_mut(filter, ROUND_TRIP_RECORD)?;
        record.entries = Sorted::of(&record.entries).with(lists);
        record.entries_complete = true;
        Some(())
    }

    /// Makes the clip of the SPATIAL_FILTER `filter` a plain one again: the
    /// two lists of an inverted clip are taken out of its
    /// `ACAD_XREC_ROUNDTRIP` record, and the record goes, with its entry in
    /// the extension dictionary, when nothing else is in it. The filter's
    /// boundary is left as it is.
    pub fn clear_inverted_clip(&mut self, filter: Handle) {
        let Some(record) = self.xrecord_mut(filter, ROUND_TRIP_RECORD) else {
            return;
        };
        let rest = Sorted::of(&record.entries).with(Vec::new());
        if !rest.is_empty() {
            record.entries = rest;
            record.entries_complete = true;
            return;
        }
        let handle = record.handle;
        if let Some(ObjectType::Dictionary(dictionary)) = self
            .extension_dictionary_handle(filter)
            .and_then(|extension| self.objects.get_mut(&extension))
        {
            dictionary.remove(ROUND_TRIP_RECORD);
        }
        self.objects.remove(&handle);
        self.reactors_by_handle.remove(&handle);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn points(list: &[(f64, f64)]) -> Vec<Vector2> {
        list.iter().map(|(x, y)| Vector2::new(*x, *y)).collect()
    }

    #[test]
    fn the_two_lists_are_told_from_what_else_the_record_holds() {
        let hole = points(&[(2.0, 2.0), (4.0, 4.0)]);
        let slit = points(&[(0.0, 0.0), (9.0, 0.0), (9.0, 9.0)]);
        let foreign = [
            XRecordEntry::string(102, "ACAD_OTHER"),
            XRecordEntry::point3d(10, 1.0, 1.0, 0.0),
            XRecordEntry::int16(70, 3),
            XRecordEntry::string(1, "ACAD_INVERTEDCLIP_ROUNDTRIP"),
        ];
        let mut entries = foreign[..2].to_vec();
        entries.extend(List::Drawn.entries(&hole));
        // A group that is no point ends a list.
        entries.push(foreign[2].clone());
        entries.extend(List::Compare.entries(&slit));
        // The name of a list under another group is no name.
        entries.push(foreign[3].clone());
        let sorted = Sorted::of(&entries);
        assert_eq!(sorted.drawn.as_deref(), Some(&hole[..]));
        assert_eq!(sorted.compare.as_deref(), Some(&slit[..]));
        assert_eq!(sorted.others, foreign);
        assert_eq!(sorted.slot, Some(2));
        // Put back, the lists stand together where the first one stood.
        let again = Sorted::of(&entries).with(List::Drawn.entries(&slit).collect());
        assert_eq!(again.len(), foreign.len() + 1 + slit.len());
        assert_eq!(again[..2], foreign[..2]);
        assert_eq!(List::named_by(&again[2]), Some(List::Drawn));
        assert_eq!(again[again.len() - 2..], foreign[2..]);
        // Without lists nothing is one, and new ones go to the end.
        let none = Sorted::of(&foreign);
        assert!(none.drawn.is_none() && none.compare.is_none() && none.slot.is_none());
        assert_eq!(none.with(Vec::new()), foreign);
    }

    #[test]
    fn boundaries_compare_by_their_points_within_what_a_file_loses() {
        let a = points(&[(1000.0, 2000.0), (3000.0, 4000.0)]);
        let mut b = a.clone();
        assert!(same_boundary(&a, &b));
        b[1].x += 1e-7;
        assert!(same_boundary(&a, &b), "the last digits of a coordinate");
        b[1].x += 1e-3;
        assert!(!same_boundary(&a, &b));
        assert!(!same_boundary(&a, &a[..1]));
        assert!(same_boundary(&[], &[]));
    }
}
