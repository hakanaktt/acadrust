//! Geometric tolerancing symbols for a feature control frame when `gdt.shx`
//! is not among the fonts: the geometric characteristics, the diameter sign,
//! the material conditions and the projected tolerance zone of ASME Y14.5 /
//! ISO 1101, drawn here as strokes.
//!
//! A symbol is selected by the lowercase letter the GDT font keeps it under.
//! Coordinates are in a font 21 units high (the baseline at 0), and each
//! symbol advances the pen as far as its counterpart in the font does, so a
//! frame has the same boxes with or without the font file.

use crate::types::Vector2;

/// Cap height of the symbol definitions.
const ABOVE: f64 = 21.0;
/// Middle of the capitals: the tall symbols are centred on it.
const MIDDLE: f64 = 10.5;
/// Bottom and top of the symbols that fill a frame's height.
const LOW: f64 = -5.25;
const HIGH: f64 = 26.25;
/// Centre and radius of the circle round a material condition letter.
const RING_X: f64 = 17.75;
const RING: f64 = 15.75;

type Chain = Vec<(f64, f64)>;

/// Points of an arc about `(cx, cy)`, from `from` to `to` degrees.
fn arc(cx: f64, cy: f64, radius: f64, from: f64, to: f64) -> Chain {
    let steps = (((to - from).abs() / 7.5).ceil() as usize).max(1);
    (0..=steps)
        .map(|step| {
            let angle = (from + (to - from) * step as f64 / steps as f64).to_radians();
            (cx + radius * angle.cos(), cy + radius * angle.sin())
        })
        .collect()
}

fn circle(cx: f64, cy: f64, radius: f64) -> Chain {
    arc(cx, cy, radius, 0.0, 360.0)
}

/// An arrow rising at 45 degrees from `(x, LOW)` to the top of the frame: its
/// shaft and the outline of its head.
fn runout_arrow(x: f64) -> Vec<Chain> {
    let rise = HIGH - LOW;
    let tip = (x + rise, HIGH);
    let step = std::f64::consts::FRAC_1_SQRT_2;
    let base = (tip.0 - 9.0 * step, tip.1 - 9.0 * step);
    let (side_x, side_y) = (-3.0 * step, 3.0 * step);
    vec![
        vec![(x, LOW), base],
        vec![
            tip,
            (base.0 + side_x, base.1 + side_y),
            (base.0 - side_x, base.1 - side_y),
            tip,
        ],
    ]
}

/// A material condition: `letter` inside a circle.
fn ringed(letter: Chain) -> Vec<Chain> {
    vec![circle(RING_X, MIDDLE, RING), letter]
}

/// The strokes of the symbol under `letter` and its advance, in cap heights.
/// `None` for a letter that has no symbol.
pub(super) fn symbol(letter: char) -> Option<(Vec<Vec<Vector2>>, f64)> {
    let (chains, advance): (Vec<Chain>, f64) = match letter {
        // Angularity.
        'a' => (vec![vec![(33.5, 0.0), (2.0, 0.0), (33.5, 18.2)]], 35.5),
        // Perpendicularity.
        'b' => (
            vec![
                vec![(2.0, LOW), (44.0, LOW)],
                vec![(23.0, LOW), (23.0, HIGH)],
            ],
            46.0,
        ),
        // Flatness.
        'c' => (
            vec![vec![
                (2.0, 0.0),
                (33.5, 0.0),
                (45.5, 21.0),
                (14.0, 21.0),
                (2.0, 0.0),
            ]],
            47.5,
        ),
        // Profile of a surface.
        'd' => {
            let mut half = arc(23.0, 0.0, 21.0, 0.0, 180.0);
            half.push((44.0, 0.0));
            (vec![half], 46.0)
        }
        // Circularity.
        'e' => (vec![circle(RING_X, MIDDLE, RING)], 35.5),
        // Parallelism.
        'f' => (
            vec![
                vec![(2.0, LOW), (20.2, HIGH)],
                vec![(14.3, LOW), (32.5, HIGH)],
            ],
            34.5,
        ),
        // Cylindricity.
        'g' => (
            vec![
                circle(23.0, MIDDLE, 10.3),
                vec![(2.0, LOW), (20.2, HIGH)],
                vec![(25.8, LOW), (44.0, HIGH)],
            ],
            46.0,
        ),
        // Circular runout.
        'h' => (runout_arrow(2.0), 35.5),
        // Symmetry.
        'i' => (
            vec![
                vec![(2.0, MIDDLE), (33.5, MIDDLE)],
                vec![(8.0, 21.0), (27.5, 21.0)],
                vec![(8.0, 0.0), (27.5, 0.0)],
            ],
            35.5,
        ),
        // Position.
        'j' => (
            vec![
                circle(RING_X, MIDDLE, 10.5),
                vec![(2.0, MIDDLE), (33.5, MIDDLE)],
                vec![(RING_X, LOW), (RING_X, HIGH)],
            ],
            35.5,
        ),
        // Profile of a line.
        'k' => (vec![arc(23.0, 0.0, 21.0, 0.0, 180.0)], 46.0),
        // Least material condition.
        'l' => (ringed(vec![(13.0, 19.0), (13.0, 2.0), (23.0, 2.0)]), 35.5),
        // Maximum material condition.
        'm' => (
            ringed(vec![
                (10.75, 2.0),
                (10.75, 19.0),
                (RING_X, 8.0),
                (24.75, 19.0),
                (24.75, 2.0),
            ]),
            35.5,
        ),
        // Diameter.
        'n' => (
            vec![circle(12.0, MIDDLE, 8.5), vec![(1.5, 0.0), (22.5, 21.0)]],
            24.0,
        ),
        // Square.
        'o' => (
            vec![vec![
                (2.0, 0.0),
                (23.0, 0.0),
                (23.0, 21.0),
                (2.0, 21.0),
                (2.0, 0.0),
            ]],
            25.0,
        ),
        // Projected tolerance zone.
        'p' => {
            let mut letter = vec![(13.5, 2.0), (13.5, 19.0), (19.0, 19.0)];
            letter.extend(arc(19.0, 15.0, 4.0, 90.0, -90.0));
            letter.push((13.5, 11.0));
            (ringed(letter), 35.5)
        }
        // Centre line.
        'q' => (
            vec![
                arc(10.5, 12.0, 7.0, 50.0, 310.0),
                vec![(8.5, 21.0), (8.5, 0.0), (17.5, 0.0)],
            ],
            21.0,
        ),
        // Concentricity.
        'r' => (
            vec![circle(RING_X, MIDDLE, RING), circle(RING_X, MIDDLE, 8.0)],
            35.5,
        ),
        // Regardless of feature size.
        's' => {
            let mut letter = arc(RING_X, 14.5, 4.5, 30.0, 270.0);
            letter.extend(arc(RING_X, 6.0, 4.5, 90.0, -150.0));
            (ringed(letter), 35.5)
        }
        // Total runout.
        't' => {
            let mut chains = runout_arrow(2.0);
            chains.extend(runout_arrow(25.0));
            chains.push(vec![(2.0, LOW), (25.0, LOW)]);
            (chains, 58.5)
        }
        // Straightness.
        'u' => (vec![vec![(2.0, MIDDLE), (44.0, MIDDLE)]], 46.0),
        // Counterbore.
        'v' => (
            vec![vec![(2.0, 21.0), (2.0, 0.0), (44.0, 0.0), (44.0, 21.0)]],
            46.0,
        ),
        // Countersink.
        'w' => (vec![vec![(2.0, 21.0), (23.0, 0.0), (44.0, 21.0)]], 46.0),
        // Depth.
        'x' => (
            vec![
                vec![(2.0, 21.0), (23.0, 21.0)],
                vec![(12.5, 21.0), (12.5, 0.0)],
                vec![(9.0, 7.0), (12.5, 0.0), (16.0, 7.0)],
            ],
            25.0,
        ),
        // Conical taper.
        'y' => (
            vec![
                vec![(2.0, MIDDLE), (101.75, MIDDLE)],
                vec![(12.0, -10.5), (12.0, 31.5), (91.75, MIDDLE), (12.0, -10.5)],
            ],
            103.75,
        ),
        // Slope.
        'z' => (
            vec![vec![(2.0, 0.0), (80.75, 0.0), (2.0, 21.0), (2.0, 0.0)]],
            82.75,
        ),
        _ => return None,
    };
    let chains = chains
        .into_iter()
        .map(|chain| {
            chain
                .into_iter()
                .map(|(x, y)| Vector2::new(x / ABOVE, y / ABOVE))
                .collect()
        })
        .collect();
    Some((chains, advance / ABOVE))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_lowercase_letter_has_a_symbol_inside_its_advance() {
        for letter in 'a'..='z' {
            let (chains, advance) = symbol(letter).expect("a symbol");
            assert!(!chains.is_empty(), "{letter}");
            for point in chains.iter().flatten() {
                assert!(
                    point.x >= 0.0 && point.x <= advance,
                    "{letter}: {point:?} is outside the advance {advance}"
                );
            }
        }
        assert!(symbol('A').is_none());
        assert!(symbol('1').is_none());
    }

    #[test]
    fn position_is_a_circle_on_a_crosshair_centred_on_the_capitals() {
        let (chains, advance) = symbol('j').unwrap();
        assert!((advance - 35.5 / 21.0).abs() < 1e-12);
        let lowest = chains
            .iter()
            .flatten()
            .map(|p| p.y)
            .fold(f64::MAX, f64::min);
        let highest = chains
            .iter()
            .flatten()
            .map(|p| p.y)
            .fold(f64::MIN, f64::max);
        assert!(((lowest + highest) / 2.0 - 0.5).abs() < 1e-12);
        assert!((highest - lowest - 1.5).abs() < 1e-12);
        // The circle is the one chain that closes on itself.
        let closed: Vec<_> = chains
            .iter()
            .filter(|chain| chain.first() == chain.last() || chain.len() > 8)
            .collect();
        assert_eq!(closed.len(), 1);
    }
}
