//! The catchments (`AECC_CATCHMENT`, the application's
//! `AeccDbCatchmentArea`): what the application's saved records confirm
//! about the entity, read by position like the parcel's Information
//! properties — the record has no field decoder (a solver body), so
//! only the texts and the reference list are read.
//!
//! The captured form (the bandcatchedit stages and the userclicks2 and
//! userclicks3/4 pairs, all holding the entity at one handle): four
//! texts — the class's own `AeccImp*` text, an empty slot, the name,
//! an empty slot — and six reference slots, all null but two: the
//! third slot soft-references the record's catchment group
//! (`AECC_STR_CATCHMENT_AREA_GROUP`), the fifth slot its catchment
//! style (`AECC_CATCHMENT_STYLE`). The rename pair proves the name
//! slot: the application's rename moves exactly that text and the
//! record keeps its references (`set_catchment_name` writes the same
//! slot). The record does not reference its label — the label
//! (`AECC_CATCHMENTAREA_LABEL`) references the catchment (soft and
//! hard), and the application's captures hold entity stages with the
//! label gone and the entity's references standing.
//!
//! The class body opens with the catchment's boundary ([`boundary`]).
//!
//! Everything else — the rest of the body's bits and any record this
//! corpus has not staged — is unmapped: [`Catchment`] carries the three
//! proven fields, and the reader refuses a record whose texts or
//! reference slots do not read as the captured form.

use super::bits::Bits;
use crate::types::{Handle, Vector3};

/// What a catchment record maps, by the fields the captures confirm.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct Catchment {
    /// The catchment's name (the record's third text; the rename pair's
    /// `Catchment - (1)` → `Catchment - Bla` moves exactly this text).
    pub name: String,
    /// The catchment group (`AECC_STR_CATCHMENT_AREA_GROUP`) the
    /// record's third reference slot points at; `None` while the slot
    /// is null.
    pub group: Option<Handle>,
    /// The catchment style (`AECC_CATCHMENT_STYLE`) the record's fifth
    /// reference slot points at; `None` while the slot is null.
    pub style: Option<Handle>,
}

/// The typed catchment over the record's texts and references; `None`
/// for a form the captured records do not show: the class's own text
/// not first, no name slot, or fewer reference slots than the captured
/// form's five (the sixth slot is carried past).
pub fn catchment(strings: &[String], refs: &[(u64, u8)]) -> Option<Catchment> {
    (strings.len() > 2 && strings[0].starts_with("AeccImp") && refs.len() >= 5).then_some(())?;
    let at = |slot: usize| {
        refs.get(slot)
            .filter(|(v, _)| *v != 0)
            .map(|(v, _)| Handle::new(*v))
    };
    Some(Catchment {
        name: strings[2].clone(),
        group: at(2),
        style: at(4),
    })
}

/// The boundary of a catchment, closed on its first point:
///
/// ```text
/// BL 80, 0, 80, 80, 0, BL, BL, 2 bits, BL 0, 128 bits,
/// BL 1, 1, 1, 0, 0, BL n, n x 3BD
/// ```
// ponytail: one form is known, a catchment of one ring; the long before a
// second one gets its name with a drawing that has it. The runoff
// coefficient and the flow path come after and are not read.
pub(super) fn boundary(data: &[u8], start: usize, end: usize) -> Option<Vec<Vector3>> {
    let mut bits = Bits::new(data, start, end);
    let expect = |bits: &mut Bits<'_>, words: &[i32]| words.iter().all(|w| bits.bit_long() == Some(*w)).then_some(());
    expect(&mut bits, &[80, 0, 80, 80, 0])?;
    bits.bit_long()?;
    bits.bit_long()?;
    bits.skip(2)?;
    expect(&mut bits, &[0])?;
    bits.skip(128)?;
    expect(&mut bits, &[1, 1, 1, 0, 0])?;
    let n = usize::try_from(bits.bit_long()?).ok().filter(|n| *n >= 4 && n * 6 <= bits.remaining())?;
    let mut real = || bits.bit_double().filter(|v| v.is_finite());
    let points = (0..n).map(|_| Some(Vector3::new(real()?, real()?, real()?))).collect::<Option<Vec<_>>>()?;
    (points.first() == points.last()).then_some(points)
}
