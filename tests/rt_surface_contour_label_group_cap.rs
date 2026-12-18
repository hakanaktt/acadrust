//! Proof tests on the application's own stages: the surface contour label
//! group's create — row 41 of the label-group CRUD map (class
//! `AeccDbSurfaceContourLabeling`) — the application's `P0` → `P1`
//! transition of the `LN_cv41` capture (Civil 3D 2027), replayed through
//! this crate's own writer ([`add_surface_contour_label_group`]).
//!
//! The proof (the CRUD map's rung (ii), the unmapped class run): the
//! created record's class body equals the application's own record bit for
//! bit (first bit to close — the decoded record equal and the raw record
//! ranges compared bit for bit); the reference list matches field by
//! field — the same count, the same kinds, the two null soft pointers, the
//! surface's soft pointer, the null hard pointer, one hard pointer per
//! label (the application's self slots name its own record `0x742D` where
//! the crate's name the crate's own handle), and the three style hard
//! pointers; the common data's owner (the surface's own owner, as the
//! document holds it), reactors, xdictionary, layer and the record's
//! strings match.
//!
//! Three columns: for `T` (the application's before-stage `P0`), `A` (the
//! after-stage `P1`) and `C` (`T` with the crate's create applied), the
//! created record of `C` equals `A`'s counterpart. Runs when
//! `CTR41_CAP_DIR` is set; an empty folder fails (no test may pass without
//! its stages).

use acadrust::classes::civil::create::{add_surface_contour_label_group, SurfaceContourLabelGroup};
use acadrust::classes::civil::LabelGroupRecord;
use acadrust::entities::{EntityType, ExtendedEntityData};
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
    let ExtendedEntityData::Arch(a) = &e.data else {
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
/// reference list field by field.
fn assert_created_equals(a: &Record, c: &Record, created: Handle, name: &str) {
    // (1) the typed read equal — every field, the class run included.
    assert_eq!(c.record, a.record, "{name}: the created record's typed read");
    // (2) the class body equal first bit to close, in the raw bytes.
    assert_eq!(c.end - c.start, a.end - a.start, "{name}: the class body's bit length");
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
    assert_eq!(a.refs.len(), count, "{name}: the application's reference count");
    assert_eq!(c.refs.len(), count, "{name}: the created record's reference count");
    for i in 0..count {
        let (a_value, a_kind) = a.refs[i];
        let (c_value, c_kind) = c.refs[i];
        assert_eq!(c_kind, a_kind, "{name}: reference {i} kind");
        let expected = match i {
            0 | 1 | 3 => 0,
            2 => SURFACE,
            _ if i < 4 + labels => {
                assert!(
                    a_value == 0 || a_value == A_HANDLE,
                    "{name}: the application's slot {i} is neither null nor self"
                );
                if a_value == A_HANDLE {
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

/// The create against the application's own first created group: the
/// `P0` → `P1` transition, `C` = `P0` with the crate's create, whose
/// fourteen per-label slots name the crate's own handle where the
/// application's name `0x742D`.
#[test]
fn create_matches_the_p1_record() {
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
    let c = arch(&doc, created.value());
    assert_created_equals(&a, &c, created, "P0 + the crate's create vs P1's 0x742D");
}
