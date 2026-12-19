//! wgpu draw path for a compiled [`Scene`](super::Scene).
//!
//! The caller owns the device and the surface. [`Renderer`] uploads the scene
//! once and writes a camera uniform on every frame, so a pan does not rebuild
//! geometry. [`render_rgba`] is the offscreen entry point.
//!
//! # Draw order
//!
//! A scene without shaded or hidden faces is painted in the order of its
//! ranks ([`Stroke::order`](super::Stroke::order)), whatever the kind of the
//! primitives and whatever their elevation. Opaque primitives carry their
//! rank as their depth, so a few draw calls over the whole scene sort
//! themselves in the depth buffer. Primitives that blend (transparent fills
//! and strokes, TrueType glyphs, pictures with transparent pixels) are drawn
//! after them, sorted by rank, against that depth buffer: what ranks higher
//! and is opaque hides them, and they blend over all that ranks lower. A
//! scene with lit or hidden-line faces keeps the depth of its geometry.
//!
//! # Precision
//!
//! Positions are uploaded as 32-bit floats relative to an origin picked from
//! the prepared view, and the camera subtracts the view target, kept in
//! double precision, before it scales: a drawing far from the world origin
//! keeps its detail.

use std::collections::HashSet;
use std::ops::Range;

use wgpu::util::DeviceExt;

use crate::document::CadDocument;
use crate::types::{Handle, Vector3};

#[cfg(target_arch = "wasm32")]
use std::{
    cell::RefCell,
    future::Future,
    pin::Pin,
    rc::Rc,
    task::{Context, Poll, Waker},
};

use super::scene::{Curve, CurvedSurface, DrawPath, EntityRef, Fill, Scene, Stroke};
use super::ttf_atlas::{AtlasLimits, BuiltAtlas};
use super::visual_style::LightingModel;
use super::{CompileOptions, View, DEFAULT_MODEL_LINEWEIGHT_PX_PER_MM};

/// A straight segment: two points, the index of its stroke's appearance and
/// its pattern coordinate.
const LINE_STRIDE: u64 = 32;
/// An analytic curve: four vectors, then as a segment with the curve kind
/// and its length.
const CURVE_STRIDE: u64 = 80;
const FILL_STRIDE: u64 = 28;
const GLYPH_STRIDE: u64 = 28;
const PICTURE_STRIDE: u64 = 28;
const DEPTH_FORMAT: wgpu::TextureFormat = wgpu::TextureFormat::Depth24Plus;
const CAMERA_SIZE: u64 = 208;
/// One analytic surface patch. Sixteen-byte aligned, six vectors.
const SURFACE_STRIDE: u64 = 96;
const SHADER: &str = include_str!("shader.wgsl");

/// Most bytes put in one vertex buffer, when the device allows that many: a
/// scene larger than that is split over several buffers.
const CHUNK_BYTES: u64 = 64 << 20;
/// Bytes of a stroke's appearance: three RGBA float texels.
const ENTRY_BYTES: usize = 48;
/// Widest stroke and pattern table texture.
const TABLE_SIDE: u32 = 4096;
/// Side of a glyph atlas page, and how many there may be.
const ATLAS_PAGE: u32 = 2048;
const ATLAS_PAGES: u32 = 16;
/// Dashes of one linetype period the stroke shader walks. A linetype holds
/// twelve elements at most; a longer pattern is drawn continuous.
const MAX_PATTERN_RUNS: usize = 16;
/// Ranks the depth buffer tells apart. A rank takes two depth steps (its
/// fills, then its strokes and text), four 24-bit depth values apart so that
/// rounding in the rasterizer cannot swap neighbours.
const MAX_RANKS: u32 = (1 << 21) - 1;
const DEPTH_STEP: f32 = 1.0 / (1u32 << 22) as f32;
/// A segment that runs further from the origin than this many times the
/// scene's reach is cut there: a ray or a construction line.
const FAR_FACTOR: f64 = 64.0;

/// Color used for entities in the selection set. Cyan reads clearly on both
/// the dark model background and the light paper background, as AutoCAD does.
pub const HIGHLIGHT_RGB: [u8; 3] = [0, 200, 255];

/// Clear color and swapchain format for an embedded renderer.
///
/// Scene colours are sRGB and come out as the bytes the drawing names on
/// either kind of target: an sRGB `format` receives them linearised, another
/// one as they are. Blending (transparency, antialiased edges) happens in the
/// space of the target, so a half transparent fill is lighter on an sRGB
/// target than on a linear one; TrueType text is corrected for that against
/// `background`.
#[derive(Debug, Clone)]
pub struct RendererConfig {
    pub format: wgpu::TextureFormat,
    /// 4 or more draws with four samples a pixel, anything else with one.
    pub samples: u32,
    /// sRGB, as the drawing's colours. Wipeouts and background masks paint it.
    pub background: [f32; 4],
}

impl Default for RendererConfig {
    fn default() -> Self {
        Self {
            // Colors in the scene are authored in sRGB space. An sRGB target
            // keeps shader lighting linear.
            format: wgpu::TextureFormat::Rgba8UnormSrgb,
            samples: 4,
            // AutoCAD's dark model-space background. ACI 7 contrasts against it.
            background: [33.0 / 255.0, 40.0 / 255.0, 48.0 / 255.0, 1.0],
        }
    }
}

/// Tightly packed RGBA8 image from [`render_rgba`].
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct RgbaImage {
    pub width: u32,
    pub height: u32,
    pub pixels: Vec<u8>,
}

#[derive(Debug, thiserror::Error)]
pub enum RenderError {
    #[error("no GPU adapter is available")]
    NoAdapter,
    #[error("{0}")]
    Device(String),
}

/// What the renderer may allocate, from the limits of the device.
#[derive(Debug, Clone, Copy)]
struct DeviceLimits {
    /// Most bytes of one vertex buffer.
    buffer: u64,
    /// Most bytes of one storage buffer binding.
    storage: u64,
    /// Side of the largest texture.
    texture: u32,
    /// Side of a stroke table.
    table_side: u32,
}

impl DeviceLimits {
    fn of(device: &wgpu::Device) -> Self {
        let limits = device.limits();
        let buffer = limits.max_buffer_size.min(CHUNK_BYTES);
        Self {
            buffer,
            storage: limits.max_storage_buffer_binding_size.min(buffer),
            texture: limits.max_texture_dimension_2d,
            table_side: limits.max_texture_dimension_2d.min(TABLE_SIDE),
        }
    }
}

/// One vertex or instance buffer of a scene split over several.
struct Chunk {
    buffer: wgpu::Buffer,
    /// Vertices or instances in the buffer.
    count: u32,
    /// For strokes, the table their appearance is in.
    table: usize,
}

struct SurfaceChunk {
    bind: wgpu::BindGroup,
}

struct PreparedPicture {
    bind: wgpu::BindGroup,
    vertices: wgpu::Buffer,
    count: u32,
}

/// One draw call of a frame. `blend` selects the pipeline that blends over
/// what is already drawn.
#[derive(Debug, Clone, PartialEq)]
enum Draw {
    Picture { index: usize, blend: bool },
    Fills { chunk: usize, range: Range<u32>, blend: bool },
    Surfaces { chunk: usize, range: Range<u32>, blend: bool },
    Lines { chunk: usize, range: Range<u32>, blend: bool },
    Curves { chunk: usize, range: Range<u32>, blend: bool },
    Glyphs { chunk: usize, range: Range<u32>, page: usize },
}

/// The kinds of primitives, in the order a rank paints its own.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
enum Kind {
    Picture,
    Fill,
    Surface,
    Stroke,
    Glyph,
}

struct Pipelines {
    /// Each pair is the opaque pipeline, then the blending one.
    fill: [wgpu::RenderPipeline; 2],
    line: [wgpu::RenderPipeline; 2],
    curve: [wgpu::RenderPipeline; 2],
    picture: [wgpu::RenderPipeline; 2],
    /// `None` when the device (for example a WebGL2 fallback) cannot sample a
    /// storage buffer from a fragment shader. Fills then keep their mesh.
    surface: Option<[wgpu::RenderPipeline; 2]>,
    glyph: wgpu::RenderPipeline,
}

/// Draws a [`Scene`]: strokes, fills, analytic surfaces, TrueType glyphs and
/// pictures.
///
/// [`Renderer::prepare`] uploads a scene, [`Renderer::render`] draws it with
/// any camera. A scene of any size is accepted: its geometry is split over
/// as many buffers as the device's limits ask for. See the
/// [module documentation](self) for the draw order and the precision.
pub struct Renderer {
    pipelines: Pipelines,
    camera_bind: wgpu::BindGroup,
    camera_buf: wgpu::Buffer,
    texture_layout: wgpu::BindGroupLayout,
    table_layout: wgpu::BindGroupLayout,
    surface_layout: Option<wgpu::BindGroupLayout>,
    sampler: wgpu::Sampler,
    fills: Vec<Chunk>,
    lines: Vec<Chunk>,
    curves: Vec<Chunk>,
    glyphs: Vec<Chunk>,
    surfaces: Vec<SurfaceChunk>,
    /// Stroke appearance tables, each with the linetype patterns.
    tables: Vec<wgpu::BindGroup>,
    /// Glyph atlas pages.
    pages: Vec<wgpu::BindGroup>,
    pictures: Vec<PreparedPicture>,
    /// The frame, in drawing sequence.
    draws: Vec<Draw>,
    /// The TrueType faces parsed for the scenes prepared so far.
    faces: super::ttf_atlas::FaceCache,
    msaa: Option<wgpu::Texture>,
    msaa_view: Option<wgpu::TextureView>,
    format: wgpu::TextureFormat,
    samples: u32,
    /// Coverage below which an opaque stroke fragment is dropped.
    cut: f32,
    background: wgpu::Color,
    background_rgba: [f32; 4],
    width: u32,
    height: u32,
    px_per_mm: f32,
    /// World point the uploaded positions are relative to.
    origin: Vector3,
    z_scale: f64,
    z_bias: f64,
    depth_bounds: Option<(Vector3, Vector3)>,
    depth: wgpu::Texture,
    depth_view: wgpu::TextureView,
    /// Outermost entity handles drawn with [`HIGHLIGHT_RGB`].
    selection: HashSet<Handle>,
    limits: DeviceLimits,
}

/// What one pipeline differs in from the others.
struct PipelineSpec<'a> {
    label: &'static str,
    layout: &'a wgpu::PipelineLayout,
    vertex: &'static str,
    fragment: &'static str,
    buffers: &'a [Option<wgpu::VertexBufferLayout<'static>>],
    depth_write: bool,
    depth_compare: wgpu::CompareFunction,
    blend: bool,
    /// The fragment's alpha is its coverage: it becomes a sample mask, and
    /// the alpha of the target is left alone.
    coverage: bool,
    /// Each instance is a strip of four vertices: a stroke's quad.
    strip: bool,
}

fn pipeline(
    device: &wgpu::Device,
    shader: &wgpu::ShaderModule,
    format: wgpu::TextureFormat,
    samples: u32,
    spec: &PipelineSpec<'_>,
) -> wgpu::RenderPipeline {
    device.create_render_pipeline(&wgpu::RenderPipelineDescriptor {
        label: Some(spec.label),
        layout: Some(spec.layout),
        vertex: wgpu::VertexState {
            module: shader,
            entry_point: Some(spec.vertex),
            compilation_options: Default::default(),
            buffers: spec.buffers,
        },
        primitive: wgpu::PrimitiveState {
            topology: if spec.strip {
                wgpu::PrimitiveTopology::TriangleStrip
            } else {
                wgpu::PrimitiveTopology::TriangleList
            },
            cull_mode: None,
            ..Default::default()
        },
        depth_stencil: Some(wgpu::DepthStencilState {
            format: DEPTH_FORMAT,
            depth_write_enabled: Some(spec.depth_write),
            depth_compare: Some(spec.depth_compare),
            stencil: wgpu::StencilState::default(),
            bias: wgpu::DepthBiasState::default(),
        }),
        multisample: wgpu::MultisampleState {
            count: samples,
            alpha_to_coverage_enabled: spec.coverage,
            ..Default::default()
        },
        fragment: Some(wgpu::FragmentState {
            module: shader,
            entry_point: Some(spec.fragment),
            compilation_options: Default::default(),
            targets: &[Some(wgpu::ColorTargetState {
                format,
                blend: spec.blend.then_some(wgpu::BlendState::ALPHA_BLENDING),
                write_mask: if spec.coverage {
                    wgpu::ColorWrites::COLOR
                } else {
                    wgpu::ColorWrites::ALL
                },
            })],
        }),
        multiview_mask: None,
        cache: None,
    })
}

impl Renderer {
    pub fn new(device: &wgpu::Device, _queue: &wgpu::Queue, config: &RendererConfig) -> Self {
        let samples = if config.samples >= 4 { 4 } else { 1 };
        // The edge of an opaque stroke is its coverage of the pixel. With
        // several samples that coverage picks the samples to write, which
        // keeps the depth buffer exact. It needs an opaque background, since
        // the alpha of the target cannot then be written.
        let coverage = samples > 1 && config.background[3] >= 1.0;
        let shader = device.create_shader_module(wgpu::ShaderModuleDescriptor {
            label: Some("acadrust-render"),
            source: wgpu::ShaderSource::Wgsl(SHADER.into()),
        });
        let layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("acadrust-camera"),
            entries: &[wgpu::BindGroupLayoutEntry {
                binding: 0,
                visibility: wgpu::ShaderStages::VERTEX_FRAGMENT,
                ty: wgpu::BindingType::Buffer {
                    ty: wgpu::BufferBindingType::Uniform,
                    has_dynamic_offset: false,
                    min_binding_size: None,
                },
                count: None,
            }],
        });
        let camera_buf = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("acadrust-camera"),
            size: CAMERA_SIZE,
            usage: wgpu::BufferUsages::UNIFORM | wgpu::BufferUsages::COPY_DST,
            mapped_at_creation: false,
        });
        let camera_bind = device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("acadrust-camera"),
            layout: &layout,
            entries: &[wgpu::BindGroupEntry {
                binding: 0,
                resource: camera_buf.as_entire_binding(),
            }],
        });
        let texture_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("acadrust-atlas"),
            entries: &[
                wgpu::BindGroupLayoutEntry {
                    binding: 0,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Texture {
                        sample_type: wgpu::TextureSampleType::Float { filterable: true },
                        view_dimension: wgpu::TextureViewDimension::D2,
                        multisampled: false,
                    },
                    count: None,
                },
                wgpu::BindGroupLayoutEntry {
                    binding: 1,
                    visibility: wgpu::ShaderStages::FRAGMENT,
                    ty: wgpu::BindingType::Sampler(wgpu::SamplerBindingType::Filtering),
                    count: None,
                },
            ],
        });
        // Float tables read texel by texel: the appearance of each stroke in
        // the vertex shader, the linetype patterns in the fragment shader.
        // WebGL2 has no storage buffer for them.
        let table_entry = |binding: u32, visibility: wgpu::ShaderStages| wgpu::BindGroupLayoutEntry {
            binding,
            visibility,
            ty: wgpu::BindingType::Texture {
                sample_type: wgpu::TextureSampleType::Float { filterable: false },
                view_dimension: wgpu::TextureViewDimension::D2,
                multisampled: false,
            },
            count: None,
        };
        let table_layout = device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
            label: Some("acadrust-stroke-tables"),
            entries: &[
                table_entry(2, wgpu::ShaderStages::VERTEX),
                table_entry(3, wgpu::ShaderStages::FRAGMENT),
            ],
        });
        let plain_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("acadrust-fills"),
            bind_group_layouts: &[Some(&layout)],
            immediate_size: 0,
        });
        let textured_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("acadrust-glyphs"),
            bind_group_layouts: &[Some(&layout), Some(&texture_layout)],
            immediate_size: 0,
        });
        let stroke_layout = device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
            label: Some("acadrust-strokes"),
            bind_group_layouts: &[Some(&layout), Some(&table_layout)],
            immediate_size: 0,
        });
        let build = |spec: PipelineSpec<'_>| pipeline(device, &shader, config.format, samples, &spec);
        // Opaque primitives write their depth and replace what is nearer the
        // back. Blending ones are drawn in sequence afterwards: a strict test
        // against the depth they write keeps one entity from blending twice
        // where its own primitives overlap (the round ends of two segments).
        let pair = |label: &'static str,
                    layout: &wgpu::PipelineLayout,
                    vertex: &'static str,
                    fragment: [&'static str; 2],
                    buffers: &[Option<wgpu::VertexBufferLayout<'static>>],
                    coverage: bool,
                    blend_depth: (bool, wgpu::CompareFunction)| {
            [
                build(PipelineSpec {
                    label,
                    layout,
                    vertex,
                    fragment: fragment[0],
                    buffers,
                    depth_write: true,
                    depth_compare: wgpu::CompareFunction::LessEqual,
                    blend: false,
                    coverage,
                    strip: buffers.iter().flatten().any(|layout| layout.step_mode == wgpu::VertexStepMode::Instance),
                }),
                build(PipelineSpec {
                    label,
                    layout,
                    vertex,
                    fragment: fragment[1],
                    buffers,
                    depth_write: blend_depth.0,
                    depth_compare: blend_depth.1,
                    blend: true,
                    coverage: false,
                    strip: buffers.iter().flatten().any(|layout| layout.step_mode == wgpu::VertexStepMode::Instance),
                }),
            ]
        };
        let strict = (true, wgpu::CompareFunction::Less);
        let fill = pair(
            "acadrust-fills",
            &plain_layout,
            "vs_fill",
            ["fs_fill", "fs_fill_blend"],
            &[Some(fill_layout())],
            false,
            strict,
        );
        let line = pair(
            "acadrust-strokes",
            &stroke_layout,
            "vs_line",
            ["fs_line", "fs_line_blend"],
            &[Some(line_layout())],
            coverage,
            strict,
        );
        let curve = pair(
            "acadrust-curves",
            &stroke_layout,
            "vs_curve",
            ["fs_curve", "fs_curve_blend"],
            &[Some(curve_layout())],
            coverage,
            strict,
        );
        // A blending picture leaves the depth alone: in a shaded view the
        // pictures lie under everything, as they always did.
        let picture = pair(
            "acadrust-pictures",
            &textured_layout,
            "vs_picture",
            ["fs_picture", "fs_picture_blend"],
            &[Some(picture_layout())],
            false,
            (false, wgpu::CompareFunction::LessEqual),
        );
        let glyph = build(PipelineSpec {
            label: "acadrust-glyphs",
            layout: &textured_layout,
            vertex: "vs_glyph",
            fragment: "fs_glyph",
            buffers: &[Some(glyph_layout())],
            depth_write: false,
            depth_compare: wgpu::CompareFunction::LessEqual,
            blend: true,
            coverage: false,
            strip: false,
        });
        let storage_ok = device.limits().max_storage_buffers_per_shader_stage > 0;
        let (surface, surface_layout) = if storage_ok {
            let surface_layout =
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("acadrust-surfaces"),
                    entries: &[wgpu::BindGroupLayoutEntry {
                        binding: 0,
                        visibility: wgpu::ShaderStages::FRAGMENT,
                        ty: wgpu::BindingType::Buffer {
                            ty: wgpu::BufferBindingType::Storage { read_only: true },
                            has_dynamic_offset: false,
                            min_binding_size: None,
                        },
                        count: None,
                    }],
                });
            // Group 1 is unused by the surface shader but keeps the storage
            // buffer at a distinct group from the glyph atlas sampled elsewhere.
            let empty_layout =
                device.create_bind_group_layout(&wgpu::BindGroupLayoutDescriptor {
                    label: Some("acadrust-empty"),
                    entries: &[],
                });
            let surface_pipeline_layout =
                device.create_pipeline_layout(&wgpu::PipelineLayoutDescriptor {
                    label: Some("acadrust-surfaces"),
                    bind_group_layouts: &[Some(&layout), Some(&empty_layout), Some(&surface_layout)],
                    immediate_size: 0,
                });
            let surface = pair(
                "acadrust-surfaces",
                &surface_pipeline_layout,
                "vs_surface",
                ["fs_surface", "fs_surface_blend"],
                &[],
                false,
                (true, wgpu::CompareFunction::LessEqual),
            );
            (Some(surface), Some(surface_layout))
        } else {
            (None, None)
        };
        let sampler = device.create_sampler(&wgpu::SamplerDescriptor {
            label: Some("acadrust-atlas"),
            mag_filter: wgpu::FilterMode::Linear,
            min_filter: wgpu::FilterMode::Linear,
            ..Default::default()
        });
        let depth = depth_texture(device, 1, 1, samples);
        let depth_view = depth.create_view(&wgpu::TextureViewDescriptor::default());
        Self {
            pipelines: Pipelines {
                fill,
                line,
                curve,
                picture,
                surface,
                glyph,
            },
            camera_bind,
            camera_buf,
            texture_layout,
            table_layout,
            surface_layout,
            sampler,
            fills: Vec::new(),
            lines: Vec::new(),
            curves: Vec::new(),
            glyphs: Vec::new(),
            surfaces: Vec::new(),
            tables: Vec::new(),
            pages: Vec::new(),
            pictures: Vec::new(),
            draws: Vec::new(),
            faces: super::ttf_atlas::FaceCache::default(),
            msaa: None,
            msaa_view: None,
            format: config.format,
            samples,
            cut: if coverage { 0.1 } else { 0.5 },
            background: to_color(clear_color(config.format, config.background)),
            background_rgba: config.background,
            width: 0,
            height: 0,
            px_per_mm: DEFAULT_MODEL_LINEWEIGHT_PX_PER_MM as f32,
            origin: Vector3::ZERO,
            z_scale: 0.0,
            z_bias: 0.5,
            depth_bounds: None,
            depth,
            depth_view,
            selection: HashSet::new(),
            limits: DeviceLimits::of(device),
        }
    }

    /// Replace the selection set. The new colors take effect on the next
    /// [`Renderer::prepare`], so a caller changing selection re-uploads the
    /// scene once and then keeps panning without further work.
    pub fn set_selection<I>(&mut self, handles: I)
    where
        I: IntoIterator<Item = Handle>,
    {
        self.selection = handles.into_iter().collect();
    }

    /// Handles currently drawn highlighted.
    pub fn selection(&self) -> &HashSet<Handle> {
        &self.selection
    }

    /// Drop every selected entity.
    pub fn clear_selection(&mut self) {
        self.selection.clear();
    }

    /// Lower what a buffer and a stroke table may hold, to split a small
    /// scene the way a huge one is.
    #[cfg(test)]
    pub(super) fn limit_buffers(&mut self, bytes: u64, table_side: u32) {
        self.limits.buffer = bytes;
        self.limits.storage = bytes;
        self.limits.table_side = table_side;
    }

    /// Draw calls of a frame, and the buffers of each kind they read.
    #[cfg(test)]
    pub(super) fn frame_stats(&self) -> (usize, [usize; 4]) {
        (
            self.draws.len(),
            [
                self.fills.len(),
                self.lines.len(),
                self.curves.len(),
                self.tables.len(),
            ],
        )
    }

    pub fn resize(&mut self, device: &wgpu::Device, width: u32, height: u32) {
        self.width = width.max(1);
        self.height = height.max(1);
        self.depth = depth_texture(device, self.width, self.height, self.samples);
        self.depth_view = self
            .depth
            .create_view(&wgpu::TextureViewDescriptor::default());
        if self.samples == 1 {
            self.msaa = None;
            self.msaa_view = None;
            return;
        }
        let texture = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("acadrust-msaa"),
            size: wgpu::Extent3d {
                width: self.width,
                height: self.height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: self.samples,
            dimension: wgpu::TextureDimension::D2,
            format: self.format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
            view_formats: &[],
        });
        self.msaa_view = Some(texture.create_view(&wgpu::TextureViewDescriptor::default()));
        self.msaa = Some(texture);
    }

    /// Upload `scene`. The camera is not part of the upload: [`Renderer::render`]
    /// draws it with any view afterwards.
    ///
    /// TrueType faces are parsed from the bytes the scene holds
    /// ([`Scene::fonts`]), the face a run names in a collection included: no
    /// font file is opened, so a scene draws the same wherever its fonts came
    /// from and whatever has become of them since. A face is parsed once for
    /// all the prepares of a renderer that are given its bytes; faces the
    /// latest scene does not use are dropped.
    ///
    /// `view` and `viewport_px` are the view the upload is tuned for. TrueType
    /// glyphs are rasterized at the size they have in it, and positions are
    /// stored relative to its target (kept within the extents of the scene),
    /// where they are most exact: 32-bit floats resolve about a ten-millionth
    /// of the distance to that point. Prepare again after zooming far in, or
    /// after moving many times the size of the scene away, to keep text sharp
    /// and geometry exact.
    ///
    /// A scene of any size is uploaded, split over as many buffers as the
    /// device's `max_buffer_size` asks for; a picture larger than
    /// `max_texture_dimension_2d` is scaled down. What can still fail is the
    /// device running out of memory, which wgpu reports through its error
    /// scopes ([`render_rgba`] returns it as a [`RenderError`]).
    pub fn prepare(
        &mut self,
        device: &wgpu::Device,
        queue: &wgpu::Queue,
        scene: &Scene,
        view: &View,
        viewport_px: (u32, u32),
    ) {
        self.px_per_mm = scene.model_lineweight_px_per_mm as f32;
        let (z_scale, z_bias, bounds) = depth_map(scene);
        self.z_scale = z_scale;
        self.z_bias = z_bias;
        self.depth_bounds = bounds;
        let extents = scene.bounds_min_max();
        self.origin = scene_origin(extents, view);
        let atlas = self.build_atlas(scene, view, viewport_px);
        let flat = is_flat(scene);
        let upload = Upload {
            device,
            queue,
            scene,
            selection: &self.selection,
            background: self.background_rgba,
            srgb: self.format.is_srgb(),
            origin: self.origin,
            reach: scene_reach(extents, self.origin, view),
            order: DrawOrder::new(scene, flat),
            limits: self.limits,
            analytic: self.pipelines.surface.is_some(),
            texture_layout: &self.texture_layout,
            table_layout: &self.table_layout,
            surface_layout: self.surface_layout.as_ref(),
            sampler: &self.sampler,
        };
        let uploaded = upload.run(&atlas);
        self.fills = uploaded.fills;
        self.lines = uploaded.lines;
        self.curves = uploaded.curves;
        self.glyphs = uploaded.glyphs;
        self.surfaces = uploaded.surfaces;
        self.tables = uploaded.tables;
        self.pages = uploaded.pages;
        self.pictures = uploaded.pictures;
        self.draws = uploaded.draws;
    }

    fn build_atlas(&mut self, scene: &Scene, view: &View, viewport_px: (u32, u32)) -> BuiltAtlas {
        let limits = AtlasLimits {
            page_size: self.limits.texture.min(ATLAS_PAGE),
            max_pages: ATLAS_PAGES,
        };
        // The bytes of every face are the scene's: no font file is opened,
        // and a face parsed for an earlier view or scene is not parsed again.
        let faces = &mut self.faces;
        let built = super::ttf_atlas::build_atlas(&scene.glyphs, view, viewport_px, limits, |name| {
            faces.face(scene, name)
        });
        faces.sweep();
        built
    }

    /// How many TrueType faces the renderer holds parsed.
    #[cfg(test)]
    pub(crate) fn parsed_fonts(&self) -> usize {
        self.faces.len()
    }

    pub fn render(
        &mut self,
        encoder: &mut wgpu::CommandEncoder,
        color: &wgpu::TextureView,
        view: &View,
        viewport_px: (u32, u32),
        queue: &wgpu::Queue,
    ) {
        let width = viewport_px.0.max(1);
        let height = viewport_px.1.max(1);
        queue.write_buffer(
            &self.camera_buf,
            0,
            &camera_bytes(&CameraState {
                view,
                width,
                height,
                px_per_mm: self.px_per_mm,
                z_scale: self.z_scale,
                z_bias: self.z_bias,
                bounds: self.depth_bounds,
                origin: self.origin,
                srgb: self.format.is_srgb(),
                cut: self.cut,
                background: self.background_rgba,
            }),
        );
        let (attachment, resolve) = if let Some(msaa) = self.msaa_view.as_ref() {
            (msaa, Some(color))
        } else {
            (color, None)
        };
        let mut pass = encoder.begin_render_pass(&wgpu::RenderPassDescriptor {
            label: Some("acadrust"),
            color_attachments: &[Some(wgpu::RenderPassColorAttachment {
                view: attachment,
                depth_slice: None,
                resolve_target: resolve,
                ops: wgpu::Operations {
                    load: wgpu::LoadOp::Clear(self.background),
                    store: wgpu::StoreOp::Store,
                },
            })],
            depth_stencil_attachment: Some(wgpu::RenderPassDepthStencilAttachment {
                view: &self.depth_view,
                depth_ops: Some(wgpu::Operations {
                    load: wgpu::LoadOp::Clear(1.0),
                    store: wgpu::StoreOp::Store,
                }),
                stencil_ops: None,
            }),
            timestamp_writes: None,
            occlusion_query_set: None,
            multiview_mask: None,
        });
        pass.set_bind_group(0, &self.camera_bind, &[]);
        for draw in &self.draws {
            match draw {
                Draw::Picture { index, blend } => {
                    let picture = &self.pictures[*index];
                    pass.set_pipeline(&self.pipelines.picture[usize::from(*blend)]);
                    pass.set_bind_group(1, &picture.bind, &[]);
                    pass.set_vertex_buffer(0, picture.vertices.slice(..));
                    pass.draw(0..picture.count, 0..1);
                }
                Draw::Fills {
                    chunk,
                    range,
                    blend,
                } => {
                    pass.set_pipeline(&self.pipelines.fill[usize::from(*blend)]);
                    pass.set_vertex_buffer(0, self.fills[*chunk].buffer.slice(..));
                    pass.draw(range.clone(), 0..1);
                }
                Draw::Surfaces {
                    chunk,
                    range,
                    blend,
                } => {
                    if let Some(pipelines) = &self.pipelines.surface {
                        pass.set_pipeline(&pipelines[usize::from(*blend)]);
                        pass.set_bind_group(2, &self.surfaces[*chunk].bind, &[]);
                        pass.draw(0..3, range.clone());
                    }
                }
                Draw::Lines {
                    chunk,
                    range,
                    blend,
                } => {
                    let chunk = &self.lines[*chunk];
                    pass.set_pipeline(&self.pipelines.line[usize::from(*blend)]);
                    pass.set_bind_group(1, &self.tables[chunk.table], &[]);
                    // Bound from the first instance: WebGL2 has no base instance.
                    pass.set_vertex_buffer(0, chunk.buffer.slice(instance_bytes(range, LINE_STRIDE)));
                    pass.draw(0..4, 0..range.end - range.start);
                }
                Draw::Curves {
                    chunk,
                    range,
                    blend,
                } => {
                    let chunk = &self.curves[*chunk];
                    pass.set_pipeline(&self.pipelines.curve[usize::from(*blend)]);
                    pass.set_bind_group(1, &self.tables[chunk.table], &[]);
                    pass.set_vertex_buffer(0, chunk.buffer.slice(instance_bytes(range, CURVE_STRIDE)));
                    pass.draw(0..4, 0..range.end - range.start);
                }
                Draw::Glyphs { chunk, range, page } => {
                    pass.set_pipeline(&self.pipelines.glyph);
                    pass.set_bind_group(1, &self.pages[*page], &[]);
                    pass.set_vertex_buffer(0, self.glyphs[*chunk].buffer.slice(..));
                    pass.draw(range.clone(), 0..1);
                }
            }
        }
    }
}

fn instance_bytes(range: &Range<u32>, stride: u64) -> Range<u64> {
    u64::from(range.start) * stride..u64::from(range.end) * stride
}

/// Whether the scene is painted in the order of its ranks. It is not when
/// faces hide what lies behind them: a shaded or hidden-line style, or a
/// sheet with such a viewport.
fn is_flat(scene: &Scene) -> bool {
    if scene.visual_style.hidden_removal {
        return false;
    }
    // A viewport of a sheet gives every fill seen through it face normals,
    // also a plain hatch or a wipeout. Faces painted with the background in
    // more than one plane are the hidden-line picture of a solid.
    let mut facing: Option<Vector3> = None;
    for fill in &scene.fills {
        if fill.lighting != LightingModel::None || fill.analytic.is_some() {
            return false;
        }
        if !fill.background {
            continue;
        }
        for normal in &fill.normals {
            if normal.length_squared() < 1e-12 {
                continue;
            }
            match facing {
                None => facing = Some(*normal),
                Some(first) => {
                    let off = first.cross(normal).length_squared();
                    if off > 1e-6 * first.length_squared() * normal.length_squared() {
                        return false;
                    }
                }
            }
        }
    }
    true
}

/// Point the uploaded positions are relative to: the target of the prepared
/// view, kept within the extents of the scene.
fn scene_origin(extents: Option<(Vector3, Vector3)>, view: &View) -> Vector3 {
    let target = view.target;
    let finite = |point: Vector3| point.x.is_finite() && point.y.is_finite() && point.z.is_finite();
    match extents {
        Some((min, max)) if finite(min) && finite(max) => {
            if finite(target) {
                Vector3::new(
                    target.x.max(min.x).min(max.x),
                    target.y.max(min.y).min(max.y),
                    target.z.max(min.z).min(max.z),
                )
            } else {
                (min + max) * 0.5
            }
        }
        _ if finite(target) => target,
        _ => Vector3::ZERO,
    }
}

/// Distance from the origin within which a segment is uploaded as it is:
/// twice what the bounded geometry and the prepared view span.
fn scene_reach(extents: Option<(Vector3, Vector3)>, origin: Vector3, view: &View) -> f64 {
    let mut reach = view.height.abs();
    if let Some((min, max)) = extents {
        let low = origin - min;
        let high = max - origin;
        let corner = Vector3::new(
            low.x.abs().max(high.x.abs()),
            low.y.abs().max(high.y.abs()),
            low.z.abs().max(high.z.abs()),
        );
        reach = reach.max(corner.length());
    }
    if reach.is_finite() && reach > 0.0 {
        reach * 2.0
    } else {
        f64::MAX
    }
}

/// Parameters at which a segment from `a` to `b`, both relative to the
/// origin, is cut when it runs past `reach`.
///
/// The ends of a ray or a construction line lie millions of units out, where
/// a 32-bit float is whole units wide: drawn as one segment, the line would
/// miss its own base point. The part within [`FAR_FACTOR`] times `reach` is
/// kept, in pieces that start at the point nearest the origin and grow with
/// the distance, so every piece has an end stored about as exactly as the
/// geometry around it.
fn far_pieces(a: Vector3, b: Vector3, reach: f64) -> Vec<(f64, f64)> {
    let delta = b - a;
    let length_squared = delta.length_squared();
    // The ends are finite: so is everything below.
    if length_squared <= 0.0 || !length_squared.is_finite() {
        return Vec::new();
    }
    let limit = reach * FAR_FACTOR;
    // The foot of the origin on the line, and how far along the line the
    // limit lies from it.
    let foot = -a.dot(&delta) / length_squared;
    let chord = limit * limit - (a + delta * foot).length_squared();
    if chord <= 0.0 {
        return Vec::new();
    }
    let length = length_squared.sqrt();
    let low = (foot - chord.sqrt() / length).max(0.0);
    let high = (foot + chord.sqrt() / length).min(1.0);
    if low >= high {
        return Vec::new();
    }
    let nearest = foot.clamp(low, high);
    let mut cuts = vec![nearest];
    for direction in [-1.0, 1.0] {
        let end = if direction < 0.0 { low } else { high };
        let mut step = reach;
        loop {
            let at = nearest + direction * step / length;
            if (at - end) * direction >= 0.0 {
                break;
            }
            cuts.push(at);
            step *= 4.0;
        }
        cuts.push(end);
    }
    cuts.sort_by(f64::total_cmp);
    cuts.dedup();
    cuts.windows(2).map(|pair| (pair[0], pair[1])).collect()
}

/// Depth of each rank, when the scene is painted in the order of its ranks.
struct DrawOrder {
    flat: bool,
    /// Lowest rank present.
    first: u32,
    /// The ranks present, sorted, when their span is more than the depth
    /// buffer tells apart.
    ranks: Option<Vec<u32>>,
}

impl DrawOrder {
    fn new(scene: &Scene, flat: bool) -> Self {
        let orders = || {
            scene
                .strokes
                .iter()
                .map(|stroke| stroke.order)
                .chain(scene.fills.iter().map(|fill| fill.order))
                .chain(scene.glyphs.iter().map(|glyph| glyph.order))
                .chain(scene.pictures.iter().map(|picture| picture.order))
        };
        let first = orders().min().unwrap_or(0);
        let last = orders().max().unwrap_or(0);
        let ranks = (flat && last - first >= MAX_RANKS).then(|| {
            let mut ranks: Vec<u32> = orders().collect();
            ranks.sort_unstable();
            ranks.dedup();
            ranks
        });
        Self { flat, first, ranks }
    }

    /// Position of `order` among the ranks, below [`MAX_RANKS`]. Neighbours
    /// share one when there are more ranks than that: they are then told
    /// apart by their kind only, as all primitives were before.
    fn slot(&self, order: u32) -> u32 {
        let Some(ranks) = &self.ranks else {
            return order.saturating_sub(self.first).min(MAX_RANKS - 1);
        };
        let index = ranks.partition_point(|rank| *rank < order) as u64;
        let count = ranks.len() as u64;
        if count <= u64::from(MAX_RANKS) {
            index as u32
        } else {
            (index * u64::from(MAX_RANKS) / count) as u32
        }
    }

    /// Depth of a primitive of rank `order`, nearer the higher the rank, or
    /// -1 when the scene keeps the depth of its geometry. `over` is for the
    /// strokes and the text of a rank, which lie over its fills.
    fn depth(&self, order: u32, over: bool) -> f32 {
        if !self.flat {
            return -1.0;
        }
        let step = 2 * self.slot(order) + u32::from(over) + 1;
        1.0 - step as f32 * DEPTH_STEP
    }

    /// Where a blending primitive comes in the sequence of the frame.
    fn key(&self, order: u32) -> u32 {
        if self.flat {
            self.slot(order)
        } else {
            0
        }
    }
}

/// Fills a kind's vertex or instance buffers, starting a new one when the
/// current one is full.
struct ChunkWriter<'a> {
    device: &'a wgpu::Device,
    label: &'static str,
    usage: wgpu::BufferUsages,
    stride: usize,
    /// Most bytes a buffer holds.
    capacity: usize,
    bytes: Vec<u8>,
    chunks: Vec<Chunk>,
    /// [`Chunk::table`] of the buffer being filled.
    table: usize,
}

impl<'a> ChunkWriter<'a> {
    /// `unit` elements are written together and stay in one buffer: the
    /// three corners of a triangle.
    fn new(
        device: &'a wgpu::Device,
        label: &'static str,
        usage: wgpu::BufferUsages,
        stride: u64,
        unit: u64,
        limit: u64,
    ) -> Self {
        let block = stride * unit;
        Self {
            device,
            label,
            usage,
            stride: stride as usize,
            capacity: ((limit / block).max(1) * block) as usize,
            bytes: Vec::new(),
            chunks: Vec::new(),
            table: 0,
        }
    }

    /// The buffer being filled and the elements already in it.
    fn cursor(&self) -> (usize, u32) {
        (self.chunks.len(), (self.bytes.len() / self.stride) as u32)
    }

    /// Start a new buffer unless `elements` more fit the current one.
    fn make_room(&mut self, elements: usize) {
        if self.bytes.len() + elements * self.stride > self.capacity {
            self.flush();
        }
    }

    fn flush(&mut self) {
        if self.bytes.is_empty() {
            return;
        }
        let buffer = self
            .device
            .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                label: Some(self.label),
                contents: &self.bytes,
                usage: self.usage,
            });
        self.chunks.push(Chunk {
            buffer,
            count: (self.bytes.len() / self.stride) as u32,
            table: self.table,
        });
        self.bytes.clear();
    }

    /// Elements written between two cursors, by buffer.
    fn spans(&self, from: (usize, u32), to: (usize, u32)) -> Vec<(usize, Range<u32>)> {
        (from.0..=to.0)
            .filter_map(|chunk| {
                let start = if chunk == from.0 { from.1 } else { 0 };
                let end = if chunk == to.0 {
                    to.1
                } else {
                    self.chunks.get(chunk)?.count
                };
                (start < end).then_some((chunk, start..end))
            })
            .collect()
    }

    fn finish(mut self) -> Vec<Chunk> {
        self.flush();
        self.chunks
    }
}

fn push_f32(bytes: &mut Vec<u8>, value: f32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn push_u32(bytes: &mut Vec<u8>, value: u32) {
    bytes.extend_from_slice(&value.to_le_bytes());
}

fn push_point(bytes: &mut Vec<u8>, point: Vector3) {
    push_f32(bytes, point.x as f32);
    push_f32(bytes, point.y as f32);
    push_f32(bytes, point.z as f32);
}

fn push_vec3(bytes: &mut Vec<u8>, point: Vector3, w: f32) {
    push_point(bytes, point);
    push_f32(bytes, w);
}

fn is_finite(point: Vector3) -> bool {
    point.x.is_finite() && point.y.is_finite() && point.z.is_finite()
}

/// A linetype pattern in the pattern table.
#[derive(Debug, Clone, Copy)]
struct TablePattern {
    /// First texel of its dashes.
    first: u32,
    count: u32,
    period: f64,
}

/// Dashes of a pattern as `(start, end)` from the start of the period, and
/// the period. A dot is a dash of no length. `None` is a pattern the shader
/// does not draw: such a stroke is continuous.
fn pattern_dashes(elements: &[f64]) -> Option<(Vec<(f32, f32)>, f64)> {
    let mut dashes = Vec::new();
    let mut cursor = 0.0f64;
    for element in elements {
        let span = element.abs();
        if *element >= 0.0 {
            dashes.push((cursor as f32, (cursor + span) as f32));
        }
        cursor += span;
    }
    let drawn = cursor.is_finite()
        && cursor > 1e-12
        && !dashes.is_empty()
        && dashes.len() <= MAX_PATTERN_RUNS;
    drawn.then_some((dashes, cursor))
}

/// The pattern of a stroke as its segments need it.
#[derive(Clone, Copy)]
struct Fit {
    period: f64,
    stretch: f64,
    phase: f64,
}

impl Fit {
    /// Pattern coordinate at the arc length `travelled` from the stroke start.
    fn at(fit: Option<Fit>, travelled: f64) -> f32 {
        match fit {
            Some(fit) => ((fit.phase + travelled) / fit.stretch).rem_euclid(fit.period) as f32,
            None => 0.0,
        }
    }
}

/// Stroke geometry and the tables of stroke appearances it refers to.
struct StrokeSink<'a> {
    lines: ChunkWriter<'a>,
    curves: ChunkWriter<'a>,
    /// Bytes of the tables that are full, then of the one being filled.
    tables: Vec<Vec<u8>>,
    /// Entries a table holds.
    capacity: usize,
    last: Option<[f32; 12]>,
}

impl StrokeSink<'_> {
    /// Index of `entry` in the table being filled. Strokes that follow each
    /// other with the same appearance share one entry.
    fn entry(&mut self, entry: [f32; 12]) -> u32 {
        let filled = self.tables.last().map_or(0, |table| table.len() / ENTRY_BYTES);
        if self.last == Some(entry) && filled > 0 {
            return filled as u32 - 1;
        }
        if filled >= self.capacity || self.tables.is_empty() {
            // The buffers so far keep the table they were written against.
            self.lines.flush();
            self.curves.flush();
            self.tables.push(Vec::new());
            self.lines.table = self.tables.len() - 1;
            self.curves.table = self.tables.len() - 1;
        }
        let table = self.tables.last_mut().expect("a table was just added");
        for value in entry {
            push_f32(table, value);
        }
        self.last = Some(entry);
        (table.len() / ENTRY_BYTES) as u32 - 1
    }

    fn line(&mut self, start: Vector3, end: Vector3, entry: u32, phase: f32) {
        self.lines.make_room(1);
        let bytes = &mut self.lines.bytes;
        push_point(bytes, start);
        push_point(bytes, end);
        push_u32(bytes, entry);
        push_f32(bytes, phase);
    }

    /// `pattern` is the pattern coordinate at the start of the curve and the
    /// length of the curve in pattern units.
    fn curve(&mut self, vectors: [(Vector3, f32); 4], entry: u32, kind: u32, pattern: (f32, f32)) {
        self.curves.make_room(1);
        let bytes = &mut self.curves.bytes;
        for (vector, w) in vectors {
            push_vec3(bytes, vector, w);
        }
        push_u32(bytes, entry);
        push_u32(bytes, kind);
        push_f32(bytes, pattern.0);
        push_f32(bytes, pattern.1);
    }
}

/// What [`Upload::run`] hands back to the renderer.
struct Uploaded {
    fills: Vec<Chunk>,
    lines: Vec<Chunk>,
    curves: Vec<Chunk>,
    glyphs: Vec<Chunk>,
    surfaces: Vec<SurfaceChunk>,
    tables: Vec<wgpu::BindGroup>,
    pages: Vec<wgpu::BindGroup>,
    pictures: Vec<PreparedPicture>,
    draws: Vec<Draw>,
}

/// A primitive that blends, in the sequence of the frame.
struct Layered {
    key: u32,
    kind: Kind,
    index: usize,
}

/// One upload of a scene.
struct Upload<'a> {
    device: &'a wgpu::Device,
    queue: &'a wgpu::Queue,
    scene: &'a Scene,
    selection: &'a HashSet<Handle>,
    background: [f32; 4],
    /// The target encodes sRGB.
    srgb: bool,
    origin: Vector3,
    reach: f64,
    order: DrawOrder,
    limits: DeviceLimits,
    /// The device draws analytic surfaces.
    analytic: bool,
    texture_layout: &'a wgpu::BindGroupLayout,
    table_layout: &'a wgpu::BindGroupLayout,
    surface_layout: Option<&'a wgpu::BindGroupLayout>,
    sampler: &'a wgpu::Sampler,
}

/// Adds `draw`, as part of the draw before it when it continues that one.
fn push_draw(draws: &mut Vec<(Kind, Draw)>, kind: Kind, draw: Draw) {
    if let Some((_, last)) = draws.last_mut() {
        let joined = match (last, &draw) {
            (
                Draw::Fills {
                    chunk,
                    range,
                    blend,
                },
                Draw::Fills {
                    chunk: next,
                    range: more,
                    blend: same,
                },
            )
            | (
                Draw::Surfaces {
                    chunk,
                    range,
                    blend,
                },
                Draw::Surfaces {
                    chunk: next,
                    range: more,
                    blend: same,
                },
            )
            | (
                Draw::Lines {
                    chunk,
                    range,
                    blend,
                },
                Draw::Lines {
                    chunk: next,
                    range: more,
                    blend: same,
                },
            )
            | (
                Draw::Curves {
                    chunk,
                    range,
                    blend,
                },
                Draw::Curves {
                    chunk: next,
                    range: more,
                    blend: same,
                },
            ) if *chunk == *next && *blend == *same && range.end == more.start => {
                range.end = more.end;
                true
            }
            (
                Draw::Glyphs { chunk, range, page },
                Draw::Glyphs {
                    chunk: next,
                    range: more,
                    page: same,
                },
            ) if *chunk == *next && *page == *same && range.end == more.start => {
                range.end = more.end;
                true
            }
            _ => false,
        };
        if joined {
            return;
        }
    }
    draws.push((kind, draw));
}

impl Upload<'_> {
    fn rgb(&self, source: &EntityRef, aci7: bool, rgb: [u8; 3]) -> [u8; 3] {
        if self.selection.contains(&source.selection_handle()) {
            HIGHLIGHT_RGB
        } else if aci7 {
            contrast(self.background)
        } else {
            rgb
        }
    }

    fn writer(&self, label: &'static str, stride: u64, unit: u64) -> ChunkWriter<'_> {
        ChunkWriter::new(
            self.device,
            label,
            wgpu::BufferUsages::VERTEX,
            stride,
            unit,
            self.limits.buffer,
        )
    }

    fn run(&self, atlas: &BuiltAtlas) -> Uploaded {
        let scene = self.scene;
        let flat = self.order.flat;
        let (patterns, pattern_view) = self.pattern_table();
        let mut fills = self.writer("acadrust-fills", FILL_STRIDE, 3);
        let mut glyphs = self.writer("acadrust-glyphs", GLYPH_STRIDE, 6);
        let mut surfaces = ChunkWriter::new(
            self.device,
            "acadrust-surfaces",
            wgpu::BufferUsages::STORAGE,
            SURFACE_STRIDE,
            1,
            self.limits.storage,
        );
        let mut strokes = StrokeSink {
            lines: self.writer("acadrust-strokes", LINE_STRIDE, 1),
            curves: self.writer("acadrust-curves", CURVE_STRIDE, 1),
            tables: Vec::new(),
            capacity: (self.limits.table_side as usize).pow(2) / 3,
            last: None,
        };
        let mut pictures = Vec::new();
        // The opaque draws of each kind, then the blending ones in sequence.
        let mut opaque: Vec<(Kind, Draw)> = Vec::new();
        let mut layered: Vec<Layered> = Vec::new();

        for (index, picture) in scene.pictures.iter().enumerate() {
            if !picture_is_drawn(picture) {
                continue;
            }
            // In a shaded view the pictures lie under everything.
            let solid = flat
                && picture.opacity >= 0.999
                && picture.rgba.iter().skip(3).step_by(4).all(|alpha| *alpha == 255);
            if solid {
                let depth = self.order.depth(picture.order, false);
                pictures.push(self.picture(picture, depth));
                opaque.push((
                    Kind::Picture,
                    Draw::Picture {
                        index: pictures.len() - 1,
                        blend: false,
                    },
                ));
            } else if picture.opacity > 0.001 {
                layered.push(Layered {
                    key: self.order.key(picture.order),
                    kind: Kind::Picture,
                    index,
                });
            }
        }

        for (index, fill) in scene.fills.iter().enumerate() {
            let opacity = if fill.background { 1.0 } else { fill.style.opacity };
            if opacity <= 0.001 {
                continue;
            }
            let surface = fill.analytic.as_ref().filter(|_| self.analytic);
            if opacity < 0.999 {
                layered.push(Layered {
                    key: self.order.key(fill.order),
                    kind: if surface.is_some() { Kind::Surface } else { Kind::Fill },
                    index,
                });
            } else if let Some(surface) = surface {
                self.surface(&mut surfaces, fill, surface);
            } else {
                self.fill(&mut fills, fill);
            }
        }
        whole(&mut opaque, &fills, Kind::Fill, |chunk, range| Draw::Fills {
            chunk,
            range,
            blend: false,
        });
        whole(&mut opaque, &surfaces, Kind::Surface, |chunk, range| Draw::Surfaces {
            chunk,
            range,
            blend: false,
        });

        for (index, stroke) in scene.strokes.iter().enumerate() {
            if stroke.style.opacity <= 0.001 {
                continue;
            }
            if stroke.style.opacity < 0.999 {
                layered.push(Layered {
                    key: self.order.key(stroke.order),
                    kind: Kind::Stroke,
                    index,
                });
            } else {
                self.stroke(&mut strokes, stroke, &patterns);
            }
        }
        // A table that fills up starts new buffers: the opaque part of the
        // strokes is whatever the buffers hold by now.
        whole(&mut opaque, &strokes.lines, Kind::Stroke, |chunk, range| Draw::Lines {
            chunk,
            range,
            blend: false,
        });
        whole(&mut opaque, &strokes.curves, Kind::Stroke, |chunk, range| Draw::Curves {
            chunk,
            range,
            blend: false,
        });

        for (index, glyph) in scene.glyphs.iter().enumerate() {
            if glyph.opacity > 0.001 && atlas.runs.get(index).is_some_and(|run| !run.is_empty()) {
                layered.push(Layered {
                    key: self.order.key(glyph.order),
                    kind: Kind::Glyph,
                    index,
                });
            }
        }

        // Ranks grow in the order the lists were walked, so the sort moves little.
        layered.sort_by_key(|item| (item.key, item.kind));
        let mut blended: Vec<(Kind, Draw)> = Vec::new();
        for item in &layered {
            match item.kind {
                Kind::Picture => {
                    let picture = &scene.pictures[item.index];
                    let depth = self.order.depth(picture.order, false);
                    pictures.push(self.picture(picture, depth));
                    blended.push((
                        Kind::Picture,
                        Draw::Picture {
                            index: pictures.len() - 1,
                            blend: true,
                        },
                    ));
                }
                Kind::Fill => {
                    let from = fills.cursor();
                    self.fill(&mut fills, &scene.fills[item.index]);
                    for (chunk, range) in fills.spans(from, fills.cursor()) {
                        push_draw(
                            &mut blended,
                            Kind::Fill,
                            Draw::Fills {
                                chunk,
                                range,
                                blend: true,
                            },
                        );
                    }
                }
                Kind::Surface => {
                    let fill = &scene.fills[item.index];
                    let Some(surface) = &fill.analytic else {
                        continue;
                    };
                    let from = surfaces.cursor();
                    self.surface(&mut surfaces, fill, surface);
                    for (chunk, range) in surfaces.spans(from, surfaces.cursor()) {
                        push_draw(
                            &mut blended,
                            Kind::Surface,
                            Draw::Surfaces {
                                chunk,
                                range,
                                blend: true,
                            },
                        );
                    }
                }
                Kind::Stroke => {
                    let stroke = &scene.strokes[item.index];
                    // The entry comes first: a new table starts new buffers.
                    let entry = self.stroke_entry(&mut strokes, stroke, &patterns);
                    let from = (strokes.lines.cursor(), strokes.curves.cursor());
                    self.stroke_geometry(&mut strokes, stroke, entry);
                    for (chunk, range) in strokes.lines.spans(from.0, strokes.lines.cursor()) {
                        push_draw(
                            &mut blended,
                            Kind::Stroke,
                            Draw::Lines {
                                chunk,
                                range,
                                blend: true,
                            },
                        );
                    }
                    for (chunk, range) in strokes.curves.spans(from.1, strokes.curves.cursor()) {
                        push_draw(
                            &mut blended,
                            Kind::Stroke,
                            Draw::Curves {
                                chunk,
                                range,
                                blend: true,
                            },
                        );
                    }
                }
                Kind::Glyph => {
                    let run = &scene.glyphs[item.index];
                    let rgb = self.rgb(&run.source, run.aci7, run.rgb);
                    let color = [rgb[0], rgb[1], rgb[2], alpha_byte(run.opacity)];
                    let depth = self.order.depth(run.order, true);
                    for quad in &atlas.quads[atlas.runs[item.index].clone()] {
                        glyphs.make_room(6);
                        let from = glyphs.cursor();
                        self.glyph(&mut glyphs.bytes, quad, color, depth);
                        push_draw(
                            &mut blended,
                            Kind::Glyph,
                            Draw::Glyphs {
                                chunk: from.0,
                                range: from.1..from.1 + 6,
                                page: quad.page as usize,
                            },
                        );
                    }
                }
            }
        }

        let draws: Vec<Draw> = if flat {
            opaque.into_iter().chain(blended).map(|(_, draw)| draw).collect()
        } else {
            // The passes of a shaded view, each kind's opaque primitives
            // before its blending ones.
            let mut draws = Vec::new();
            for kind in [Kind::Picture, Kind::Fill, Kind::Surface, Kind::Stroke, Kind::Glyph] {
                for (_, draw) in opaque.iter().chain(&blended).filter(|(of, _)| *of == kind) {
                    draws.push(draw.clone());
                }
            }
            draws
        };

        let tables = strokes
            .tables
            .iter()
            .map(|table| {
                let view = self.float_texture("acadrust-stroke-table", table);
                self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("acadrust-stroke-tables"),
                    layout: self.table_layout,
                    entries: &[
                        wgpu::BindGroupEntry {
                            binding: 2,
                            resource: wgpu::BindingResource::TextureView(&view),
                        },
                        wgpu::BindGroupEntry {
                            binding: 3,
                            resource: wgpu::BindingResource::TextureView(&pattern_view),
                        },
                    ],
                })
            })
            .collect();
        let pages = atlas
            .pages
            .iter()
            .map(|page| {
                let view = self.texture(
                    "acadrust-atlas",
                    wgpu::TextureFormat::R8Unorm,
                    (page.width, page.height),
                    &page.pixels,
                );
                self.textured(&view)
            })
            .collect();
        let surfaces = surfaces
            .finish()
            .into_iter()
            .filter_map(|chunk| {
                let bind = self.device.create_bind_group(&wgpu::BindGroupDescriptor {
                    label: Some("acadrust-surfaces"),
                    layout: self.surface_layout?,
                    entries: &[wgpu::BindGroupEntry {
                        binding: 0,
                        resource: chunk.buffer.as_entire_binding(),
                    }],
                });
                Some(SurfaceChunk { bind })
            })
            .collect();
        Uploaded {
            fills: fills.finish(),
            lines: strokes.lines.finish(),
            curves: strokes.curves.finish(),
            glyphs: glyphs.finish(),
            surfaces,
            tables,
            pages,
            pictures,
            draws,
        }
    }

    /// The linetype patterns as a texture, and where each lies in it.
    fn pattern_table(&self) -> (Vec<Option<TablePattern>>, wgpu::TextureView) {
        let mut texels = Vec::new();
        let patterns = self
            .scene
            .patterns
            .iter()
            .map(|elements| {
                let (dashes, period) = pattern_dashes(elements)?;
                let first = (texels.len() / 16) as u32;
                for (start, end) in &dashes {
                    for value in [*start, *end, 0.0, 0.0] {
                        push_f32(&mut texels, value);
                    }
                }
                Some(TablePattern {
                    first,
                    count: dashes.len() as u32,
                    period,
                })
            })
            .collect();
        (patterns, self.float_texture("acadrust-patterns", &texels))
    }

    /// A table of RGBA float texels, as wide as the device allows and as tall
    /// as `texels` needs.
    fn float_texture(&self, label: &'static str, texels: &[u8]) -> wgpu::TextureView {
        let width = self.limits.table_side.max(1);
        let count = (texels.len() / 16) as u32;
        let height = count.div_ceil(width).max(1);
        let mut padded = texels.to_vec();
        padded.resize((width * height) as usize * 16, 0);
        self.texture(
            label,
            wgpu::TextureFormat::Rgba32Float,
            (width, height),
            &padded,
        )
    }

    fn texture(
        &self,
        label: &'static str,
        format: wgpu::TextureFormat,
        size: (u32, u32),
        pixels: &[u8],
    ) -> wgpu::TextureView {
        let extent = wgpu::Extent3d {
            width: size.0,
            height: size.1,
            depth_or_array_layers: 1,
        };
        let texture = self.device.create_texture(&wgpu::TextureDescriptor {
            label: Some(label),
            size: extent,
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::TEXTURE_BINDING | wgpu::TextureUsages::COPY_DST,
            view_formats: &[],
        });
        let texel = format.block_copy_size(None).unwrap_or(4);
        self.queue.write_texture(
            wgpu::TexelCopyTextureInfo {
                texture: &texture,
                mip_level: 0,
                origin: wgpu::Origin3d::ZERO,
                aspect: wgpu::TextureAspect::All,
            },
            pixels,
            wgpu::TexelCopyBufferLayout {
                offset: 0,
                bytes_per_row: Some(size.0 * texel),
                rows_per_image: Some(size.1),
            },
            extent,
        );
        texture.create_view(&wgpu::TextureViewDescriptor::default())
    }

    fn textured(&self, view: &wgpu::TextureView) -> wgpu::BindGroup {
        self.device.create_bind_group(&wgpu::BindGroupDescriptor {
            label: Some("acadrust-atlas"),
            layout: self.texture_layout,
            entries: &[
                wgpu::BindGroupEntry {
                    binding: 0,
                    resource: wgpu::BindingResource::TextureView(view),
                },
                wgpu::BindGroupEntry {
                    binding: 1,
                    resource: wgpu::BindingResource::Sampler(self.sampler),
                },
            ],
        })
    }

    fn picture(&self, picture: &super::scene::Picture, depth: f32) -> PreparedPicture {
        // The texture has the encoding of the target: its bytes come out as
        // they are.
        let format = if self.srgb {
            wgpu::TextureFormat::Rgba8UnormSrgb
        } else {
            wgpu::TextureFormat::Rgba8Unorm
        };
        let bytes = picture.width as usize * picture.height as usize * 4;
        let view = match shrink(&picture.rgba[..bytes], picture.width, picture.height, self.limits.texture) {
            Some((pixels, width, height)) => {
                self.texture("acadrust-picture", format, (width, height), &pixels)
            }
            None => self.texture(
                "acadrust-picture",
                format,
                (picture.width, picture.height),
                &picture.rgba[..bytes],
            ),
        };
        let mut vertices = Vec::with_capacity(picture.triangles.len() * PICTURE_STRIDE as usize);
        for (point, uv) in picture.triangles.iter().zip(&picture.uvs) {
            push_vec3(&mut vertices, *point - self.origin, depth);
            push_f32(&mut vertices, uv[0]);
            push_f32(&mut vertices, uv[1]);
            push_f32(&mut vertices, picture.opacity);
        }
        PreparedPicture {
            bind: self.textured(&view),
            vertices: self
                .device
                .create_buffer_init(&wgpu::util::BufferInitDescriptor {
                    label: Some("acadrust-picture-vertices"),
                    contents: &vertices,
                    usage: wgpu::BufferUsages::VERTEX,
                }),
            count: picture.triangles.len() as u32,
        }
    }

    fn fill(&self, writer: &mut ChunkWriter<'_>, fill: &Fill) {
        let depth = self.order.depth(fill.order, false);
        let selected = self.selection.contains(&fill.source.selection_handle());
        let flat_rgb = if fill.background && !selected {
            [0, 1, 2].map(|channel| (self.background[channel] * 255.0).round() as u8)
        } else {
            self.rgb(&fill.source, fill.style.aci7, fill.style.rgb)
        };
        let alpha = if fill.background {
            255
        } else {
            alpha_byte(fill.style.opacity)
        };
        let lighting = (lighting_code(fill.lighting) * 8191.0) as i16;
        let whole = fill.triangles.len() - fill.triangles.len() % 3;
        for (index, point) in fill.triangles[..whole].iter().enumerate() {
            if index % 3 == 0 {
                // A triangle stays in one buffer.
                writer.make_room(3);
            }
            let rgb = match fill.vertex_rgb.get(index) {
                Some(rgb) if !selected && !fill.background => *rgb,
                _ => flat_rgb,
            };
            let bytes = &mut writer.bytes;
            push_vec3(bytes, *point - self.origin, depth);
            bytes.extend_from_slice(&[rgb[0], rgb[1], rgb[2], alpha]);
            let normal = fill.normals.get(index).copied().unwrap_or(Vector3::ZERO);
            let length = normal.length();
            let scale = if length > 1e-12 { 32767.0 / length } else { 0.0 };
            for axis in [normal.x, normal.y, normal.z] {
                bytes.extend_from_slice(&((axis * scale).round() as i16).to_le_bytes());
            }
            bytes.extend_from_slice(&lighting.to_le_bytes());
        }
    }

    /// The analytic surface of `fill`, drawn by the per-fragment surface pass
    /// instead of its triangle mesh.
    fn surface(&self, writer: &mut ChunkWriter<'_>, fill: &Fill, surface: &CurvedSurface) {
        let rgb = self.rgb(&fill.source, fill.style.aci7, fill.style.rgb);
        let (kind, flip, center, radius, axis, major, east, minor, north) = match surface {
            CurvedSurface::Sphere {
                center,
                radius,
                flip,
            } => (
                0.0,
                *flip,
                *center,
                *radius,
                Vector3::ZERO,
                0.0,
                Vector3::ZERO,
                0.0,
                Vector3::ZERO,
            ),
            CurvedSurface::Torus {
                center,
                axis,
                east,
                north,
                major,
                minor,
                flip,
            } => (
                1.0, *flip, *center, 0.0, *axis, *major, *east, *minor, *north,
            ),
        };
        writer.make_room(1);
        let bytes = &mut writer.bytes;
        push_f32(bytes, kind);
        push_f32(bytes, if flip { 1.0 } else { 0.0 });
        push_f32(bytes, lighting_code(fill.lighting));
        push_f32(bytes, self.order.depth(fill.order, false));
        for channel in rgb {
            push_f32(bytes, f32::from(channel) / 255.0);
        }
        push_f32(bytes, fill.style.opacity);
        push_vec3(bytes, center - self.origin, radius as f32);
        push_vec3(bytes, axis, major as f32);
        push_vec3(bytes, east, minor as f32);
        push_vec3(bytes, north, 0.0);
    }

    fn stroke(&self, sink: &mut StrokeSink<'_>, stroke: &Stroke, patterns: &[Option<TablePattern>]) {
        let entry = self.stroke_entry(sink, stroke, patterns);
        self.stroke_geometry(sink, stroke, entry);
    }

    /// The pattern `stroke` is drawn with, when the shader draws it.
    fn fit(stroke: &Stroke, patterns: &[Option<TablePattern>]) -> Option<(TablePattern, Fit)> {
        let pattern = stroke.pattern.as_deref()?;
        let table = (*patterns.get(pattern.pattern as usize)?)?;
        let usable = pattern.stretch > 0.0 && pattern.stretch.is_finite() && pattern.phase.is_finite();
        usable.then_some((
            table,
            Fit {
                period: table.period,
                stretch: pattern.stretch,
                phase: pattern.phase,
            },
        ))
    }

    /// The table entry of `stroke` with its pattern, when it has one.
    fn stroke_entry(
        &self,
        sink: &mut StrokeSink<'_>,
        stroke: &Stroke,
        patterns: &[Option<TablePattern>],
    ) -> (u32, Option<Fit>) {
        let rgb = self.rgb(&stroke.source, stroke.style.aci7, stroke.style.rgb);
        let (half_width, mode) = if stroke.style.sheet && self.scene.sheet_units_per_mm > 0.0 {
            (
                (stroke.style.lineweight_mm * 0.5 * self.scene.sheet_units_per_mm) as f32,
                2.0,
            )
        } else if stroke.style.cosmetic {
            (0.0, 1.0)
        } else {
            ((stroke.style.lineweight_mm * 0.5) as f32, 0.0)
        };
        let fit = Self::fit(stroke, patterns);
        let pattern = match fit {
            Some((table, fit)) => [
                table.first as f32,
                table.count as f32,
                table.period as f32,
                (1.0 / fit.stretch) as f32,
            ],
            None => [0.0; 4],
        };
        let entry = sink.entry([
            f32::from(rgb[0]) / 255.0,
            f32::from(rgb[1]) / 255.0,
            f32::from(rgb[2]) / 255.0,
            stroke.style.opacity.min(1.0),
            half_width,
            mode,
            self.order.depth(stroke.order, true),
            0.0,
            pattern[0],
            pattern[1],
            pattern[2],
            pattern[3],
        ]);
        (entry, fit.map(|(_, fit)| fit))
    }

    fn stroke_geometry(&self, sink: &mut StrokeSink<'_>, stroke: &Stroke, entry: (u32, Option<Fit>)) {
        let (entry, fit) = entry;
        // Arc length from the start of the stroke, for its pattern.
        let mut travelled = 0.0;
        if stroke.curves.is_empty() {
            for pair in stroke.points.windows(2) {
                travelled += self.segment(sink, stroke, pair[0], pair[1], entry, fit, travelled);
            }
            return;
        }
        for curve in &stroke.curves {
            if let Curve::Line { start, end } = curve {
                travelled += self.segment(sink, stroke, *start, *end, entry, fit, travelled);
                continue;
            }
            // Only a patterned stroke needs the length of its curves.
            let length = fit.map_or(0.0, |_| super::curves::curve_length(curve));
            let pattern = (
                Fit::at(fit, travelled),
                fit.map_or(0.0, |fit| (length / fit.stretch) as f32),
            );
            match curve {
                Curve::Line { .. } => {}
                Curve::Elliptic {
                    center,
                    u,
                    v,
                    start,
                    sweep,
                } => {
                    let center = *center - self.origin;
                    if is_finite(center) {
                        sink.curve(
                            [
                                (center, *start as f32),
                                (*u, *sweep as f32),
                                (*v, 0.0),
                                (Vector3::ZERO, 0.0),
                            ],
                            entry,
                            1,
                            pattern,
                        );
                    }
                }
                Curve::Cubic {
                    p0,
                    p1,
                    p2,
                    p3,
                    weights,
                } => {
                    let points = [*p0, *p1, *p2, *p3].map(|point| point - self.origin);
                    if points.iter().all(|point| is_finite(*point)) {
                        sink.curve(
                            [0, 1, 2, 3].map(|index| (points[index], weights[index] as f32)),
                            entry,
                            2,
                            pattern,
                        );
                    }
                }
            }
            travelled += length;
        }
    }

    /// Upload one straight segment and return its length, which only a
    /// patterned stroke needs.
    #[expect(clippy::too_many_arguments, reason = "the segment, its stroke and where its pattern stands")]
    fn segment(
        &self,
        sink: &mut StrokeSink<'_>,
        stroke: &Stroke,
        start: Vector3,
        end: Vector3,
        entry: u32,
        fit: Option<Fit>,
        travelled: f64,
    ) -> f64 {
        let a = start - self.origin;
        let b = end - self.origin;
        let length_squared = (b - a).length_squared();
        let length = if fit.is_some() { length_squared.sqrt() } else { 0.0 };
        if !is_finite(a) || !is_finite(b) || (!stroke.dot && length_squared <= 1e-18) {
            return length;
        }
        let limit = self.reach * self.reach;
        let far = stroke.path == DrawPath::Infinite
            || a.length_squared() > limit
            || b.length_squared() > limit;
        if !far {
            sink.line(a, b, entry, Fit::at(fit, travelled));
            return length;
        }
        let delta = b - a;
        let whole = length_squared.sqrt();
        for (from, to) in far_pieces(a, b, self.reach) {
            sink.line(
                a + delta * from,
                a + delta * to,
                entry,
                Fit::at(fit, travelled + whole * from),
            );
        }
        length
    }

    fn glyph(&self, bytes: &mut Vec<u8>, quad: &super::ttf_atlas::AtlasQuad, color: [u8; 4], depth: f32) {
        let corners = [0, 1, 2, 0, 2, 3];
        let uvs = [
            (quad.uv[0], quad.uv[1]),
            (quad.uv[2], quad.uv[1]),
            (quad.uv[2], quad.uv[3]),
            (quad.uv[0], quad.uv[3]),
        ];
        for corner in corners {
            push_vec3(bytes, quad.corners[corner] - self.origin, depth);
            push_f32(bytes, uvs[corner].0);
            push_f32(bytes, uvs[corner].1);
            bytes.extend_from_slice(&color);
        }
    }
}

/// Adds a draw for each buffer `writer` has filled or started so far.
fn whole(
    draws: &mut Vec<(Kind, Draw)>,
    writer: &ChunkWriter<'_>,
    kind: Kind,
    draw: impl Fn(usize, Range<u32>) -> Draw,
) {
    for (chunk, range) in writer.spans((0, 0), writer.cursor()) {
        draws.push((kind, draw(chunk, range)));
    }
}

fn picture_is_drawn(picture: &super::scene::Picture) -> bool {
    picture.width > 0
        && picture.height > 0
        && picture.rgba.len() >= picture.width as usize * picture.height as usize * 4
        && picture.triangles.len() >= 3
        && picture.uvs.len() == picture.triangles.len()
}

/// `rgba` averaged down by a whole factor so that neither side is longer
/// than `limit`, or `None` when it already fits.
fn shrink(rgba: &[u8], width: u32, height: u32, limit: u32) -> Option<(Vec<u8>, u32, u32)> {
    let limit = limit.max(1);
    let factor = width.max(height).div_ceil(limit);
    if factor <= 1 {
        return None;
    }
    let (small_width, small_height) = (width.div_ceil(factor), height.div_ceil(factor));
    let mut pixels = Vec::with_capacity((small_width * small_height * 4) as usize);
    for row in 0..small_height {
        for column in 0..small_width {
            let mut sum = [0u32; 4];
            let mut count = 0u32;
            for y in row * factor..((row + 1) * factor).min(height) {
                for x in column * factor..((column + 1) * factor).min(width) {
                    let at = ((y * width + x) * 4) as usize;
                    for channel in 0..4 {
                        sum[channel] += u32::from(rgba[at + channel]);
                    }
                    count += 1;
                }
            }
            pixels.extend(sum.map(|channel| ((channel + count / 2) / count.max(1)) as u8));
        }
    }
    Some((pixels, small_width, small_height))
}

fn alpha_byte(opacity: f32) -> u8 {
    (opacity.clamp(0.0, 1.0) * 255.0).round() as u8
}

fn lighting_code(lighting: LightingModel) -> f32 {
    match lighting {
        LightingModel::None => 0.0,
        LightingModel::Constant => 1.0,
        LightingModel::Phong => 2.0,
        LightingModel::Gooch => 3.0,
    }
}

/// Compile `doc` and read an RGBA8 image back. Returns [`RenderError::NoAdapter`]
/// when the machine has no wgpu adapter, so headless tests can skip.
///
/// `options` may keep linetypes whole
/// ([`LinetypeMode::Pattern`](super::LinetypeMode::Pattern)): the renderer
/// draws their dashes itself.
pub async fn render_rgba(
    doc: &CadDocument,
    view: &View,
    width: u32,
    height: u32,
    options: &CompileOptions,
) -> Result<RgbaImage, RenderError> {
    render_rgba_with(
        doc,
        view,
        width,
        height,
        options,
        &RendererConfig::default(),
    )
    .await
}

/// [`render_rgba`] with an explicit clear color and sample count.
///
/// A scene of any size is drawn. An image the device cannot hold, or a device
/// that runs out of memory, is a [`RenderError::Device`].
pub async fn render_rgba_with(
    doc: &CadDocument,
    view: &View,
    width: u32,
    height: u32,
    options: &CompileOptions,
    config: &RendererConfig,
) -> Result<RgbaImage, RenderError> {
    let width = width.max(1);
    let height = height.max(1);
    let instance = wgpu::Instance::new(wgpu::InstanceDescriptor::new_without_display_handle());
    let adapter = instance
        .request_adapter(&wgpu::RequestAdapterOptions::default())
        .await
        .map_err(|_no_adapter| RenderError::NoAdapter)?;
    let (device, queue) = adapter
        .request_device(&wgpu::DeviceDescriptor::default())
        .await
        .map_err(|error| RenderError::Device(error.to_string()))?;
    let limits = device.limits();
    let padded = padded_bytes_per_row(width);
    if width.max(height) > limits.max_texture_dimension_2d
        || padded * u64::from(height) > limits.max_buffer_size
    {
        return Err(RenderError::Device(format!(
            "a {width} x {height} image is more than the device draws"
        )));
    }
    let format = config.format;
    let scene = super::compile(doc, options);
    // Whatever the device reports while it uploads and draws comes back as an
    // error instead of wgpu's default, which is to panic.
    let (buffer, reports) = {
        let scopes = [
            wgpu::ErrorFilter::Validation,
            wgpu::ErrorFilter::OutOfMemory,
            wgpu::ErrorFilter::Internal,
        ]
        .map(|filter| device.push_error_scope(filter));
        let mut renderer = Renderer::new(
            &device,
            &queue,
            &RendererConfig {
                format,
                samples: config.samples,
                background: config.background,
            },
        );
        renderer.prepare(&device, &queue, &scene, view, (width, height));
        drop(scene);
        renderer.resize(&device, width, height);
        let target = device.create_texture(&wgpu::TextureDescriptor {
            label: Some("acadrust-target"),
            size: wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
            mip_level_count: 1,
            sample_count: 1,
            dimension: wgpu::TextureDimension::D2,
            format,
            usage: wgpu::TextureUsages::RENDER_ATTACHMENT | wgpu::TextureUsages::COPY_SRC,
            view_formats: &[],
        });
        let target_view = target.create_view(&wgpu::TextureViewDescriptor::default());
        let mut encoder = device.create_command_encoder(&wgpu::CommandEncoderDescriptor::default());
        renderer.render(&mut encoder, &target_view, view, (width, height), &queue);
        let buffer = device.create_buffer(&wgpu::BufferDescriptor {
            label: Some("acadrust-readback"),
            size: padded * height as u64,
            usage: wgpu::BufferUsages::COPY_DST | wgpu::BufferUsages::MAP_READ,
            mapped_at_creation: false,
        });
        encoder.copy_texture_to_buffer(
            target.as_image_copy(),
            wgpu::TexelCopyBufferInfo {
                buffer: &buffer,
                layout: wgpu::TexelCopyBufferLayout {
                    offset: 0,
                    bytes_per_row: Some(padded as u32),
                    rows_per_image: Some(height),
                },
            },
            wgpu::Extent3d {
                width,
                height,
                depth_or_array_layers: 1,
            },
        );
        queue.submit(Some(encoder.finish()));
        // Scopes come off in the reverse order.
        let [validation, memory, internal] = scopes;
        let internal = internal.pop();
        let memory = memory.pop();
        let validation = validation.pop();
        (buffer, [validation, memory, internal])
    };
    for report in reports {
        if let Some(error) = report.await {
            return Err(RenderError::Device(error.to_string()));
        }
    }
    let slice = buffer.slice(..);
    #[cfg(not(target_arch = "wasm32"))]
    {
        let (sender, receiver) = std::sync::mpsc::channel();
        slice.map_async(wgpu::MapMode::Read, move |result| {
            _ = sender.send(result);
        });
        device
            .poll(wgpu::PollType::wait_indefinitely())
            .map_err(|error| RenderError::Device(error.to_string()))?;
        receiver
            .recv()
            .map_err(|_closed| RenderError::Device("readback closed".to_string()))?
            .map_err(|error| RenderError::Device(error.to_string()))?;
    }
    #[cfg(target_arch = "wasm32")]
    map_readback_wasm(slice).await?;
    let mapped = slice
        .get_mapped_range()
        .map_err(|error| RenderError::Device(error.to_string()))?;
    let mut pixels = vec![0u8; (width * height * 4) as usize];
    for row in 0..height as usize {
        let src = row * padded as usize;
        let dst = row * width as usize * 4;
        pixels[dst..dst + width as usize * 4]
            .copy_from_slice(&mapped[src..src + width as usize * 4]);
    }
    drop(mapped);
    buffer.unmap();
    Ok(RgbaImage {
        width,
        height,
        pixels,
    })
}

#[cfg(target_arch = "wasm32")]
struct MapState {
    result: Option<Result<(), wgpu::BufferAsyncError>>,
    waker: Option<Waker>,
}

#[cfg(target_arch = "wasm32")]
struct MapFuture {
    state: Rc<RefCell<MapState>>,
}

#[cfg(target_arch = "wasm32")]
impl Future for MapFuture {
    type Output = Result<(), wgpu::BufferAsyncError>;

    fn poll(self: Pin<&mut Self>, cx: &mut Context<'_>) -> Poll<Self::Output> {
        let mut state = self.state.borrow_mut();
        if let Some(result) = state.result.take() {
            Poll::Ready(result)
        } else {
            state.waker = Some(cx.waker().clone());
            Poll::Pending
        }
    }
}

#[cfg(target_arch = "wasm32")]
async fn map_readback_wasm(slice: wgpu::BufferSlice<'_>) -> Result<(), RenderError> {
    let state = Rc::new(RefCell::new(MapState {
        result: None,
        waker: None,
    }));
    let callback_state = Rc::clone(&state);
    slice.map_async(wgpu::MapMode::Read, move |result| {
        let mut state = callback_state.borrow_mut();
        state.result = Some(result);
        if let Some(waker) = state.waker.take() {
            waker.wake();
        }
    });
    MapFuture { state }
        .await
        .map_err(|error| RenderError::Device(error.to_string()))
}

const FILL_ATTRIBUTES: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
    0 => Float32x4,
    1 => Unorm8x4,
    2 => Snorm16x4,
];

const GLYPH_ATTRIBUTES: [wgpu::VertexAttribute; 3] = wgpu::vertex_attr_array![
    0 => Float32x4,
    1 => Float32x2,
    2 => Unorm8x4,
];

const PICTURE_ATTRIBUTES: [wgpu::VertexAttribute; 2] = wgpu::vertex_attr_array![
    0 => Float32x4,
    1 => Float32x3,
];

const LINE_ATTRIBUTES: [wgpu::VertexAttribute; 4] = wgpu::vertex_attr_array![
    0 => Float32x3,
    1 => Float32x3,
    2 => Uint32,
    3 => Float32,
];

const CURVE_ATTRIBUTES: [wgpu::VertexAttribute; 6] = wgpu::vertex_attr_array![
    0 => Float32x4,
    1 => Float32x4,
    2 => Float32x4,
    3 => Float32x4,
    4 => Uint32x2,
    5 => Float32x2,
];

fn fill_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: FILL_STRIDE,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &FILL_ATTRIBUTES,
    }
}

fn glyph_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: GLYPH_STRIDE,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &GLYPH_ATTRIBUTES,
    }
}

fn picture_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: PICTURE_STRIDE,
        step_mode: wgpu::VertexStepMode::Vertex,
        attributes: &PICTURE_ATTRIBUTES,
    }
}

fn line_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: LINE_STRIDE,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &LINE_ATTRIBUTES,
    }
}

fn curve_layout() -> wgpu::VertexBufferLayout<'static> {
    wgpu::VertexBufferLayout {
        array_stride: CURVE_STRIDE,
        step_mode: wgpu::VertexStepMode::Instance,
        attributes: &CURVE_ATTRIBUTES,
    }
}

/// Invert a column-major 4x4 matrix. The surface pass needs the ray through a
/// pixel, which is the inverse of the projection the strokes use.
fn invert4(m: &[f32; 16]) -> [f32; 16] {
    let mut a = [[0f64; 8]; 4];
    for row in 0..4 {
        for column in 0..4 {
            a[row][column] = m[column * 4 + row] as f64;
        }
        a[row][4 + row] = 1.0;
    }
    for column in 0..4 {
        let mut pivot = column;
        for row in column + 1..4 {
            if a[row][column].abs() > a[pivot][column].abs() {
                pivot = row;
            }
        }
        if a[pivot][column].abs() < 1e-12 {
            let mut identity = [0f32; 16];
            identity[0] = 1.0;
            identity[5] = 1.0;
            identity[10] = 1.0;
            identity[15] = 1.0;
            return identity;
        }
        a.swap(column, pivot);
        let divisor = a[column][column];
        for entry in 0..8 {
            a[column][entry] /= divisor;
        }
        for row in 0..4 {
            if row == column {
                continue;
            }
            let factor = a[row][column];
            if factor != 0.0 {
                for entry in 0..8 {
                    a[row][entry] -= factor * a[column][entry];
                }
            }
        }
    }
    let mut out = [0f32; 16];
    for row in 0..4 {
        for column in 0..4 {
            out[column * 4 + row] = a[row][4 + column] as f32;
        }
    }
    out
}

/// What the camera uniform is computed from.
struct CameraState<'a> {
    view: &'a View,
    width: u32,
    height: u32,
    px_per_mm: f32,
    z_scale: f64,
    z_bias: f64,
    bounds: Option<(Vector3, Vector3)>,
    origin: Vector3,
    srgb: bool,
    cut: f32,
    background: [f32; 4],
}

fn camera_bytes(state: &CameraState<'_>) -> [u8; CAMERA_SIZE as usize] {
    let matrix = camera_matrix(
        state.view,
        state.width,
        state.height,
        state.z_scale,
        state.z_bias,
        state.bounds,
    );
    let inverse = invert4(&matrix);
    // The view target relative to the origin of the uploaded positions, as a
    // float and what the float leaves out.
    let eye = state.view.target - state.origin;
    let eye_hi = [eye.x as f32, eye.y as f32, eye.z as f32];
    let eye_lo = [
        (eye.x - f64::from(eye_hi[0])) as f32,
        (eye.y - f64::from(eye_hi[1])) as f32,
        (eye.z - f64::from(eye_hi[2])) as f32,
    ];
    let mut values = [0f32; (CAMERA_SIZE / 4) as usize];
    values[..16].copy_from_slice(&matrix);
    values[16..32].copy_from_slice(&inverse);
    values[32..35].copy_from_slice(&eye_hi);
    values[36..39].copy_from_slice(&eye_lo);
    values[40] = state.width as f32;
    values[41] = state.height as f32;
    values[42] = state.px_per_mm;
    values[43] = if state.srgb { 1.0 } else { 0.0 };
    values[44] = state.cut;
    values[48..52].copy_from_slice(&state.background);
    let mut bytes = [0u8; CAMERA_SIZE as usize];
    for (index, value) in values.iter().enumerate() {
        let offset = index * 4;
        bytes[offset..offset + 4].copy_from_slice(&value.to_le_bytes());
    }
    bytes
}

/// Projection of a point given relative to the view target. The shader
/// subtracts the target first, so the matrix holds no large translation that
/// would cancel against large coordinates.
fn camera_matrix(
    view: &View,
    width: u32,
    height: u32,
    z_scale: f64,
    z_bias: f64,
    bounds: Option<(Vector3, Vector3)>,
) -> [f32; 16] {
    let (right, up, normal) = view.basis();
    let aspect = width as f64 / height.max(1) as f64;
    let world_h = view.height.max(1e-9);
    let world_w = world_h * aspect;
    let sx = 2.0 / world_w;
    let sy = 2.0 / world_h;
    let (depth_scale, depth_bias) =
        depth_coefficients(normal, view.target, z_scale, z_bias, bounds);
    [
        (sx * right.x) as f32,
        (sy * up.x) as f32,
        (depth_scale * normal.x) as f32,
        0.0,
        (sx * right.y) as f32,
        (sy * up.y) as f32,
        (depth_scale * normal.y) as f32,
        0.0,
        (sx * right.z) as f32,
        (sy * up.z) as f32,
        (depth_scale * normal.z) as f32,
        0.0,
        0.0,
        0.0,
        depth_bias as f32,
        1.0,
    ]
}

/// Depth of a point `p` as `scale * normal.dot(p - target) + bias`. The plan
/// view keeps the historical world-Z mapping so an existing top view sorts
/// the same pixels. Any other direction maps closeness along the camera axis
/// into 0 at the near side.
fn depth_coefficients(
    normal: Vector3,
    target: Vector3,
    z_scale: f64,
    z_bias: f64,
    bounds: Option<(Vector3, Vector3)>,
) -> (f64, f64) {
    let plan = normal.z > 1.0 - 1e-5 && normal.x.abs() < 1e-5 && normal.y.abs() < 1e-5;
    if plan {
        return (z_scale, z_scale * target.z + z_bias);
    }
    let Some((min, max)) = bounds else {
        return (-1.0, 0.5);
    };
    let mut min_d = f64::INFINITY;
    let mut max_d = f64::NEG_INFINITY;
    for x in [min.x, max.x] {
        for y in [min.y, max.y] {
            for z in [min.z, max.z] {
                let point = Vector3::new(x, y, z) - target;
                let depth = normal.dot(&point);
                min_d = min_d.min(depth);
                max_d = max_d.max(depth);
            }
        }
    }
    if !min_d.is_finite() || !max_d.is_finite() {
        return (-1.0, 0.5);
    }
    let span = (max_d - min_d).max(1e-4);
    let pad = span * 0.02;
    let min_d = min_d - pad;
    let max_d = max_d + pad;
    let span = (max_d - min_d).max(1e-4);
    (-1.0 / span, max_d / span)
}

fn depth_map(scene: &Scene) -> (f64, f64, Option<(Vector3, Vector3)>) {
    let mut min = Vector3::new(f64::INFINITY, f64::INFINITY, f64::INFINITY);
    let mut max = Vector3::new(f64::NEG_INFINITY, f64::NEG_INFINITY, f64::NEG_INFINITY);
    let mut any = false;
    let mut include = |point: Vector3| {
        if !point.x.is_finite() || !point.y.is_finite() || !point.z.is_finite() {
            return;
        }
        any = true;
        min.x = min.x.min(point.x);
        min.y = min.y.min(point.y);
        min.z = min.z.min(point.z);
        max.x = max.x.max(point.x);
        max.y = max.y.max(point.y);
        max.z = max.z.max(point.z);
    };
    for stroke in &scene.strokes {
        for point in &stroke.points {
            include(*point);
        }
        // Without chord samples the points are only the ends of the curves.
        if !super::curves::needs_curve_bounds(stroke) {
            continue;
        }
        for curve in &stroke.curves {
            let (low, high) = super::curves::curve_bounds(curve);
            include(low);
            include(high);
        }
    }
    for fill in &scene.fills {
        for point in &fill.triangles {
            include(*point);
        }
    }
    for glyph in &scene.glyphs {
        include(glyph.anchor);
    }
    for picture in &scene.pictures {
        for point in &picture.triangles {
            include(*point);
        }
    }
    let bounds = any.then_some((min, max));
    let (mut min_z, mut max_z) = (min.z, max.z);
    if !any || max_z - min_z < 1e-4 {
        let middle = if any { (min_z + max_z) * 0.5 } else { 0.0 };
        min_z = middle - 0.5;
        max_z = middle + 0.5;
    }
    let pad = (max_z - min_z) * 0.02;
    min_z -= pad;
    max_z += pad;
    let span = (max_z - min_z).max(1e-4);
    // Larger world Z is closer to a plan camera, so it gets the smaller depth.
    (-1.0 / span, max_z / span, bounds)
}

fn depth_texture(device: &wgpu::Device, width: u32, height: u32, samples: u32) -> wgpu::Texture {
    device.create_texture(&wgpu::TextureDescriptor {
        label: Some("acadrust-depth"),
        size: wgpu::Extent3d {
            width: width.max(1),
            height: height.max(1),
            depth_or_array_layers: 1,
        },
        mip_level_count: 1,
        sample_count: samples.max(1),
        dimension: wgpu::TextureDimension::D2,
        format: DEPTH_FORMAT,
        usage: wgpu::TextureUsages::RENDER_ATTACHMENT,
        view_formats: &[],
    })
}

fn padded_bytes_per_row(width: u32) -> u64 {
    let unpadded = width as u64 * 4;
    let align = wgpu::COPY_BYTES_PER_ROW_ALIGNMENT as u64;
    unpadded.div_ceil(align) * align
}

fn to_color(rgba: [f32; 4]) -> wgpu::Color {
    wgpu::Color {
        r: rgba[0] as f64,
        g: rgba[1] as f64,
        b: rgba[2] as f64,
        a: rgba[3] as f64,
    }
}

pub(super) fn clear_color(format: wgpu::TextureFormat, rgba: [f32; 4]) -> [f32; 4] {
    if !format.is_srgb() {
        return rgba;
    }
    [
        srgb_to_linear(rgba[0]),
        srgb_to_linear(rgba[1]),
        srgb_to_linear(rgba[2]),
        rgba[3],
    ]
}

fn srgb_to_linear(channel: f32) -> f32 {
    if channel <= 0.04045 {
        channel / 12.92
    } else {
        ((channel + 0.055) / 1.055).powf(2.4)
    }
}

fn contrast(background: [f32; 4]) -> [u8; 3] {
    let luminance = 0.2126 * background[0] + 0.7152 * background[1] + 0.0722 * background[2];
    if luminance > 0.5 {
        [0, 0, 0]
    } else {
        [255, 255, 255]
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Clip coordinates of `point`, given relative to the view target.
    fn clip(matrix: [f32; 16], point: Vector3) -> [f32; 3] {
        let p = [point.x as f32, point.y as f32, point.z as f32, 1.0];
        let mut out = [0.0; 3];
        for row in 0..3 {
            out[row] = matrix[row] * p[0]
                + matrix[4 + row] * p[1]
                + matrix[8 + row] * p[2]
                + matrix[12 + row] * p[3];
        }
        out
    }

    #[test]
    fn plan_matrix_keeps_the_top_view_and_its_depth() {
        let view = View {
            target: Vector3::new(10.0, -4.0, 5.0),
            height: 100.0,
            twist: 0.4,
            ..View::default()
        };
        let z_scale = -0.02;
        let z_bias = 0.6;
        let matrix = camera_matrix(&view, 200, 100, z_scale, z_bias, None);
        let aspect = 2.0;
        let sx = 2.0 / (100.0 * aspect);
        let sy = 2.0 / 100.0;
        let (sin, cos) = 0.4_f64.sin_cos();
        let point = Vector3::new(12.0, 3.0, 8.0);
        let dx = point.x - 10.0;
        let dy = point.y - (-4.0);
        let expected_x = sx * (cos * dx + sin * dy);
        let expected_y = sy * (-sin * dx + cos * dy);
        let got = clip(matrix, point - view.target);
        assert!((got[0] as f64 - expected_x).abs() < 1e-5);
        assert!((got[1] as f64 - expected_y).abs() < 1e-5);
        let expected_z = z_scale * point.z + z_bias;
        assert!((got[2] as f64 - expected_z).abs() < 1e-5);
    }

    #[test]
    fn front_matrix_puts_world_x_right_and_world_z_up() {
        let view = View {
            target: Vector3::ZERO,
            height: 10.0,
            direction: -Vector3::UNIT_Y,
            ..View::default()
        };
        let bounds = Some((Vector3::new(-5.0, -5.0, -5.0), Vector3::new(5.0, 5.0, 5.0)));
        let matrix = camera_matrix(&view, 100, 100, -1.0, 1.0, bounds);
        let right = clip(matrix, Vector3::UNIT_X);
        let up = clip(matrix, Vector3::UNIT_Z);
        let near = clip(matrix, Vector3::new(0.0, -5.0, 0.0));
        let far = clip(matrix, Vector3::new(0.0, 5.0, 0.0));
        assert!(right[0] > 0.0, "world +X should move right, {right:?}");
        assert!(up[1] > 0.0, "world +Z should move up, {up:?}");
        assert!(
            near[2] < far[2],
            "the camera side should be nearer, near {near:?} far {far:?}"
        );
    }

    #[test]
    fn camera_keeps_the_target_in_two_floats() {
        let origin = Vector3::new(5_000_000.0, 5_000_000.0, 0.0);
        let view = View {
            target: Vector3::new(5_000_123.456_789, 4_999_000.000_123, 0.0),
            height: 0.1,
            ..View::default()
        };
        let bytes = camera_bytes(&CameraState {
            view: &view,
            width: 100,
            height: 100,
            px_per_mm: 8.0,
            z_scale: -1.0,
            z_bias: 0.5,
            bounds: None,
            origin,
            srgb: true,
            cut: 0.5,
            background: [0.0; 4],
        });
        let float = |index: usize| {
            let at = index * 4;
            f64::from(f32::from_le_bytes([bytes[at], bytes[at + 1], bytes[at + 2], bytes[at + 3]]))
        };
        // A single float is 1e-5 off here; the pair is a thousand times closer.
        let eye = view.target - origin;
        assert!((float(32) + float(36) - eye.x).abs() < 1e-9, "{}", float(32) + float(36));
        assert!((float(33) + float(37) - eye.y).abs() < 1e-9, "{}", float(33) + float(37));
        // The matrix scales and holds no translation in the picture plane.
        assert_eq!(float(12), 0.0);
        assert_eq!(float(13), 0.0);
        assert_eq!(float(0), 20.0);
    }

    #[test]
    fn the_origin_follows_the_prepared_view_within_the_extents() {
        let extents = Some((Vector3::new(0.0, 0.0, 0.0), Vector3::new(10.0, 20.0, 0.0)));
        let looking_at = |x: f64, y: f64| View {
            target: Vector3::new(x, y, 0.0),
            ..View::default()
        };
        assert_eq!(scene_origin(extents, &looking_at(4.0, 5.0)), Vector3::new(4.0, 5.0, 0.0));
        assert_eq!(scene_origin(extents, &looking_at(-50.0, 500.0)), Vector3::new(0.0, 20.0, 0.0));
        assert_eq!(scene_origin(extents, &looking_at(f64::NAN, 0.0)), Vector3::new(5.0, 10.0, 0.0));
        assert_eq!(scene_origin(None, &looking_at(7.0, 8.0)), Vector3::new(7.0, 8.0, 0.0));
        // Twice the farthest corner from the origin.
        let reach = scene_reach(extents, Vector3::new(4.0, 5.0, 0.0), &looking_at(4.0, 5.0));
        assert!((reach - 2.0 * 6.0_f64.hypot(15.0)).abs() < 1e-9, "{reach}");
    }

    #[test]
    fn a_far_segment_is_cut_from_the_point_nearest_the_origin() {
        // A construction line through (3, 4), a billion units either way.
        let direction = Vector3::new(0.6, 0.8, 0.0);
        let base = Vector3::new(3.0, 4.0, 0.0) + Vector3::new(-0.8, 0.6, 0.0) * 2.0;
        let (a, b) = (base - direction * 1e9, base + direction * 1e9);
        let pieces = far_pieces(a, b, 10.0);
        assert_eq!(pieces.len(), 8, "{pieces:?}");
        let at = |t: f64| a + (b - a) * t;
        // The pieces follow each other and stop where the line leaves the limit.
        for pair in pieces.windows(2) {
            assert_eq!(pair[0].1, pair[1].0);
        }
        let (first, last) = (at(pieces[0].0), at(pieces[7].1));
        assert!((first.length() - 640.0).abs() < 1e-3, "{}", first.length());
        assert!((last.length() - 640.0).abs() < 1e-3, "{}", last.length());
        // The middle cut is the foot of the origin on the line, 2 away, and
        // the pieces next to it reach 10 along the line.
        let foot = at(pieces[3].1);
        assert!((foot.length() - 2.0).abs() < 1e-3, "{foot:?}");
        assert!(((at(pieces[4].1) - foot).length() - 10.0).abs() < 1e-3);
        assert!(((at(pieces[2].1) - foot).length() - 10.0).abs() < 1e-3);
        assert!(((at(pieces[5].1) - foot).length() - 40.0).abs() < 1e-3);
        // A ray starts at its base point.
        let ray = far_pieces(base, b, 10.0);
        assert_eq!(ray.len(), 4, "{ray:?}");
        assert_eq!(ray[0].0, 0.0);
        // A segment wholly beyond the limit is not drawn.
        assert!(far_pieces(direction * 1e6, direction * 2e6, 10.0).is_empty());
    }

    fn order_of(ranks: Vec<u32>) -> DrawOrder {
        let first = ranks.iter().copied().min().unwrap_or(0);
        let last = ranks.iter().copied().max().unwrap_or(0);
        DrawOrder {
            flat: true,
            first,
            ranks: (last - first >= MAX_RANKS).then_some(ranks),
        }
    }

    #[test]
    fn a_higher_rank_is_nearer_and_its_strokes_lie_over_its_fills() {
        let order = order_of(vec![1, 2, 3]);
        let depths = [
            order.depth(1, false),
            order.depth(1, true),
            order.depth(2, false),
            order.depth(2, true),
            order.depth(3, false),
        ];
        assert!(depths.windows(2).all(|pair| pair[0] > pair[1]), "{depths:?}");
        assert!(depths.iter().all(|depth| *depth > 0.0 && *depth < 1.0));
        // Neighbours are four 24-bit depth values apart.
        let step = f64::from(depths[0]) - f64::from(depths[1]);
        assert!((step * f64::from(1u32 << 24) - 4.0).abs() < 1e-6, "{step}");
        // A scene that keeps the depth of its geometry gives no rank depth.
        let shaded = DrawOrder {
            flat: false,
            first: 1,
            ranks: None,
        };
        assert_eq!(shaded.depth(2, true), -1.0);
        assert_eq!(shaded.key(2), 0);
    }

    #[test]
    fn sparse_ranks_are_compacted_to_fit_the_depth_buffer() {
        // Four ranks spread over more values than the depth buffer has steps.
        let order = order_of(vec![5, 1_000_000, 3_000_000_000, 4_000_000_000]);
        assert_eq!(
            [5, 1_000_000, 3_000_000_000, 4_000_000_000].map(|rank| order.slot(rank)),
            [0, 1, 2, 3]
        );
        // More ranks than steps share them in order, down to the last depth.
        let many: Vec<u32> = (0..3 * MAX_RANKS).map(|rank| rank * 2).collect();
        let order = order_of(many);
        assert_eq!(order.slot(0), 0);
        assert_eq!(order.slot(2 * (3 * MAX_RANKS - 1)), MAX_RANKS - 1);
        assert!(order.slot(2_000_000) <= order.slot(2_000_002));
        assert!(order.slot(2_000_000) < order.slot(2_000_010));
        assert!(order.depth(2 * (3 * MAX_RANKS - 1), true) > 0.0);
    }

    #[test]
    fn pattern_dashes_are_runs_from_the_start_of_the_period() {
        // Dash 1, gap 2, dot, gap 2.
        let (dashes, period) = pattern_dashes(&[1.0, -2.0, 0.0, -2.0]).unwrap();
        assert_eq!(dashes, vec![(0.0, 1.0), (3.0, 3.0)]);
        assert_eq!(period, 5.0);
        // Nothing to draw, no length, or more dashes than the shader walks.
        assert!(pattern_dashes(&[]).is_none());
        assert!(pattern_dashes(&[-1.0, -2.0]).is_none());
        assert!(pattern_dashes(&[0.0]).is_none());
        assert!(pattern_dashes(&[1.0, -1.0].repeat(MAX_PATTERN_RUNS + 1)).is_none());
        // The coordinate of a point 7.25 along a stroke stretched by 1.5,
        // clipped 2 into its curve.
        let fit = Fit {
            period: 5.0,
            stretch: 1.5,
            phase: 2.0,
        };
        assert!((Fit::at(Some(fit), 7.25) - 1.1666666).abs() < 1e-6);
        assert_eq!(Fit::at(None, 7.25), 0.0);
    }

    /// The browser viewer falls back to WebGL2, which wgpu serves through
    /// GLSL ES 3.00: every entry point but the analytic surfaces (a storage
    /// buffer, left out on such a device) has to translate to it. The check
    /// needs wgpu's GLES backend, which its default features build on Linux.
    #[cfg(target_os = "linux")]
    #[test]
    fn the_shader_translates_for_webgl2() {
        use wgpu::naga;
        let module = naga::front::wgsl::parse_str(SHADER).expect("the shader parses");
        let info = naga::valid::Validator::new(
            naga::valid::ValidationFlags::all(),
            naga::valid::Capabilities::empty(),
        )
        .validate(&module)
        .expect("the shader validates");
        let options = naga::back::glsl::Options {
            version: naga::back::glsl::Version::Embedded {
                version: 300,
                is_webgl: true,
            },
            ..naga::back::glsl::Options::default()
        };
        let mut translated = 0;
        for entry in &module.entry_points {
            if entry.name.contains("surface") {
                continue;
            }
            let pipeline = naga::back::glsl::PipelineOptions {
                shader_stage: entry.stage,
                entry_point: entry.name.clone(),
                multiview: None,
            };
            let mut source = String::new();
            let mut writer = naga::back::glsl::Writer::new(
                &mut source,
                &module,
                &info,
                &options,
                &pipeline,
                naga::proc::BoundsCheckPolicies::default(),
            )
            .unwrap_or_else(|error| panic!("{}: {error}", entry.name));
            writer
                .write()
                .unwrap_or_else(|error| panic!("{}: {error}", entry.name));
            assert!(source.contains("#version 300 es"), "{}", entry.name);
            translated += 1;
        }
        // Lines, curves, fills and pictures in two fragment forms, glyphs in one.
        assert_eq!(translated, 5 + 9);
    }

    #[test]
    fn a_picture_past_the_texture_limit_is_averaged_down() {
        // 5 x 3, left half black, right half white, limit 2: a factor of 3.
        let mut rgba = Vec::new();
        for _row in 0..3 {
            for column in 0..5 {
                let value = if column < 3 { 0 } else { 255 };
                rgba.extend_from_slice(&[value, value, value, 255]);
            }
        }
        let (pixels, width, height) = shrink(&rgba, 5, 3, 2).unwrap();
        assert_eq!((width, height), (2, 1));
        assert_eq!(pixels, vec![0, 0, 0, 255, 255, 255, 255, 255]);
        assert!(shrink(&rgba, 5, 3, 5).is_none());
    }
}
