// Real-time global illumination with irradiance probes (DDGI): a grid of probes over the scene
// traces rays in a compute shader against BVHs of the scene's meshes, and blends what they see
// into small octahedral textures of irradiance and of distance (mean and mean square, for a
// visibility test that stops light leaking through walls). Lit surfaces sample the eight probes
// around them. Each frame a slice of the probes is updated; hits are lit by the sun (with a shadow
// ray), the lights and the probes themselves, so light bounces again every frame.
//
// It runs on any WebGPU device, including browsers: it needs only compute shaders and storage
// buffers, no ray-tracing hardware.

GI_IRRADIANCE_SIZE :: 6; // interior texels per probe side; tiles have a one-texel border
GI_DEPTH_SIZE :: 14;
GI_MAX_TRIANGLES :: 1_000_000;

Gi_State :: struct {
    version: s64; // bumps when textures or buffers are recreated, so bind groups follow

    origin: Vec3;
    spacing: float;
    counts: [3] s32;
    total: s32;
    next_probe: s32;
    ready: bool;
    full_update: bool; // the next update covers every probe (after the grid changed)
    inputs_key: u64; // what the probes' light follows from (`gi_inputs_key`), and the updates traced since it changed
    updates: s64;
    frame: u32;
    probes_this_frame: s32;
    rays: s32;

    irradiance: Gpu_Texture;
    irradiance_next: Gpu_Texture;
    depth: Gpu_Texture;
    depth_next: Gpu_Texture;

    nodes: [..] Bvh_Node; // every mesh's BVH, then the instances' BVH
    triangles: [..] Vec4; // three corners per triangle, mesh space; w of the first: material
    mesh_roots: [..] u32; // by mesh slot; NO_TEXTURE when the mesh has none
    mesh_tri_base: [..] u32;
    mesh_version: s64 = -1; // the scene rebuild the mesh BVHs were made from
    instances: [..] Gi_Instance;
    tlas_root: u32;
    blas_node_count: s64;

    node_buffer: Gpu_Buffer;
    triangle_buffer: Gpu_Buffer;
    instance_buffer: Gpu_Buffer;
    ray_buffer: Gpu_Buffer;
    uniform_buffer: Gpu_Buffer;

    trace_pipeline: WGPUComputePipeline;
    irradiance_pipeline: WGPUComputePipeline;
    depth_pipeline: WGPUComputePipeline;
    trace_layout: WGPUBindGroupLayout;
    blend_layout: WGPUBindGroupLayout;
    trace_group: WGPUBindGroup;
    irradiance_group: WGPUBindGroup;
    depth_group: WGPUBindGroup;
    built_key: s64 = -1;
    last_ray_growths: s64;

    stats: Gi_Stats;
}

Gi_Stats :: struct {
    probes: s64;
    probes_updated: s64; // this frame
    rays: s64; // this frame
    triangles: s64;
    tlas_builds: s64;
    blas_builds: s64;
}

// An instance as the tracer sees it, as WGSL's `Gi_Instance`.
Gi_Instance :: struct {
    world_to_mesh: [16] float;
    mesh_to_world: [16] float;
    root: u32;
    material: u32;
    pad0: u32;
    pad1: u32;
}

Gi_Uniform :: struct {
    rotation: [16] float;
    origin: Vec4; // w: spacing
    counts: [4] u32; // x, y, z, total
    params: [4] u32; // rays per probe, first probe, probes this frame, tlas root
    params2: Vec4; // hysteresis, max ray distance, ready
}

free :: (gi: *Gi_State) {
    release(*gi.irradiance);
    release(*gi.irradiance_next);
    release(*gi.depth);
    release(*gi.depth_next);
    release(*gi.node_buffer);
    release(*gi.triangle_buffer);
    release(*gi.instance_buffer);
    release(*gi.ray_buffer);
    release(*gi.uniform_buffer);
    array_free(gi.nodes);
    array_free(gi.triangles);
    array_free(gi.mesh_roots);
    array_free(gi.mesh_tri_base);
    array_free(gi.instances);
}

create_gi_pipelines :: (r: *Renderer) {
    gpu := *r.gpu;
    gi := *r.gi;
    C :: WGPUShaderStage.Compute;

    gi.trace_layout = create_layout(gpu, "gi trace",
        bind(0, .UNIFORM, C),
        bind(1, .UNIFORM, C),
        bind(2, .STORAGE_READ, C),
        bind(3, .STORAGE_READ, C),
        bind(4, .STORAGE_READ, C),
        bind(5, .STORAGE_READ, C),
        bind(6, .STORAGE_READ, C),
        bind(7, .STORAGE, C),
        bind(8, .TEXTURE, C),
        bind(9, .TEXTURE, C),
        bind(10, .SAMPLER, C));
    gi.blend_layout = create_layout(gpu, "gi blend",
        bind(0, .UNIFORM, C),
        bind(1, .STORAGE_READ, C),
        bind(2, .TEXTURE_UNFILTERABLE, C),
        bind(3, .STORAGE_TEXTURE_WRITE, C, format = .RGBA16Float));

    gi.trace_pipeline = compute_pipeline(r, tprint("%\n%\n%", COMMON_WGSL, GI_COMMON_WGSL, GI_TRACE_WGSL), "trace_probes", gi.trace_layout, "gi trace");
    blend_code := tprint("%\n%\n%", COMMON_WGSL, GI_COMMON_WGSL, GI_BLEND_WGSL);

    gi.irradiance_pipeline = compute_pipeline(r, blend_code, "blend_irradiance", gi.blend_layout, "gi irradiance");
    gi.depth_pipeline = compute_pipeline(r, blend_code, "blend_depth", gi.blend_layout, "gi depth");
}

release_gi_pipelines :: (r: *Renderer) {
    gi := *r.gi;
    for WGPUComputePipeline.[gi.trace_pipeline, gi.irradiance_pipeline, gi.depth_pipeline] if it wgpuComputePipelineRelease(it);
    for WGPUBindGroupLayout.[gi.trace_layout, gi.blend_layout] if it wgpuBindGroupLayoutRelease(it);
}

add_gi_passes :: (r: *Renderer) {
    if r.settings.gi add_pass(*r.graph, "gi probes", gi_pass, r, side_effects = true);
}

// The textures lit surfaces sample: the probes' when GI has run, else neutral ones.
gi_views :: (r: *Renderer) -> irradiance: WGPUTextureView, depth: WGPUTextureView {
    if r.gi.irradiance.view return r.gi.irradiance.view, r.gi.depth.view;
    return r.black.view, r.black.view;
}

release_gi_bind_groups :: (r: *Renderer) {
    gi := *r.gi;
    for *WGPUBindGroup.[gi.trace_group, gi.irradiance_group, gi.depth_group] if it.* wgpuBindGroupRelease(it.*);

    gi.trace_group = null;
    gi.irradiance_group = null;
    gi.depth_group = null;
}

create_gi_bind_groups :: (r: *Renderer) {
    gi := *r.gi;
    gpu := *r.gpu;

    if !gi.irradiance.view || !gi.node_buffer.buffer return;

    gi.trace_group = create_bind_group(gpu, gi.trace_layout, .[
        .{ slot = 0, buffer = r.frame_buffer.buffer },
        .{ slot = 1, buffer = gi.uniform_buffer.buffer },
        .{ slot = 2, buffer = gi.node_buffer.buffer },
        .{ slot = 3, buffer = gi.triangle_buffer.buffer },
        .{ slot = 4, buffer = gi.instance_buffer.buffer },
        .{ slot = 5, buffer = r.scene.material_buffer.buffer },
        .{ slot = 6, buffer = r.light_buffer.buffer },
        .{ slot = 7, buffer = gi.ray_buffer.buffer },
        .{ slot = 8, view = gi.irradiance.view },
        .{ slot = 9, view = gi.depth.view },
        .{ slot = 10, sampler = r.samplers.linear_clamp },
    ], "gi trace");

    gi.irradiance_group = create_bind_group(gpu, gi.blend_layout, .[
        .{ slot = 0, buffer = gi.uniform_buffer.buffer },
        .{ slot = 1, buffer = gi.ray_buffer.buffer },
        .{ slot = 2, view = gi.irradiance.view },
        .{ slot = 3, view = gi.irradiance_next.view },
    ], "gi irradiance");

    gi.depth_group = create_bind_group(gpu, gi.blend_layout, .[
        .{ slot = 0, buffer = gi.uniform_buffer.buffer },
        .{ slot = 1, buffer = gi.ray_buffer.buffer },
        .{ slot = 2, view = gi.depth.view },
        .{ slot = 3, view = gi.depth_next.view },
    ], "gi depth");
}

// Fits the probe grid to the scene, rebuilds acceleration structures and uploads this frame's
// work. Runs before the frame's buffers are uploaded.
update_gi :: (r: *Renderer, game: *Game) {
    gi := *r.gi;
    s := *r.settings;

    gi.probes_this_frame = 0;
    gi.stats.probes_updated = 0;
    gi.stats.rays = 0;
    if !s.gi return;

    // While what they see stays the same, probes keep the light they converged to, wherever the camera goes.
    key := gi_inputs_key(r);

    if key != gi.inputs_key {
        gi.inputs_key = key;
        gi.updates = 0;
    }

    r.gi_settled = gi.total > 0 && gi.updates >= gi_settle_frames(r);

    if r.gi_settled return;

    scene := *r.scene;
    if !scene.instances.count || is_empty(scene.bounds) return;

    profile_zone("gi update");
    gpu := *r.gpu;

    // What the probes write follows from the scene (and their rays turn every frame), so it is
    // not part of the frame's hash: settling must not change it.
    hashing := gpu.hashing;

    gpu.hashing = false;
    defer gpu.hashing = hashing;

    // The grid: probes `spacing` apart over the scene's bounds, widened until within budget.
    bounds := inflate(scene.bounds, s.gi_spacing * 0.5);
    spacing := s.gi_spacing;
    counts: [3] s32;

    while true {
        size := bounds.max - bounds.min;
        for 0..2 counts[it] = clamp(cast(s32) ceil(size.e[it] / spacing) + 1, 2, 64);
        if counts[0] * counts[1] * counts[2] <= s.gi_max_probes break;
        spacing *= 1.25;
    }

    origin := bounds.min;
    total := counts[0] * counts[1] * counts[2];

    if total != gi.total || counts[0] != gi.counts[0] || counts[1] != gi.counts[1] || spacing != gi.spacing || length(origin - gi.origin) > spacing * 0.5 {
        gi.counts = counts;
        gi.total = total;
        gi.spacing = spacing;
        gi.origin = origin;
        gi.next_probe = 0;
        gi.full_update = true;
        create_gi_textures(r);
    }

    // New probes hold no light, so they are traced even for an app that wants no refinement now.
    if !r.refine && !gi.full_update return;

    build_gi_bvhs(r, game);

    gi.rays = clamp(s.gi_rays, 16, 256);
    per_frame := ifx gi.full_update then gi.total else min(gi.total, max(s.gi_probes_per_frame, 1));

    gi.probes_this_frame = per_frame;

    uniform: Gi_Uniform;

    gi.frame += 1;
    rotation := random_rotation(gi.frame);

    uniform.rotation = rotation.e;
    uniform.origin = .{ origin.x, origin.y, origin.z, spacing };
    uniform.counts = .[cast(u32) counts[0], cast(u32) counts[1], cast(u32) counts[2], cast(u32) total];
    uniform.params = .[cast(u32) gi.rays, cast(u32) gi.next_probe, cast(u32) per_frame, gi.tlas_root];
    uniform.params2 = .{ ifx gi.full_update then 0 else s.gi_hysteresis, spacing * 2.5, cast(float) gi.ready, 0 };
    upload_value(gpu, *gi.uniform_buffer, *uniform, .Uniform, "gi");

    ensure(gpu, *gi.ray_buffer, cast(u64) (per_frame * gi.rays * 16), .Storage, "gi rays");

    if gi.ray_buffer.growths != gi.last_ray_growths {
        gi.last_ray_growths = gi.ray_buffer.growths;
        gi.version += 1;
    }

    gi.next_probe = (gi.next_probe + per_frame) % gi.total;
    gi.updates += 1;
    gi.stats.probes = total;
    gi.stats.probes_updated = per_frame;
    gi.stats.rays = per_frame * gi.rays;
}

// A hash of what the trace and blend passes read: the grid's settings, the geometry, where the
// instances in the hierarchy are and their materials, the lights, the sun and the sky. Nothing of
// the camera.
gi_inputs_key :: (r: *Renderer) -> u64 {
    s := *r.settings;
    f := *r.frame;
    scene := *r.scene;

    h: u64 = HASH_SEED;

    fold :: (value: $T) #expand {
        copy := value;
        h = hash_bytes(h, *copy, size_of(T));
    }

    fold(s.gi_spacing);
    fold(s.gi_max_probes);
    fold(s.gi_rays);
    fold(s.gi_probes_per_frame);
    fold(s.gi_hysteresis);

    fold(scene.stats.rebuilds); // the meshes
    fold(scene.bounds.min);
    fold(scene.bounds.max);

    for inst: scene.instances {
        if inst.flags & INSTANCE_BLENDED continue;

        fold(scene.batch_meshes[inst.batch]);
        fold(inst.model);
        fold(inst.material);
    }

    h = hash_bytes(h, scene.materials.data, cast(u64) (scene.materials.count * size_of(Gpu_Material)));
    h = hash_bytes(h, r.lights.data, cast(u64) (r.lights.count * size_of(Gpu_Light)));

    // The alpha of the sun's colour and of the sky's top is about shadow maps and exposure.
    fold(f.sun_dir);
    fold(f.sun_color.x);
    fold(f.sun_color.y);
    fold(f.sun_color.z);
    fold(f.sky_top.x);
    fold(f.sky_top.y);
    fold(f.sky_top.z);
    fold(f.sky_horizon); // its alpha is the ambient strength
    fold(f.ground);

    return h;
}

// Fills in the frame constants the lit pass reads.
gi_frame :: (r: *Renderer, f: *Frame_Uniform) {
    gi := *r.gi;
    f.ddgi_origin = .{ gi.origin.x, gi.origin.y, gi.origin.z, gi.spacing };
    ready := r.settings.gi && gi.ready && gi.irradiance.view != null;
    f.ddgi_counts = .[cast(u32) gi.counts[0], cast(u32) gi.counts[1], cast(u32) gi.counts[2], cast(u32) ready];
}

gi_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    gi := *r.gi;

    if !gi.probes_this_frame || !gi.trace_group return;

    pass := wgpuCommandEncoderBeginComputePass(encoder, null);

    wgpuComputePassEncoderSetPipeline(pass, gi.trace_pipeline);
    wgpuComputePassEncoderSetBindGroup(pass, 0, gi.trace_group, 0, null);
    wgpuComputePassEncoderDispatchWorkgroups(pass, cast(u32) (gi.probes_this_frame * gi.rays + 63) / 64, 1, 1);

    // Every probe's tile is written each frame: updated ones blend new rays in, the rest copy.
    wgpuComputePassEncoderSetPipeline(pass, gi.irradiance_pipeline);
    wgpuComputePassEncoderSetBindGroup(pass, 0, gi.irradiance_group, 0, null);
    wgpuComputePassEncoderDispatchWorkgroups(pass, cast(u32) gi.total, 1, 1);

    wgpuComputePassEncoderSetPipeline(pass, gi.depth_pipeline);
    wgpuComputePassEncoderSetBindGroup(pass, 0, gi.depth_group, 0, null);
    wgpuComputePassEncoderDispatchWorkgroups(pass, cast(u32) gi.total, 1, 1);
    wgpuComputePassEncoderEnd(pass);
    wgpuComputePassEncoderRelease(pass);

    copy_whole(encoder, *gi.irradiance_next, *gi.irradiance);
    copy_whole(encoder, *gi.depth_next, *gi.depth);

    gi.ready = true;
    gi.full_update = false;
}

#scope_module

copy_whole :: (encoder: WGPUCommandEncoder, from: *Gpu_Texture, to: *Gpu_Texture) {
    source: WGPUTexelCopyTextureInfo;
    source.texture = from.texture;
    source.aspect = .All;
    destination: WGPUTexelCopyTextureInfo;
    destination.texture = to.texture;
    destination.aspect = .All;
    extent := WGPUExtent3D.{ cast(u32) from.width, cast(u32) from.height, 1 };

    wgpuCommandEncoderCopyTextureToTexture(encoder, *source, *destination, *extent);
}

create_gi_textures :: (r: *Renderer) {
    gi := *r.gi;
    gpu := *r.gpu;

    release(*gi.irradiance);
    release(*gi.irradiance_next);
    release(*gi.depth);
    release(*gi.depth_next);

    per_row := gi.counts[0] * gi.counts[1];
    rows := gi.counts[2];
    iw := per_row * (GI_IRRADIANCE_SIZE + 2);
    ih := rows * (GI_IRRADIANCE_SIZE + 2);
    dw := per_row * (GI_DEPTH_SIZE + 2);
    dh := rows * (GI_DEPTH_SIZE + 2);

    sampled := WGPUTextureUsage.TextureBinding | .CopyDst;
    written := WGPUTextureUsage.StorageBinding | .CopySrc;

    gi.irradiance = create_texture(gpu, iw, ih, .RGBA16Float, sampled, label = "gi irradiance");
    gi.irradiance_next = create_texture(gpu, iw, ih, .RGBA16Float, written, label = "gi irradiance next");
    gi.depth = create_texture(gpu, dw, dh, .RGBA16Float, sampled, label = "gi depth");
    gi.depth_next = create_texture(gpu, dw, dh, .RGBA16Float, written, label = "gi depth next");
    gi.ready = false;
    gi.version += 1;
}

// Mesh BVHs follow the scene's mesh buffers; the instance BVH is rebuilt every update.
build_gi_bvhs :: (r: *Renderer, game: *Game) {
    gi := *r.gi;
    scene := *r.scene;
    gpu := *r.gpu;

    if gi.mesh_version != scene.stats.rebuilds {
        gi.mesh_version = scene.stats.rebuilds;
        array_reset_keeping_memory(*gi.nodes);
        array_reset_keeping_memory(*gi.triangles);
        array_resize(*gi.mesh_roots, scene.meshes.count, initialize = false);
        array_resize(*gi.mesh_tri_base, scene.meshes.count, initialize = false);

        for *slot, mesh_index: scene.meshes {
            gi.mesh_roots[mesh_index] = NO_TEXTURE;
            if slot.batch_count == 0 continue;

            triangle_count := slot.index_count / 3;
            if triangle_count == 0 || gi.triangles.count / 3 + triangle_count > GI_MAX_TRIANGLES continue;

            boxes := NewArray(triangle_count, Aabb3,, temp);
            corners := NewArray(triangle_count * 3, Vec3,, temp);

            for t: 0..cast(s64) triangle_count - 1 {
                box: Aabb3;

                for k: 0..2 {
                    index := scene.indices[slot.first_index + t * 3 + k];
                    p := scene.vertices[slot.first_vertex + index].position;
                    corners[t * 3 + k] = p;
                    box = merge(box, p);
                }

                boxes[t] = inflate(box, 1.0e-4);
            }

            order: [..] u32;
            order.allocator = temp;
            root := build_bvh(*gi.nodes, boxes, *order);

            // Triangles in leaf order, so leaves refer to contiguous ranges. Leaves of this mesh
            // index from its own base.
            base := cast(u32) (gi.triangles.count / 3);

            gi.mesh_tri_base[mesh_index] = base;

            for order {
                for k: 0..2 {
                    p := corners[it * 3 + k];
                    array_add(*gi.triangles, .{ p.x, p.y, p.z, 0 });
                }
            }

            // Make leaf ranges global.
            for n: cast(s64) root..gi.nodes.count - 1 {
                node := *gi.nodes[n];
                if node.count node.first += base;
            }

            gi.mesh_roots[mesh_index] = root;
            gi.stats.blas_builds += 1;
        }

        gi.blas_node_count = gi.nodes.count;
        gi.stats.triangles = gi.triangles.count / 3;

        if !gi.triangles.count array_add(*gi.triangles, .{}, .{}, .{});

        upload(gpu, *gi.triangle_buffer, gi.triangles, .Storage, "gi triangles");
    }

    // The instance BVH, appended after the meshes' nodes.
    gi.nodes.count = gi.blas_node_count;
    array_reset_keeping_memory(*gi.instances);

    boxes: [..] Aabb3;
    boxes.allocator = frame_allocator(r.frame_memory);

    for inst: scene.instances {
        if inst.flags & INSTANCE_BLENDED continue;

        mesh := scene.batch_meshes[inst.batch];
        if mesh < 0 || mesh >= gi.mesh_roots.count || gi.mesh_roots[mesh] == NO_TEXTURE continue;

        // One entry per mesh instance: batches of the same instance share the mesh BVH, so only
        // the first batch adds it.
        slot := *scene.meshes[mesh];
        if cast(s32) inst.batch != slot.first_batch continue;

        model: Mat4;

        memcpy(*model, inst.model.data, 64);
        inverse_model := inverse(model);

        g: Gi_Instance;
        g.world_to_mesh = inverse_model.e;
        g.mesh_to_world = inst.model;
        g.root = gi.mesh_roots[mesh];
        g.material = inst.material;
        array_add(*gi.instances, g);

        s := inst.sphere;

        array_add(*boxes, from_center_half_extents(Aabb3, .{ s.x, s.y, s.z }, .{ s.w, s.w, s.w }));
    }

    order: [..] u32;
    order.allocator = frame_allocator(r.frame_memory);

    if gi.instances.count {
        gi.tlas_root = build_bvh(*gi.nodes, boxes, *order);
        // Leaves index instances through `order`: reorder the instances to match.
        reordered := NewArray(gi.instances.count, Gi_Instance,, frame_allocator(r.frame_memory));
        for order reordered[it_index] = gi.instances[it];
        for reordered gi.instances[it_index] = it;
    } else {
        gi.tlas_root = cast(u32) gi.nodes.count;
        array_add(*gi.nodes, .{ count = 0, first = 0 });
        empty: Gi_Instance;
        array_add(*gi.instances, empty);
    }

    gi.stats.tlas_builds += 1;
    upload(gpu, *gi.node_buffer, gi.nodes, .Storage, "gi nodes");
    upload(gpu, *gi.instance_buffer, gi.instances, .Storage, "gi instances");

    key := gi.node_buffer.growths * 1000 + gi.triangle_buffer.growths * 100 + gi.instance_buffer.growths;
    if key != gi.built_key {
        gi.built_key = key;
        gi.version += 1;
    }
}

random_rotation :: (frame: u32) -> Mat4 {
    // A rotation from a hashed frame number: an axis on the sphere and an angle.
    h := frame * 2654435761;
    a := cast(float) (h & 0xFFFF) / 65535.0;
    b := cast(float) ((h >> 16) & 0xFFFF) / 65535.0;
    c := cast(float) ((frame * 40503) & 0xFFFF) / 65535.0;

    z := a * 2 - 1;
    rr := sqrt(max(1 - z * z, 0));
    phi := b * TAU;
    axis := Vec3.{ rr * cos(phi), rr * sin(phi), z };

    return transform_matrix(.{ rotation = quat_axis_angle(axis, c * TAU) });
}

GI_COMMON_WGSL :: #string WGSL
struct Gi {
    rotation: mat4x4<f32>,
    origin: vec4<f32>,
    counts: vec4<u32>,
    params: vec4<u32>,  // rays, first probe, probes this frame, tlas root
    params2: vec4<f32>, // hysteresis, max distance, ready
}

const IRRADIANCE_SIZE: u32 = 6u;
const DEPTH_SIZE: u32 = 14u;

fn probe_position(gi: Gi, index: u32) -> vec3<f32> {
    let x = index % gi.counts.x;
    let y = (index / gi.counts.x) % gi.counts.y;
    let z = index / (gi.counts.x * gi.counts.y);
    return gi.origin.xyz + vec3<f32>(f32(x), f32(y), f32(z)) * gi.origin.w;
}

// The i-th of n directions spread evenly over the sphere.
fn spherical_fibonacci(i: f32, n: f32) -> vec3<f32> {
    let phi = 2.0 * PI * fract(i * 0.6180339887);
    let cos_theta = 1.0 - (2.0 * i + 1.0) / n;
    let sin_theta = sqrt(saturate(1.0 - cos_theta * cos_theta));
    return vec3<f32>(cos(phi) * sin_theta, sin(phi) * sin_theta, cos_theta);
}

fn ray_direction(gi: Gi, ray: u32) -> vec3<f32> {
    return normalize((gi.rotation * vec4<f32>(spherical_fibonacci(f32(ray), f32(gi.params.x)), 0.0)).xyz);
}

// Which probe the n-th updated probe of this frame is.
fn updated_probe(gi: Gi, n: u32) -> u32 {
    return (gi.params.y + n) % gi.counts.w;
}

// Whether a probe is updated this frame, and as which one.
fn update_slot(gi: Gi, probe: u32) -> i32 {
    let n = (probe + gi.counts.w - gi.params.y) % gi.counts.w;
    if (n < gi.params.z) {
        return i32(n);
    }
    return -1;
}
WGSL

GI_TRACE_WGSL :: #string WGSL
struct Node {
    lo: vec3<f32>,
    first: u32,
    hi: vec3<f32>,
    count: u32,
}

struct Gi_Instance {
    world_to_mesh: mat4x4<f32>,
    mesh_to_world: mat4x4<f32>,
    root: u32,
    material: u32,
    pad0: u32,
    pad1: u32,
}

struct Light {
    position: vec4<f32>,
    color: vec4<f32>,
    direction: vec4<f32>,
    params: vec4<f32>,
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<uniform> gi: Gi;
@group(0) @binding(2) var<storage, read> nodes: array<Node>;
@group(0) @binding(3) var<storage, read> triangles: array<vec4<f32>>;
@group(0) @binding(4) var<storage, read> gi_instances: array<Gi_Instance>;
@group(0) @binding(5) var<storage, read> materials: array<Material>;
@group(0) @binding(6) var<storage, read> lights: array<Light>;
@group(0) @binding(7) var<storage, read_write> rays: array<vec4<f32>>;
@group(0) @binding(8) var irradiance: texture_2d<f32>;
@group(0) @binding(9) var depth: texture_2d<f32>;
@group(0) @binding(10) var clamp_sampler: sampler;

struct Hit {
    t: f32,
    instance: u32,
    triangle: u32,
    normal: vec3<f32>, // mesh space, unnormalised
}

fn slab(lo: vec3<f32>, hi: vec3<f32>, origin: vec3<f32>, inv_dir: vec3<f32>, max_t: f32) -> f32 {
    let t0 = (lo - origin) * inv_dir;
    let t1 = (hi - origin) * inv_dir;
    let near = max(max(min(t0.x, t1.x), min(t0.y, t1.y)), min(t0.z, t1.z));
    let far = min(min(max(t0.x, t1.x), max(t0.y, t1.y)), max(t0.z, t1.z));
    if (far >= max(near, 0.0) && near < max_t) {
        return max(near, 0.0);
    }
    return 1e30;
}

fn safe_inverse(d: vec3<f32>) -> vec3<f32> {
    let e = 1e-12;
    return 1.0 / select(d, vec3<f32>(e), abs(d) < vec3<f32>(e));
}

// Closest hit within one mesh's BVH, in mesh space; updates `hit` when nearer.
fn trace_mesh(root: u32, origin: vec3<f32>, dir: vec3<f32>, hit: ptr<function, Hit>, instance: u32) {
    let inv_dir = safe_inverse(dir);
    var stack: array<u32, 32>;
    var top = 0u;
    stack[0] = root;
    top = 1u;

    while (top > 0u) {
        top--;
        let node = nodes[stack[top]];
        if (slab(node.lo, node.hi, origin, inv_dir, (*hit).t) >= (*hit).t) {
            continue;
        }

        if (node.count == 0u) {
            if (top < 31u) {
                stack[top] = node.first;
                stack[top + 1u] = node.first + 1u;
                top += 2u;
            }
            continue;
        }

        for (var i = 0u; i < node.count; i++) {
            let tri = node.first + i;
            let a = triangles[tri * 3u].xyz;
            let b = triangles[tri * 3u + 1u].xyz;
            let c = triangles[tri * 3u + 2u].xyz;
            let e1 = b - a;
            let e2 = c - a;
            let p = cross(dir, e2);
            let det = dot(e1, p);
            if (abs(det) < 1e-12) {
                continue;
            }
            let inv_det = 1.0 / det;
            let s = origin - a;
            let u = dot(s, p) * inv_det;
            if (u < 0.0 || u > 1.0) {
                continue;
            }
            let q = cross(s, e1);
            let v = dot(dir, q) * inv_det;
            if (v < 0.0 || u + v > 1.0) {
                continue;
            }
            let t = dot(e2, q) * inv_det;
            if (t > 1e-4 && t < (*hit).t) {
                (*hit).t = t;
                (*hit).instance = instance;
                (*hit).triangle = tri;
                (*hit).normal = cross(e1, e2);
            }
        }
    }
}

// Closest hit in the scene. Instance transforms are affine, so `t` is the same in world and mesh
// space when the mesh-space direction is not renormalised.
fn trace(origin: vec3<f32>, dir: vec3<f32>, max_t: f32) -> Hit {
    var hit: Hit;
    hit.t = max_t;
    hit.instance = 0xFFFFFFFFu;

    let inv_dir = safe_inverse(dir);
    var stack: array<u32, 32>;
    stack[0] = gi.params.w;
    var top = 1u;

    while (top > 0u) {
        top--;
        let node = nodes[stack[top]];
        if (slab(node.lo, node.hi, origin, inv_dir, hit.t) >= hit.t) {
            continue;
        }

        if (node.count == 0u) {
            if (node.first == 0u) {
                continue; // the empty scene's root
            }
            if (top < 31u) {
                stack[top] = node.first;
                stack[top + 1u] = node.first + 1u;
                top += 2u;
            }
            continue;
        }

        for (var i = 0u; i < node.count; i++) {
            let instance = gi_instances[node.first + i];
            let local_origin = (instance.world_to_mesh * vec4<f32>(origin, 1.0)).xyz;
            let local_dir = (instance.world_to_mesh * vec4<f32>(dir, 0.0)).xyz;
            trace_mesh(instance.root, local_origin, local_dir, &hit, node.first + i);
        }
    }
    return hit;
}

fn sample_probes(p: vec3<f32>, n: vec3<f32>) -> vec3<f32> {
    if (gi.params2.z == 0.0) {
        return vec3<f32>(0.0);
    }

    let spacing = gi.origin.w;
    let grid = (p + n * spacing * 0.2 - gi.origin.xyz) / spacing;
    let counts = gi.counts.xyz;
    let base = vec3<u32>(clamp(floor(grid), vec3<f32>(0.0), vec3<f32>(counts) - 2.0));
    let alpha = clamp(grid - vec3<f32>(base), vec3<f32>(0.0), vec3<f32>(1.0));
    let size = vec2<f32>(textureDimensions(irradiance));
    let per_row = gi.counts.x * gi.counts.y;

    var sum = vec3<f32>(0.0);
    var weights = 0.0;
    for (var i = 0u; i < 8u; i++) {
        let offset = vec3<u32>(i & 1u, (i >> 1u) & 1u, (i >> 2u) & 1u);
        let probe = min(base + offset, counts - 1u);
        let index = probe.x + probe.y * counts.x + probe.z * per_row;
        let dir = normalize(probe_position(gi, index) - p);
        let tri = mix(vec3<f32>(1.0) - alpha, alpha, vec3<f32>(offset));
        let w = max(dot(dir, n), 0.05) * tri.x * tri.y * tri.z;
        let tile = vec2<f32>(f32(index % per_row), f32(index / per_row)) * f32(IRRADIANCE_SIZE + 2u);
        let uv = (tile + 1.0 + oct_encode(n) * f32(IRRADIANCE_SIZE)) / size;
        sum += textureSampleLevel(irradiance, clamp_sampler, uv, 0.0).rgb * w;
        weights += w;
    }
    return sum / max(weights, 1e-5);
}

fn shade_hit(p: vec3<f32>, n: vec3<f32>, albedo: vec3<f32>, emissive: vec3<f32>) -> vec3<f32> {
    var light = vec3<f32>(0.0);

    if (frame.sun_dir.w > 0.0 && dot(n, frame.sun_dir.xyz) > 0.0) {
        let shadow = trace(p + n * 0.01, frame.sun_dir.xyz, 1e4);
        if (shadow.instance == 0xFFFFFFFFu) {
            light += frame.sun_color.rgb * saturate(dot(n, frame.sun_dir.xyz));
        }
    }

    let count = min(frame.cluster_dims.w, 32u);
    for (var i = 0u; i < count; i++) {
        let l = lights[i];
        let to_light = l.position.xyz - p;
        let d2 = dot(to_light, to_light);
        let dir = to_light * inverseSqrt(max(d2, 1e-8));
        var attenuation = distance_falloff(d2, l.position.w);
        if (l.color.w > 1.5) {
            attenuation *= smoothstep(l.direction.w, l.params.x, dot(-dir, l.direction.xyz));
        }
        light += l.color.rgb * attenuation * saturate(dot(n, dir));
    }

    // Light that bounced before: what the probes saw last time.
    light += sample_probes(p, n);
    return albedo / PI * light + emissive;
}

// One invocation per ray: trace it, light the hit, and store radiance and distance (negative for
// back faces, so probes inside walls can tell).
@compute @workgroup_size(64)
fn trace_probes(@builtin(global_invocation_id) id: vec3<u32>) {
    let ray_count = gi.params.x;
    let n = id.x / ray_count;
    let r = id.x % ray_count;
    if (n >= gi.params.z) {
        return;
    }

    let probe = updated_probe(gi, n);
    let origin = probe_position(gi, probe);
    let dir = ray_direction(gi, r);
    let max_t = gi.params2.y * 4.0;
    let hit = trace(origin, dir, max_t);

    var result: vec4<f32>;
    if (hit.instance == 0xFFFFFFFFu) {
        result = vec4<f32>(sky_color(frame, dir, false) * frame.sky_horizon.w, max_t);
    } else {
        let instance = gi_instances[hit.instance];
        let normal_world = normalize(normal_matrix(instance.mesh_to_world) * hit.normal);
        let back_face = dot(normal_world, dir) > 0.0;
        if (back_face) {
            result = vec4<f32>(0.0, 0.0, 0.0, -hit.t * 0.2);
        } else {
            let m = materials[instance.material];
            let p = origin + dir * hit.t;
            let color = shade_hit(p + normal_world * 0.01, normal_world, m.base_color.rgb, m.emissive.rgb);
            result = vec4<f32>(color, hit.t);
        }
    }
    rays[n * ray_count + r] = result;
}
WGSL

GI_BLEND_WGSL :: #string WGSL
@group(0) @binding(0) var<uniform> gi: Gi;
@group(0) @binding(1) var<storage, read> rays: array<vec4<f32>>;
@group(0) @binding(2) var previous: texture_2d<f32>;
@group(0) @binding(3) var next: texture_storage_2d<rgba16float, write>;

var<workgroup> tile_values: array<vec4<f32>, 256>;

// Where a bordered tile texel copies from: interior texels are themselves, border texels mirror
// the interior across the octahedron's edges so bilinear filtering wraps correctly.
fn border_source(p: vec2<u32>, n: u32) -> vec2<u32> {
    let last = n + 1u;
    var x = p.x;
    var y = p.y;
    let on_x = x == 0u || x == last;
    let on_y = y == 0u || y == last;
    if (on_x && on_y) {
        return vec2<u32>(select(1u, n, x == 0u), select(1u, n, y == 0u));
    }
    if (on_y) {
        return vec2<u32>(last - x, select(n, 1u, y == 0u));
    }
    if (on_x) {
        return vec2<u32>(select(n, 1u, x == 0u), last - y);
    }
    return p;
}

fn blend_tile(probe: u32, local: vec2<u32>, n: u32, is_depth: bool) {
    let bordered = n + 2u;
    let per_row = gi.counts.x * gi.counts.y;
    let tile = vec2<u32>(probe % per_row, probe / per_row) * bordered;
    let inside = local.x < bordered && local.y < bordered;
    let interior = inside && local.x >= 1u && local.y >= 1u && local.x <= n && local.y <= n;
    let index = local.y * 16u + local.x;

    if (interior) {
        let old = textureLoad(previous, vec2<i32>(tile + local), 0);
        var value = old;
        let slot = update_slot(gi, probe);
        if (slot >= 0) {
            let dir = oct_decode((vec2<f32>(local - 1u) + 0.5) / f32(n));
            let ray_count = gi.params.x;
            let max_distance = gi.params2.y;
            var sum = vec4<f32>(0.0);
            for (var r = 0u; r < ray_count; r++) {
                let ray = rays[u32(slot) * ray_count + r];
                let ray_dir = ray_direction(gi, r);
                let cosine = dot(dir, ray_dir);
                if (is_depth) {
                    let w = pow(max(cosine, 0.0), 50.0);
                    let d = min(abs(ray.a), max_distance);
                    sum += vec4<f32>(d * w, d * d * w, 0.0, w);
                } else {
                    let w = max(cosine, 0.0);
                    sum += vec4<f32>(ray.rgb * w, w);
                }
            }

            if (sum.a > 1e-5) {
                var fresh: vec4<f32>;
                if (is_depth) {
                    fresh = vec4<f32>(sum.xy / sum.a, 0.0, 1.0);
                } else {
                    fresh = vec4<f32>(sum.rgb / sum.a, 1.0);
                }
                value = mix(fresh, old, gi.params2.x);
            }
        }
        tile_values[index] = value;
    }

    workgroupBarrier();

    if (inside) {
        let source = border_source(local, n);
        textureStore(next, vec2<i32>(tile + local), tile_values[source.y * 16u + source.x]);
    }
}

@compute @workgroup_size(16, 16)
fn blend_irradiance(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>) {
    blend_tile(group.x, local.xy, IRRADIANCE_SIZE, false);
}

@compute @workgroup_size(16, 16)
fn blend_depth(@builtin(workgroup_id) group: vec3<u32>, @builtin(local_invocation_id) local: vec3<u32>) {
    blend_tile(group.x, local.xy, DEPTH_SIZE, true);
}
WGSL
