//! The pipe-network part catalogs: the installed content a Civil 3D
//! drawing's part definitions snapshot, read typed and whole.
//!
//! A gravity catalog lives in a `Pipes Catalog` folder: one `.apc` manifest
//! per catalog (see [`manifest`]), whose `TableRef`s name per-family part
//! tables (see [`family`]). An in-DWG part definition
//! (`AECC_NETWORK_PART_DEF`, see `super::network`) carries an identity —
//! `CatID` (the manifest's `pXML` `id`), `PrtNm`/`PrtID` (a manifest
//! family), `BTRowID` (the family table's `ColumnUnique` primary key) —
//! and a snapshot of one row's fields. This module resolves such an
//! identity back to the catalog and reproduces the row's values and its
//! calculated size name, which unlocks part validation for the roundtrip
//! writers and catalog-backed part selection.
//!
//! ```text
//! ACADRUST_PART_CATALOG_DIR   the `Pipes Catalog` folder (tests read it
//!                             as data; nothing embeds a local path)
//! ```
//!
//! Row GUIDs are reused across family tables, so a `BTRowID` resolves only
//! within the family its own `PrtID` names. The size-name expressions'
//! `FormatNumber` prints with en-US grouping and trimmed trailing zeros —
//! the corpus-verified forms (see [`expr`]).

pub(crate) mod expr;
pub(crate) mod family;
pub(crate) mod manifest;

pub use family::{Column, PartFamily, Role, Row, RowAddress, Value};
pub use manifest::{Catalog, CatalogSet, Chapter, FamilyRef, SearchAttribs};
