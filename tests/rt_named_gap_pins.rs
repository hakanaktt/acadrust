//! The named-gap pins of the entdel d9 captures, red-when-fixed: each
//! test carves the application's bytes where the writer matches them
//! byte for bit and pins the residual where it does not, so the test
//! runs red the day someone fills a gap and green while the gaps stay
//! honest.
//!
//! - `the_named_gap_network_data_fields`: the `AECC_NETWORK` record's
//!   data-stream fields on a part's delete — the deleted-pipe counter
//!   and the structure count, located by the record's own typed field
//!   walk (`ToolsetEntity::network_fields`, the decode model merged on
//!   main) and written the application's way; the two cached summary
//!   spans and — on a structure's delete — the cached preview's crown
//!   band stay the before-file's bytes — the named gaps (the preview is
//!   the display cache the application regenerates; no model says which
//!   structure each preview polyline draws, so the writer does not
//!   guess).
//!
//! Needs the entdel capture folder in `ENTDEL_CAP_DIR` (the guarded
//! `probes/C-Temp-scratch/entdel` stage); skipped without it.
#![cfg(feature = "civil")]
use acadrust::classes::ToolsetEntity;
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

fn load(dir: &Path, name: &str) -> CadDocument {
    DwgReader::from_file(dir.join(name)).unwrap().read().unwrap()
}

/// The arch entity's whole stored record at `handle`.
fn record_of(doc: &CadDocument, handle: u64) -> Vec<u8> {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => a.raw_dwg_data.clone(),
            _ => None,
        },
        _ => None,
    }
    .unwrap_or_else(|| panic!("the record {handle:X} is in the drawing"))
}

/// The arch record at `handle`, for its own typed walks.
fn arch_of(doc: &CadDocument, handle: u64) -> ToolsetEntity {
    match doc.get_entity(Handle::new(handle)) {
        Some(EntityType::Extended(x)) => match &x.data {
            ExtendedEntityData::Civil(a) => Some(a.clone()),
            _ => None,
        },
        _ => None,
    }
    .unwrap_or_else(|| panic!("the record {handle:X} is an application record"))
}

/// The named gaps of the network's record, as `(from, to)` byte
/// ranges: the spans the delete writers keep at the before-file's
/// bytes. The two cached summary spans the reader never decodes (a
/// pipe's delete moves `740..743` and `767..775`, a structure's
/// `740..744` and `766..775`), and — on a structure's delete — the
/// cached preview's crown band, the nine elevation payloads the
/// application re-caches to the first surviving structure's surface
/// (the display cache; no model says which structure each preview
/// polyline draws, so the writer keeps the preview's bytes).
fn network_gap_spans(structure_delete: bool) -> Vec<(usize, usize)> {
    let mut spans: Vec<(usize, usize)> = if structure_delete {
        vec![(740, 744), (766, 775)]
    } else {
        vec![(740, 743), (767, 775)]
    };
    if structure_delete {
        for &at in &[252usize, 276, 336, 408, 432, 468, 492, 648, 672] {
            spans.push((at, at + 8));
        }
    }
    spans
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
    let rebuilt_walk = arch_of(&doc, NETWORK)
        .network_fields()
        .expect("the rebuilt record's own field walk locates both fields");
    assert_eq!(rebuilt_walk.deleted_pipe_counter.to_bits(), 0, "the counter stays at zero through a structure's delete");
    assert_eq!(rebuilt_walk.structure_count, 2, "the structure count follows the structure down");
}

/// The capture's second pipe (the network carries two).
const SECOND_PIPE: u64 = 0x477B;

/// The deleted-pipe counter is written relative to what the
/// before-record's own field walk reads, never a constant: a pipe's
/// delete takes the walked zero to one (the pipe capture's single
/// delete — the application's after-file reads one — is that write).
/// The second pipe of the sequence names the field from the walk: the
/// record carries the counter as the two-bit BD whose in-place
/// constants are 0.0 and 1.0 — the decode model pins the two bits and
/// reads no other value — so two deleted pipes would need the raw BD
/// form, sixty-six bits, the data stream shifted behind it; no
/// captured leg shows that form here, and the crate's edits are in
/// place, so the before bytes carry and the residue stays named. A
/// structure's delete writes nothing to the field (the pinned
/// structure leg shows the counter carrying through at its before
/// bytes).
#[test]
fn the_deleted_pipe_counter_counts_relative_to_its_walk() {
    let Ok(cap) = std::env::var("ENTDEL_CAP_DIR") else {
        return;
    };
    let cap = Path::new(&cap);
    let mut doc = load(cap, PIPE_PAIR.0);
    let before_walk = arch_of(&doc, NETWORK)
        .network_fields()
        .expect("the before-record's own field walk locates both fields");
    assert_eq!(before_walk.deleted_pipe_counter.to_bits(), 0, "the before-record's counter reads zero");
    remove_pipe(&mut doc, Handle::new(PIPE)).expect("the writer removes the first pipe");
    let first = arch_of(&doc, NETWORK)
        .network_fields()
        .expect("the rebuilt record's own field walk locates both fields");
    assert_eq!(
        first.deleted_pipe_counter.to_bits(),
        (before_walk.deleted_pipe_counter + 1.0).to_bits(),
        "the counter reads the walked before value plus one after the first pipe's delete"
    );
    assert_eq!(first.structure_count, 3, "the structure count carries through the first pipe delete");
    remove_pipe(&mut doc, Handle::new(SECOND_PIPE)).expect("the writer removes the second pipe");
    let second = arch_of(&doc, NETWORK)
        .network_fields()
        .expect("the twice-rebuilt record's own field walk locates both fields");
    assert_eq!(
        second.deleted_pipe_counter.to_bits(),
        first.deleted_pipe_counter.to_bits(),
        "the counter carries its before bytes through the second delete: the walked two-bit form carries only 0.0 and 1.0 in place"
    );
    assert_eq!(second.structure_count, 3, "the structure count carries through the second pipe delete");
}
