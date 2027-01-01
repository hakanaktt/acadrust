// Positions reach the shader relative to the origin the renderer picked when
// it uploaded the scene. `eye_hi + eye_lo` is the view target relative to that
// origin, split in two floats per axis, and `view_proj` maps a position
// relative to the target: subtracting first keeps the pixels exact far from
// the world origin.
struct Camera {
    view_proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    eye_hi: vec4<f32>,
    eye_lo: vec4<f32>,
    viewport: vec2<f32>,
    px_per_mm: f32,
    // 1 when the target encodes sRGB: colours are linearised before they are written.
    srgb: f32,
    // Coverage below which an opaque stroke fragment is dropped. 0.5 without
    // alpha-to-coverage, which then writes whole pixels only.
    cut: f32,
    _pad0: f32,
    _pad1: f32,
    _pad2: f32,
    // The view background, sRGB.
    background: vec4<f32>,
}

@group(0) @binding(0)
var<uniform> camera: Camera;

struct FragOut {
    @location(0) color: vec4<f32>,
    @builtin(frag_depth) depth: f32,
}

const TAU: f32 = 6.28318530718;

fn rel(p: vec3<f32>) -> vec3<f32> {
    return (p - camera.eye_hi.xyz) - camera.eye_lo.xyz;
}

// The projection is orthographic: w is 1.
fn clip_of(p: vec3<f32>) -> vec4<f32> {
    return camera.view_proj * vec4<f32>(rel(p), 1.0);
}

fn ndc_of(p: vec3<f32>) -> vec2<f32> {
    return clip_of(p).xy;
}

fn ndc_dir(v: vec3<f32>) -> vec2<f32> {
    return (camera.view_proj * vec4<f32>(v, 0.0)).xy;
}

// Keep analytic edges just in front of their coplanar fill.  A large
// normalized offset makes edges from shallow internal faces pass the
// depth test through an outer skin (the model depth span can be dozens
// of drawing units).  1e-4 is enough to resolve rasterization ties while
// staying below the thickness of ordinary CAD features.
fn pulled(z: f32) -> f32 {
    return clamp(z - 0.0001, 0.0, 1.0);
}

fn depth_of(p: vec3<f32>) -> f32 {
    return pulled(clip_of(p).z);
}

fn frag_ndc(frag: vec4<f32>) -> vec2<f32> {
    let viewport = max(camera.viewport, vec2<f32>(1.0, 1.0));
    return vec2<f32>(frag.x / viewport.x * 2.0 - 1.0, 1.0 - frag.y / viewport.y * 2.0);
}

fn ndc_px(delta: vec2<f32>) -> f32 {
    return length(delta * camera.viewport * 0.5);
}

fn px_per_world() -> f32 {
    let axis = vec2<f32>(camera.view_proj[0][0], camera.view_proj[0][1]);
    let axis_px = vec2<f32>(axis.x * camera.viewport.x, axis.y * camera.viewport.y) * 0.5;
    return max(length(axis_px), 1e-6);
}

// Scene colours are sRGB. An sRGB target wants them linear and encodes them
// back, so the pixel is the colour the drawing names on either kind of target.
fn linear_of(rgb: vec3<f32>) -> vec3<f32> {
    let low = rgb / 12.92;
    let high = pow((rgb + vec3<f32>(0.055)) / 1.055, vec3<f32>(2.4));
    return select(high, low, rgb <= vec3<f32>(0.04045));
}

fn to_target(rgb: vec3<f32>) -> vec3<f32> {
    if camera.srgb < 0.5 {
        return rgb;
    }
    return linear_of(rgb);
}

// --- Strokes ---------------------------------------------------------------
//
// A stroke's appearance is three texels of `stroke_table`, shared by all its
// segments: colour, then (half width, width mode, depth, unused), then
// (first pattern texel, pattern run count, period, 1 / stretch). A depth below
// zero asks for the depth of the geometry; otherwise it is the draw order.

@group(1) @binding(2)
var stroke_table: texture_2d<f32>;

// One texel per dash of a linetype pattern: its start and end in pattern
// units from the start of the period. A dot is a dash of no length.
@group(1) @binding(3)
var pattern_table: texture_2d<f32>;

struct StrokeEntry {
    color: vec4<f32>,
    params: vec4<f32>,
    pattern: vec4<f32>,
}

fn table_texel(table: texture_2d<f32>, index: u32) -> vec4<f32> {
    let width = textureDimensions(table).x;
    return textureLoad(table, vec2<u32>(index % width, index / width), 0);
}

fn stroke_entry(index: u32) -> StrokeEntry {
    let base = index * 3u;
    return StrokeEntry(
        table_texel(stroke_table, base),
        table_texel(stroke_table, base + 1u),
        table_texel(stroke_table, base + 2u),
    );
}

fn stroke_half_px(params: vec4<f32>) -> f32 {
    if params.y < 0.5 {
        return max(params.x * camera.px_per_mm, 0.5);
    }
    if params.y > 1.5 {
        // params.x is the half-width in drawing units.
        return max(params.x * px_per_world(), 0.5);
    }
    return 0.5;
}

// Where the pattern coordinate `t` of a piece of a stroke lies among the
// dashes of the piece, in pixels along the stroke: x is the signed distance
// to the nearest dash, negative inside one, and y the offset to the nearest
// dot. `window` holds the coordinates at the two ends of the piece (a
// segment, or a curve): what the pattern draws before or after it belongs to
// the pieces next to it, and a dash that would only start on the far end
// is not drawn. `px_per_unit` is pixels per pattern unit.
fn pattern_distance(pattern: vec4<f32>, t: f32, window: vec2<f32>, px_per_unit: f32) -> vec2<f32> {
    let first = u32(pattern.x + 0.5);
    let count = u32(pattern.y + 0.5);
    let period = pattern.z;
    let base = floor(t / period) * period;
    let at = t - base;
    let low = window.x - base;
    let high = window.y - base;
    // A hundredth of a pixel.
    let sliver = 0.01 / px_per_unit;
    var dash = 1e30;
    var dot = 1e30;
    for (var i = 0u; i < count; i++) {
        let run = table_texel(pattern_table, first + i).xy;
        // The run, and its copies in the periods before and after.
        for (var k = -1; k <= 1; k++) {
            let shift = f32(k) * period;
            if run.y <= run.x {
                let mark = run.x + shift;
                // A dot on the joint of two pieces goes with both: the pixel
                // it takes can lie in either, and they paint it alike.
                let mine = mark >= low - sliver && mark <= high + sliver;
                if mine && abs(mark - at) < abs(dot) {
                    dot = mark - at;
                }
            } else {
                let begin = max(run.x + shift, low);
                let end = min(run.y + shift, high);
                if end - begin > sliver {
                    // A pixel centred on the start of a dash is in it, one on
                    // its end is not.
                    let before = (begin - at) * px_per_unit - 0.001;
                    let after = (at - end) * px_per_unit + 0.001;
                    dash = min(dash, max(before, after));
                }
            }
        }
    }
    // Dashes too small to tell apart alias into noise: such a line is drawn
    // continuous, which is also how it reads.
    let period_px = period * px_per_unit;
    return vec2<f32>(mix(-1.0, dash, smoothstep(2.0, 3.0, period_px)), dot * px_per_unit);
}

// Coverage of a pixel by a hairline's dot: the pixel the dot falls in, as a
// point is drawn. The dot lies `along` pixels further on the stroke, whose
// direction on screen is the unit `tangent`, and the pixel `across` pixels
// off the stroke's centre line.
fn dot_coverage(along: f32, across: f32, tangent: vec2<f32>) -> f32 {
    let to_dot = tangent * along - vec2<f32>(-tangent.y, tangent.x) * across;
    // A dot between two pixels takes the one the rasterizer gives a point.
    let reach = max(abs(to_dot.x - 0.001), abs(to_dot.y - 0.001));
    return clamp(1.0 - reach, 0.0, 1.0);
}

// Coverage of a pixel by a patterned stroke, from where it lies among the
// dashes (`pattern_distance`), its distance from the stroke's centre line and
// how far past the end of the piece it is.
fn dashed_coverage(place: vec2<f32>, across: f32, beyond: f32, half_px: f32, tangent: vec2<f32>) -> f32 {
    if half_px > 1.0 {
        // Dashes and dots end round, like the stroke.
        let gap = beyond + min(max(place.x, 0.0), abs(place.y));
        return clamp(half_px + 0.5 - length(vec2<f32>(gap, across)), 0.0, 1.0);
    }
    let inside = clamp(half_px + 0.5 - abs(across), 0.0, 1.0);
    return max(min(inside, clamp(0.5 - place.x, 0.0, 1.0)), dot_coverage(place.y, across, tangent));
}

struct LineOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    // Pixels along the segment from its start, and across it.
    @location(1) local: vec2<f32>,
    // Length and half width in pixels, 1 for round ends, pattern units per pixel.
    @location(2) @interpolate(flat) shape: vec4<f32>,
    @location(3) @interpolate(flat) pattern: vec4<f32>,
    // Pattern coordinates at the start and the end of the segment, and its
    // direction on screen.
    @location(4) @interpolate(flat) run: vec4<f32>,
}

@vertex
fn vs_line(
    @builtin(vertex_index) vertex: u32,
    @location(0) a: vec3<f32>,
    @location(1) b: vec3<f32>,
    @location(2) entry_index: u32,
    @location(3) phase: f32,
) -> LineOut {
    // A strip of two triangles. x is 0 at the start and 1 at the end. y is the side.
    let corner = vec2<f32>(f32(vertex & 1u), f32(vertex >> 1u) * 2.0 - 1.0);
    let entry = stroke_entry(entry_index);
    let half_viewport = max(camera.viewport, vec2<f32>(1.0, 1.0)) * 0.5;
    let start_clip = clip_of(a);
    let end_clip = clip_of(b);
    let start_px = start_clip.xy * half_viewport;
    let delta = end_clip.xy * half_viewport - start_px;
    let len_px = length(delta);
    // A point is uploaded as a zero-length segment: a square around it.
    let point = len_px <= 1e-3;
    var dir = vec2<f32>(1.0, 0.0);
    if !point {
        dir = delta / len_px;
    }
    let normal = vec2<f32>(-dir.y, dir.x);
    let half_px = stroke_half_px(entry.params);
    // Hairlines keep their butt ends. A wider stroke gets round ends, drawn
    // per fragment, which also join it to the next segment.
    let round_ends = half_px > 1.0;
    var side = half_px;
    var reach = 0.0;
    if round_ends {
        side = half_px + 1.0;
        reach = side;
    } else if point {
        reach = half_px;
    }
    let along = mix(-reach, len_px + reach, corner.x);
    let across = corner.y * side;
    let pos = start_px + dir * along + normal * across;
    var depth = entry.params.z;
    if depth < 0.0 {
        depth = mix(pulled(start_clip.z), pulled(end_clip.z), corner.x);
    }
    var units_per_px = 0.0;
    if !point {
        units_per_px = length(b - a) * entry.pattern.w / len_px;
    }
    return LineOut(
        vec4<f32>(pos / half_viewport, depth, 1.0),
        vec4<f32>(to_target(entry.color.rgb), entry.color.a),
        vec2<f32>(along, across),
        vec4<f32>(len_px, half_px, f32(round_ends), units_per_px),
        entry.pattern,
        vec4<f32>(phase, phase + len_px * units_per_px, dir.x, -dir.y),
    );
}

fn line_coverage(in: LineOut) -> f32 {
    let len_px = in.shape.x;
    let half_px = in.shape.y;
    let inside = clamp(in.local.x, 0.0, len_px);
    let beyond = abs(in.local.x - inside);
    if in.pattern.y > 0.5 && in.shape.w > 0.0 {
        let place = pattern_distance(in.pattern, in.run.x + inside * in.shape.w, in.run.xy, 1.0 / in.shape.w);
        // The normal of the stroke points down on screen where it points up
        // in the picture plane.
        return dashed_coverage(place, -in.local.y, beyond, half_px, in.run.zw);
    }
    if in.shape.z > 0.5 {
        return clamp(half_px + 0.5 - length(vec2<f32>(beyond, in.local.y)), 0.0, 1.0);
    }
    return 1.0;
}

// Opaque strokes write depth, so a fragment is either part of the stroke or
// dropped: with multisampling its coverage becomes a sample mask
// (alpha-to-coverage), without it the pixel is in or out.
fn opaque_alpha(coverage: f32) -> f32 {
    if camera.cut >= 0.5 {
        return 1.0;
    }
    return coverage;
}

@fragment
fn fs_line(in: LineOut) -> @location(0) vec4<f32> {
    let coverage = line_coverage(in);
    if coverage < camera.cut {
        discard;
    }
    return vec4<f32>(in.color.rgb, opaque_alpha(coverage));
}

@fragment
fn fs_line_blend(in: LineOut) -> @location(0) vec4<f32> {
    let alpha = in.color.a * line_coverage(in);
    if alpha <= 0.004 {
        discard;
    }
    return vec4<f32>(in.color.rgb, alpha);
}

struct CurveOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) color: vec4<f32>,
    @location(1) @interpolate(flat) a: vec4<f32>,
    @location(2) @interpolate(flat) b: vec4<f32>,
    @location(3) @interpolate(flat) c: vec4<f32>,
    @location(4) @interpolate(flat) d: vec4<f32>,
    // Kind (1 elliptic, 2 cubic), half width in pixels, depth.
    @location(5) @interpolate(flat) shape: vec4<f32>,
    @location(6) @interpolate(flat) pattern: vec4<f32>,
    // Pattern coordinates at the start and the end of the curve.
    @location(7) @interpolate(flat) run: vec2<f32>,
}

fn in_sweep(t: f32, start: f32, sweep: f32) -> bool {
    if abs(sweep) >= TAU - 1e-3 {
        return true;
    }
    let rel = t - start - floor((t - start) / TAU) * TAU;
    if sweep >= 0.0 {
        return rel <= sweep + 1e-3;
    }
    return rel >= TAU + sweep - 1e-3 || rel <= 1e-3;
}

fn elliptic_at(center: vec3<f32>, u: vec3<f32>, v: vec3<f32>, t: f32) -> vec3<f32> {
    return center + u * cos(t) + v * sin(t);
}

fn include_elliptic(t: f32, start: f32, sweep: f32, center: vec3<f32>, u: vec3<f32>, v: vec3<f32>, bound: vec4<f32>) -> vec4<f32> {
    if !in_sweep(t, start, sweep) && !in_sweep(t + TAU, start, sweep) && !in_sweep(t - TAU, start, sweep) {
        return bound;
    }
    let p = elliptic_at(center, u, v, t).xy;
    return vec4<f32>(min(bound.x, p.x), min(bound.y, p.y), max(bound.z, p.x), max(bound.w, p.y));
}

fn elliptic_bounds(center: vec3<f32>, u: vec3<f32>, v: vec3<f32>, start: f32, sweep: f32) -> vec4<f32> {
    var bound = vec4<f32>(1e20, 1e20, -1e20, -1e20);
    bound = include_elliptic(start, start, sweep, center, u, v, bound);
    bound = include_elliptic(start + sweep, start, sweep, center, u, v, bound);
    bound = include_elliptic(atan2(v.x, u.x), start, sweep, center, u, v, bound);
    bound = include_elliptic(atan2(v.x, u.x) + 3.14159265, start, sweep, center, u, v, bound);
    bound = include_elliptic(atan2(v.y, u.y), start, sweep, center, u, v, bound);
    bound = include_elliptic(atan2(v.y, u.y) + 3.14159265, start, sweep, center, u, v, bound);
    return bound;
}

fn bernstein(t: f32) -> vec4<f32> {
    let m = 1.0 - t;
    return vec4<f32>(m * m * m, 3.0 * m * m * t, 3.0 * m * t * t, t * t * t);
}

fn cubic_at(p0: vec4<f32>, p1: vec4<f32>, p2: vec4<f32>, p3: vec4<f32>, t: f32) -> vec3<f32> {
    let b = bernstein(t);
    let w0 = max(abs(p0.w), 1e-4);
    let w1 = max(abs(p1.w), 1e-4);
    let w2 = max(abs(p2.w), 1e-4);
    let w3 = max(abs(p3.w), 1e-4);
    let weight = b.x * w0 + b.y * w1 + b.z * w2 + b.w * w3;
    let point = p0.xyz * (b.x * w0) + p1.xyz * (b.y * w1) + p2.xyz * (b.z * w2) + p3.xyz * (b.w * w3);
    return point / max(abs(weight), 1e-4);
}

fn cubic_bounds(p0: vec4<f32>, p1: vec4<f32>, p2: vec4<f32>, p3: vec4<f32>) -> vec4<f32> {
    let a = cubic_at(p0, p1, p2, p3, 0.0).xy;
    let b = cubic_at(p0, p1, p2, p3, 1.0).xy;
    var bound = vec4<f32>(min(a.x, b.x), min(a.y, b.y), max(a.x, b.x), max(a.y, b.y));
    // The curve stays inside the control hull, so the hull covers the arc.
    let hull = array<vec2<f32>, 4>(p0.xy, p1.xy, p2.xy, p3.xy);
    for (var i = 0; i < 4; i++) {
        bound = vec4<f32>(
            min(bound.x, hull[i].x),
            min(bound.y, hull[i].y),
            max(bound.z, hull[i].x),
            max(bound.w, hull[i].y),
        );
    }
    return bound;
}

fn newton_elliptic(center: vec3<f32>, u: vec3<f32>, v: vec3<f32>, seed: f32, p: vec2<f32>) -> f32 {
    var t = seed;
    for (var i = 0; i < 6; i++) {
        let pos = elliptic_at(center, u, v, t).xy;
        let d1 = -u.xy * sin(t) + v.xy * cos(t);
        let d2 = -u.xy * cos(t) - v.xy * sin(t);
        let diff = pos - p;
        let f = dot(diff, d1);
        let fp = dot(d1, d1) + dot(diff, d2);
        if abs(fp) < 1e-8 {
            break;
        }
        t = t - f / fp;
    }
    return t;
}

fn closest_elliptic(center: vec3<f32>, u: vec3<f32>, v: vec3<f32>, start: f32, sweep: f32, p: vec2<f32>) -> vec4<f32> {
    var best = elliptic_at(center, u, v, start);
    var best_t = start;
    var best_d = distance(best.xy, p);
    let end_t = start + sweep;
    let end = elliptic_at(center, u, v, end_t);
    let end_d = distance(end.xy, p);
    if end_d < best_d {
        best = end;
        best_t = end_t;
        best_d = end_d;
    }
    let det = u.x * v.y - u.y * v.x;
    var seed = start + sweep * 0.5;
    if abs(det) > 1e-6 {
        let q = p - center.xy;
        seed = atan2((u.x * q.y - u.y * q.x) / det, (q.x * v.y - q.y * v.x) / det);
    }
    let seeds = array<f32, 4>(seed, seed + 3.14159265, start, end_t);
    for (var i = 0; i < 4; i++) {
        let t = newton_elliptic(center, u, v, seeds[i], p);
        if in_sweep(t, start, sweep) || in_sweep(t + TAU, start, sweep) || in_sweep(t - TAU, start, sweep) {
            let pos = elliptic_at(center, u, v, t);
            let d = distance(pos.xy, p);
            if d < best_d {
                best = pos;
                best_t = t;
                best_d = d;
            }
        }
    }
    return vec4<f32>(best, best_t);
}

fn closest_cubic(p0: vec4<f32>, p1: vec4<f32>, p2: vec4<f32>, p3: vec4<f32>, p: vec2<f32>) -> vec4<f32> {
    var best_t = 0.0;
    var best_d = distance(cubic_at(p0, p1, p2, p3, 0.0).xy, p);
    for (var i = 1; i <= 8; i++) {
        let t = f32(i) / 8.0;
        let d = distance(cubic_at(p0, p1, p2, p3, t).xy, p);
        if d < best_d {
            best_d = d;
            best_t = t;
        }
    }
    var t = best_t;
    for (var n = 0; n < 5; n++) {
        let dt = 0.002;
        let left_t = clamp(t - dt, 0.0, 1.0);
        let right_t = clamp(t + dt, 0.0, 1.0);
        let left = cubic_at(p0, p1, p2, p3, left_t).xy;
        let right = cubic_at(p0, p1, p2, p3, right_t).xy;
        let mid = cubic_at(p0, p1, p2, p3, t).xy;
        let span = max(right_t - left_t, 1e-4);
        let slope = (right - left) / span;
        let diff = mid - p;
        let f = dot(diff, slope);
        let fp = max(dot(slope, slope), 1e-8);
        t = clamp(t - f / fp, 0.0, 1.0);
    }
    let polished = cubic_at(p0, p1, p2, p3, t);
    if distance(polished.xy, p) < best_d {
        return vec4<f32>(polished, t);
    }
    return vec4<f32>(cubic_at(p0, p1, p2, p3, best_t), best_t);
}

fn project_cubic(p: vec4<f32>) -> vec4<f32> {
    return vec4<f32>(ndc_of(p.xyz), 0.0, p.w);
}

// Arc length of `u cos t + v sin t` from `start` over the signed angle `span`.
fn elliptic_length(u: vec3<f32>, v: vec3<f32>, start: f32, span: f32) -> f32 {
    let uu = dot(u, u);
    let vv = dot(v, v);
    // A circle has a constant speed.
    if abs(uu - vv) <= 1e-5 * (uu + vv) && abs(dot(u, v)) <= 1e-5 * (uu + vv) {
        return sqrt(uu) * abs(span);
    }
    // Simpson's rule.
    let steps = 24;
    let h = span / f32(steps);
    var acc = 0.0;
    for (var i = 0; i <= steps; i++) {
        let t = start + h * f32(i);
        var weight = 2.0;
        if i == 0 || i == steps {
            weight = 1.0;
        } else if i % 2 == 1 {
            weight = 4.0;
        }
        acc += weight * length(-u * sin(t) + v * cos(t));
    }
    return abs(acc * h / 3.0);
}

// Length of the cubic from its start to the parameter `t`, as the chords the
// compiler measures it with.
fn cubic_length(p0: vec4<f32>, p1: vec4<f32>, p2: vec4<f32>, p3: vec4<f32>, t: f32) -> f32 {
    let steps = 16;
    var acc = 0.0;
    var previous = cubic_at(p0, p1, p2, p3, 0.0);
    for (var i = 1; i <= steps; i++) {
        let point = cubic_at(p0, p1, p2, p3, t * f32(i) / f32(steps));
        acc += distance(point, previous);
        previous = point;
    }
    return acc;
}

@vertex
fn vs_curve(
    @builtin(vertex_index) vertex: u32,
    @location(0) a: vec4<f32>,
    @location(1) b: vec4<f32>,
    @location(2) c: vec4<f32>,
    @location(3) d: vec4<f32>,
    @location(4) tag: vec2<u32>,
    // Pattern coordinate at the start of the curve, and its length in
    // pattern units.
    @location(5) phase: vec2<f32>,
) -> CurveOut {
    let entry = stroke_entry(tag.x);
    let kind = f32(tag.y);
    var bound = vec4<f32>(1e20, 1e20, -1e20, -1e20);
    var depth_p = a.xyz;
    if tag.y == 1u {
        // Center with the start angle, u with the sweep, v.
        bound = elliptic_bounds(
            vec3<f32>(ndc_of(a.xyz), 0.0),
            vec3<f32>(ndc_dir(b.xyz), 0.0),
            vec3<f32>(ndc_dir(c.xyz), 0.0),
            a.w,
            b.w,
        );
    } else {
        bound = cubic_bounds(project_cubic(a), project_cubic(b), project_cubic(c), project_cubic(d));
        depth_p = (a.xyz + d.xyz) * 0.5;
    }
    let half_px = stroke_half_px(entry.params);
    let pad = (half_px + 1.5) * vec2<f32>(2.0, 2.0) / max(camera.viewport, vec2<f32>(1.0, 1.0));
    let uv = vec2<f32>(f32(vertex & 1u), f32(vertex >> 1u));
    let ndc = mix(bound.xy - pad, bound.zw + pad, uv);
    var depth = entry.params.z;
    if depth < 0.0 {
        depth = depth_of(depth_p);
    }
    return CurveOut(
        vec4<f32>(ndc, depth, 1.0),
        vec4<f32>(to_target(entry.color.rgb), entry.color.a),
        a,
        b,
        c,
        d,
        vec4<f32>(kind, half_px, entry.params.z, 0.0),
        entry.pattern,
        vec2<f32>(phase.x, phase.x + phase.y),
    );
}

// Coverage of the fragment by the stroke, and its depth.
fn curve_fragment(in: CurveOut) -> vec2<f32> {
    let pixel = frag_ndc(in.clip);
    let half_viewport = camera.viewport * 0.5;
    let patterned = in.pattern.y > 0.5;
    var closest = pixel;
    var depth = in.clip.z;
    // World length from the start of the curve, pixels per world unit there
    // and the direction of the curve on screen.
    var travelled = 0.0;
    var px_per_world_unit = 1.0;
    var tangent = vec2<f32>(1.0, 0.0);
    if in.shape.x < 1.5 {
        let start = in.a.w;
        let sweep = in.b.w;
        let u = ndc_dir(in.b.xyz);
        let v = ndc_dir(in.c.xyz);
        let hit = closest_elliptic(
            vec3<f32>(ndc_of(in.a.xyz), 0.0),
            vec3<f32>(u, 0.0),
            vec3<f32>(v, 0.0),
            start,
            sweep,
            pixel,
        );
        closest = hit.xy;
        if in.shape.z < 0.0 {
            depth = depth_of(elliptic_at(in.a.xyz, in.b.xyz, in.c.xyz, hit.w));
        }
        if patterned {
            // The angle swept from the start, the way the arc runs.
            var span = hit.w - start - floor((hit.w - start) / TAU) * TAU;
            if sweep < 0.0 {
                span = span - TAU;
                if span < sweep - 1e-2 {
                    span = 0.0;
                }
            } else if span > sweep + 1e-2 {
                span = 0.0;
            }
            travelled = elliptic_length(in.b.xyz, in.c.xyz, start, span);
            let speed = length(-in.b.xyz * sin(hit.w) + in.c.xyz * cos(hit.w));
            // The way the arc runs, in pixels with y down.
            let step = (-u * sin(hit.w) + v * cos(hit.w)) * half_viewport * sign(sweep);
            let speed_px = length(step);
            px_per_world_unit = speed_px / max(speed, 1e-20);
            tangent = vec2<f32>(step.x, -step.y) / max(speed_px, 1e-20);
        }
    } else {
        let p0 = project_cubic(in.a);
        let p1 = project_cubic(in.b);
        let p2 = project_cubic(in.c);
        let p3 = project_cubic(in.d);
        let hit = closest_cubic(p0, p1, p2, p3, pixel);
        closest = hit.xy;
        if in.shape.z < 0.0 {
            depth = depth_of(cubic_at(in.a, in.b, in.c, in.d, hit.w));
        }
        if patterned {
            travelled = cubic_length(in.a, in.b, in.c, in.d, hit.w);
            let before = clamp(hit.w - 0.01, 0.0, 1.0);
            let after = clamp(hit.w + 0.01, 0.0, 1.0);
            let world = distance(cubic_at(in.a, in.b, in.c, in.d, after), cubic_at(in.a, in.b, in.c, in.d, before));
            let step = (cubic_at(p0, p1, p2, p3, after).xy - cubic_at(p0, p1, p2, p3, before).xy) * half_viewport;
            let screen = length(step);
            px_per_world_unit = screen / max(world, 1e-20);
            tangent = vec2<f32>(step.x, -step.y) / max(screen, 1e-20);
        }
    }
    let half_px = in.shape.y;
    // From the curve to the pixel, in pixels with y down.
    let offset = (pixel - closest) * half_viewport * vec2<f32>(1.0, -1.0);
    var coverage = clamp(half_px + 0.5 - length(offset), 0.0, 1.0);
    if patterned {
        // Pixels per pattern unit: the pattern is stretched along the curve.
        let px_per_unit = px_per_world_unit / max(in.pattern.w, 1e-20);
        let place = pattern_distance(in.pattern, in.run.x + travelled * in.pattern.w, in.run, px_per_unit);
        let across = dot(offset, vec2<f32>(-tangent.y, tangent.x));
        let beyond = abs(dot(offset, tangent));
        coverage = dashed_coverage(place, across, beyond, half_px, tangent);
    }
    return vec2<f32>(coverage, depth);
}

@fragment
fn fs_curve(in: CurveOut) -> FragOut {
    let result = curve_fragment(in);
    if result.x < camera.cut {
        discard;
    }
    return FragOut(vec4<f32>(in.color.rgb, opaque_alpha(result.x)), result.y);
}

@fragment
fn fs_curve_blend(in: CurveOut) -> FragOut {
    let result = curve_fragment(in);
    let alpha = in.color.a * result.x;
    if alpha <= 0.004 {
        discard;
    }
    return FragOut(vec4<f32>(in.color.rgb, alpha), result.y);
}

// --- Fills -------------------------------------------------------------------

struct FillIn {
    // xyz position. w is the draw-order depth, or negative for the depth of
    // the geometry.
    @location(0) pos: vec4<f32>,
    @location(1) color: vec4<f32>,
    // xyz normal. w is the lighting model, a quarter of it.
    @location(2) normal: vec4<f32>,
}

struct FillOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) @interpolate(flat) lighting: f32,
}

@vertex
fn vs_fill(in: FillIn) -> FillOut {
    var clip = clip_of(in.pos.xyz);
    if in.pos.w >= 0.0 {
        clip.z = in.pos.w;
    }
    return FillOut(clip, in.color, in.normal.xyz, in.normal.w * 4.0);
}

fn lit(color: vec3<f32>, lighting: f32, normal: vec3<f32>) -> vec3<f32> {
    if lighting < 1.5 {
        return color * 0.72;
    }
    let light = normalize(vec3<f32>(0.22, 0.42, 0.88));
    let diffuse = dot(normal, light);
    if lighting > 2.5 {
        // AutoCAD's Conceptual palette is a light olive warm side and a
        // restrained slate-blue cool side. Multiply it by the entity color so
        // layer and object colors (already resolved through the ACI palette)
        // stay visible while the view still reads as Conceptual.
        // These are linear-light values; the sRGB render target encodes them
        // to the familiar pale olive and slate-blue viewport colors.
        let warm = vec3<f32>(0.47, 0.56, 0.265) * color;
        let cool = vec3<f32>(0.03, 0.11, 0.33) * color;
        let conceptual_light = normalize(vec3<f32>(-0.40, 0.70, 0.60));
        let factor = clamp(dot(normal, conceptual_light) * 0.5 + 0.5, 0.0, 1.0);
        let gooch = mix(cool, warm, factor);
        let shade = 0.82 + 0.18 * max(diffuse, 0.0);
        return gooch * shade;
    }
    let shade = 0.28 + 0.72 * max(diffuse, 0.0);
    return color * shade;
}

fn fill_color(in: FillOut, front_facing: bool) -> vec3<f32> {
    // Vertex colours are interpolated as the bytes the drawing gives, then
    // converted for the target.
    let color = to_target(in.color.rgb);
    if in.lighting < 0.5 || length(in.normal) <= 1e-4 {
        return color;
    }
    // Triangle winding is normalized against the ACIS surface normal before
    // upload. Face-forward the normal for the visible side so open shells
    // retain readable cool shading without exposing winding artifacts.
    var normal = normalize(in.normal);
    if !front_facing {
        normal = -normal;
    }
    return lit(color, in.lighting, normal);
}

@fragment
fn fs_fill(in: FillOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    return vec4<f32>(fill_color(in, front_facing), 1.0);
}

@fragment
fn fs_fill_blend(in: FillOut, @builtin(front_facing) front_facing: bool) -> @location(0) vec4<f32> {
    if in.color.a <= 0.001 {
        discard;
    }
    return vec4<f32>(fill_color(in, front_facing), in.color.a);
}

// --- Analytic closed surfaces -------------------------------------------
//
// A filled analytic face is uploaded as a descriptor instead of a triangle
// mesh. Each patch is drawn as one full-screen triangle and evaluated per
// fragment, so its silhouette follows the true surface at any zoom.

struct SurfacePatch {
    // x: 0 sphere, 1 torus. y: sense flip. z: lighting model. w: draw-order
    // depth, or negative for the depth of the surface.
    kind: vec4<f32>,
    color: vec4<f32>,
    // xyz center. w sphere radius.
    center: vec4<f32>,
    // xyz torus axis. w major radius.
    axis: vec4<f32>,
    // xyz ring east. w minor radius.
    east: vec4<f32>,
    // xyz ring north.
    north: vec4<f32>,
}

@group(2) @binding(0)
var<storage, read> patches: array<SurfacePatch>;

struct SurfaceOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) @interpolate(flat) surface_index: u32,
}

@vertex
fn vs_surface(
    @builtin(vertex_index) vertex: u32,
    @builtin(instance_index) instance: u32,
) -> SurfaceOut {
    var corners = array<vec2<f32>, 3>(
        vec2<f32>(-1.0, -1.0),
        vec2<f32>(3.0, -1.0),
        vec2<f32>(-1.0, 3.0),
    );
    return SurfaceOut(vec4<f32>(corners[vertex], 0.0, 1.0), instance);
}

fn hit_sphere(o: vec3<f32>, d: vec3<f32>, c: vec3<f32>, r: f32) -> f32 {
    let oc = o - c;
    let b = dot(oc, d);
    let disc = b * b - (dot(oc, oc) - r * r);
    if disc < 0.0 {
        return -1.0;
    }
    let s = sqrt(disc);
    var t = -b - s;
    if t < 0.0 {
        t = -b + s;
    }
    return t;
}

fn torus_value(p: vec3<f32>, c: vec3<f32>, a: vec3<f32>, major: f32, minor: f32) -> f32 {
    let q = p - c;
    let qa = dot(q, a);
    let qp = q - a * qa;
    let s = dot(qp, qp) + qa * qa + major * major - minor * minor;
    return s * s - 4.0 * major * major * dot(qp, qp);
}

/// Nearest positive root of the torus quartic. A bounded sign search over the
/// bounding-sphere chord is robust and keeps the silhouette smooth; a grazing
/// contact still lands within half a step, well under a pixel.
fn hit_torus(
    o: vec3<f32>,
    d: vec3<f32>,
    c: vec3<f32>,
    a: vec3<f32>,
    major: f32,
    minor: f32,
) -> f32 {
    let oc = o - c;
    let b = dot(oc, d);
    let reach = major + minor;
    let disc = b * b - (dot(oc, oc) - reach * reach);
    if disc < 0.0 {
        return -1.0;
    }
    let s = sqrt(disc);
    let t1 = -b + s;
    if t1 < 0.0 {
        return -1.0;
    }
    let t0 = max(-b - s, 0.0);
    let steps = 64;
    var prev_t = t0;
    var prev = torus_value(o + d * prev_t, c, a, major, minor);
    if abs(prev) < 1e-6 {
        return prev_t;
    }
    for (var i = 1; i <= steps; i++) {
        let t = t0 + (t1 - t0) * f32(i) / f32(steps);
        let value = torus_value(o + d * t, c, a, major, minor);
        if value * prev <= 0.0 {
            var lo = prev_t;
            var hi = t;
            var flo = prev;
            for (var k = 0; k < 24; k++) {
                let mid = (lo + hi) * 0.5;
                let fm = torus_value(o + d * mid, c, a, major, minor);
                if flo * fm <= 0.0 {
                    hi = mid;
                } else {
                    lo = mid;
                    flo = fm;
                }
            }
            return (lo + hi) * 0.5;
        }
        prev_t = t;
        prev = value;
    }
    return -1.0;
}

// `hit` and `center` are relative to the view target.
fn surface_normal(surface: SurfacePatch, center: vec3<f32>, hit: vec3<f32>, ray: vec3<f32>) -> vec3<f32> {
    var normal = surface.axis.xyz;
    if surface.kind.x < 0.5 {
        normal = normalize(hit - center);
    } else {
        let q = hit - center;
        let qa = dot(q, surface.axis.xyz);
        let radial = q - surface.axis.xyz * qa;
        let length_radial = length(radial);
        if length_radial > 1e-6 {
            let tube = center + radial / length_radial * surface.axis.w;
            normal = normalize(hit - tube);
        }
    }
    if surface.kind.y > 0.5 {
        normal = -normal;
    }
    // Two-sided: face the viewer so open or reversed shells stay readable.
    if dot(normal, ray) > 0.0 {
        normal = -normal;
    }
    return normalize(normal);
}

// Colour and depth of the patch at this fragment. The colour's alpha is zero
// where the ray misses the surface.
fn surface_fragment(in: SurfaceOut) -> FragOut {
    let surface = patches[in.surface_index];
    let ndc = frag_ndc(in.clip);
    // The ray through the pixel, relative to the view target.
    let near4 = camera.inv_view_proj * vec4<f32>(ndc, 0.0, 1.0);
    let far4 = camera.inv_view_proj * vec4<f32>(ndc, 1.0, 1.0);
    let origin = near4.xyz / near4.w;
    let delta = far4.xyz / far4.w - origin;
    let span = length(delta);
    if span <= 1e-9 {
        return FragOut(vec4<f32>(0.0), 1.0);
    }
    let dir = delta / span;
    let center = rel(surface.center.xyz);
    var t = -1.0;
    if surface.kind.x < 0.5 {
        t = hit_sphere(origin, dir, center, surface.center.w);
    } else {
        t = hit_torus(origin, dir, center, surface.axis.xyz, surface.axis.w, surface.east.w);
    }
    if t < 0.0 || t > span {
        return FragOut(vec4<f32>(0.0), 1.0);
    }
    let hit = origin + dir * t;
    var depth = surface.kind.w;
    if depth < 0.0 {
        depth = clamp((camera.view_proj * vec4<f32>(hit, 1.0)).z, 0.0, 1.0);
    }
    var color = to_target(surface.color.rgb);
    if surface.kind.z >= 0.5 {
        color = lit(color, surface.kind.z, surface_normal(surface, center, hit, dir));
    }
    return FragOut(vec4<f32>(color, surface.color.a), depth);
}

@fragment
fn fs_surface(in: SurfaceOut) -> FragOut {
    let result = surface_fragment(in);
    if result.color.a <= 0.001 {
        discard;
    }
    return FragOut(vec4<f32>(result.color.rgb, 1.0), result.depth);
}

@fragment
fn fs_surface_blend(in: SurfaceOut) -> FragOut {
    let result = surface_fragment(in);
    if result.color.a <= 0.001 {
        discard;
    }
    return result;
}

// --- Glyphs and pictures -------------------------------------------------

@group(1) @binding(0)
var atlas_texture: texture_2d<f32>;

@group(1) @binding(1)
var atlas_sampler: sampler;

struct GlyphIn {
    // xyz position. w as for fills.
    @location(0) pos: vec4<f32>,
    @location(1) uv: vec2<f32>,
    @location(2) color: vec4<f32>,
}

struct GlyphOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) @interpolate(flat) color: vec4<f32>,
    // The colour as the drawing names it, sRGB.
    @location(2) @interpolate(flat) ink: vec3<f32>,
}

@vertex
fn vs_glyph(in: GlyphIn) -> GlyphOut {
    var clip = clip_of(in.pos.xyz);
    if in.pos.w >= 0.0 {
        clip.z = in.pos.w;
    }
    return GlyphOut(clip, in.uv, vec4<f32>(to_target(in.color.rgb), in.color.a), in.color.rgb);
}

// A glyph's coverage is the share of the pixel its outline takes. Blended
// as it is on an sRGB target, in linear light, a half covered pixel of dark
// text on a light ground comes out much nearer the ground than the text:
// thin strokes fade. Text is weighted the way a screen shows a mix of the
// two sRGB values instead, which is also what a target without encoding
// blends: this is the alpha that gives that mix over the view background.
fn text_alpha(ink: vec3<f32>, alpha: f32) -> f32 {
    if camera.srgb < 0.5 {
        return alpha;
    }
    let weights = vec3<f32>(0.2126, 0.7152, 0.0722);
    let ground = camera.background.rgb;
    let under = dot(linear_of(ground), weights);
    let over = dot(linear_of(ink), weights);
    if abs(over - under) < 1e-3 {
        return alpha;
    }
    let mixed = dot(linear_of(mix(ground, ink, alpha)), weights);
    return clamp((mixed - under) / (over - under), 0.0, 1.0);
}

@fragment
fn fs_glyph(in: GlyphOut) -> @location(0) vec4<f32> {
    let coverage = textureSample(atlas_texture, atlas_sampler, in.uv).r;
    let alpha = text_alpha(in.ink, in.color.a * coverage);
    if alpha <= 0.001 {
        discard;
    }
    // Some adapters round the blend factor to eight bits. The last step
    // from 254/255 to opaque skips several sRGB levels for dark ink on a
    // light ground. Resolve that sub-step against the same opaque ground
    // as text_alpha, keeping its full precision until the sRGB conversion.
    if camera.srgb > 0.5 && camera.background.a == 1.0 && alpha > 254.0 / 255.0 && alpha < 1.0 {
        return vec4<f32>(mix(linear_of(camera.background.rgb), in.color.rgb, alpha), 1.0);
    }
    return vec4<f32>(in.color.rgb, alpha);
}

struct PictureIn {
    // xyz position. w as for fills.
    @location(0) pos: vec4<f32>,
    // Texture coordinates, then the opacity of the picture.
    @location(1) uv: vec3<f32>,
}

struct PictureOut {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec3<f32>,
}

@vertex
fn vs_picture(in: PictureIn) -> PictureOut {
    var clip = clip_of(in.pos.xyz);
    if in.pos.w >= 0.0 {
        clip.z = in.pos.w;
    }
    return PictureOut(clip, in.uv);
}

// The texture has the encoding of the target, so its texels come out as
// they are stored.
@fragment
fn fs_picture(in: PictureOut) -> @location(0) vec4<f32> {
    let color = textureSample(atlas_texture, atlas_sampler, in.uv.xy);
    return vec4<f32>(color.rgb, 1.0);
}

@fragment
fn fs_picture_blend(in: PictureOut) -> @location(0) vec4<f32> {
    let color = textureSample(atlas_texture, atlas_sampler, in.uv.xy);
    let alpha = color.a * in.uv.z;
    if alpha <= 0.001 {
        discard;
    }
    return vec4<f32>(color.rgb, alpha);
}
