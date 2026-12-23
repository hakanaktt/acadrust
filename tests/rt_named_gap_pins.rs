//! The named-gap pins of the entdel d9 captures, red-when-fixed: each
//! test carves the application's bytes where the writer matches them
//! byte for bit and pins the residual where it does not, so the test
//! runs red the day someone fills a gap and green while the gaps stay
//! honest.
//!
//! - `the_named_gap_network_data_fields`: the `AECC_NETWORK` record's
//!   data-stream fields on a part's delete — the deleted-pipe counter
//!   and the structure count, located by the record's own typed field
//!   walk (`ArchEntityData::network_fields`, the decode model merged on
//!   main) and written the application's way; the two cached summary
//!   spans stay the before-file's bytes — the named gap. On a
//!   structure's delete the cached preview's crown band re-caches the
//!   first surviving structure's own surface elevation, its points
//!   picked by the (owner, index) identity the record gives every
//!   point (the decode model's pinned band), never by their value.
//!
//! Needs the entdel capture folder in `ENTDEL_CAP_DIR` (the guarded
//! `probes/C-Temp-scratch/entdel` stage); skipped without it.
use acadrust::classes::arch::ArchEntityData;
use acadrust::classes::civil::create::{remove_pipe, remove_structure};
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;
use acadrust::CadDocument;
use std::path::Path;

const PIPE: u64 = 0x4778;
const STRUCTURE: u64 = 0x4773;
const NETWORK: u64 = 0x4774;
const PIPE_PAIR: (&str, &str) = ("ENTDEL_d9pipe_1.dwg", "ENTDEL_d9pipe_2.dwg");
const STRUCTURE_PAIR: (&str, &str) = ("ENTDEL_d9structure_1.dwg", "ENTDEL_d9structure_2.dwg");

/// The capture's three structures, ascending.
const STRUCTURES: [u64; 3] = [0x4773, 0x4775, 0x4776];

/// The f64 a structure record carries as its reference elevation.
const STRUCTURE_RECORD_ELEVATION_OFFSET: usize = 255;

/// The nine BD payloads of the reference elevation in the network's
/// record (the selector sits in the two bits before each payload).
const ELEVATION_OFFSETS: [usize; 9] = [252, 276, 336, 408, 432, 468, 492, 648, 672];

fn load(dir: &Path, name: &str) -> CadDocument {
    DwgReader::from_file(dir.join(name)).unwrap().read().unwrap()
}

/// The arch entity's whole stored record at `handle`.
fn record_of(doc: &CadDocument, handle: u64) -> Vec<u8> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => a.raw_dwg_data.clone(),
            _ => None,
        },
        _ => None,
    }
    .unwrap_or_else(|| panic!("the record {handle:X} is in the drawing"))
}

/// The arch record at `handle`, for its own typed walks.
fn arch_of(doc: &CadDocument, handle: u64) -> ArchEntityData {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Arch(a) => Some(a.clone()),
            _ => None,
        },
        _ => None,
    }
    .unwrap_or_else(|| panic!("the record {handle:X} is an application record"))
}

/// The two summary spans of the network's record, as `(from, to)` byte
/// ranges: the named gap the delete writers keep at the before-file's
/// bytes. A pipe's delete moves `740..743` and `767..775`, a
/// structure's `740..744` and `766..775`.
fn network_gap_spans(structure_delete: bool) -> [(usize, usize); 2] {
    if structure_delete {
        [(740, 744), (766, 775)]
    } else {
        [(740, 743), (767, 775)]
    }
}

/// The first surviving structure of `doc` in ascending handle order.
fn first_surviving_structure(doc: &CadDocument) -> u64 {
    STRUCTURES
        .into_iter()
        .find(|h| doc.get_entity(Handle::new(*h)).is_some())
        .expect("the drawing keeps a surviving structure")
}

/// A structure record's reference-elevation bytes.
fn elevation_bytes(doc: &CadDocument, handle: u64) -> Vec<u8> {
    let raw = record_of(doc, handle);
    let from = STRUCTURE_RECORD_ELEVATION_OFFSET;
    raw[from..from + 8].to_vec()
}

/// Pins one network record comparison: every byte outside `gaps` is the
/// application's, every byte inside them is the before-file's, and the
/// application's own bytes differ there — so the assertion turns red
/// the day someone completes the gap.
fn pin_network_gaps(
    rebuilt: &[u8],
    app: &[u8],
    before: &[u8],
    gaps: &[(usize, usize)],
    what: &str,
) {
    assert_eq!(rebuilt.len(), app.len(), "{what}: the rebuilt network record is the application's length");
    for index in 0..app.len() {
        if gaps.iter().any(|&(from, to)| index >= from && index < to) {
            continue;
        }
        assert_eq!(
            rebuilt[index], app[index],
            "{what}: the rebuilt network byte {index} is the application's (but for the two named-gap summary spans)"
        );
    }
    for &(from, to) in gaps {
        assert_ne!(
            &app[from..to],
            &before[from..to],
            "{what}: the application's save moves the gap span {from}..{to} (the named gap is a real residual)"
        );
        assert_eq!(
            &rebuilt[from..to],
            &before[from..to],
            "{what}: the rebuilt network keeps the before-file's bytes in the gap span {from}..{to}"
        );
    }
}

/// The network's data-stream fields, written the application's way on
/// both captured deletes; the two cached summary spans stay the
/// before-file's bytes. Red while the writer mis-locates a field or
/// fills the gap.
#[test]
fn the_named_gap_network_data_fields() {
    let Ok(cap) = std::env::var("ENTDEL_CAP_DIR") else {
        return;
    };
    let cap = Path::new(&cap);

    // The pipe's delete: the deleted-pipe counter goes up, the summary
    // spans stay the before-file's, the structure count carries through.
    let (before, after) = PIPE_PAIR;
    let app = load(cap, after);
    let mut doc = load(cap, before);
    let before_network = record_of(&doc, NETWORK);
    let before_walk = arch_of(&doc, NETWORK)
        .network_fields()
        .expect("the before-record's own field walk locates both fields");
    assert_eq!((before_walk.counter_at, before_walk.count_at), (7128, 7130), "the walk arrives at both fields by position");
    assert_eq!(before_walk.deleted_pipe_counter.to_bits(), 0, "the before-record's deleted-pipe counter reads zero");
    assert_eq!(before_walk.structure_count, 3, "the before-record's surviving-structure count");
    remove_pipe(&mut doc, Handle::new(PIPE)).expect("the writer removes the pipe");
    let rebuilt = record_of(&doc, NETWORK);
    let app_network = record_of(&app, NETWORK);
    pin_network_gaps(&rebuilt, &app_network, &before_network, &network_gap_spans(false), "the pipe delete");
    assert_eq!(rebuilt[891], 0x50, "the rebuilt deleted-pipe counter byte at 891 is the application's");
    let source = elevation_bytes(&doc, first_surviving_structure(&doc));
    for &offset in &ELEVATION_OFFSETS {
        assert_eq!(
            rebuilt[offset..offset + 8],
            source[..],
            "the rebuilt elevation copy at {offset} is the first surviving structure's own bytes"
        );
    }
    let rebuilt_walk = arch_of(&doc, NETWORK)
        .network_fields()
        .expect("the rebuilt record's own field walk locates both fields");
    assert_eq!(rebuilt_walk.counter_at, before_walk.counter_at, "the walk lands on the same spans after the rebuild");
    assert_eq!(rebuilt_walk.deleted_pipe_counter.to_bits(), 4607182418800017408, "the rebuilt deleted-pipe counter reads one");
    assert_eq!(rebuilt_walk.structure_count, 3, "the structure count carries through a pipe's delete");

    // The structure's delete: the structure count goes down, the
    // counter stays at zero, the summary spans stay the before-file's.
    let (before, after) = STRUCTURE_PAIR;
    let app = load(cap, after);
    let mut doc = load(cap, before);
    let before_network = record_of(&doc, NETWORK);
    let before_walk = arch_of(&doc, NETWORK)
        .network_fields()
        .expect("the before-record's own field walk locates both fields");
    assert_eq!(before_walk.structure_count, 3, "the before-record's surviving-structure count");
    remove_structure(&mut doc, Handle::new(STRUCTURE)).expect("the writer removes the structure");
    let rebuilt = record_of(&doc, NETWORK);
    let app_network = record_of(&app, NETWORK);
    pin_network_gaps(&rebuilt, &app_network, &before_network, &network_gap_spans(true), "the structure delete");
    assert_eq!(rebuilt[892], 0x21, "the rebuilt structure-count byte at 892 is the application's");
    let source = elevation_bytes(&doc, first_surviving_structure(&doc));
    for &offset in &ELEVATION_OFFSETS {
        assert_eq!(
            rebuilt[offset..offset + 8],
            source[..],
            "the rebuilt elevation copy at {offset} is the first surviving structure's own bytes"
        );
    }
    let rebuilt_walk = arch_of(&doc, NETWORK)
        .network_fields()
        .expect("the rebuilt record's own field walk locates both fields");
    assert_eq!(rebuilt_walk.deleted_pipe_counter.to_bits(), 0, "the counter stays at zero through a structure's delete");
    assert_eq!(rebuilt_walk.structure_count, 2, "the structure count follows the structure down");
}
