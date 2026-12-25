//! Row 41's save-side proof: the surface contour label group's create
//! (`AECC_SURFACE_CONTOUR_LABEL_GROUP` → `AeccDbSurfaceContourLabeling`)
//! round-tripped through a real DWG FILE. The in-memory proof is
//! `tests/rt_surface_contour_label_group_cap.rs` (base `11656e26`) — this
//! file copies its file-local helpers and constants VERBATIM (the `Record`
//! material builder, `open`, `arch`, `bits_eq`, `a_group`,
//! `assert_created_equals`; `SURFACE`, `A_HANDLE`, `A_STYLES`,
//! `A_RUN_POINTS`, `LAYER`) and adds the save form proven in the pv24 lane
//! (`rt_station_elevation_label_restyle_cap.rs`'s `save_and_reopen`):
//! `DwgWriter::write_to_file`, then `DwgReader::from_file` … `read()`.
//!
//! The ONE proof: read the application's `P1` record `A` (group `0x742D`),
//! create from `A`'s values in the application's `P0`, SAVE the document
//! (the crate-made file this lane leaves on disk), REOPEN the saved bytes,
//! and `assert_created_equals` the RE-READ record against `A` — the saved
//! bytes are the proof, and the created handle's entity must survive the
//! round trip. The saved file's path is printed for the census job.
//!
//! Runs when `CTR41_CAP_DIR` is set (the capture stages); an empty folder
//! fails (no test may pass without its stages). The save lands under
//! `CTR41_WORK_DIR` — never inside the capture folder.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::create::{add_surface_contour_label_group, SurfaceContourLabelGroup};
use acadrust::classes::aec::civil::LabelGroupRecord;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgWriter;
use acadrust::types::Handle;
use acadrust::{CadDocument, DwgReader};

/// The surface the groups label (every stage of the capture holds it,
/// owned by `0x1F`).
const SURFACE: u64 = 0x72AF;

/// The application's first created group in `P1` — fourteen labels whose
/// per-label slots name the record itself.
const A_HANDLE: u64 = 0x742D;

/// A's three styles, in stream order (all three the same label style in
/// `P1`).
const A_STYLES: [u64; 3] = [0x25C7, 0x25C7, 0x25C7];

/// A's run: the record's bounding corners at `z = 0` (the decode's run
/// slots; the crate's bit writers give the compact form for the zero `z`).
const A_RUN_POINTS: [[f64; 3]; 3] = [
    [25374.431684583426, 37769.20287792198, 0.0],
    [-2876.9148207748076, 24418.577801729833, 0.0],
    [-17953.401601221878, 17293.94314285647, 0.0],
];

/// The layer the recorded creates sit on.
const LAYER: &str = "C-TOPO-TEXT";

/// One record's proof material: the typed record, its raw class-body bit
/// range and bytes, the compared common data, the strings and the
/// reference list as the reader holds it ((handle, kind) pairs, in stream
/// order).
struct Record {
    record: LabelGroupRecord,
    start: usize,
    end: usize,
    raw: Vec<u8>,
    owner: Handle,
    reactors: Vec<Handle>,
    xdict: Option<Handle>,
    layer: String,
    layer_handle: Option<Handle>,
    strings: Vec<String>,
    refs: Vec<(u64, u8)>,
}

/// Reads a capture stage.
fn open(dir: &std::path::Path, name: &str) -> CadDocument {
    let mut reader = DwgReader::from_file(dir.join(name)).expect("the capture stage opens");
    reader.read().expect("the capture stage parses")
}

/// The proof material of one architecture entity.
fn arch(doc: &CadDocument, handle: u64) -> Record {
    let Some(EntityType::Extended(e)) = doc
        .entities()
        .find(|e| matches!(e, EntityType::Extended(x) if x.common.handle.value() == handle))
    else {
        panic!("{handle:#x} is not in the drawing");
    };
    let ExtendedEntityData::Civil(a) = &e.data else {
        panic!("{handle:#x} is not an architecture entity");
    };
    let (record, start, end) = a
        .label_group_record_at()
        .unwrap_or_else(|| panic!("{handle:#x} does not decode"));
    let decoded = a.decode();
    Record {
        record,
        start,
        end,
        raw: a.raw_dwg_data.clone().unwrap_or_default(),
        owner: e.common.owner_handle,
        reactors: e.common.reactors.clone(),
        xdict: e.common.xdictionary_handle,
        layer: e.common.layer.clone(),
        layer_handle: e.common.layer_handle,
        strings: decoded.strings,
        refs: a.typed_handles(),
    }
}

/// `len` bits of `a` at `a_start` equal `b` at `b_start`.
fn bits_eq(a: &[u8], a_start: usize, b: &[u8], b_start: usize, len: usize) -> bool {
    (0..len).all(|i| {
        (a[(a_start + i) / 8] >> (7 - (a_start + i) % 8)) & 1
            == (b[(b_start + i) / 8] >> (7 - (b_start + i) % 8)) & 1
    })
}

/// The create's input group, from the application's own record (the
/// writer-proof shape: the reader decodes the application's record, the
/// writer re-creates from its values) and the decode's run constants.
fn a_group(a: &LabelGroupRecord) -> SurfaceContourLabelGroup {
    SurfaceContourLabelGroup {
        surface: Handle::new(SURFACE),
        labels: a.labels.clone(),
        settings: a.settings.clone(),
        run_flags: 0b111,
        run_start: 0.0,
        run_end: 0.0,
        run_points: A_RUN_POINTS.to_vec(),
        minor_labels_visible: true,
        styles: A_STYLES.map(Handle::new),
        label_self_refs: vec![true; a.labels.len()],
        bits: 0b010,
        form_byte: None,
        layer: LAYER.to_owned(),
    }
}

/// The proof's one comparison: `C`'s created record against `A`'s own —
/// the typed read, the raw class body bit for bit, the common data and the
/// reference list field by field. `self_handle` is the handle the
/// application's self slots name (its own record's handle).
fn assert_created_equals(a: &Record, c: &Record, created: Handle, self_handle: u64, name: &str) {
    // (1) the typed read equal — every field, the class run included.
    assert_eq!(
        c.record, a.record,
        "{name}: the created record's typed read"
    );
    // (2) the class body equal first bit to close, in the raw bytes.
    assert_eq!(
        c.end - c.start,
        a.end - a.start,
        "{name}: the class body's bit length"
    );
    assert!(
        bits_eq(&c.raw, c.start, &a.raw, a.start, a.end - a.start),
        "{name}: the class body differs from the application's own"
    );
    // (3) the common data: the owner (the surface's own owner, as the
    // document holds it), the reactors, the xdictionary, the layer.
    assert_eq!(c.owner, a.owner, "{name}: the owner");
    assert_eq!(c.reactors, a.reactors, "{name}: the reactors");
    assert_eq!(c.xdict, a.xdict, "{name}: the xdictionary");
    assert_eq!(c.layer, a.layer, "{name}: the layer");
    assert_eq!(c.layer_handle, a.layer_handle, "{name}: the layer handle");
    // (4) the record's strings — the class texts.
    assert_eq!(c.strings, a.strings, "{name}: the record's strings");
    // (5) the reference list, field by field (the reader's own stream
    // parse): the same count, the same kinds, the nulls null, the surface
    // the surface, the styles the styles, and every self slot the created
    // record's own handle.
    let labels = a.record.labels.len();
    let count = 4 + labels + 3;
    assert_eq!(
        a.refs.len(),
        count,
        "{name}: the application's reference count"
    );
    assert_eq!(
        c.refs.len(),
        count,
        "{name}: the created record's reference count"
    );
    for i in 0..count {
        let (a_value, a_kind) = a.refs[i];
        let (c_value, c_kind) = c.refs[i];
        assert_eq!(c_kind, a_kind, "{name}: reference {i} kind");
        let expected = match i {
            0 | 1 | 3 => 0,
            2 => SURFACE,
            _ if i < 4 + labels => {
                assert!(
                    a_value == 0 || a_value == self_handle,
                    "{name}: the application's slot {i} is neither null nor self"
                );
                if a_value == self_handle {
                    created.value()
                } else {
                    a_value
                }
            }
            _ => a_value,
        };
        assert_eq!(c_value, expected, "{name}: reference {i} value");
    }
}

/// The create's save-side proof: `P0` + the crate's create, SAVED to a
/// real DWG file under `CTR41_WORK_DIR` (the crate-made contour-create
/// file the lane leaves for the census), the saved bytes RE-OPENED, and
/// the re-read record compared against the application's own `P1` record
/// `0x742D` — the saved file is the proof.
#[test]
fn create_survives_save_and_reopen() {
    let Some(dir) = std::env::var_os("CTR41_CAP_DIR") else {
        println!("CTR41_CAP_DIR not set — nothing to prove");
        return;
    };
    let dir = std::path::PathBuf::from(dir);
    let p1 = open(&dir, "P1_contour_1.dwg");
    let a = arch(&p1, A_HANDLE);
    assert_eq!(a.record.labels.len(), 14, "A's label count");
    assert_eq!(a.owner.value(), 0x1F, "A's owner (the surface's own owner)");
    let group = a_group(&a.record);
    let mut doc = open(&dir, "P0_contour_0.dwg");
    let created = add_surface_contour_label_group(&mut doc, &group).expect("the create");
    // The save: the crate-made file lands in the lane's own scratch work
    // dir (never inside the capture folder), its path printed for the
    // census job that opens it application-side.
    let work = std::env::var_os("CTR41_WORK_DIR").unwrap_or_else(|| {
        panic!("CTR41_WORK_DIR not set — the save proof has nowhere to write");
    });
    let work = std::path::PathBuf::from(work);
    std::fs::create_dir_all(&work).expect("the work dir is created");
    let path = work.join(format!("contoursave41_c_p1_{}.dwg", std::process::id()));
    DwgWriter::write_to_file(&path, &doc).expect("the save writes");
    println!("saved: {}", path.display());
    // The reopen: every assertion below runs on the saved bytes.
    let mut reader = DwgReader::from_file(&path).expect("the saved file opens");
    let saved = reader.read().expect("the saved file parses");
    let c = arch(&saved, created.value());
    assert_created_equals(
        &a,
        &c,
        created,
        A_HANDLE,
        "P0 + the crate's create, saved and re-opened, vs P1's 0x742D",
    );
}
