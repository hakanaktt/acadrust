//! Intersections (`AECC_INTERSECTION`): where the roads meet and the angle
//! of each region between them.
//!
//! ```text
//! BL 80, 0, 80, 80, 0, BL, BL, 2 bits, GUID, 2 bits
//! BL kind (1 crossing, 2 tee junction), BL, BL n, BL
//! n x { BD station, 4 x BL, BL arm }                 roads
//! 4 (crossing) or 2 (tee) x { BL index (1 up), BL quadrant
//!   (NE 2, SE 4, SW 3, NW 1), BD angle, 2 bits }      regions
//! ```
//!
//! A corridor-target intersection (kind 0, made against a corridor's
//! targets) keeps the head words and the word after the kind, then opens
//! its roads like a corridor region block:
//!
//! ```text
//! BL 0, BL, BL 0
//! B, GUID (the corridor's, nil in the record), BL, BL, BL n, BL
//! n x { BD station, 4 x BL, BL arm }                 roads
//! 2 x { BL index, BL quadrant, BD angle, 2 bits }     regions (a tee)
//! ```
//!
//! A road's station is where the intersection lies on the road's alignment
//! (the record keeps no location: it follows from the first road). The
//! roads' alignments are the record's references, in road order.

use super::bits::Bits;

/// Stations of an intersection's roads and the angles of its regions, in
/// record order.
#[derive(Debug, Clone, PartialEq)]
#[cfg_attr(feature = "serde", derive(serde::Serialize, serde::Deserialize))]
pub struct IntersectionLayout {
    /// A tee junction (one road starting or ending on the other) rather
    /// than a crossing.
    pub tee: bool,
    pub road_stations: Vec<f64>,
    /// Radians.
    pub region_angles: Vec<f64>,
}

// ponytail: the BLs around the roads, the regions' quadrant words and
// their 2 bits are read past.
pub(super) fn layout(data: &[u8], start: usize, end: usize) -> Option<IntersectionLayout> {
    let mut bits = Bits::new(data, start, end);
    for want in [80, 0, 80, 80, 0] {
        (bits.bit_long()? == want).then_some(())?;
    }
    bits.bit_long()?;
    bits.bit_long()?;
    bits.skip(2 + 128 + 2)?;
    let kind = bits.bit_long()?;
    // A corridor-target intersection counts its roads after the corridor
    // region block's opening — a lead bit, the corridor's 128-bit
    // identifier (nil in the record) and two words — before the closing
    // word, as the standard forms count them before theirs. Its roads run
    // along a tee junction (both arms 2 in the record, two regions).
    let guided = kind == 0;
    if guided {
        bits.bit_long()?;
        bits.bit_long()?;
        (!bits.bit()?).then_some(())?;
        bits.skip(128)?;
        bits.bit_long()?;
        bits.bit_long()?;
    }
    let n = if guided {
        let n = usize::try_from(bits.bit_long()?).ok().filter(|n| *n * 60 <= bits.remaining())?;
        bits.bit_long()?;
        n
    } else {
        match kind {
            1 => {}
            2 => {}
            _ => return None,
        }
        bits.bit_long()?;
        let n = usize::try_from(bits.bit_long()?).ok().filter(|n| *n * 60 <= bits.remaining())?;
        bits.bit_long()?;
        n
    };
    let mut road_stations = Vec::with_capacity(n);
    let mut arms = [0; 2];
    for road in 0..n {
        road_stations.push(bits.bit_double().filter(|v| v.is_finite())?);
        let mut arm = 0;
        for _ in 0..5 {
            arm = bits.bit_long()?;
        }
        if let Some(slot) = arms.get_mut(road) {
            *slot = arm;
        }
    }
    let tee = match kind {
        1 => false,
        2 => true,
        _ => arms == [2, 2],
    };
    let region_angles = (1..=if tee { 2 } else { 4 })
        .map(|i| {
            (bits.bit_long()? == i).then_some(())?;
            bits.bit_long()?;
            let angle = bits.bit_double().filter(|v| v.is_finite())?;
            bits.skip(2)?;
            Some(angle)
        })
        .collect::<Option<Vec<_>>>()?;
    Some(IntersectionLayout { tee, road_stations, region_angles })
}

#[cfg(test)]
mod tests {
    // The class body of Profile-5F's corridor-target intersection, from the
    // common head to the regions' end (the body starts at bit 5 of the first
    // byte; the regions end 761 bits in).
    const CORRIDOR_TARGET_BODY: &str = "EAA12A0A84022F81080631E0080A040808000203E20002CA09895DA793992028000000000000000000000000000031010240902404726D0951E5168840405014050140A405014050140901408DC284454FB21F93F90241054314454FB21F93FE";

    #[test]
    fn corridor_target_intersections_keep_their_stations_and_regions() {
        use super::layout;
        let data = (0..CORRIDOR_TARGET_BODY.len() / 2)
            .map(|i| u8::from_str_radix(&CORRIDOR_TARGET_BODY[2 * i..2 * i + 2], 16).unwrap())
            .collect::<Vec<_>>();
        let layout = super::layout(&data, 5, 5 + 761).unwrap();
        // A tee junction on the corridor's baseline: the branch road starts
        // there (station 0) and both arms run along it.
        assert!(layout.tee);
        assert_eq!(layout.road_stations, vec![770.8619709717298, 0.0]);
        assert_eq!(layout.region_angles.len(), 2);
        assert!(layout.region_angles.iter().all(|a| (a - std::f64::consts::FRAC_PI_2).abs() < 1e-12));
    }
}
