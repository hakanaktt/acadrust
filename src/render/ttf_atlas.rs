//! Rasterize TrueType runs into atlas pages and world-space quads.
//!
//! A glyph is rasterized once for each font and raster size it is drawn with:
//! every occurrence shares that cell. Sizes are rounded up to a bucket, so
//! text keeps its sharpness at the prepared view while runs of nearly the
//! same height share their cells. When the cells do not fit the pages the
//! device allows, the largest raster size is halved until they do: big text
//! turns softer, no text is dropped.
//!
//! A face is parsed from the bytes its scene holds ([`Scene::font`]), in
//! place, and the face a run names in a collection is the one rasterized. No
//! font file is opened here. Glyphs are set one after another by their
//! advances: there is no kerning and no shaping.

#![cfg_attr(
    all(not(feature = "gpu"), not(test)),
    expect(dead_code, reason = "only the gpu renderer draws from the atlas")
)]

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use crate::types::{Matrix3, Vector3};

use super::scene::{GlyphRun, Scene};
use super::View;

/// Smallest and largest raster size of a glyph: its em, in pixels. Text
/// smaller on screen is minified from the smallest, larger text magnified
/// from the largest.
const MIN_RASTER_PX: f32 = 4.0;
const MAX_RASTER_PX: f32 = 256.0;

pub(crate) struct AtlasQuad {
    pub corners: [Vector3; 4],
    pub uv: [f32; 4],
    /// Index into [`BuiltAtlas::pages`].
    pub page: u32,
}

/// One R8 coverage texture.
pub(crate) struct AtlasPage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

pub(crate) struct BuiltAtlas {
    pub pages: Vec<AtlasPage>,
    pub quads: Vec<AtlasQuad>,
    /// The quads of each run, in the order of the runs given.
    pub runs: Vec<Range<usize>>,
}

/// What the atlas may allocate.
#[derive(Debug, Clone, Copy)]
pub(crate) struct AtlasLimits {
    /// Side of a page, in texels.
    pub page_size: u32,
    pub max_pages: u32,
}

/// Raster height shared by the sizes just below it: eight to sixteen buckets
/// for each doubling, so a glyph is minified by an eighth at most.
pub(crate) fn raster_bucket(pixels: f32) -> f32 {
    let pixels = pixels.max(MIN_RASTER_PX);
    let step = 2f32.powf(pixels.log2().floor() - 3.0).max(1.0);
    (pixels / step).ceil() * step
}

/// Places cells on shelves, one page after another. Cells are kept one texel
/// apart, and from the page border, so linear filtering does not bleed.
pub(crate) struct ShelfPacker {
    size: u32,
    max_pages: u32,
    page: u32,
    x: u32,
    y: u32,
    shelf: u32,
    /// Rows in use on each page.
    heights: Vec<u32>,
}

impl ShelfPacker {
    pub(crate) fn new(limits: AtlasLimits) -> Self {
        Self {
            size: limits.page_size,
            max_pages: limits.max_pages,
            page: 0,
            x: 1,
            y: 1,
            shelf: 0,
            heights: vec![0],
        }
    }

    /// Page and top-left texel of a new `width` by `height` cell, or `None`
    /// when no page has room left.
    pub(crate) fn place(&mut self, width: u32, height: u32) -> Option<(u32, u32, u32)> {
        if width + 2 > self.size || height + 2 > self.size {
            return None;
        }
        if self.x + width + 1 > self.size {
            self.x = 1;
            self.y += self.shelf + 1;
            self.shelf = 0;
        }
        if self.y + height + 1 > self.size {
            if self.page + 1 >= self.max_pages {
                return None;
            }
            self.page += 1;
            self.heights.push(0);
            self.x = 1;
            self.y = 1;
            self.shelf = 0;
        }
        let at = (self.page, self.x, self.y);
        self.x += width + 1;
        self.shelf = self.shelf.max(height);
        self.heights[self.page as usize] = self.y + self.shelf + 1;
        Some(at)
    }
}

#[derive(Clone, Copy)]
struct Cell {
    page: u32,
    x: u32,
    y: u32,
    metrics: fontdue::Metrics,
}

/// Cells of one attempt at a largest raster size.
struct Cells {
    packer: ShelfPacker,
    pages: Vec<Vec<u8>>,
    /// By font, glyph and raster height. `None` is a glyph that has no ink.
    cells: HashMap<(usize, u16, u32), Option<Cell>>,
}

/// The bytes of a face and what parsing them gave: `None` when they are no
/// font.
type ParsedFace = (Arc<[u8]>, Option<Arc<fontdue::Font>>);

/// The faces a renderer has parsed, kept from one prepare to the next: a
/// face is parsed once for all the views of a scene, and for every scene
/// that shares its bytes, as the scenes compiled with one
/// [`FontLibrary`](super::FontLibrary) do.
#[derive(Default)]
pub(crate) struct FaceCache {
    /// By the address of the bytes and the face's index in them. An entry
    /// holds the bytes, so that the address stays theirs.
    faces: HashMap<(usize, u32), ParsedFace>,
    /// What was asked for since the last [`Self::sweep`].
    used: HashSet<(usize, u32)>,
}

impl FaceCache {
    /// The face a glyph run of `scene` calls `name` ([`GlyphRun::font`]),
    /// parsed in place from the bytes the scene holds. `None` when the scene
    /// has no such font or its bytes are not a font.
    pub(crate) fn face(&mut self, scene: &Scene, name: &str) -> Option<Arc<fontdue::Font>> {
        let (bytes, index) = scene.font(name)?;
        let key = (Arc::as_ptr(bytes).cast::<u8>().addr(), index);
        self.used.insert(key);
        let (_, face) = self.faces.entry(key).or_insert_with(|| {
            let settings = fontdue::FontSettings {
                collection_index: index,
                ..fontdue::FontSettings::default()
            };
            let parsed = fontdue::Font::from_bytes(&bytes[..], settings).ok();
            (Arc::clone(bytes), parsed.map(Arc::new))
        });
        face.clone()
    }

    /// Forgets the faces that were not asked for since the last sweep, and
    /// lets go of their bytes.
    pub(crate) fn sweep(&mut self) {
        let used = std::mem::take(&mut self.used);
        self.faces.retain(|key, _| used.contains(key));
    }

    /// How many faces are held.
    #[cfg(test)]
    pub(crate) fn len(&self) -> usize {
        self.faces.len()
    }
}

/// The atlas of `runs`. `font_at` gives the face a run names in
/// [`GlyphRun::font`]; it is asked once a name.
pub(crate) fn build_atlas(
    runs: &[GlyphRun],
    view: &View,
    viewport_px: (u32, u32),
    limits: AtlasLimits,
    mut font_at: impl FnMut(&str) -> Option<Arc<fontdue::Font>>,
) -> BuiltAtlas {
    let pixels_per_world = viewport_px.1.max(1) as f64 / view.height.max(1e-6);
    let mut fonts: Vec<(&str, Option<Arc<fontdue::Font>>)> = Vec::new();
    let run_fonts: Vec<Option<usize>> = runs
        .iter()
        .map(|run| {
            let key = run.font.as_str();
            let index = match fonts.iter().position(|(name, _)| *name == key) {
                Some(index) => index,
                None => {
                    fonts.push((key, font_at(key)));
                    fonts.len() - 1
                }
            };
            fonts[index].1.is_some().then_some(index)
        })
        .collect();
    let mut cap = MAX_RASTER_PX;
    loop {
        if let Some(built) = pack(runs, &run_fonts, &fonts, pixels_per_world, cap, limits) {
            return built;
        }
        if cap <= MIN_RASTER_PX {
            // Not even the smallest size fits: nothing sensible is left to try.
            return BuiltAtlas {
                pages: Vec::new(),
                quads: Vec::new(),
                runs: vec![0..0; runs.len()],
            };
        }
        cap = (cap * 0.5).max(MIN_RASTER_PX);
    }
}

/// The atlas with no glyph rasterized above `cap` pixels, or `None` when
/// the cells do not fit `limits`.
fn pack(
    runs: &[GlyphRun],
    run_fonts: &[Option<usize>],
    fonts: &[(&str, Option<Arc<fontdue::Font>>)],
    pixels_per_world: f64,
    cap: f32,
    limits: AtlasLimits,
) -> Option<BuiltAtlas> {
    let mut state = Cells {
        packer: ShelfPacker::new(limits),
        pages: Vec::new(),
        cells: HashMap::new(),
    };
    let size = limits.page_size;
    let mut quads = Vec::new();
    let mut ranges = Vec::with_capacity(runs.len());
    for (run, font_index) in runs.iter().zip(run_fonts) {
        let from = quads.len();
        let font = font_index.and_then(|index| Some((index, fonts[index].1.as_deref()?)));
        let Some((font_index, font)) = font else {
            ranges.push(from..from);
            continue;
        };
        // The run's height is that of its capitals: the em is larger.
        let em = run.height / super::ttf_metrics::cap_ratio(font);
        // Keep the raster atlas within a useful size range, but map its pixels
        // back to the requested world-space text height.  Using the viewport
        // scale here after clamping makes small text grow and large text shrink.
        let wanted = (em * pixels_per_world).clamp(0.0, f64::from(MAX_RASTER_PX)) as f32;
        let pixel_height = raster_bucket(wanted).min(cap.max(MIN_RASTER_PX));
        let world_per_raster_pixel = em / f64::from(pixel_height);
        let mut placed = Vec::new();
        let width_factor = run.width_factor.abs();
        let mut advance = 0.0f32;
        for ch in run.text.chars() {
            let glyph = font.lookup_glyph_index(ch);
            let key = (font_index, glyph, pixel_height.to_bits());
            let cell = match state.cells.get(&key) {
                Some(cell) => *cell,
                None => {
                    let cell = rasterize(&mut state, font, glyph, pixel_height, size)?;
                    state.cells.insert(key, cell);
                    cell
                }
            };
            let metrics = match cell {
                Some(cell) => {
                    placed.push((cell, advance));
                    cell.metrics
                }
                None => font.metrics_indexed(glyph, pixel_height),
            };
            advance += metrics.advance_width * width_factor as f32;
        }
        let width = f64::from(advance) * world_per_raster_pixel;
        let shift_x = match run.horizontal {
            1 | 4 => -width * 0.5,
            2 => -width,
            _ => 0.0,
        };
        let shift_y = match run.vertical {
            2 | 4 => -run.height * 0.5,
            3 => -run.height,
            _ => 0.0,
        };
        let basis = Matrix3::arbitrary_axis(run.normal);
        let rotation = Matrix3::rotation_z(run.rotation);
        let axis_x = if run.axis_x.length_squared() > 1e-12 {
            run.axis_x
        } else {
            basis * (rotation * Vector3::UNIT_X)
        };
        let axis_y = if run.axis_y.length_squared() > 1e-12 {
            run.axis_y
        } else {
            basis * (rotation * Vector3::UNIT_Y)
        };
        let slant = run.oblique.tan();
        for (cell, pen) in placed {
            let metrics = cell.metrics;
            let left = f64::from(pen) * world_per_raster_pixel
                + f64::from(metrics.xmin) * width_factor * world_per_raster_pixel
                + shift_x;
            let bottom = f64::from(metrics.ymin) * world_per_raster_pixel + shift_y;
            let right = left + metrics.width as f64 * width_factor * world_per_raster_pixel;
            let top = bottom + metrics.height as f64 * world_per_raster_pixel;
            let corner = |mut x: f64, mut y: f64| {
                if run.backward {
                    x = -x;
                }
                if run.upside_down {
                    y = -y;
                }
                x += y * slant;
                run.anchor + axis_x * x + axis_y * y
            };
            quads.push(AtlasQuad {
                corners: [
                    corner(left, top),
                    corner(right, top),
                    corner(right, bottom),
                    corner(left, bottom),
                ],
                // In texels for now: the page heights are not known yet.
                uv: [
                    cell.x as f32,
                    cell.y as f32,
                    (cell.x + metrics.width as u32) as f32,
                    (cell.y + metrics.height as u32) as f32,
                ],
                page: cell.page,
            });
        }
        ranges.push(from..quads.len());
    }
    // A page is as tall as its shelves, not the whole square.
    let pages: Vec<AtlasPage> = state
        .pages
        .into_iter()
        .zip(&state.packer.heights)
        .map(|(mut pixels, height)| {
            let height = (*height).clamp(1, size);
            pixels.truncate((size * height) as usize);
            AtlasPage {
                width: size,
                height,
                pixels,
            }
        })
        .collect();
    for quad in &mut quads {
        let height = pages[quad.page as usize].height as f32;
        quad.uv = [
            quad.uv[0] / size as f32,
            quad.uv[1] / height,
            quad.uv[2] / size as f32,
            quad.uv[3] / height,
        ];
    }
    Some(BuiltAtlas {
        pages,
        quads,
        runs: ranges,
    })
}

/// Rasterize `glyph` into a new cell. The outer `None` is an atlas with no
/// room left, the inner one a glyph without ink.
fn rasterize(
    state: &mut Cells,
    font: &fontdue::Font,
    glyph: u16,
    pixel_height: f32,
    size: u32,
) -> Option<Option<Cell>> {
    let metrics = font.metrics_indexed(glyph, pixel_height);
    if metrics.width == 0 || metrics.height == 0 {
        return Some(None);
    }
    let (page, x, y) = state
        .packer
        .place(metrics.width as u32, metrics.height as u32)?;
    while state.pages.len() <= page as usize {
        state.pages.push(vec![0u8; (size * size) as usize]);
    }
    let (metrics, bitmap) = font.rasterize_indexed(glyph, pixel_height);
    blit(
        &mut state.pages[page as usize],
        size,
        x,
        y,
        &bitmap,
        metrics.width,
        metrics.height,
    );
    Some(Some(Cell {
        page,
        x,
        y,
        metrics,
    }))
}

fn blit(atlas: &mut [u8], size: u32, x: u32, y: u32, bitmap: &[u8], width: usize, height: usize) {
    for row in 0..height {
        let src = row * width;
        let dst = ((y as usize + row) * size as usize) + x as usize;
        let end = dst + width;
        if end <= atlas.len() && src + width <= bitmap.len() {
            atlas[dst..end].copy_from_slice(&bitmap[src..src + width]);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::types::Handle;

    const ROOMY: AtlasLimits = AtlasLimits {
        page_size: 2048,
        max_pages: 4,
    };

    fn test_font() -> fontdue::Font {
        fontdue::Font::from_bytes(
            include_bytes!("../../tests/data/acadrust-test.ttf").as_slice(),
            fontdue::FontSettings::default(),
        )
        .expect("test font")
    }

    fn run(text: &str, height: f64, x: f64) -> GlyphRun {
        GlyphRun {
            text: text.to_string(),
            anchor: Vector3::new(x, 0.0, 0.0),
            rotation: 0.0,
            height,
            width_factor: 1.0,
            horizontal: 0,
            vertical: 0,
            normal: Vector3::UNIT_Z,
            axis_x: Vector3::UNIT_X,
            axis_y: Vector3::UNIT_Y,
            oblique: 0.0,
            backward: false,
            upside_down: false,
            font: "acadrust-test.ttf".to_string(),
            font_path: std::path::PathBuf::new(),
            rgb: [255, 255, 255],
            aci7: false,
            opacity: 1.0,
            source: super::super::scene::EntityRef {
                handle: Handle::new(1),
                insert_path: Arc::from([]),
            },
            order: 1,
        }
    }

    /// The atlas of `runs` in a view where a drawing unit is `scale` pixels.
    fn atlas(runs: &[GlyphRun], scale: f64, limits: AtlasLimits) -> BuiltAtlas {
        let view = View {
            height: 100.0 / scale,
            ..View::default()
        };
        build_atlas(runs, &view, (100, 100), limits, |_| Some(Arc::new(test_font())))
    }

    /// A scene that holds `bytes` under each of `names`.
    fn scene_of(names: &[&str], bytes: &Arc<[u8]>) -> Scene {
        let mut scene = crate::render::compile(
            &crate::CadDocument::new(),
            &crate::render::CompileOptions::default(),
        );
        scene.fonts = names
            .iter()
            .map(|name| (name.to_string(), Arc::clone(bytes)))
            .collect();
        scene
    }

    #[test]
    fn a_face_is_parsed_from_the_bytes_of_the_scene_and_once() {
        let bytes: Arc<[u8]> = include_bytes!("../../tests/data/acadrust-test.ttf")
            .as_slice()
            .into();
        let scene = scene_of(&["acadrust-test.ttf"], &bytes);
        let mut cache = FaceCache::default();
        let first = cache.face(&scene, "acadrust-test.ttf").expect("the face");
        assert_ne!(first.lookup_glyph_index('A'), 0);
        // The bytes are parsed where they are: the scene's, the caller's and
        // the cache's own handle on them, and no copy.
        assert_eq!(Arc::strong_count(&bytes), 3);
        // Asked again, and by another scene of the same bytes: the same face.
        let again = cache.face(&scene_of(&["acadrust-test.ttf"], &bytes), "acadrust-test.ttf");
        assert!(Arc::ptr_eq(&first, &again.expect("the face")));
        assert_eq!(cache.len(), 1);
        // A name the scene does not hold, and bytes that are no font.
        assert!(cache.face(&scene, "other.ttf").is_none());
        let junk: Arc<[u8]> = Arc::from(&b"not a font"[..]);
        assert!(cache.face(&scene_of(&["junk.ttf"], &junk), "junk.ttf").is_none());
        // A sweep keeps what was asked for since the one before it.
        cache.sweep();
        assert_eq!(cache.len(), 2);
        drop(cache.face(&scene, "acadrust-test.ttf"));
        cache.sweep();
        assert_eq!(cache.len(), 1);
        cache.sweep();
        assert_eq!(cache.len(), 0);
        assert_eq!(Arc::strong_count(&bytes), 2);
    }

    #[test]
    fn the_face_a_run_names_in_a_collection_is_the_one_parsed() {
        use crate::render::fonts::tests::{collection, Made};
        // The second face has a glyph for 中 and none for `A`; the first the
        // other way round.
        let han = Made {
            only: Some('中'),
            ..Made::family("Gothic UI")
        };
        let pack = collection(&[Made::family("Gothic"), han]);
        let scene = scene_of(&["pack.ttc", "pack.ttc#1"], &pack);
        let mut cache = FaceCache::default();
        let first = cache.face(&scene, "pack.ttc").expect("the first face");
        let second = cache.face(&scene, "pack.ttc#1").expect("the second face");
        assert!(first.lookup_glyph_index('A') != 0 && first.lookup_glyph_index('中') == 0);
        assert!(second.lookup_glyph_index('中') != 0 && second.lookup_glyph_index('A') == 0);
        assert_eq!(cache.len(), 2);
        assert!(cache.face(&scene, "pack.ttc#2").is_none());
    }

    /// Distinct cells the quads of `built` point at.
    fn cells(built: &BuiltAtlas) -> usize {
        let mut cells: Vec<(u32, [u32; 4])> = built
            .quads
            .iter()
            .map(|quad| (quad.page, quad.uv.map(f32::to_bits)))
            .collect();
        cells.sort_unstable();
        cells.dedup();
        cells.len()
    }

    fn quad_height(quad: &AtlasQuad) -> f64 {
        let ys = quad.corners.iter().map(|point| point.y);
        ys.clone().fold(f64::NEG_INFINITY, f64::max) - ys.fold(f64::INFINITY, f64::min)
    }

    #[test]
    fn clamped_raster_size_preserves_ttf_world_height() {
        let run = run("A", 10.0, 0.0);
        let unclamped = quad_height(&atlas(std::slice::from_ref(&run), 1.0, ROOMY).quads[0]);
        let clamped = quad_height(&atlas(std::slice::from_ref(&run), 1000.0, ROOMY).quads[0]);
        assert!(
            (unclamped - clamped).abs() < 1.0,
            "raster clamp changed world glyph height: unclamped={unclamped}, clamped={clamped}"
        );
    }

    #[test]
    fn a_run_is_sized_by_its_capitals() {
        // The test font has no `H`: its capitals, 0.7 em tall, are what the
        // fallback ratio takes them for, and a run 10 high draws them 10 high.
        let font = test_font();
        assert_eq!(font.lookup_glyph_index('H'), 0);
        assert_eq!(crate::render::ttf_metrics::cap_ratio(&font), 0.7);
        let mut centred = run("AB", 10.0, 0.0);
        let built = atlas(std::slice::from_ref(&centred), 10.0, ROOMY);
        let extent = |quad: &AtlasQuad, axis: fn(&Vector3) -> f64| {
            let values = quad.corners.iter().map(axis);
            (
                values.clone().fold(f64::INFINITY, f64::min),
                values.fold(f64::NEG_INFINITY, f64::max),
            )
        };
        let (bottom, top) = extent(&built.quads[0], |point| point.y);
        assert!(bottom.abs() < 0.15 && (top - 10.0).abs() < 0.15, "{bottom}..{top}");
        // The em is 10 / 0.7: the advance of 0.6 em puts `B` 8.57 further on,
        // and both glyphs are 0.5 em wide behind a bearing of 0.05 em.
        let (left, right) = extent(&built.quads[0], |point| point.x);
        assert!((left - 0.714).abs() < 0.15 && (right - 7.857).abs() < 0.15, "{left}..{right}");
        let (next, _) = extent(&built.quads[1], |point| point.x);
        assert!((next - left - 8.571).abs() < 0.15, "{next}");
        // Middle and top justification move by the run's height, the capitals.
        centred.vertical = 2;
        let built = atlas(std::slice::from_ref(&centred), 10.0, ROOMY);
        let (bottom, top) = extent(&built.quads[0], |point| point.y);
        assert!((bottom + 5.0).abs() < 0.15 && (top - 5.0).abs() < 0.15, "{bottom}..{top}");
        centred.vertical = 3;
        let built = atlas(std::slice::from_ref(&centred), 10.0, ROOMY);
        let (bottom, top) = extent(&built.quads[0], |point| point.y);
        assert!((bottom + 10.0).abs() < 0.15 && top.abs() < 0.15, "{bottom}..{top}");
    }

    #[test]
    fn raster_sizes_round_up_to_a_shared_bucket() {
        assert_eq!(raster_bucket(1.0), 4.0);
        assert_eq!(raster_bucket(9.2), 10.0);
        assert_eq!(raster_bucket(17.0), 18.0);
        assert_eq!(raster_bucket(18.0), 18.0);
        assert_eq!(raster_bucket(100.0), 104.0);
        for pixels in [5.0f32, 13.3, 31.9, 77.0, 200.0] {
            let bucket = raster_bucket(pixels);
            assert!(
                bucket >= pixels && bucket <= pixels * 1.126,
                "{pixels} -> {bucket}"
            );
        }
    }

    #[test]
    fn repeated_characters_share_one_cell() {
        // Twelve glyphs of two shapes at one size: two cells.
        let runs = [run("ABAB AB", 10.0, 0.0), run("BBAAAB", 10.0, 50.0)];
        let built = atlas(&runs, 2.0, ROOMY);
        assert_eq!(cells(&built), 2);
        assert_eq!(built.quads.len(), 12);
        assert_eq!(built.runs, vec![0..6, 6..12]);
        assert_eq!(built.pages.len(), 1);
        // The page is as tall as its one shelf.
        assert!(built.pages[0].height < 64, "{}", built.pages[0].height);
        assert_eq!(
            built.pages[0].pixels.len() as u32,
            built.pages[0].width * built.pages[0].height
        );
        // Sizes within one bucket share the cells too, another size does not.
        let near = [
            run("AB", 10.0, 0.0),
            run("AB", 9.9, 30.0),
            run("AB", 20.0, 60.0),
        ];
        assert_eq!(cells(&atlas(&near, 2.0, ROOMY)), 4);
    }

    #[test]
    fn shelves_fill_a_page_then_the_next() {
        let mut packer = ShelfPacker::new(AtlasLimits {
            page_size: 32,
            max_pages: 2,
        });
        // Two 14 x 10 cells on a shelf, two shelves on a page.
        let placed: Vec<_> = (0..8).map(|_| packer.place(14, 10)).collect();
        assert_eq!(
            placed,
            vec![
                Some((0, 1, 1)),
                Some((0, 16, 1)),
                Some((0, 1, 12)),
                Some((0, 16, 12)),
                Some((1, 1, 1)),
                Some((1, 16, 1)),
                Some((1, 1, 12)),
                Some((1, 16, 12)),
            ]
        );
        assert_eq!(packer.place(14, 10), None, "both pages are full");
        assert_eq!(
            packer.place(31, 4),
            None,
            "wider than a page with its margins"
        );
        assert_eq!(packer.heights, vec![23, 23]);
    }

    #[test]
    fn a_full_atlas_shrinks_the_glyphs_instead_of_dropping_them() {
        // Text 200 pixels tall does not fit two 64-texel pages at that size.
        let runs = [run("AB", 10.0, 0.0), run("BA", 5.0, 30.0)];
        let tight = AtlasLimits {
            page_size: 64,
            max_pages: 2,
        };
        let built = atlas(&runs, 20.0, tight);
        assert_eq!(built.quads.len(), 4, "every glyph keeps its quad");
        assert!(built.pages.len() <= 2);
        assert!(built
            .pages
            .iter()
            .all(|page| page.width == 64 && page.height <= 64));
        assert!(
            built
                .pages
                .iter()
                .any(|page| page.pixels.iter().any(|&pixel| pixel > 0)),
            "the glyphs are rasterized"
        );
        // The world size is that of the roomy atlas.
        let roomy = atlas(&runs, 20.0, ROOMY);
        for (small, large) in built.quads.iter().zip(&roomy.quads) {
            assert!(
                (quad_height(small) - quad_height(large)).abs() < 0.5,
                "{} against {}",
                quad_height(small),
                quad_height(large)
            );
        }
    }
}
