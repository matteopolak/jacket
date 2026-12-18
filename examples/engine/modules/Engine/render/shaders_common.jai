// WGSL shared by the renderer's shaders: the scene's structs and bindings, vertex pulling,
// matrices and the lighting maths. Every shader is this text followed by its own.

COMMON_WGSL :: #string WGSL
struct Instance {
    model: mat4x4<f32>,
    sphere: vec4<f32>,
    material: u32,
    batch: u32,
    flags: u32,
    entity: u32,
}

struct Batch {
    index_count: u32,
    first_index: u32,
    base_vertex: i32,
    visible_offset: u32,
    pad0: u32,
    pad1: u32,
    pad2: u32,
    pad3: u32,
}

struct Material {
    base_color: vec4<f32>,
    emissive: vec4<f32>,
    params: vec4<f32>,
    params2: vec4<f32>,
    textures: vec4<u32>,
    textures2: vec4<u32>,
}

struct Frame {
    view_proj: mat4x4<f32>,
    view: mat4x4<f32>,
    proj: mat4x4<f32>,
    inv_view_proj: mat4x4<f32>,
    inv_proj: mat4x4<f32>,
    prev_view_proj: mat4x4<f32>,
    cascades: array<mat4x4<f32>, 4>,
    camera_pos: vec4<f32>,      // w: time
    sun_dir: vec4<f32>,         // towards the sun; w: 1 when there is one
    sun_color: vec4<f32>,       // rgb * intensity; w: casts shadows
    screen: vec4<f32>,          // width, height, 1 / width, 1 / height
    cluster_dims: vec4<u32>,    // x, y, z, light count
    cluster_params: vec4<f32>,  // near, log scale, log bias, cluster far
    sky_top: vec4<f32>,         // w: exposure
    sky_horizon: vec4<f32>,     // w: ambient intensity
    ground: vec4<f32>,
    cascade_splits: vec4<f32>,  // view depth where each cascade ends
    shadow_params: vec4<f32>,   // 1 / map size, depth bias, normal bias, pcf radius
    effects: vec4<f32>,         // ssao strength, ssr strength, gi strength, fog density
    ddgi_origin: vec4<f32>,     // w: probe spacing
    ddgi_counts: vec4<u32>,     // probes on x, y, z; w: 1 when the probes are ready
    debug: vec4<u32>,           // x: view mode
    skinning: vec4<u32>,        // x: word of the skinning table
}

const INSTANCE_CASTS_SHADOWS: u32 = 1u;
const INSTANCE_DOUBLE_SIDED: u32 = 2u;
const INSTANCE_SKINNED: u32 = 4u;
const INSTANCE_BLENDED: u32 = 8u;
const MATERIAL_UNLIT: u32 = 1u;
const NO_TEXTURE: u32 = 0xFFFFFFFFu;
const PI: f32 = 3.14159265;

struct Vertex {
    position: vec3<f32>,
    normal: vec3<f32>,
    uv: vec2<f32>,
    tangent: vec4<f32>,
}

// The normal matrix of a model matrix with any scale: the cofactor matrix, which is the inverse
// transpose times the determinant (the length is normalised away).
fn normal_matrix(m: mat4x4<f32>) -> mat3x3<f32> {
    let a = m[0].xyz;
    let b = m[1].xyz;
    let c = m[2].xyz;
    return mat3x3<f32>(cross(b, c), cross(c, a), cross(a, b));
}

fn saturate(x: f32) -> f32 {
    return clamp(x, 0.0, 1.0);
}

// A view-space position from a reversed depth and a uv.
fn view_position(uv: vec2<f32>, depth: f32, inv_proj: mat4x4<f32>) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let v = inv_proj * ndc;
    return v.xyz / v.w;
}

fn world_position(uv: vec2<f32>, depth: f32, inv_view_proj: mat4x4<f32>) -> vec3<f32> {
    let ndc = vec4<f32>(uv.x * 2.0 - 1.0, 1.0 - uv.y * 2.0, depth, 1.0);
    let w = inv_view_proj * ndc;
    return w.xyz / w.w;
}

// Octahedral encoding of a direction into [0, 1]^2 (for normals and probe textures).
fn oct_encode(n: vec3<f32>) -> vec2<f32> {
    var p = n.xy / (abs(n.x) + abs(n.y) + abs(n.z));
    if (n.z < 0.0) {
        let s = select(vec2<f32>(-1.0), vec2<f32>(1.0), p >= vec2<f32>(0.0));
        p = (1.0 - abs(p.yx)) * s;
    }
    return p * 0.5 + 0.5;
}

fn oct_decode(e: vec2<f32>) -> vec3<f32> {
    let f = e * 2.0 - 1.0;
    var n = vec3<f32>(f.x, f.y, 1.0 - abs(f.x) - abs(f.y));
    let t = saturate(-n.z);
    let s = select(vec2<f32>(t), vec2<f32>(-t), n.xy >= vec2<f32>(0.0));
    n = vec3<f32>(n.xy + s, n.z);
    return normalize(n);
}

// The sky: a gradient from the horizon to the zenith, the ground below, and the sun's disc.
fn sky_color(frame: Frame, dir: vec3<f32>, with_sun: bool) -> vec3<f32> {
    let up = dir.y;
    var color: vec3<f32>;
    if (up >= 0.0) {
        color = mix(frame.sky_horizon.rgb, frame.sky_top.rgb, pow(saturate(up), 0.5));
    } else {
        color = mix(frame.sky_horizon.rgb, frame.ground.rgb, pow(saturate(-up), 0.35));
    }

    if (with_sun && frame.sun_dir.w > 0.0) {
        let d = dot(dir, frame.sun_dir.xyz);
        color += frame.sun_color.rgb * (smoothstep(0.9995, 0.9998, d) * 8.0 + pow(saturate(d), 64.0) * 0.15);
    }
    return color;
}

// GGX microfacet specular with Smith visibility and Schlick Fresnel.
fn d_ggx(n_dot_h: f32, a: f32) -> f32 {
    let a2 = a * a;
    let d = n_dot_h * n_dot_h * (a2 - 1.0) + 1.0;
    return a2 / (PI * d * d + 1e-7);
}

fn v_smith(n_dot_v: f32, n_dot_l: f32, a: f32) -> f32 {
    let a2 = a * a;
    let gv = n_dot_l * sqrt(n_dot_v * n_dot_v * (1.0 - a2) + a2);
    let gl = n_dot_v * sqrt(n_dot_l * n_dot_l * (1.0 - a2) + a2);
    return 0.5 / (gv + gl + 1e-5);
}

fn fresnel(f0: vec3<f32>, v_dot_h: f32) -> vec3<f32> {
    return f0 + (vec3<f32>(1.0) - f0) * pow(1.0 - v_dot_h, 5.0);
}

fn fresnel_roughness(f0: vec3<f32>, n_dot_v: f32, roughness: f32) -> vec3<f32> {
    return f0 + (max(vec3<f32>(1.0 - roughness), f0) - f0) * pow(1.0 - n_dot_v, 5.0);
}

// Light reflected towards the eye from one light.
fn brdf(n: vec3<f32>, v: vec3<f32>, l: vec3<f32>, albedo: vec3<f32>, metallic: f32, roughness: f32) -> vec3<f32> {
    let h = normalize(v + l);
    let n_dot_l = saturate(dot(n, l));
    let n_dot_v = max(dot(n, v), 1e-4);
    let n_dot_h = saturate(dot(n, h));
    let v_dot_h = saturate(dot(v, h));
    let a = roughness * roughness;
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let f = fresnel(f0, v_dot_h);
    let specular = f * d_ggx(n_dot_h, a) * v_smith(n_dot_v, n_dot_l, a);
    let diffuse = (vec3<f32>(1.0) - f) * (1.0 - metallic) * albedo / PI;
    return (diffuse + specular) * n_dot_l;
}

// The environment's specular response without a lookup table (Karis' fit).
fn env_brdf(f0: vec3<f32>, n_dot_v: f32, roughness: f32) -> vec3<f32> {
    let c0 = vec4<f32>(-1.0, -0.0275, -0.572, 0.022);
    let c1 = vec4<f32>(1.0, 0.0425, 1.04, -0.04);
    let r = roughness * c0 + c1;
    let a004 = min(r.x * r.x, exp2(-9.28 * n_dot_v)) * r.x + r.y;
    let ab = vec2<f32>(-1.04, 1.04) * a004 + r.zw;
    return f0 * ab.x + ab.y;
}

// Inverse-square falloff that reaches zero at the light's range.
fn distance_falloff(distance_sq: f32, range: f32) -> f32 {
    let r = distance_sq / (range * range);
    let window = saturate(1.0 - r * r);
    return window * window / max(distance_sq, 1e-4);
}

fn hash12(p: vec2<f32>) -> f32 {
    var p3 = fract(vec3<f32>(p.xyx) * 0.1031);
    p3 += dot(p3, p3.yzx + 33.33);
    return fract((p3.x + p3.y) * p3.z);
}

// Interleaved gradient noise, for dithering samples per pixel.
fn ign(p: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(p, vec2<f32>(0.06711056, 0.00583715))));
}
WGSL

// The scene bindings used by every pass that draws scene geometry (group 0).
SCENE_BINDINGS_WGSL :: #string WGSL
@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> visible: array<u32>;
@group(0) @binding(3) var<storage, read> vertices: array<f32>;
@group(0) @binding(4) var<storage, read> materials: array<Material>;
@group(0) @binding(5) var srgb_textures: texture_2d_array<f32>;
@group(0) @binding(6) var linear_textures: texture_2d_array<f32>;
@group(0) @binding(7) var material_sampler: sampler;
@group(0) @binding(8) var<storage, read> views: array<View>;
@group(0) @binding(9) var<storage, read> skinning: array<u32>;

struct Draw {
    visible_offset: u32, // where this batch's instances start in the visible list
    view: u32,           // which view: 0 the camera, 1.. shadow cascades
    direct: u32,         // an instance drawn on its own (blended), or NO_TEXTURE for a batch
    pad: u32,
}

@group(1) @binding(0) var<uniform> draw: Draw;

struct View {
    view_proj: mat4x4<f32>,
    planes: array<vec4<f32>, 6>,
    flags: vec4<u32>,   // x: is a shadow view, y: occlusion culling on
    params: vec4<f32>,  // hi-z width, height, mip count
}

// Vertices are 12 floats: position, normal, uv, tangent.
fn load_vertex(index: u32) -> Vertex {
    let b = index * 12u;
    var v: Vertex;
    v.position = vec3<f32>(vertices[b], vertices[b + 1u], vertices[b + 2u]);
    v.normal = vec3<f32>(vertices[b + 3u], vertices[b + 4u], vertices[b + 5u]);
    v.uv = vec2<f32>(vertices[b + 6u], vertices[b + 7u]);
    v.tangent = vec4<f32>(vertices[b + 8u], vertices[b + 9u], vertices[b + 10u], vertices[b + 11u]);
    return v;
}

fn instance_index(instance: u32) -> u32 {
    if (draw.direct != NO_TEXTURE) {
        return draw.direct;
    }
    return visible[draw.visible_offset + instance];
}

// Layer 0 of each texture array is white, so a missing texture samples as a neutral multiplier.
// Sampling is unconditional: texture sampling must stay in uniform control flow.
fn texture_layer(layer: u32) -> u32 {
    return select(layer, 0u, layer == NO_TEXTURE);
}

fn sample_srgb(layer: u32, uv: vec2<f32>) -> vec4<f32> {
    return textureSample(srgb_textures, material_sampler, uv, texture_layer(layer));
}

fn sample_linear(layer: u32, uv: vec2<f32>) -> vec4<f32> {
    return textureSample(linear_textures, material_sampler, uv, texture_layer(layer));
}

struct Geometry_Out {
    @builtin(position) @invariant clip: vec4<f32>,
    @location(0) world: vec3<f32>,
    @location(1) normal: vec3<f32>,
    @location(2) uv: vec2<f32>,
    @location(3) tangent: vec4<f32>,
    @location(4) @interpolate(flat) instance: u32,
}

fn palette_matrix(first: u32) -> mat4x4<f32> {
    var c: array<vec4<f32>, 4>;
    for (var k = 0u; k < 4u; k++) {
        let w = first + k * 4u;
        c[k] = vec4<f32>(bitcast<f32>(skinning[w]), bitcast<f32>(skinning[w + 1u]), bitcast<f32>(skinning[w + 2u]), bitcast<f32>(skinning[w + 3u]));
    }
    return mat4x4<f32>(c[0], c[1], c[2], c[3]);
}

// Moves a vertex by its joints: the palette blend of up to four joint matrices.
fn skin_vertex(v: Vertex, vertex: u32, index: u32) -> Vertex {
    let table = frame.skinning.x + index * 2u;
    let palette = skinning[table];
    let s = skinning[table + 1u] + vertex * 3u;
    let joints = vec4<u32>(skinning[s] & 0xFFFFu, skinning[s] >> 16u, skinning[s + 1u] & 0xFFFFu, skinning[s + 1u] >> 16u);
    let weights = unpack4x8unorm(skinning[s + 2u]);

    var m = mat4x4<f32>(vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0), vec4<f32>(0.0));
    for (var k = 0u; k < 4u; k++) {
        if (weights[k] > 0.0) {
            m += palette_matrix(palette + joints[k] * 16u) * weights[k];
        }
    }

    var out = v;
    out.position = (m * vec4<f32>(v.position, 1.0)).xyz;
    out.normal = (m * vec4<f32>(v.normal, 0.0)).xyz;
    out.tangent = vec4<f32>((m * vec4<f32>(v.tangent.xyz, 0.0)).xyz, v.tangent.w);
    return out;
}

@vertex
fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Geometry_Out {
    let index = instance_index(instance);
    let inst = instances[index];
    var v = load_vertex(vertex);
    if ((inst.flags & INSTANCE_SKINNED) != 0u) {
        v = skin_vertex(v, vertex, index);
    }
    let world = inst.model * vec4<f32>(v.position, 1.0);
    let nm = normal_matrix(inst.model);

    var out: Geometry_Out;
    out.clip = views[draw.view].view_proj * world;
    out.world = world.xyz;
    out.normal = normalize(nm * v.normal);
    out.uv = v.uv;
    out.tangent = vec4<f32>(normalize((inst.model * vec4<f32>(v.tangent.xyz, 0.0)).xyz), v.tangent.w);
    out.instance = index;
    return out;
}

// Discards pixels a masked material cuts out; returns the base colour.
fn material_alpha(m: Material, uv: vec2<f32>) -> vec4<f32> {
    let suv = uv * m.params2.yz;
    let color = m.base_color * sample_srgb(m.textures.x, suv);
    if (color.a < m.params2.x) {
        discard;
    }
    return color;
}

// The shading normal: the geometric normal, bent by the normal map, facing the eye on double-sided
// surfaces.
fn surface_normal(in: Geometry_Out, m: Material, front: bool) -> vec3<f32> {
    let mapped = sample_linear(m.textures.z, in.uv * m.params2.yz).xyz * 2.0 - 1.0;
    var n = normalize(in.normal);
    if (!front) {
        n = -n;
    }

    var t = in.tangent.xyz - n * dot(n, in.tangent.xyz);
    if (m.textures.z != NO_TEXTURE && dot(t, t) > 1e-8) {
        t = normalize(t);
        let b = cross(n, t) * select(-1.0, 1.0, in.tangent.w >= 0.0);
        let tn = vec3<f32>(mapped.xy * m.params.z, mapped.z);
        n = normalize(t * tn.x + b * tn.y + n * tn.z);
    }
    return n;
}
WGSL
