//! The catchment's rename writer — the application's rename of a
//! catchment (`AECC_CATCHMENT`, the application's `AeccDbCatchmentArea`).
//!
//! The captured application form (the bandcatchedit capture, Civil 3D
//! 2027, the user's rename of a catchment on a scratch copy of the
//! tutorial corpus's Grading-3 round): the record's name string — the
//! third text of the record, after the class's own `AeccImp*` text and
//! an empty slot — carries the new name; every other text carries; the
//! class body's bits carry (the record's small per-save counter bytes
//! are save churn the writer does not claim); the references carry.
//! The record has no field decoder (a solver body), so the writer
//! replays its class body bit for bit and rewrites only the text list.
//!
//! The record must qualify before anything is written
//! (all-or-nothing): a catchment the crate reads by dxf name, with a
//! main stream and the captured text layout (the `AeccImp*` class text
//! first, the name in the third slot).

use super::network::{arch_entity, typed};
use super::support::{invalid, put_entity, Body, Ref};
use crate::CadDocument;
use crate::error::DxfError;
use crate::types::Handle;

/// The name's slot in the record's text list: the class's own
/// `AeccImp*` text sits at 0, an empty slot at 1, the name at 2 (the
/// capture's three stages read `Catchment - (1)`, `Catchment - Bla`
/// and `Catchment - Foo` there, each rename writing exactly this slot).
const NAME_SLOT: usize = 2;

/// Renames an existing catchment (`catchment`) — the application's
/// rename of a catchment. The class body's bits, the record's other
/// texts and its references carry; only the name slot is written.
///
/// Refused, by name: a `catchment` that is not a civil record; a
/// record of another class; a record without a main stream; a record
/// whose texts do not read as the captured layout (no `AeccImp*` class
/// text first, no name slot); and an empty name.
pub fn set_catchment_name(doc: &mut CadDocument, catchment: Handle, name: &str) -> Result<(), DxfError> {
    if name.trim().is_empty() {
        return Err(invalid("a catchment needs a name"));
    }
    let refused = || invalid("not a catchment this crate renames");
    let a = arch_entity(doc, catchment).filter(|a| a.dxf_name == "AECC_CATCHMENT").ok_or_else(refused)?;
    let (data, start, end) = a.main_stream().ok_or_else(refused)?;
    let mut strings = a.decode().strings;
    if strings.len() <= NAME_SLOT || !strings[0].starts_with("AeccImp") {
        return Err(invalid("the catchment's texts do not read as the captured layout"));
    }
    let dxf = a.dxf_name.clone();
    strings[NAME_SLOT] = name.to_string();
    let refs: Vec<Ref> = a.typed_handles().into_iter().map(typed).collect();
    let bits: Vec<bool> = (start..end).map(|p| data[p / 8] >> (7 - p % 8) & 1 == 1).collect();
    let common = doc.get_entity(catchment).ok_or_else(refused)?.common().clone();
    put_entity(doc, &dxf, common, |w| bits.iter().for_each(|b| w.write_bit(*b)), Body { refs, strings })?;
    Ok(())
}
