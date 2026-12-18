// WGSL for the passes that work on scene geometry: GPU culling, the depth prepass, shadows, the
// hierarchical depth pyramid, clustered light assignment and forward shading.

// Culls every instance against every view (the camera and the shadow cascades) and writes the
// visible ones into each batch's list, counting them into the batch's indirect draw arguments.
// The camera view is also tested against last frame's depth pyramid (Hi-Z occlusion).
CULL_WGSL :: #string WGSL
struct View {
    view_proj: mat4x4<f32>,
    planes: array<vec4<f32>, 6>,
    flags: vec4<u32>,
    params: vec4<f32>,
}

struct Cull {
    prev_view_proj: mat4x4<f32>,
    instance_count: u32,
    batch_count: u32,
    view_count: u32,
    list_size: u32, // instances per view list
}

@group(0) @binding(0) var<uniform> cull: Cull;
@group(0) @binding(1) var<storage, read> instances: array<Instance>;
@group(0) @binding(2) var<storage, read> batches: array<Batch>;
@group(0) @binding(3) var<storage, read_write> args: array<atomic<u32>>;
@group(0) @binding(4) var<storage, read_write> visible: array<u32>;
@group(0) @binding(5) var<storage, read> views: array<View>;
@group(0) @binding(6) var hiz: texture_2d<f32>;
@group(0) @binding(7) var<storage, read_write> stats: array<atomic<u32>>; // frustum-culled, occlusion-culled, visible

fn occluded(sphere: vec4<f32>, view: View) -> bool {
    var lo = vec2<f32>(1e9);
    var hi = vec2<f32>(-1e9);
    var nearest = 0.0;

    for (var i = 0u; i < 8u; i++) {
        let s = vec3<f32>(f32(i & 1u), f32((i >> 1u) & 1u), f32((i >> 2u) & 1u)) * 2.0 - 1.0;
        let clip = cull.prev_view_proj * vec4<f32>(sphere.xyz + s * sphere.w, 1.0);
        if (clip.w <= 1e-4) {
            return false; // crosses the camera plane: keep it
        }
        let ndc = clip.xyz / clip.w;
        let uv = vec2<f32>(ndc.x * 0.5 + 0.5, 0.5 - ndc.y * 0.5);
        lo = min(lo, uv);
        hi = max(hi, uv);
        nearest = max(nearest, ndc.z); // reversed depth: nearer is larger
    }

    lo = clamp(lo, vec2<f32>(0.0), vec2<f32>(1.0));
    hi = clamp(hi, vec2<f32>(0.0), vec2<f32>(1.0));
    let mips = i32(view.params.z);
    let extent = (hi - lo) * view.params.xy;
    let level = clamp(i32(ceil(log2(max(max(extent.x, extent.y), 1.0)))), 0, mips - 1);
    let dims = vec2<i32>(textureDimensions(hiz, level));
    let a = clamp(vec2<i32>(lo * vec2<f32>(dims)), vec2<i32>(0), dims - 1);
    let b = clamp(vec2<i32>(hi * vec2<f32>(dims)), vec2<i32>(0), dims - 1);

    // The pyramid keeps the farthest depth of each area: the object is hidden when its nearest
    // point is farther than everything drawn there.
    let d = min(min(textureLoad(hiz, a, level).r, textureLoad(hiz, vec2<i32>(b.x, a.y), level).r),
                min(textureLoad(hiz, vec2<i32>(a.x, b.y), level).r, textureLoad(hiz, b, level).r));
    return nearest < d;
}

@compute @workgroup_size(64)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let index = id.x;
    let v = id.y;
    if (index >= cull.instance_count || v >= cull.view_count) {
        return;
    }

    let inst = instances[index];
    let view = views[v];
    if ((inst.flags & INSTANCE_BLENDED) != 0u) {
        return;
    }
    if (view.flags.x != 0u && (inst.flags & INSTANCE_CASTS_SHADOWS) == 0u) {
        return;
    }

    for (var p = 0u; p < 6u; p++) {
        let plane = view.planes[p];
        if (dot(plane.xyz, inst.sphere.xyz) + plane.w < -inst.sphere.w) {
            if (v == 0u) {
                atomicAdd(&stats[0], 1u);
            }
            return;
        }
    }

    if (view.flags.y != 0u && occluded(inst.sphere, view)) {
        atomicAdd(&stats[1], 1u);
        return;
    }

    if (v == 0u) {
        atomicAdd(&stats[2], 1u);
    }

    let batch = batches[inst.batch];
    let slot = atomicAdd(&args[(v * cull.batch_count + inst.batch) * 5u + 1u], 1u);
    visible[v * cull.list_size + batch.visible_offset + slot] = index;
}
WGSL

// The depth prepass writes depth, the view-space normal, roughness and metalness, which SSAO, SSR and the
// depth pyramid use before the lit pass runs.
DEPTH_WGSL :: #string WGSL
@fragment
fn fs(in: Geometry_Out, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let m = materials[instances[in.instance].material];
    _ = material_alpha(m, in.uv);
    let n = surface_normal(in, m, front);
    let vn = normalize((frame.view * vec4<f32>(n, 0.0)).xyz);
    let mr = sample_linear(m.textures.y, in.uv * m.params2.yz);
    let roughness = clamp(m.params.y * mr.g, 0.02, 1.0);
    let metal = select(0.0, 0.5, m.params.x * mr.b > 0.5);
    // Alpha packs roughness (0 to 0.49) and whether the surface is metal (+0.5), for SSR.
    return vec4<f32>(vn * 0.5 + 0.5, roughness * 0.49 + metal);
}

// Shadow maps only need depth, and masked materials still cut holes.
@fragment
fn fs_shadow(in: Geometry_Out) {
    let m = materials[instances[in.instance].material];
    _ = material_alpha(m, in.uv);
}
WGSL

// Builds the depth pyramid: level 0 copies the depth buffer, each next level keeps the farthest
// (smallest, with reversed depth) value of the texels it covers.
HIZ_WGSL :: #string WGSL
@group(0) @binding(0) var source_depth: texture_depth_2d;
@group(0) @binding(1) var destination: texture_storage_2d<r32float, write>;

@compute @workgroup_size(8, 8)
fn copy(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(destination);
    if (id.x >= dims.x || id.y >= dims.y) {
        return;
    }
    let d = textureLoad(source_depth, vec2<i32>(id.xy), 0);
    textureStore(destination, vec2<i32>(id.xy), vec4<f32>(d, 0.0, 0.0, 0.0));
}
WGSL

HIZ_DOWN_WGSL :: #string WGSL
@group(0) @binding(0) var source: texture_2d<f32>;
@group(0) @binding(1) var destination: texture_storage_2d<r32float, write>;

@compute @workgroup_size(8, 8)
fn down(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = textureDimensions(destination);
    if (id.x >= dims.x || id.y >= dims.y) {
        return;
    }

    let src = vec2<i32>(textureDimensions(source));
    let base = vec2<i32>(id.xy) * 2;
    // Odd sizes: the last texel also covers the source's last row or column.
    let extra = vec2<i32>(select(0, 1, (src.x & 1) == 1 && i32(id.x) == i32(dims.x) - 1),
                          select(0, 1, (src.y & 1) == 1 && i32(id.y) == i32(dims.y) - 1));
    var d = 1.0;
    for (var y = 0; y <= 1 + extra.y; y++) {
        for (var x = 0; x <= 1 + extra.x; x++) {
            let p = min(base + vec2<i32>(x, y), src - 1);
            d = min(d, textureLoad(source, p, 0).r);
        }
    }
    textureStore(destination, vec2<i32>(id.xy), vec4<f32>(d, 0.0, 0.0, 0.0));
}
WGSL

// Assigns point and spot lights to the clusters (screen tiles split into depth slices) they touch.
CLUSTER_WGSL :: #string WGSL
struct Light {
    position: vec4<f32>,  // xyz, range
    color: vec4<f32>,     // rgb * intensity, kind (1 point, 2 spot)
    direction: vec4<f32>, // xyz (the way the light points), cos outer angle
    params: vec4<f32>,    // cos inner angle
}

const CLUSTER_MAX_LIGHTS: u32 = 64u;

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> lights: array<Light>;
@group(0) @binding(2) var<storage, read_write> cluster_lights: array<u32>;
@group(0) @binding(3) var<storage, read_write> cluster_counts: array<u32>;

fn slice_depth(k: f32) -> f32 {
    let near = frame.cluster_params.x;
    let far = frame.cluster_params.w;
    return near * pow(far / near, k / f32(frame.cluster_dims.z));
}

// A point of the view-space ray through an NDC position, at a view distance.
fn ray_at(ndc: vec2<f32>, distance: f32) -> vec3<f32> {
    let p = frame.inv_proj * vec4<f32>(ndc, 1.0, 1.0);
    let near_point = p.xyz / p.w;
    return near_point * (distance / -near_point.z);
}

@compute @workgroup_size(4, 4, 4)
fn main(@builtin(global_invocation_id) id: vec3<u32>) {
    let dims = frame.cluster_dims.xyz;
    if (any(id >= dims)) {
        return;
    }
    let cluster = id.x + id.y * dims.x + id.z * dims.x * dims.y;

    let lo_ndc = vec2<f32>(f32(id.x) / f32(dims.x), f32(id.y) / f32(dims.y)) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let hi_ndc = vec2<f32>(f32(id.x + 1u) / f32(dims.x), f32(id.y + 1u) / f32(dims.y)) * vec2<f32>(2.0, -2.0) + vec2<f32>(-1.0, 1.0);
    let z0 = slice_depth(f32(id.z));
    var z1 = slice_depth(f32(id.z + 1u));
    if (id.z + 1u == dims.z) {
        z1 = 1e6; // the last slice reaches to infinity
    }

    var lo = vec3<f32>(1e9);
    var hi = vec3<f32>(-1e9);
    for (var i = 0u; i < 8u; i++) {
        let ndc = vec2<f32>(select(lo_ndc.x, hi_ndc.x, (i & 1u) != 0u), select(lo_ndc.y, hi_ndc.y, (i & 2u) != 0u));
        let p = ray_at(ndc, select(z0, z1, (i & 4u) != 0u));
        lo = min(lo, p);
        hi = max(hi, p);
    }

    var n = 0u;
    let count = frame.cluster_dims.w;
    for (var l = 0u; l < count && n < CLUSTER_MAX_LIGHTS; l++) {
        let light = lights[l];
        let center = (frame.view * vec4<f32>(light.position.xyz, 1.0)).xyz;
        let closest = clamp(center, lo, hi);
        let d = closest - center;
        if (dot(d, d) <= light.position.w * light.position.w) {
            cluster_lights[cluster * CLUSTER_MAX_LIGHTS + n] = l;
            n++;
        }
    }
    cluster_counts[cluster] = n;
}
WGSL

// Forward shading: PBR with the sun's cascaded shadows, clustered point and spot lights, probe GI
// or sky ambient, SSAO and fog.
FORWARD_WGSL :: #string WGSL
struct Light {
    position: vec4<f32>,
    color: vec4<f32>,
    direction: vec4<f32>,
    params: vec4<f32>,
}

const CLUSTER_MAX_LIGHTS: u32 = 64u;

@group(2) @binding(0) var<storage, read> lights: array<Light>;
@group(2) @binding(1) var<storage, read> cluster_lights: array<u32>;
@group(2) @binding(2) var<storage, read> cluster_counts: array<u32>;
@group(2) @binding(3) var shadow_map: texture_depth_2d_array;
@group(2) @binding(4) var shadow_sampler: sampler_comparison;
@group(2) @binding(5) var ao_texture: texture_2d<f32>;
@group(2) @binding(6) var clamp_sampler: sampler;
@group(2) @binding(7) var ddgi_irradiance_map: texture_2d<f32>;
@group(2) @binding(8) var ddgi_depth_map: texture_2d<f32>;

fn cascade_of(view_depth: f32) -> u32 {
    var c = 0u;
    for (var i = 0u; i < 3u; i++) {
        if (view_depth > frame.cascade_splits[i]) {
            c = i + 1u;
        }
    }
    return c;
}

// A point on a Vogel disk: `count` points spread evenly over the unit disk, turned by `angle`.
fn vogel_disk(i: u32, count: u32, angle: f32) -> vec2<f32> {
    let r = sqrt((f32(i) + 0.5) / f32(count));
    let theta = f32(i) * 2.39996323 + angle;
    return vec2<f32>(cos(theta), sin(theta)) * r;
}

// Noise that changes from pixel to pixel without repeating patterns, to turn the sample disk.
fn interleaved_gradient_noise(frag: vec2<f32>) -> f32 {
    return fract(52.9829189 * fract(dot(frag, vec2<f32>(0.06711056, 0.00583715))));
}

const SHADOW_TAPS: u32 = 16u;
const BLOCKER_TAPS: u32 = 8u;

// How lit a point is in one cascade, from 0 to 1. The filter is sized in world units, so shadows
// are equally soft in every cascade, and it widens with the distance from the blocker: sharp where
// an object meets the ground, softer further out.
fn cascade_shadow(c: u32, world: vec3<f32>, n: vec3<f32>, angle: f32) -> f32 {
    let m = frame.cascades[c];
    let texel = frame.shadow_params.x;

    // World units per unit of shadow-map uv, and per unit of light depth.
    let world_per_uv = 2.0 / length(vec3<f32>(m[0][0], m[1][0], m[2][0]));
    let world_per_depth = 1.0 / length(vec3<f32>(m[0][2], m[1][2], m[2][2]));
    let world_per_texel = world_per_uv * texel;

    // Push the point off the surface along the normal by about a texel, more where the light grazes.
    let n_dot_l = saturate(dot(n, frame.sun_dir.xyz));
    let offset = n * world_per_texel * frame.shadow_params.z * 40.0 * (1.0 - n_dot_l + 0.2);
    let p = m * vec4<f32>(world + offset, 1.0);
    let uv = vec2<f32>(p.x * 0.5 + 0.5, 0.5 - p.y * 0.5);
    if (any(uv < vec2<f32>(0.0)) || any(uv > vec2<f32>(1.0)) || p.z > 1.0) {
        return 1.0;
    }

    let reference = p.z + frame.shadow_params.y;
    let softness = frame.shadow_params.w;

    // The sun's apparent size sets how fast the penumbra widens.
    let light_size = 0.012 * (0.5 + softness);
    let min_radius = world_per_texel * 1.25;
    let search = max(world_per_texel * 6.0, light_size * 2.0) / world_per_uv;

    // Find the average blocker between the point and the light.
    let size = vec2<f32>(textureDimensions(shadow_map));
    var blocker_sum = 0.0;
    var blockers = 0.0;
    for (var i = 0u; i < BLOCKER_TAPS; i++) {
        let tap = clamp(uv + vogel_disk(i, BLOCKER_TAPS, angle) * search, vec2<f32>(0.0), vec2<f32>(0.9999));
        let d = textureLoad(shadow_map, vec2<i32>(tap * size), i32(c), 0);
        if (d > reference) {
            blocker_sum += d;
            blockers += 1.0;
        }
    }

    if (blockers == 0.0) {
        return 1.0;
    }

    let gap = max(blocker_sum / blockers - reference, 0.0) * world_per_depth;
    let radius_world = clamp(gap * light_size * 2.0, min_radius, world_per_texel * 24.0);
    let radius = radius_world / world_per_uv;

    var lit = 0.0;
    for (var i = 0u; i < SHADOW_TAPS; i++) {
        lit += textureSampleCompareLevel(shadow_map, shadow_sampler, uv + vogel_disk(i, SHADOW_TAPS, angle) * radius, c, reference);
    }
    return lit / f32(SHADOW_TAPS);
}

// How lit a point is by the sun, from 0 to 1, fading from one cascade into the next near the split.
fn sun_shadow(world: vec3<f32>, n: vec3<f32>, view_depth: f32, frag: vec2<f32>) -> f32 {
    if (frame.sun_color.w == 0.0) {
        return 1.0;
    }

    let c = cascade_of(view_depth);
    let angle = interleaved_gradient_noise(frag) * 6.2831853;
    var lit = cascade_shadow(c, world, n, angle);

    if (c < 3u) {
        let end = frame.cascade_splits[c];
        let start = select(0.0, frame.cascade_splits[c - 1u], c > 0u);
        let fade = saturate((view_depth - mix(start, end, 0.85)) / max((end - start) * 0.15, 0.0001));
        if (fade > 0.0) {
            lit = mix(lit, cascade_shadow(c + 1u, world, n, angle), fade);
        }
    }

    return lit;
}

fn probe_index(p: vec3<u32>) -> u32 {
    return p.x + p.y * frame.ddgi_counts.x + p.z * frame.ddgi_counts.x * frame.ddgi_counts.y;
}

// Where a probe's octahedral tile is in an atlas whose tiles are `size` texels plus a border.
fn probe_uv(index: u32, dir: vec3<f32>, size: f32, atlas: vec2<f32>) -> vec2<f32> {
    let per_row = frame.ddgi_counts.x * frame.ddgi_counts.y;
    let tile = vec2<f32>(f32(index % per_row), f32(index / per_row)) * (size + 2.0);
    return (tile + 1.0 + oct_encode(dir) * size) / atlas;
}

fn ddgi_irradiance(world: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let spacing = frame.ddgi_origin.w;
    let counts = frame.ddgi_counts.xyz;
    let biased = world + (n * 0.2 + v * 0.8) * spacing * 0.25;
    let grid = (biased - frame.ddgi_origin.xyz) / spacing;
    let base = vec3<u32>(clamp(floor(grid), vec3<f32>(0.0), vec3<f32>(counts) - 2.0));
    let alpha = clamp(grid - vec3<f32>(base), vec3<f32>(0.0), vec3<f32>(1.0));
    let irradiance_size = vec2<f32>(textureDimensions(ddgi_irradiance_map));
    let depth_size = vec2<f32>(textureDimensions(ddgi_depth_map));

    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let offset = vec3<u32>(i & 1u, (i >> 1u) & 1u, (i >> 2u) & 1u);
        let probe = min(base + offset, counts - 1u);
        let probe_pos = frame.ddgi_origin.xyz + vec3<f32>(probe) * spacing;
        let to_probe = probe_pos - world;
        let distance = max(length(to_probe), 1e-4);
        let dir = to_probe / distance;
        let tri = mix(vec3<f32>(1.0) - alpha, alpha, vec3<f32>(offset));
        var w = (dot(dir, n) + 1.0) * 0.5;
        w = w * w + 0.2;

        let index = probe_index(probe);
        let biased_to_probe = probe_pos - biased;
        let biased_distance = length(biased_to_probe);
        let moments = textureSampleLevel(ddgi_depth_map, clamp_sampler, probe_uv(index, -biased_to_probe / max(biased_distance, 1e-4), 14.0, depth_size), 0.0).xy;
        if (biased_distance > moments.x) {
            let variance = abs(moments.y - moments.x * moments.x);
            let d = biased_distance - moments.x;
            let chebyshev = variance / (variance + d * d);
            w *= max(chebyshev * chebyshev * chebyshev, 0.0);
        }
        w = max(w, 1e-6) * tri.x * tri.y * tri.z;

        let irradiance = textureSampleLevel(ddgi_irradiance_map, clamp_sampler, probe_uv(index, n, 6.0, irradiance_size), 0.0).rgb;
        sum += irradiance * w;
        weights += w;
    }
    return sum / max(weights, 1e-6);
}

fn ambient_light(world: vec3<f32>, n: vec3<f32>, v: vec3<f32>) -> vec3<f32> {
    let sky = mix(frame.ground.rgb, frame.sky_top.rgb, n.y * 0.5 + 0.5) * 0.6 + frame.sky_horizon.rgb * 0.4;
    if (frame.ddgi_counts.w != 0u && frame.effects.z > 0.0) {
        return mix(sky, ddgi_irradiance(world, n, v), frame.effects.z);
    }
    return sky;
}

fn cluster_of(frag: vec4<f32>, view_depth: f32) -> u32 {
    let dims = frame.cluster_dims.xyz;
    let tile = min(vec2<u32>(frag.xy * frame.screen.zw * vec2<f32>(dims.xy)), dims.xy - 1u);
    let slice = u32(clamp(log(max(view_depth, frame.cluster_params.x)) * frame.cluster_params.y + frame.cluster_params.z, 0.0, f32(dims.z - 1u)));
    return tile.x + tile.y * dims.x + slice * dims.x * dims.y;
}

fn shade(in: Geometry_Out, front: bool, frag: vec4<f32>) -> vec4<f32> {
    let m = materials[instances[in.instance].material];
    let suv = in.uv * m.params2.yz;
    let base = material_alpha(m, in.uv);
    let mr = sample_linear(m.textures.y, suv);
    let occlusion_map = sample_linear(m.textures.w, suv).r;
    let emissive_map = sample_srgb(m.textures2.x, suv).rgb;
    let n = surface_normal(in, m, front);

    let albedo = base.rgb;
    let metallic = saturate(m.params.x * mr.b);
    let roughness = clamp(m.params.y * mr.g, 0.02, 1.0);
    let emissive = m.emissive.rgb * emissive_map;

    if ((u32(m.params2.w) & MATERIAL_UNLIT) != 0u) {
        return vec4<f32>(albedo + emissive, base.a);
    }

    let to_eye = frame.camera_pos.xyz - in.world;
    let v = normalize(to_eye);
    let view_depth = -(frame.view * vec4<f32>(in.world, 1.0)).z;

    var color = vec3<f32>(0.0);

    // The sun.
    var shadow = 1.0;
    if (frame.sun_dir.w > 0.0) {
        shadow = sun_shadow(in.world, n, view_depth, frag.xy);
        color += brdf(n, v, frame.sun_dir.xyz, albedo, metallic, roughness) * frame.sun_color.rgb * shadow;
    }

    // Clustered lights.
    let cluster = cluster_of(frag, view_depth);
    let count = cluster_counts[cluster];
    for (var i = 0u; i < count; i++) {
        let light = lights[cluster_lights[cluster * CLUSTER_MAX_LIGHTS + i]];
        let to_light = light.position.xyz - in.world;
        let d2 = dot(to_light, to_light);
        let l = to_light * inverseSqrt(max(d2, 1e-8));
        var attenuation = distance_falloff(d2, light.position.w);
        if (light.color.w > 1.5) {
            let cos_angle = dot(-l, light.direction.xyz);
            attenuation *= smoothstep(light.direction.w, light.params.x, cos_angle);
        }
        color += brdf(n, v, l, albedo, metallic, roughness) * light.color.rgb * attenuation;
    }

    // Ambient: probes or sky, darkened by SSAO and the occlusion map.
    let uv = frag.xy * frame.screen.zw;
    let ssao = textureSampleLevel(ao_texture, clamp_sampler, uv, 0.0).r;
    let ao = mix(1.0, ssao, frame.effects.x) * mix(1.0, occlusion_map, m.params.w);
    let n_dot_v = max(dot(n, v), 1e-4);
    let f0 = mix(vec3<f32>(0.04), albedo, metallic);
    let kd = (vec3<f32>(1.0) - fresnel_roughness(f0, n_dot_v, roughness)) * (1.0 - metallic);
    let irradiance = ambient_light(in.world, n, v) * frame.sky_horizon.w;
    color += kd * albedo * irradiance * ao;

    // Specular ambient from the sky (SSR replaces it where it finds a hit).
    let r = reflect(-v, n);
    let env = sky_color(frame, r, false) * mix(1.0, 0.35, roughness) * frame.sky_horizon.w;
    color += env * env_brdf(f0, n_dot_v, roughness) * ao;

    color += emissive;

    // Height fog.
    if (frame.effects.w > 0.0) {
        let distance = length(to_eye);
        let fog = 1.0 - exp(-distance * frame.effects.w * exp(-max(in.world.y, 0.0) * 0.08));
        color = mix(color, sky_color(frame, -v, false), saturate(fog));
    }

    switch (frame.debug.x) {
        case 1u: { color = albedo; }
        case 2u: { color = n * 0.5 + 0.5; }
        case 3u: { color = vec3<f32>(ao); }
        case 4u: { color = irradiance; }
        case 5u: {
            let tints = array<vec3<f32>, 4>(vec3<f32>(1.0, 0.3, 0.3), vec3<f32>(0.3, 1.0, 0.3), vec3<f32>(0.3, 0.3, 1.0), vec3<f32>(1.0, 1.0, 0.3));
            color = tints[cascade_of(view_depth)] * (shadow * 0.7 + 0.3);
        }
        case 6u: { color = mix(vec3<f32>(0.0, 0.0, 0.3), vec3<f32>(1.0, 0.2, 0.0), saturate(f32(count) / 16.0)); }
        default: {}
    }

    return vec4<f32>(color, base.a);
}

@fragment
fn fs(in: Geometry_Out, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    return shade(in, front, in.clip);
}

// Blended surfaces: premultiplied alpha.
@fragment
fn fs_blend(in: Geometry_Out, @builtin(front_facing) front: bool) -> @location(0) vec4<f32> {
    let c = shade(in, front, in.clip);
    return vec4<f32>(c.rgb * c.a, c.a);
}
WGSL

// The sky behind everything: drawn where the depth buffer is still clear.
SKY_WGSL :: #string WGSL
@group(0) @binding(0) var<uniform> frame: Frame;

struct Sky_Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) ndc: vec2<f32>,
}

@vertex
fn vs(@builtin(vertex_index) i: u32) -> Sky_Out {
    let p = vec2<f32>(f32((i << 1u) & 2u), f32(i & 2u)) * 2.0 - 1.0;
    var out: Sky_Out;
    out.clip = vec4<f32>(p, 0.0, 1.0);
    out.ndc = p;
    return out;
}

@fragment
fn fs(in: Sky_Out) -> @location(0) vec4<f32> {
    let far = frame.inv_view_proj * vec4<f32>(in.ndc, 1e-6, 1.0);
    let dir = normalize(far.xyz / far.w - frame.camera_pos.xyz);
    return vec4<f32>(sky_color(frame, dir, true), 1.0);
}
WGSL
