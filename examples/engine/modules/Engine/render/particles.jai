// Draws particles: one storage buffer of instances per frame, camera-facing quads pulled by the
// vertex shader, drawn inside the forward pass after the opaque surfaces and the blended ones.
// The pipelines test depth against the opaque scene and never write it. A procedural atlas of
// three soft shapes is the only texture.

// One particle as the GPU reads it, as WGSL's `Particle`.
Gpu_Particle :: struct {
    position: Vec4; // xyz, size
    color: Vec4; // rgb (already multiplied by the emitter's intensity), alpha
    velocity: Vec4; // xyz, streak length per unit of speed (0: a plain billboard)
    extra: Vec4; // rotation in radians, look (the atlas tile), soft distance, unused
}

// A run of consecutive instances drawn with one pipeline.
Particle_Draw :: struct {
    first: u32;
    count: u32;
    blend: Particle_Blend;
}

// What the renderer keeps for particles.
Particle_Render :: struct {
    buffer: Gpu_Buffer;
    atlas: Gpu_Texture;
    layout: WGPUBindGroupLayout;
    group: WGPUBindGroup;
    additive_pipeline: WGPURenderPipeline;
    alpha_pipeline: WGPURenderPipeline;
    draws: [..] Particle_Draw;
    total: s64; // instances this frame
}

// The side of one tile of the atlas, in pixels.
PARTICLE_TILE: s32 : 64;

// Makes the particle pipelines and the atlas.
create_particle_pipelines :: (r: *Renderer) {
    gpu := *r.gpu;
    p := *r.particles;

    p.layout = create_layout(gpu, "particles",
        bind(0, .UNIFORM, .Vertex | .Fragment),
        bind(1, .STORAGE_READ, .Vertex),
        bind(2, .TEXTURE, .Fragment),
        bind(3, .SAMPLER, .Fragment),
        bind(4, .TEXTURE_DEPTH, .Fragment));

    shader := create_shader(gpu, tprint("%\n%", COMMON_WGSL, PARTICLE_WGSL), "particles");

    defer wgpuShaderModuleRelease(shader);
    layout := create_pipeline_layout(gpu, p.layout);

    defer wgpuPipelineLayoutRelease(layout);
    formats := WGPUTextureFormat.[HDR_FORMAT];

    p.additive_pipeline = create_render_pipeline(gpu, .{
        label = "particles additive",
        shader = shader,
        layout = layout,
        color_formats = formats,
        depth_format = DEPTH_FORMAT,
        depth_write = false,
        cull = .None,
        blend = .ADD,
    });
    p.alpha_pipeline = create_render_pipeline(gpu, .{
        label = "particles alpha",
        shader = shader,
        layout = layout,
        color_formats = formats,
        depth_format = DEPTH_FORMAT,
        depth_write = false,
        cull = .None,
        blend = .ALPHA,
    });

    pixels := particle_atlas_pixels();

    defer array_free(pixels);
    width: s32 = PARTICLE_TILE * 3;

    p.atlas = create_texture(gpu, width, PARTICLE_TILE, .RGBA8Unorm, .TextureBinding | .CopyDst, label = "particle atlas");
    write_texture(gpu, *p.atlas, pixels.data, width, PARTICLE_TILE, 4);
}

// Releases everything particles hold.
release_particle_pipelines :: (r: *Renderer) {
    p := *r.particles;

    if p.additive_pipeline wgpuRenderPipelineRelease(p.additive_pipeline);
    if p.alpha_pipeline wgpuRenderPipelineRelease(p.alpha_pipeline);
    if p.layout wgpuBindGroupLayoutRelease(p.layout);

    release(*p.atlas);
    release(*p.buffer);
    array_free(p.draws);
    p.* = .{};
}

release_particle_bind_group :: (r: *Renderer) {
    if r.particles.group wgpuBindGroupRelease(r.particles.group);
    r.particles.group = null;
}

create_particle_bind_group :: (r: *Renderer) {
    p := *r.particles;

    ensure(*r.gpu, *p.buffer, 256, .Storage, "particles");

    p.group = create_bind_group(*r.gpu, p.layout, .[
        .{ slot = 0, buffer = r.frame_buffer.buffer },
        .{ slot = 1, buffer = p.buffer.buffer },
        .{ slot = 2, view = p.atlas.view },
        .{ slot = 3, sampler = r.samplers.linear_clamp },
        .{ slot = 4, view = view_of(*r.graph, r.res_depth) },
    ], "particles");
}

// Builds this frame's instances from the particle pools: emitters far to near, each emitter's
// particles in its own order, and runs of emitters that blend the same way drawn together.
gather_particles :: (r: *Renderer, game: *Game) {
    profile_zone("gather particles");

    p := *r.particles;
    p.draws.count = 0;
    p.total = 0;
    r.stats.particles = 0;
    r.stats.particle_draws = 0;

    service := cast(*Particle_Service) find_service(game, "particles");
    if !service return;

    Entry :: struct {
        pool: *Particle_Pool;
        distance: float;
        position: Vec3;
        rotation: Quat;
        scale: Vec3;
    }

    entries: [..] Entry;
    entries.allocator = frame_allocator(r.frame_memory);
    eye := Vec3.{ r.frame.camera_pos.x, r.frame.camera_pos.y, r.frame.camera_pos.z };
    total: s64;

    for pool: service.pools {
        if !pool.in_use || pool.count == 0 || !alive(*game.world, pool.owner) continue;

        entry := Entry.{ pool = pool, position = pool.position, rotation = pool.rotation, scale = pool.scale };

        // Local particles ride the emitter as the scene graph has it now.
        matrix := get(*game.world, pool.owner, World_Matrix);

        if matrix {
            entry.position = matrix.transform.position;
            entry.rotation = matrix.transform.rotation;
            entry.scale = matrix.transform.scale;
        }

        entry.distance = length(entry.position - eye);
        total += pool.count;
        array_add(*entries, entry);
    }

    if !entries.count return;

    // Far to near; equal distances keep pool order.
    for i: 1..entries.count - 1 {
        value := entries[i];
        j := i - 1;

        while j >= 0 && entries[j].distance < value.distance {
            entries[j + 1] = entries[j];
            j -= 1;
        }

        entries[j + 1] = value;
    }

    instances := NewArray(total, Gpu_Particle,, frame_allocator(r.frame_memory));
    next: s64;

    for entry: entries {
        pool := entry.pool;
        c := *pool.config;
        first := next;

        order := particle_order(pool, entry.position, eye, frame_allocator(r.frame_memory));
        stretch := ifx c.render_mode == .STRETCHED then max(c.stretch, 0.0001) else 0.0;

        for slot: 0..pool.count - 1 {
            i := ifx order.count then cast(s64) order[slot] else slot;
            t := pool.age[i] / pool.life[i];
            tint := evaluate_gradient(c.color_over_lifetime, t);
            size := pool.size[i] * evaluate_curve(c.size_over_lifetime, t, 1);
            alpha := pool.ca[i] * tint.a;

            if size <= 0 || alpha <= 0 continue;

            position := Vec3.{ pool.px[i], pool.py[i], pool.pz[i] };
            velocity := Vec3.{ pool.vx[i], pool.vy[i], pool.vz[i] };

            if c.space == .LOCAL {
                scaled := Vec3.{ position.x * entry.scale.x, position.y * entry.scale.y, position.z * entry.scale.z };
                position = entry.position + entry.rotation * scaled;
                velocity = entry.rotation * velocity;
            }

            g: Gpu_Particle;
            g.position = .{ position.x, position.y, position.z, size };
            g.color = .{ pool.cr[i] * tint.r * c.intensity, pool.cg[i] * tint.g * c.intensity, pool.cb[i] * tint.b * c.intensity, alpha };
            g.velocity = .{ velocity.x, velocity.y, velocity.z, stretch };
            g.extra = .{ pool.rotation_angle[i], cast(float) c.look, c.soft_distance, 0 };
            instances[next] = g;
            next += 1;
        }

        added := next - first;
        if added == 0 continue;

        last := p.draws.count - 1;
        if last >= 0 && p.draws[last].blend == c.blend {
            p.draws[last].count += cast(u32) added;
        } else {
            array_add(*p.draws, .{ cast(u32) first, cast(u32) added, c.blend });
        }
    }

    instances.count = next;
    p.total = next;

    if next upload(*r.gpu, *p.buffer, instances, .Storage, "particles");

    r.stats.particles = next;
    r.stats.particle_draws = p.draws.count;
    count(.PARTICLES_DRAWN, next);
    count(.PARTICLE_DRAWS, p.draws.count);
}

// Records the particle draws into the forward pass.
draw_particles :: (r: *Renderer, pass: WGPURenderPassEncoder) {
    p := *r.particles;
    if !p.draws.count return;

    wgpuRenderPassEncoderSetBindGroup(pass, 0, p.group, 0, null);
    current: WGPURenderPipeline;

    for draw: p.draws {
        pipeline := ifx draw.blend == .ADDITIVE then p.additive_pipeline else p.alpha_pipeline;
        if pipeline != current {
            wgpuRenderPassEncoderSetPipeline(pass, pipeline);
            count(.PIPELINE_SWITCHES);
            current = pipeline;
        }

        wgpuRenderPassEncoderDraw(pass, 6, draw.count, 0, draw.first);
        r.stats.draws += 1;
    }
}

#scope_file

Sort_Item :: struct {
    key: float;
    index: s32;
}

// The order to draw an emitter's particles in (empty: storage order).
particle_order :: (pool: *Particle_Pool, emitter_position: Vec3, eye: Vec3, allocator: Allocator) -> [] s32 {
    mode := pool.config.sorting;
    if mode == .NONE || pool.count < 2 return .[];

    items := NewArray(pool.count, Sort_Item,, allocator);

    for i: 0..pool.count - 1 {
        key: float;

        if mode == {
            case .BY_DISTANCE;
                // Local particles are measured from the emitter's origin: close enough for ordering.
                p := Vec3.{ pool.px[i], pool.py[i], pool.pz[i] };
                if pool.config.space == .LOCAL p += emitter_position;

                key = -length_squared(p - eye); // far first
            case .OLDEST_FIRST;
                key = -pool.age[i];
            case .YOUNGEST_FIRST;
                key = pool.age[i];
            case .NONE; // returned early above
        }

        items[i] = .{ key, cast(s32) i };
    }

    Sort.quick_sort(items, (a: Sort_Item, b: Sort_Item) -> s64 {
        if a.key != b.key return ifx a.key < b.key then -1 else 1;
        return cast(s64) a.index - cast(s64) b.index;
    });

    order := NewArray(pool.count, s32,, allocator);
    for items order[it_index] = it.index;

    return order;
}

Sort :: #import "Sort";

unit :: (x: float) -> float {
    return clamp(x, 0, 1);
}

// The pixels of the atlas: three tiles side by side (soft, puff, spark). White with the shape in
// the alpha channel, so a particle's colour decides the tint.
particle_atlas_pixels :: () -> [] u8 {
    width := PARTICLE_TILE * 3;
    pixels := NewArray(width * PARTICLE_TILE * 4, u8);

    for tile: 0..2 {
        for y: 0..PARTICLE_TILE - 1 {
            for x: 0..PARTICLE_TILE - 1 {
                u := (x + 0.5) / PARTICLE_TILE * 2 - 1;
                v := (y + 0.5) / PARTICLE_TILE * 2 - 1;
                d := sqrt(u * u + v * v);
                a: float;

                if tile == 0 {
                    // A smooth round glow.
                    a = Ease.smoothstep(1 - d);
                } else if tile == 1 {
                    // A cloud: a round body with noisy edges.
                    n := value_noise(Vec3.{ u * 2.2 + 3, v * 2.2 + 7, 1.3 }) * 0.5 + value_noise(Vec3.{ u * 5.1, v * 5.1, 4.7 }) * 0.25;
                    a = Ease.smoothstep(1 - d * (1.0 + n * 0.45)) * 0.9;
                } else {
                    // A hot core with a short skirt.
                    core := exp(-d * d * 14);
                    skirt := unit(1 - d);
                    a = unit(core + skirt * skirt * skirt * 0.5);
                }

                i := ((y * width) + tile * PARTICLE_TILE + x) * 4;
                pixels[i] = 255;
                pixels[i + 1] = 255;
                pixels[i + 2] = 255;
                pixels[i + 3] = Pack.pack_unorm8(a);
            }
        }
    }

    return pixels;
}

PARTICLE_WGSL :: #string WGSL
struct Particle {
    position: vec4<f32>, // xyz, size
    color: vec4<f32>,
    velocity: vec4<f32>, // xyz, streak length per unit of speed
    extra: vec4<f32>,    // rotation, look, soft distance
}

@group(0) @binding(0) var<uniform> frame: Frame;
@group(0) @binding(1) var<storage, read> particles: array<Particle>;
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(0) @binding(3) var atlas_sampler: sampler;
@group(0) @binding(4) var scene_depth: texture_depth_2d;

struct Particle_Out {
    @builtin(position) clip: vec4<f32>,
    @location(0) uv: vec2<f32>,
    @location(1) color: vec4<f32>,
    @location(2) view_depth: f32,
    @location(3) soft: f32,
}

@vertex
fn vs(@builtin(vertex_index) vertex: u32, @builtin(instance_index) instance: u32) -> Particle_Out {
    let p = particles[instance];
    let corners = array<vec2<f32>, 6>(
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, -1.0), vec2<f32>(1.0, 1.0),
        vec2<f32>(-1.0, -1.0), vec2<f32>(1.0, 1.0), vec2<f32>(-1.0, 1.0));
    let c = corners[vertex];
    let center = p.position.xyz;
    let half = p.position.w * 0.5;
    let right = vec3<f32>(frame.view[0][0], frame.view[1][0], frame.view[2][0]);
    let up = vec3<f32>(frame.view[0][1], frame.view[1][1], frame.view[2][1]);
    let speed = length(p.velocity.xyz);

    var world: vec3<f32>;
    if (p.velocity.w > 0.0 && speed > 0.0001) {
        // A streak: wide across the velocity as seen from the camera, long along it.
        let direction = p.velocity.xyz / speed;
        let to_eye = normalize(frame.camera_pos.xyz - center);
        var side = cross(direction, to_eye);
        let side_length = length(side);
        side = select(right, side / max(side_length, 0.0001), side_length > 0.0001);
        let long_half = half + speed * p.velocity.w * 0.5;
        world = center + side * (c.x * half) + direction * (c.y * long_half);
    } else {
        let s = sin(p.extra.x);
        let k = cos(p.extra.x);
        let axis_x = right * k + up * s;
        let axis_y = up * k - right * s;
        world = center + axis_x * (c.x * half) + axis_y * (c.y * half);
    }

    var out: Particle_Out;
    out.clip = frame.view_proj * vec4<f32>(world, 1.0);
    out.uv = vec2<f32>((p.extra.y + c.x * 0.5 + 0.5) / 3.0, 0.5 - c.y * 0.5);
    out.color = p.color;
    out.view_depth = -(frame.view * vec4<f32>(world, 1.0)).z;
    out.soft = p.extra.z;
    return out;
}

@fragment
fn fs(in: Particle_Out) -> @location(0) vec4<f32> {
    let texel = textureSample(atlas, atlas_sampler, in.uv);
    var a = texel.a * in.color.a;

    if (in.soft > 0.0) {
        // Fade out where the particle meets a surface.
        let depth = textureLoad(scene_depth, vec2<i32>(in.clip.xy), 0);
        if (depth > 0.0) {
            let uv = in.clip.xy * frame.screen.zw;
            let surface = view_position(uv, depth, frame.inv_proj);
            a = a * saturate((-surface.z - in.view_depth) / in.soft);
        }
    }

    if (a <= 0.0005) {
        discard;
    }

    return vec4<f32>(in.color.rgb * a, a);
}
WGSL
