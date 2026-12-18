// WGSL for the screen-space passes (SSAO, SSR, tonemapping, FXAA) and for debug lines and
// sprites.

FULLSCREEN_WGSL :: #string WGSL
struct Screen_Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Screen_Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u));
    var out: Screen_Out;
    out.clip = vec4<f32>(p * 2.0 - 1.0, 0.0, 1.0);
    out.uv = vec2<f32>(p.x, 1.0 - p.y);
    return out;
}
WGSL

// Ambient occlusion from the depth buffer: samples in the hemisphere around each pixel's normal,
// counting the ones that end up behind the visible surface.
SSAO_WGSL :: #string WGSL
struct Ssao {
    radius: f32,
    intensity: f32,
    samples: u32,
    bias: f32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var normals: texture_2d<f32>;
@group(0) @binding(3) var<uniform> params: Ssao;

fn depth_at(uv: vec2<f32>) -> f32 {
    let dims = vec2<i32>(textureDimensions(depth));
    let p = clamp(vec2<i32>(uv * vec2<f32>(dims)), vec2<i32>(0), dims - 1);
    return textureLoad(depth, p, 0);
}

@fragment
fn fs(in: Screen_Out) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.clip.xy);
    let d = textureLoad(depth, pixel, 0);
    if (d <= 0.0) {
        return vec4<f32>(1.0);
    }

    let p = view_position(in.uv, d, frame.inv_proj);
    let n = normalize(textureLoad(normals, pixel, 0).xyz * 2.0 - 1.0);
    let angle = ign(in.clip.xy) * 2.0 * PI;
    let up = select(vec3<f32>(0.0, 1.0, 0.0), vec3<f32>(1.0, 0.0, 0.0), abs(n.y) > 0.9);
    let t0 = normalize(cross(up, n));
    let b0 = cross(n, t0);
    let t = t0 * cos(angle) + b0 * sin(angle);
    let b = cross(n, t);

    var occlusion = 0.0;
    let count = max(params.samples, 1u);
    for (var i = 0u; i < count; i++) {
        // Points on a spiral over the hemisphere, denser near the centre.
        let fi = f32(i) + 0.5;
        let r = sqrt(fi / f32(count));
        let phi = fi * 2.39996323;
        let h = sqrt(max(1.0 - r * r, 0.0));
        let dir = t * (r * cos(phi)) + b * (r * sin(phi)) + n * h;
        let scale = mix(0.2, 1.0, fi / f32(count));
        let s = p + dir * params.radius * scale;

        let clip = frame.proj * vec4<f32>(s, 1.0);
        if (clip.w <= 0.0) {
            continue;
        }
        let suv = vec2<f32>(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5);
        if (any(suv < vec2<f32>(0.0)) || any(suv > vec2<f32>(1.0))) {
            continue;
        }

        let scene = view_position(suv, depth_at(suv), frame.inv_proj);
        let range = smoothstep(0.0, 1.0, params.radius / max(abs(p.z - scene.z), 1e-4));
        if (scene.z >= s.z + params.bias) {
            occlusion += range;
        }
    }

    let ao = pow(saturate(1.0 - occlusion / f32(count)), params.intensity);
    return vec4<f32>(ao, ao, ao, 1.0);
}
WGSL

// A depth-aware blur of the raw occlusion, to hide the per-pixel sample pattern.
SSAO_BLUR_WGSL :: #string WGSL
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var raw: texture_2d<f32>;

@fragment
fn fs(in: Screen_Out) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.clip.xy);
    let dims = vec2<i32>(textureDimensions(raw));
    let center_depth = view_position(in.uv, textureLoad(depth, pixel, 0), frame.inv_proj).z;

    var sum = 0.0;
    var weights = 0.0;
    for (var y = -2; y <= 2; y++) {
        for (var x = -2; x <= 2; x++) {
            let p = clamp(pixel + vec2<i32>(x, y), vec2<i32>(0), dims - 1);
            let uv = (vec2<f32>(p) + 0.5) / vec2<f32>(dims);
            let z = view_position(uv, textureLoad(depth, p, 0), frame.inv_proj).z;
            let w = 1.0 / (1e-3 + abs(z - center_depth));
            sum += textureLoad(raw, p, 0).r * w;
            weights += w;
        }
    }

    let ao = sum / weights;
    return vec4<f32>(ao, ao, ao, 1.0);
}
WGSL

// Screen-space reflections: marches the reflected ray through the depth buffer and picks up the
// lit colour where it hits.
SSR_WGSL :: #string WGSL
struct Ssr {
    steps: u32,
    thickness: f32,
    max_distance: f32,
    max_roughness: f32,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var depth: texture_depth_2d;
@group(0) @binding(2) var normals: texture_2d<f32>;
@group(0) @binding(3) var color: texture_2d<f32>;
@group(0) @binding(4) var clamp_sampler: sampler;
@group(0) @binding(5) var<uniform> params: Ssr;

fn project(p: vec3<f32>) -> vec3<f32> {
    let clip = frame.proj * vec4<f32>(p, 1.0);
    return vec3<f32>(clip.x / clip.w * 0.5 + 0.5, 0.5 - clip.y / clip.w * 0.5, clip.z / clip.w);
}

fn scene_z(uv: vec2<f32>) -> f32 {
    let dims = vec2<i32>(textureDimensions(depth));
    let p = clamp(vec2<i32>(uv * vec2<f32>(dims)), vec2<i32>(0), dims - 1);
    return view_position(uv, textureLoad(depth, p, 0), frame.inv_proj).z;
}

fn normal_at(uv: vec2<f32>) -> vec3<f32> {
    let dims = vec2<i32>(textureDimensions(normals));
    let p = clamp(vec2<i32>(uv * vec2<f32>(dims)), vec2<i32>(0), dims - 1);
    return normalize(textureLoad(normals, p, 0).xyz * 2.0 - 1.0);
}

@fragment
fn fs(in: Screen_Out) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.clip.xy);
    let d = textureLoad(depth, pixel, 0);
    let nr = textureLoad(normals, pixel, 0);
    let metal = nr.a >= 0.5;
    let roughness = (nr.a - select(0.0, 0.5, metal)) / 0.49;
    if (d <= 0.0 || roughness > params.max_roughness) {
        return vec4<f32>(0.0);
    }

    let surface = view_position(in.uv, d, frame.inv_proj);
    let n = normalize(nr.xyz * 2.0 - 1.0);
    let v = normalize(surface);
    // Start off the surface, more for distant pixels whose depth is coarser, so the ray does not
    // find the surface it leaves.
    let p = surface + n * (0.02 + 0.004 * -surface.z);
    let r = normalize(reflect(v, n));
    if (r.z > 0.0 && dot(r, -v) > 0.9) {
        return vec4<f32>(0.0); // reflects back at the camera: nothing on screen to find
    }

    let steps = max(params.steps, 1u);
    let jitter = ign(in.clip.xy);
    let step_length = params.max_distance / f32(steps);
    var t = step_length * (0.75 + 0.25 * jitter);
    var hit = false;
    var hit_uv = vec2<f32>(0.0);

    for (var i = 0u; i < steps; i++) {
        let s = p + r * t;
        let q = project(s);
        if (any(q.xy < vec2<f32>(0.0)) || any(q.xy > vec2<f32>(1.0)) || s.z > -frame.cluster_params.x) {
            break;
        }

        let z = scene_z(q.xy);
        // A hit: the ray went behind the depth buffer by less than a step (or the thickness), and
        // the surface there faces the ray.
        let behind = z - s.z;
        let facing = dot(normal_at(q.xy), r) < 0.0;
        if (behind > 0.0 && behind < max(params.thickness, step_length * 1.5) && facing) {
            // Refine between the last two steps.
            var lo = t - step_length;
            var hi = t;
            for (var k = 0; k < 5; k++) {
                let mid = (lo + hi) * 0.5;
                let m = p + r * mid;
                if (m.z < scene_z(project(m).xy)) {
                    hi = mid;
                } else {
                    lo = mid;
                }
            }
            hit_uv = project(p + r * hi).xy;
            hit = true;
            break;
        }
        t += step_length;
    }

    if (!hit) {
        return vec4<f32>(0.0);
    }

    let edge = min(min(hit_uv.x, 1.0 - hit_uv.x), min(hit_uv.y, 1.0 - hit_uv.y));
    let fade = smoothstep(0.0, 0.08, edge) * (1.0 - smoothstep(params.max_roughness * 0.5, params.max_roughness, roughness)) * (1.0 - t / params.max_distance);
    let f0 = select(0.04, 0.9, metal);
    let fresnel_weight = f0 + (1.0 - f0) * pow(1.0 - saturate(dot(n, -v)), 5.0);
    let weight = saturate(fade) * fresnel_weight * (1.0 - roughness);
    let reflected = textureSampleLevel(color, clamp_sampler, hit_uv, 0.0).rgb;
    return vec4<f32>(reflected, weight);
}
WGSL

// Adds reflections, applies exposure and the ACES curve and encodes to sRGB.
TONEMAP_WGSL :: #string WGSL
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var hdr: texture_2d<f32>;
@group(0) @binding(2) var reflections: texture_2d<f32>;

fn aces(x: vec3<f32>) -> vec3<f32> {
    let a = 2.51;
    let b = 0.03;
    let c = 2.43;
    let d = 0.59;
    let e = 0.14;
    return clamp((x * (a * x + b)) / (x * (c * x + d) + e), vec3<f32>(0.0), vec3<f32>(1.0));
}

fn to_srgb(c: vec3<f32>) -> vec3<f32> {
    return select(1.055 * pow(c, vec3<f32>(1.0 / 2.4)) - 0.055, c * 12.92, c <= vec3<f32>(0.0031308));
}

@fragment
fn fs(in: Screen_Out) -> @location(0) vec4<f32> {
    let pixel = vec2<i32>(in.clip.xy);
    var color = textureLoad(hdr, pixel, 0).rgb;
    let ssr = textureLoad(reflections, pixel, 0);
    color += ssr.rgb * ssr.a * frame.effects.y;

    var mapped = color * frame.sky_top.w;
    if (frame.debug.x == 0u) {
        mapped = aces(mapped);
    }
    var encoded = to_srgb(clamp(mapped, vec3<f32>(0.0), vec3<f32>(1.0)));
    // Dither away banding in dark gradients.
    encoded += (ign(in.clip.xy) - 0.5) / 255.0;

    // Luma in alpha, for FXAA.
    let luma = dot(encoded, vec3<f32>(0.299, 0.587, 0.114));
    return vec4<f32>(encoded, luma);
}
WGSL

// Fast approximate anti-aliasing on the tonemapped image, writing the final colour.
FXAA_WGSL :: #string WGSL
struct Fxaa {
    enabled: u32,
    output_srgb: u32, // the target encodes on write, so write linear colour
    pad0: u32,
    pad1: u32,
}

@group(0) @binding(0) var ldr: texture_2d<f32>;
@group(0) @binding(1) var clamp_sampler: sampler;
@group(0) @binding(2) var<uniform> params: Fxaa;

fn to_linear(c: vec3<f32>) -> vec3<f32> {
    return select(pow((c + 0.055) / 1.055, vec3<f32>(2.4)), c / 12.92, c <= vec3<f32>(0.04045));
}

fn luma_at(uv: vec2<f32>) -> f32 {
    return textureSampleLevel(ldr, clamp_sampler, uv, 0.0).a;
}

@fragment
fn fs(in: Screen_Out) -> @location(0) vec4<f32> {
    let texel = 1.0 / vec2<f32>(textureDimensions(ldr));
    let uv = in.uv;
    var color = textureSampleLevel(ldr, clamp_sampler, uv, 0.0).rgb;

    if (params.enabled != 0u) {
        let nw = luma_at(uv + vec2<f32>(-1.0, -1.0) * texel);
        let ne = luma_at(uv + vec2<f32>(1.0, -1.0) * texel);
        let sw = luma_at(uv + vec2<f32>(-1.0, 1.0) * texel);
        let se = luma_at(uv + vec2<f32>(1.0, 1.0) * texel);
        let m = luma_at(uv);
        let lo = min(m, min(min(nw, ne), min(sw, se)));
        let hi = max(m, max(max(nw, ne), max(sw, se)));

        if (hi - lo > max(0.0312, hi * 0.125)) {
            var dir = vec2<f32>(-((nw + ne) - (sw + se)), (nw + sw) - (ne + se));
            let reduce = max((nw + ne + sw + se) * 0.25 * 0.125, 1.0 / 128.0);
            let scale = 1.0 / (min(abs(dir.x), abs(dir.y)) + reduce);
            dir = clamp(dir * scale, vec2<f32>(-8.0), vec2<f32>(8.0)) * texel;

            let a = 0.5 * (textureSampleLevel(ldr, clamp_sampler, uv + dir * (1.0 / 3.0 - 0.5), 0.0).rgb +
                           textureSampleLevel(ldr, clamp_sampler, uv + dir * (2.0 / 3.0 - 0.5), 0.0).rgb);
            let b = a * 0.5 + 0.25 * (textureSampleLevel(ldr, clamp_sampler, uv + dir * -0.5, 0.0).rgb +
                                      textureSampleLevel(ldr, clamp_sampler, uv + dir * 0.5, 0.0).rgb);
            let lb = dot(b, vec3<f32>(0.299, 0.587, 0.114));
            color = select(b, a, lb < lo || lb > hi);
        }
    }

    if (params.output_srgb != 0u) {
        color = to_linear(color);
    }
    return vec4<f32>(color, 1.0);
}
WGSL

// Debug lines, depth-tested against the scene.
LINES_WGSL :: #string WGSL
struct Line_Vertex {
    position: vec4<f32>,
    color: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> line_vertices: array<Line_Vertex>;

struct Line_Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) color: vec4<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Line_Out {
    let v = line_vertices[i];
    var out: Line_Out;
    out.clip = frame.view_proj * vec4<f32>(v.position.xyz, 1.0);
    // Pull lines slightly towards the camera so they win over the surfaces they lie on.
    out.clip.z += 1e-5 * out.clip.w;
    out.color = v.color;
    return out;
}

@fragment
fn fs(in: Line_Out) -> @location(0) vec4<f32> {
    return vec4<f32>(in.color.rgb * in.color.a, in.color.a);
}
WGSL

// Sprites and text: quads from a storage buffer, textured from the sRGB texture array or the
// built-in font.
SPRITE_WGSL :: #string WGSL
struct Sprite {
    origin: vec4<f32>, // world (or pixel) position of the quad's first corner
    axis_x: vec4<f32>,
    axis_y: vec4<f32>,
    uv: vec4<f32>,     // x, y, w, h
    color: vec4<f32>,
    params: vec4<u32>, // layer, flags (1 font, 2 nearest, 4 screen space, 8 encode to sRGB, 16 SDF glyph), SDF edge bits
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> sprites: array<Sprite>;
@group(0) @binding(2) var textures: texture_2d_array<f32>;
@group(0) @binding(3) var font: texture_2d<f32>;
@group(0) @binding(4) var linear_sampler: sampler;
@group(0) @binding(5) var nearest_sampler: sampler;
@group(0) @binding(6) var sdf: texture_2d<f32>;

struct Sprite_Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) @interpolate(flat) params: vec3<u32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Sprite_Out {
    let s = sprites[i / 6u];
    let corners = array<vec2<f32>, 6>(vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 0.0), vec2<f32>(1.0, 1.0), vec2<f32>(0.0, 1.0));
    let c = corners[i % 6u];
    let p = s.origin.xyz + s.axis_x.xyz * c.x + s.axis_y.xyz * c.y;

    var out: Sprite_Out;
    if ((s.params.y & 4u) != 0u) {
        out.clip = vec4<f32>(p.x * frame.screen.z * 2.0 - 1.0, 1.0 - p.y * frame.screen.w * 2.0, 0.5, 1.0);
    } else {
        out.clip = frame.view_proj * vec4<f32>(p, 1.0);
    }
    out.uv = s.uv.xy + vec2<f32>(c.x, 1.0 - c.y) * s.uv.zw;
    out.color = s.color;
    out.params = s.params.xyz;
    return out;
}

@fragment
fn fs(in: Sprite_Out) -> @location(0) vec4<f32> {
    let smooth_texel = textureSample(textures, linear_sampler, in.uv, in.params.x);
    let crisp_texel = textureSample(textures, nearest_sampler, in.uv, in.params.x);
    let glyph = textureSample(font, nearest_sampler, in.uv);
    // A distance field: covered above the edge, smoothed over about a pixel at any size.
    let field = textureSample(sdf, linear_sampler, in.uv).r;
    let blur = max(fwidth(field) * 0.6, 1.0e-4);
    let edge = bitcast<f32>(in.params.z);
    let coverage = smoothstep(edge - blur, edge + blur, field);
    var texel = select(smooth_texel, crisp_texel, (in.params.y & 2u) != 0u);
    texel = select(texel, vec4<f32>(1.0, 1.0, 1.0, glyph.r), (in.params.y & 1u) != 0u);
    texel = select(texel, vec4<f32>(1.0, 1.0, 1.0, coverage), (in.params.y & 16u) != 0u);
    let c = texel * in.color;
    if (c.a <= 0.001) {
        discard;
    }
    let encoded = select(1.055 * pow(c.rgb, vec3<f32>(1.0 / 2.4)) - 0.055, c.rgb * 12.92, c.rgb <= vec3<f32>(0.0031308));
    let rgb = select(c.rgb, encoded, (in.params.y & 8u) != 0u);
    return vec4<f32>(rgb * c.a, c.a);
}
WGSL
