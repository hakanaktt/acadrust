//! The sampled station/elevation chain of an application-written surface
//! profile: the application RECORDS the elevations it sampled from the
//! record's source surface — they are not computed at view time. Of
//! Assembly-2a's "Centerline EG" 325 chain points only 44 match a fresh
//! `TinSurface.FindElevationAtXY` on the source surface bit-exact (worst
//! delta 2.13e-3 ft; live `Profile.PVIs`/`Profile.Entities` walk,
//! 2026-11-30), so the chain must be read from the record's sampled
//! section: class keys, a 138-bit stamp, `BL kind`, `5 x BD, 3 x BS`,
//! 10 bits, `BL n`, then n fixed-tangent records (the design entity
//! grammar). Kind 7 chains end to start — n records, n + 1 points; kind 5
//! (the offset-sampled profiles, the fourth `BD` the offset) samples in
//! pieces whose joints restart at one station — the landings join the
//! chain.
#![cfg(feature = "civil")]

use acadrust::classes::aec::civil::Pvi;
use acadrust::entities::{EntityType, ExtendedEntityData};
use acadrust::DwgReader;

/// A drawing from the application's tutorials folder
/// (`ACADRUST_CIVIL_TUTORIALS_DIR`).
fn app_drawing(name: &str) -> Option<acadrust::CadDocument> {
    let dir = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR")?;
    let path = std::path::Path::new(&dir).join(name);
    if !path.exists() {
        return None;
    }
    Some(DwgReader::from_file(&path).unwrap().read().unwrap())
}

struct ProfileRow {
    handle: u64,
    name: Option<String>,
    chain: Vec<Pvi>,
    pieces: usize,
    pvis: usize,
}

fn profiles(doc: &acadrust::CadDocument) -> Vec<ProfileRow> {
    let mut out = Vec::new();
    for e in doc.entities() {
        let EntityType::Extended(x) = e else { continue };
        let ExtendedEntityData::Civil(a) = &x.data else { continue };
        if a.dxf_name != "AECC_PROFILE" {
            continue;
        }
        out.push(ProfileRow {
            handle: x.common.handle.value(),
            name: a.profile_name(),
            chain: a.profile_surface_chain(),
            pieces: a.profile_pieces().len(),
            pvis: a.profile_pvis().len(),
        });
    }
    out
}

/// The live-verified record decodes bit-exact: the chain's ends and three
/// interior points match the application's `Profile.PVIs` to the last bit,
/// and the sums over all 325 stations and elevations match the sums the
/// live `Profile.PVIs` walk reported (any wrong point would break them).
#[test]
fn the_surface_profiles_chain_reads_bit_exact() {
    let Some(doc) = app_drawing("Assembly-2a.dwg") else { return };
    let rows = profiles(&doc);
    let eg = rows
        .iter()
        .find(|r| r.handle == 0xd13)
        .expect("Assembly-2a carries the EG profile 0xd13");
    assert_eq!(eg.name.as_deref(), Some("Centerline EG"));
    assert_eq!(eg.chain.len(), 325, "324 tangent records chain 325 points");
    let at = |i: usize| (eg.chain[i].point.x, eg.chain[i].point.y);
    assert_eq!(at(0), (0.0, 90.46006374728078));
    assert_eq!(at(1), (9.967166696510285, 91.0207897062577));
    assert_eq!(at(2), (20.160474427848033, 91.64154034349221));
    assert_eq!(at(324), (1658.626221424433, 77.13344514654692));
    let stations: f64 = eg.chain.iter().map(|p| p.point.x).sum();
    let elevations: f64 = eg.chain.iter().map(|p| p.point.y).sum();
    assert_eq!(stations, 283043.85668402386);
    assert_eq!(elevations, 34067.12996124381);
    // The design profile next to it keeps its own form: no sampled chain,
    // its entities read as before.
    let layout = rows
        .iter()
        .find(|r| r.handle == 0xd32)
        .expect("Assembly-2a carries the layout profile 0xd32");
    assert_eq!(layout.name.as_deref(), Some("Centerline Layout"));
    assert!(layout.chain.is_empty());
    assert_eq!((layout.pieces, layout.pvis), (9, 6));
}

/// A second sampled form (a short-coded stamp slot): 789 records chain 790
/// points across the alignment's full run.
#[test]
fn the_second_sampled_form_chains_too() {
    let Some(doc) = app_drawing("Assembly-1a.dwg") else { return };
    let rows = profiles(&doc);
    let eg = rows
        .iter()
        .find(|r| r.handle == 0x494b)
        .expect("Assembly-1a carries the sampled EG profile 0x494b");
    assert_eq!(eg.name.as_deref(), Some("EG - Surface (2)"));
    assert_eq!(eg.chain.len(), 790);
    assert_eq!(
        (eg.chain[0].point.x, eg.chain[0].point.y),
        (-49.187581107924, 45.74666657342277)
    );
    assert_eq!(
        (
            eg.chain[789].point.x,
            eg.chain[789].point.y
        ),
        (859.3129939389917, 45.74643294370644)
    );
}

/// The offset-sampled record (kind 5) reads as the piecewise chain it
/// records: Profile-6C's "EG - Surface - -25.000 (4)" samples the surface
/// 25 ft left of the alignment; where resampling breaks the walk the next
/// record restarts at the same station with a new elevation (13 joints),
/// and the landing joins the chain — 137 records, 151 points. The +25
/// sibling next to it has no joints and reads through the kind-7 form as
/// before.
#[test]
fn the_offset_sampled_chain_reads() {
    let Some(doc) = app_drawing("Profile-6C.dwg") else { return };
    let rows = profiles(&doc);
    let left = rows
        .iter()
        .find(|r| r.handle == 0x1dc1)
        .expect("Profile-6C carries the offset-sampled profile 0x1dc1");
    assert_eq!(left.name.as_deref(), Some("EG - Surface - -25.000 (4)"));
    assert_eq!(left.chain.len(), 151, "137 records, 13 resampled joints");
    let at = |i: usize| (left.chain[i].point.x, left.chain[i].point.y);
    assert_eq!(at(0), (0.0, 651.0606900469056));
    // The first joint: one station, two recorded elevations.
    assert_eq!(at(23), (830.2174642286284, 660.3400505606178));
    assert_eq!(at(24), (830.2174642286284, 660.2047643941212));
    assert_eq!(at(150), (2272.708880047643, 687.4927549108064));
    let stations: f64 = left.chain.iter().map(|p| p.point.x).sum();
    let elevations: f64 = left.chain.iter().map(|p| p.point.y).sum();
    assert_eq!(stations, 182539.4845999863);
    assert_eq!(elevations, 102293.83863723064);
    let joints = left.chain.windows(2).filter(|w| w[0].point.x == w[1].point.x).count();
    assert_eq!(joints, 13, "the sampled pieces restart at 13 stations");
    assert!(left.chain.windows(2).all(|w| w[0].point.x <= w[1].point.x));
    // The +25 sibling has a continuous walk: kind 7, 154 points, unchanged.
    let right = rows
        .iter()
        .find(|r| r.handle == 0x1dc0)
        .expect("Profile-6C carries the +25 sampled profile 0x1dc0");
    assert_eq!(right.name.as_deref(), Some("EG - Surface - 25.000 (3)"));
    assert_eq!(right.chain.len(), 154);
    assert_eq!(
        (right.chain[0].point.x, right.chain[0].point.y),
        (0.0, 654.594906102179)
    );
}

/// The corpus census: of the 343 `AECC_PROFILE` records the tutorial
/// drawings carry, 117 are sampled-surface records whose chain reads —
/// the 107 kind-7 whole records and the 10 kind-5 offset-sampled ones
/// ("EG - Surface - -25.000 …", one per Profile-N drawing); 132 more read
/// through the design entity grammar (`profile_pieces`/`profile_pvis`,
/// among them the kind-0 tangent-chain surface profiles such as
/// "EG - Surface (1)"); the last 94 refuse both grammars and keep their
/// forms — the intersection-quadrant profiles (kind 0xA0000002), the
/// Align-5 road records and the pre-existing design refusals (the
/// "Layout (n)" of the Pipe Networks and Profile-3A+ samples among them).
#[test]
fn the_corpus_census_of_profile_records_holds() {
    let Some(dir) = std::env::var_os("ACADRUST_CIVIL_TUTORIALS_DIR") else { return };
    let mut records = 0;
    let (mut chains, mut structural, mut refused) = (0, 0, 0);
    for entry in std::fs::read_dir(&dir).expect("tutorials dir reads") {
        let path = entry.expect("entry").path();
        if path.extension().and_then(|e| e.to_str()) != Some("dwg") {
            continue;
        }
        let doc = DwgReader::from_file(&path).expect("open").read().expect("read");
        for row in profiles(&doc) {
            records += 1;
            if !row.chain.is_empty() {
                chains += 1;
            } else if row.pieces > 0 || row.pvis > 0 {
                structural += 1;
            } else {
                refused += 1;
            }
        }
    }
    assert_eq!((records, chains, structural, refused), (343, 117, 132, 94));
}
