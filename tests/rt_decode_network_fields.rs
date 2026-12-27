//! The network record's typed field walk (`AECC_NETWORK` `4774`,
//! `AeccDbNetwork`): the decode-model ruling of PR #1646. The four
//! captured delete records all walk from the class body's first bit
//! past the summary blob: the deleted-pipe counter reads 1 only in the
//! capture that deletes a pipe, the surviving structure count reads 3
//! before a deletion and 2 after the structure pair's, the tail closes
//! on `bit_short` 607, and the walk ends exactly at the class body's
//! last bit. The preview's per-point records give each point its
//! (owner, index) identity by ordering: 6 polylines, 18 points, and the
//! crown band is named exactly by 9 (owner, index) positions. Skipped
//! without `ENTDEL_CAP_DIR`.
#![cfg(feature = "civil")]
use acadrust::classes::aec::civil::NetworkPreviewPoint;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::io::dwg::DwgReader;
use acadrust::types::Handle;
use std::path::PathBuf;

/// The network the four records share (same handle in every one).
const NET: u64 = 0x4774;

/// The captured records, the deleted-pipe counter and surviving
/// structure count each must arrive at, the first position vector
/// double's bit pattern (the second and third are the model's pinned
/// constants), and the crown elevation the preview draws (compared by
/// bit pattern). The counter compares by bit pattern: `0.0` and `1.0`.
const RECORDS: [(&str, u64, i32, u64, u64); 4] = [
    (
        "ENTDEL_d9pipe_1.dwg",
        0,
        3,
        829229450305,
        CROWN_BITS,
    ),
    (
        "ENTDEL_d9pipe_2.dwg",
        4607182418800017408,
        3,
        829111878721,
        CROWN_BITS,
    ),
    (
        "ENTDEL_d9structure_1.dwg",
        0,
        3,
        829229450305,
        CROWN_BITS,
    ),
    (
        "ENTDEL_d9structure_2.dwg",
        0,
        2,
        141016590599233,
        RECROWN_BITS,
    ),
];

/// The pinned second and third position-vector doubles.
const VECTOR_B1_BITS: u64 = 15852745735113277440;
const VECTOR_B2_BITS: u64 = 306807724631475265;

/// The preview's points per polyline record.
const POLY_COUNTS: [usize; 6] = [5, 5, 2, 2, 2, 2];

/// The crown: the greatest elevation the preview draws (compared by
/// bit pattern). The removed structure's own surface in the three
/// records whose save leaves the preview standing — the before
/// records and the pipe pair's after (a pipe's delete moves no
/// preview byte).
const CROWN_BITS: u64 = 4662631138732900975;

/// The crown of the structure pair's after record: the application's
/// own save re-caches the crown band onto the first surviving
/// structure's surface, so the preview's greatest elevation drops to
/// it — the same nine (owner, index) positions, a lower payload.
const RECROWN_BITS: u64 = 4662631137753384846;

/// The crown band, named by (owner, index) alone: top edge and the two
/// corner marks that close it.
const CROWN_BAND: [(usize, usize); 9] = [
    (0, 2),
    (0, 3),
    (1, 0),
    (1, 3),
    (1, 4),
    (2, 0),
    (2, 1),
    (5, 0),
    (5, 1),
];

#[test]
fn the_network_class_body_walks_past_the_summary_blob_to_both_counts() {
    let Some(cap) = std::env::var_os("ENTDEL_CAP_DIR").map(PathBuf::from) else {
        eprintln!("ENTDEL_CAP_DIR unset: the network field walk is skipped");
        return;
    };
    for (name, want_counter, want_count, want_b0_bits, _crown_bits) in RECORDS {
        let doc = DwgReader::from_file(cap.join(name)).unwrap().read().unwrap();
        let EntityType::Extended(x) = doc.get_entity(Handle::new(NET)).expect("the network is in the record") else {
            panic!("{name}: the network is not an extended entity");
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            panic!("{name}: the network is not an application record");
        };
        let fields = a
            .network_fields()
            .unwrap_or_else(|| panic!("{name}: the network body does not walk"));
        let (_, _, end) = a.main_stream().expect("the record's class body");
        assert_eq!(fields.head_at, 5605, "{name}: the head opens the class body");
        assert_eq!(fields.head_word, 24324, "{name}: the head's 16-bit word");
        assert_eq!(fields.body_at, 5663, "{name}: the body's first field");
        assert_eq!(fields.pre_blob_at, 5727, "{name}: the pinned pre-blob rows");
        assert_eq!(fields.vector_key_at, 5885, "{name}: the position vector's key");
        assert_eq!(fields.vector[0].to_bits(), want_b0_bits, "{name}: the vector's varying double");
        assert_eq!(fields.vector[1].to_bits(), VECTOR_B1_BITS, "{name}: the vector's second double");
        assert_eq!(fields.vector[2].to_bits(), VECTOR_B2_BITS, "{name}: the vector's third double");
        assert_eq!(fields.pre_blob_end, 6101, "{name}: the position vector closes at the blob");
        assert_eq!(fields.blob_at, 6111, "{name}: the summary blob opens");
        assert_eq!(fields.blob_end - fields.blob_at, 94, "{name}: the summary blob's size");
        assert_eq!(fields.post_end, 7127, "{name}: the post-blob rows close");
        assert_eq!(fields.counter_at, 7128, "{name}: the deleted-pipe counter's position");
        assert_eq!(fields.deleted_pipe_counter.to_bits(), want_counter, "{name}: the deleted-pipe counter");
        assert_eq!(fields.count_at, 7130, "{name}: the structure count's position");
        assert_eq!(fields.structure_count, want_count, "{name}: the surviving structure count");
        assert_eq!(fields.closing_word_at, 7140, "{name}: the closing word's position");
        assert_eq!(fields.closing_word, 607, "{name}: the tail's closing word");
        assert_eq!(fields.end_at, 7159, "{name}: the walk's end");
        assert_eq!(fields.end_at, end, "{name}: the walk ends at the class body's end");
    }
}

#[test]
fn the_preview_gives_every_point_an_owner_and_index() {
    let Some(cap) = std::env::var_os("ENTDEL_CAP_DIR").map(PathBuf::from) else {
        eprintln!("ENTDEL_CAP_DIR unset: the preview owner/index walk is skipped");
        return;
    };
    for (name, _counter, _count, _vector, crown_bits) in RECORDS {
        let doc = DwgReader::from_file(cap.join(name)).unwrap().read().unwrap();
        let EntityType::Extended(x) = doc.get_entity(Handle::new(NET)).expect("the network is in the record") else {
            panic!("{name}: the network is not an extended entity");
        };
        let ExtendedEntityData::Civil(a) = &x.data else {
            panic!("{name}: the network is not an application record");
        };
        let points = a
            .network_preview_points()
            .unwrap_or_else(|| panic!("{name}: the preview's records do not fit the strict form"));
        assert_eq!(points.len(), 18, "{name}: the preview draws 18 points");
        for (owner, count) in POLY_COUNTS.iter().enumerate() {
            for index in 0..*count {
                let point = &points[(0..owner).map(|o| POLY_COUNTS[o]).sum::<usize>() + index];
                assert_eq!(point.owner, owner, "{name}: the point's owner");
                assert_eq!(point.index, index, "{name}: the point's index");
            }
        }
        let crown = points
            .iter()
            .map(|p: &NetworkPreviewPoint| p.point.y.to_bits())
            .fold(0u64, u64::max);
        assert_eq!(crown, crown_bits, "{name}: the crown elevation");
        let band: Vec<(usize, usize)> = points
            .iter()
            .filter(|p| p.point.y.to_bits() == crown_bits)
            .map(|p| (p.owner, p.index))
            .collect();
        assert_eq!(band, CROWN_BAND, "{name}: the crown band's (owner, index) positions");
    }
}
