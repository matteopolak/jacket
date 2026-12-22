// The renderer: draws a game's world through WebGPU into any texture (a window's, an editor pane's
// or one read back by a test).
//
// Each frame it uploads what changed, culls every instance on the GPU for the camera and the
// shadow cascades, and runs a frame graph of passes: shadows, a depth prepass, the depth pyramid
// for next frame's occlusion culling, clustered light assignment, SSAO, probe GI, forward PBR
// shading with the sky, blended surfaces, world sprites and debug lines, SSR, tonemapping, FXAA
// and a screen-space overlay for sprites and text.
//
// ```jai,no_run
// gpu: Gpu_Device;
// if !create_device(*gpu) return;
// renderer := create_renderer(*gpu, .RGBA8Unorm);
// defer destroy_renderer(renderer);
// target := create_texture(*gpu, 640, 360, .RGBA8Unorm, .RenderAttachment | .CopySrc);
// render(renderer, game, target);
// ```

// Every knob of the renderer. The editor shows these as sliders (the `@range` notes).
Render_Settings :: struct {
    shadows := true;
    shadow_size: s32 = 2048; @range(256,4096)
    shadow_distance: float = 60; @range(5,500)
    cascade_split: float = 0.75; @range(0,1) // 0: even splits, 1: logarithmic
    shadow_bias: float = 0.0005; @range(0,0.01)
    shadow_normal_bias: float = 0.02; @range(0,0.5)
    shadow_softness: s32 = 1; @range(0,3) // PCF radius in texels

    ssao := true;
    ssao_radius: float = 0.5; @range(0.05,4)
    ssao_intensity: float = 1.5; @range(0.1,4)
    ssao_samples: s32 = 12; @range(4,64)
    ssao_strength: float = 1; @range(0,1)

    ssr := true;
    ssr_steps: s32 = 32; @range(4,128)
    ssr_thickness: float = 0.35; @range(0.01,4)
    ssr_distance: float = 20; @range(1,200)
    ssr_max_roughness: float = 0.5; @range(0,1)
    ssr_strength: float = 1; @range(0,2)

    gi := true;
    gi_strength: float = 1; @range(0,2)
    gi_spacing: float = 2; @range(0.25,16) // metres between probes
    gi_max_probes: s32 = 4096; @range(64,32768)
    gi_rays: s32 = 64; @range(16,256) // per probe per update
    gi_probes_per_frame: s32 = 512; @range(16,32768)
    gi_hysteresis: float = 0.95; @range(0,0.999)

    occlusion_culling := true;
    reuse_frames := true; // a frame, or shadow maps, that would match the last ones are not drawn again
    fxaa := true;
    exposure: float = 0.8; @range(0.05,16)
    ambient: float = 0.7; @range(0,4)
    fog_density: float = 0; @range(0,0.2)
    sky_top: Color = .{ 0.12, 0.3, 0.72, 1 };
    sky_horizon: Color = .{ 0.62, 0.72, 0.85, 1 };
    ground: Color = .{ 0.22, 0.2, 0.18, 1 };
    cluster_far: float = 120; @range(10,1000)
    resolution_scale: float = 1; @range(0.25,2)
    debug_view: Debug_View;
    debug_lines := true;
}

// What the lit pass shows instead of the final image, to inspect one ingredient.
Debug_View :: enum u32 {
    LIT;
    ALBEDO;
    NORMALS;
    AMBIENT_OCCLUSION;
    GLOBAL_ILLUMINATION;
    SHADOW_CASCADES;
    LIGHT_COUNT;
}

// A camera, independent of any entity (the editor flies one of its own).
Render_View :: struct {
    position: Vec3;
    rotation: Quat;
    projection: Projection;
    fov: float = 60; // degrees, vertical
    near: float = 0.1;
    ortho_size: float = 10;
    exposure: float = 1;
    // Where screen-space sprites and text start, in pixels of the target: the top-left of the part of
    // it that is not covered. Their positions count from here. Zero is the target's corner.
    ui_origin: Vec2;
    // How wide that part is, in pixels of the target; screen-space text wraps inside it.
    // Zero reaches the target's right edge.
    ui_width: float;
}

// Numbers about the last frame, for the profiler and tests.
Render_Stats :: struct {
    draws: s64; // indirect and direct draw calls
    batches: s64;
    instances: s64;
    lights: s64;
    frustum_culled: s64; // camera view, from the GPU (a frame late)
    occlusion_culled: s64;
    visible: s64;
    shadow_draws: s64;
    sprites: s64;
    sdf_uploads: s64; // copies of the SDF glyph atlas to the GPU
    lines: s64;
    frames: s64;
    gpu_stats_frames: s64; // frames whose GPU counts were read back
    bind_group_rebuilds: s64;
    frames_reused: s64; // frames not drawn, because the target already held them (`reuse_frames`)
    particles: s64; // particle instances drawn
    particle_draws: s64;
}

CASCADES :: 4;
MAX_VIEWS :: 1 + CASCADES;
MAX_LIGHTS :: 1024;
CLUSTER_X :: 16;
CLUSTER_Y :: 9;
CLUSTER_Z :: 24;
CLUSTER_MAX_LIGHTS :: 64;
DRAW_STRIDE :: 256; // dynamic uniform offsets are aligned to 256 bytes

Renderer :: struct {
    gpu: Gpu_Device;
    output_format: WGPUTextureFormat;
    settings: Render_Settings;
    scene: Gpu_Scene;
    graph: Frame_Graph;
    timer: Gpu_Timer; // GPU time per pass, when the device has timestamps
    profiler: *Profiler; // of the game last drawn: where GPU zones go
    stats: Render_Stats;
    zones: [..] Gpu_Zone; // GPU time per pass, when the device has timestamps

    // Shapes the graph was built for; a change rebuilds it.
    built_width: s32;
    built_height: s32;
    built_settings: Render_Settings;
    built_bindings: s64 = -1;

    // Graph resources.
    res_shadow: Graph_Resource;
    res_depth: Graph_Resource;
    res_normals: Graph_Resource;
    res_ao_raw: Graph_Resource;
    res_ao: Graph_Resource;
    res_hdr: Graph_Resource;
    res_ssr: Graph_Resource;
    res_ldr: Graph_Resource;
    res_output: Graph_Resource;
    res_hiz: Graph_Resource;
    width: s32;
    height: s32;

    // Persistent textures.
    hiz: Gpu_Texture;
    hiz_views: [..] WGPUTextureView; // one per mip
    hiz_valid: bool;
    white: Gpu_Texture;
    black: Gpu_Texture;
    font: Gpu_Texture;
    sdf: Gpu_Texture; // the SDF glyph atlas of the game's fonts
    sdf_version := -1; // the atlas version last uploaded
    no_shadows: Gpu_Texture; // bound when shadows are off

    // Buffers.
    frame_buffer: Gpu_Buffer;
    view_buffer: Gpu_Buffer;
    cull_buffer: Gpu_Buffer;
    args_buffer: Gpu_Buffer;
    visible_buffer: Gpu_Buffer;
    draw_buffer: Gpu_Buffer;
    light_buffer: Gpu_Buffer;
    cluster_lights_buffer: Gpu_Buffer;
    cluster_counts_buffer: Gpu_Buffer;
    cull_stats_buffer: Gpu_Buffer;
    cull_stats_readback: WGPUBuffer;
    readback_state: Readback_State;
    ssao_buffer: Gpu_Buffer;
    ssr_buffer: Gpu_Buffer;
    fxaa_buffer: Gpu_Buffer;
    line_buffer: Gpu_Buffer;
    sprite_buffer: Gpu_Buffer;

    // Pipelines and layouts.
    samplers: struct {
        material: WGPUSampler;
        linear_clamp: WGPUSampler;
        nearest: WGPUSampler;
        shadow: WGPUSampler;
    };

    scene_layout: WGPUBindGroupLayout;
    draw_layout: WGPUBindGroupLayout;
    lighting_layout: WGPUBindGroupLayout;
    frame_layout: WGPUBindGroupLayout;
    cull_layout: WGPUBindGroupLayout;
    hiz_layout: WGPUBindGroupLayout;
    hiz_down_layout: WGPUBindGroupLayout;
    cluster_layout: WGPUBindGroupLayout;
    ssao_layout: WGPUBindGroupLayout;
    ssao_blur_layout: WGPUBindGroupLayout;
    ssr_layout: WGPUBindGroupLayout;
    tonemap_layout: WGPUBindGroupLayout;
    fxaa_layout: WGPUBindGroupLayout;
    lines_layout: WGPUBindGroupLayout;
    sprite_layout: WGPUBindGroupLayout;

    depth_pipeline: WGPURenderPipeline;
    depth_pipeline_two_sided: WGPURenderPipeline;
    shadow_pipeline: WGPURenderPipeline;
    forward_pipeline: WGPURenderPipeline;
    forward_pipeline_two_sided: WGPURenderPipeline;
    blend_pipeline: WGPURenderPipeline;
    sky_pipeline: WGPURenderPipeline;
    cull_pipeline: WGPUComputePipeline;
    hiz_copy_pipeline: WGPUComputePipeline;
    hiz_down_pipeline: WGPUComputePipeline;
    cluster_pipeline: WGPUComputePipeline;
    ssao_pipeline: WGPURenderPipeline;
    ssao_blur_pipeline: WGPURenderPipeline;
    ssr_pipeline: WGPURenderPipeline;
    tonemap_pipeline: WGPURenderPipeline;
    fxaa_pipeline: WGPURenderPipeline;
    lines_pipeline: WGPURenderPipeline;
    world_sprite_pipeline: WGPURenderPipeline;
    overlay_sprite_pipeline: WGPURenderPipeline;

    // Bind groups, rebuilt when a buffer grows or the graph is rebuilt.
    scene_group: WGPUBindGroup;
    draw_group: WGPUBindGroup;
    lighting_group: WGPUBindGroup;
    frame_group: WGPUBindGroup;
    cull_group: WGPUBindGroup;
    hiz_copy_group: WGPUBindGroup;
    hiz_down_groups: [..] WGPUBindGroup;
    cluster_group: WGPUBindGroup;
    ssao_group: WGPUBindGroup;
    ssao_blur_group: WGPUBindGroup;
    ssr_group: WGPUBindGroup;
    tonemap_group: WGPUBindGroup;
    fxaa_group: WGPUBindGroup;
    lines_group: WGPUBindGroup;
    sprite_group: WGPUBindGroup;
    shadow_layer_views: [CASCADES] WGPUTextureView;

    // This frame.
    frame: Frame_Uniform;
    views: [MAX_VIEWS] Gpu_View;
    view_count: s32;
    lights: [..] Gpu_Light;
    line_vertices: [..] Line_Vertex;
    sprites: [..] Gpu_Sprite;
    world_sprite_count: s32;
    prev_view_proj: Mat4;
    has_prev: bool;
    camera_moved_far: bool;
    frame_last_position: Vec3;
    frame_view_proj: Mat4;
    frame_camera_rotation: Quat; // which way the camera faces: billboarded text turns to it
    frame_ui_origin: Vec2; // the view's `ui_origin`, in the render's pixels
    frame_ui_right: float; // where screen-space text wraps, in the render's pixels
    sun_found: bool;
    sun_casts_shadows: bool;
    sun_direction: Vec3; // towards the sun
    gi: Gi_State;
    particles: Particle_Render;
    frame_memory: *Engine_Memory; // the game's, during `render_view`

    // Frame reuse: what the last frame drew into and the hash of what it wrote.
    last_target: WGPUTexture;
    last_key: u64;

    // Shadow map reuse: the hash of what this frame's maps depend on, and of the maps as drawn.
    shadow_key: u64;
    shadows_drawn_key: u64;

    // Global illumination has traced its probes enough for what they see now, and stopped.
    gi_settled: bool;

    // Whether global illumination probes are traced. An app being interacted with turns it off, so that on a
    // slow GPU input does not queue behind them; a still scene is then not drawn again.
    refine := true;
}

// The frame's constants, as WGSL's `Frame`.
Frame_Uniform :: struct {
    view_proj: [16] float;
    view: [16] float;
    proj: [16] float;
    inv_view_proj: [16] float;
    inv_proj: [16] float;
    prev_view_proj: [16] float;
    cascades: [CASCADES][16] float;
    camera_pos: Vec4;
    sun_dir: Vec4;
    sun_color: Vec4;
    screen: Vec4;
    cluster_dims: [4] u32;
    cluster_params: Vec4;
    sky_top: Vec4;
    sky_horizon: Vec4;
    ground: Vec4;
    cascade_splits: Vec4;
    shadow_params: Vec4;
    effects: Vec4;
    ddgi_origin: Vec4;
    ddgi_counts: [4] u32;
    debug: [4] u32;
    skinning: [4] u32; // word of the skinning table, or NO_TEXTURE
}

// A view the culling pass tests instances against, as WGSL's `View`.
Gpu_View :: struct {
    view_proj: [16] float;
    planes: [6] Vec4;
    flags: [4] u32; // shadow view, occlusion on
    params: Vec4; // hi-z width, height, mips
}

// A point or spot light, as WGSL's `Light`.
Gpu_Light :: struct {
    position: Vec4; // xyz, range
    color: Vec4; // rgb * intensity, kind
    direction: Vec4; // xyz, cos outer
    params: Vec4; // cos inner
}

Line_Vertex :: struct {
    position: Vec4;
    color: Color;
}

// A quad, as WGSL's `Sprite`.
Gpu_Sprite :: struct {
    origin: Vec4;
    axis_x: Vec4;
    axis_y: Vec4;
    uv: Vec4;
    color: Color;
    params: [4] u32; // layer, flags, and for SDF text the edge (a float's bits)
}

SPRITE_FONT :: 1;
SPRITE_NEAREST :: 2;
SPRITE_SCREEN :: 4;
SPRITE_ENCODE :: 8; // encode to sRGB in the shader: the overlay target is not an sRGB format
SPRITE_SDF :: 16; // a glyph from the SDF atlas, covered where the field is above the edge in params[2]

Gpu_Zone :: struct {
    name: string;
    milliseconds: float;
}

Readback_State :: struct {
    pending: bool;
    done: bool;
    status: WGPUMapAsyncStatus;
}

// Makes a renderer that draws into textures of `output_format` on `gpu` (which it copies; the
// device must outlive the renderer).
create_renderer :: (gpu: *Gpu_Device, output_format: WGPUTextureFormat, settings := Render_Settings.{}) -> *Renderer {
    r := New(Renderer);
    r.gpu = gpu.*;
    r.gpu.owned = false;
    r.gpu.adapter_name = "";
    r.output_format = output_format;
    r.settings = settings;

    init(*r.scene, *r.gpu);
    create_fixed_resources(r);
    create_pipelines(r);

    return r;
}

// Releases everything the renderer made (not the device).
destroy_renderer :: (r: *Renderer) {
    release_bind_groups(r);
    free(*r.graph);
    free(*r.timer);
    free(*r.scene);
    free(*r.gi);

    for *r.hiz_views if it.* wgpuTextureViewRelease(it.*);

    array_free(r.hiz_views);
    array_free(r.hiz_down_groups);
    release(*r.hiz);
    release(*r.white);
    release(*r.black);
    release(*r.font);
    release(*r.sdf);

    release(*r.frame_buffer);
    release(*r.view_buffer);
    release(*r.cull_buffer);
    release(*r.args_buffer);
    release(*r.visible_buffer);
    release(*r.draw_buffer);
    release(*r.light_buffer);
    release(*r.cluster_lights_buffer);
    release(*r.cluster_counts_buffer);
    release(*r.cull_stats_buffer);
    release(*r.ssao_buffer);
    release(*r.ssr_buffer);
    release(*r.fxaa_buffer);
    release(*r.line_buffer);
    release(*r.sprite_buffer);

    if r.cull_stats_readback {
        if r.readback_state.pending wgpuBufferUnmap(r.cull_stats_readback);
        wgpuBufferRelease(r.cull_stats_readback);
    }

    release_pipelines(r);
    release_particle_pipelines(r);
    array_free(r.lights);
    array_free(r.line_vertices);
    array_free(r.sprites);
    array_free(r.zones);
    Basic.free(r);
}

// The view of a camera entity.
camera_view :: (game: *Game, camera: Entity) -> Render_View {
    view: Render_View;
    world := get(*game.world, camera, World_Matrix);
    c := get(*game.world, camera, Camera);

    // Before the scene graph first runs, a new camera has only its local transform.
    if world {
        view.position = world.transform.position;
        view.rotation = world.transform.rotation;
    } else {
        local := get(*game.world, camera, Transform);
        if local {
            view.position = local.position;
            view.rotation = local.rotation;
        }
    }

    if c {
        view.projection = c.projection;
        view.fov = c.fov;
        view.near = c.near;
        view.ortho_size = c.ortho_size;
        view.exposure = c.exposure;
    }

    return view;
}

// The camera with the highest priority, or NO_ENTITY.
main_camera :: (game: *Game) -> Entity {
    best := NO_ENTITY;
    best_priority: s32 = -0x7FFF_FFFF - 1;

    q := query(*game.world, .[Camera], .[Editor_Only]);

    for view: q {
        cameras := column(view, Camera);
        ids := entities(view);

        for cameras if it.priority > best_priority {
            best_priority = it.priority;
            best = ids[it_index];
        }
    }

    return best;
}

// What the game shows: the view of its main camera, or a fixed one when the world has no camera.
game_view :: (game: *Game) -> Render_View {
    camera := main_camera(game);
    if camera == NO_ENTITY return .{ position = .{ 0, 2, 8 } };

    return camera_view(game, camera);
}

// Draws the game's world, seen from its main camera, into `target`.
render :: (r: *Renderer, game: *Game, target: Gpu_Texture) {
    render_view(r, game, target, game_view(game));
}

// Draws the game's world, seen from `view`, into `target`.
render_view :: (r: *Renderer, game: *Game, target: Gpu_Texture, view: Render_View) {
    profile_zone("render");
    gpu := *r.gpu;

    r.frame_memory = *game.memory;
    r.profiler = *game.profiler;

    width := max(1, cast(s32) (target.width * r.settings.resolution_scale));
    height := max(1, cast(s32) (target.height * r.settings.resolution_scale));

    if width != r.built_width || height != r.built_height || r.output_format != target.format || graph_settings_changed(r) {
        r.output_format = target.format;
        build_graph(r, width, height, target);
    }

    set_import(*r.graph, r.res_output, target);

    // Into the same texture as last time, the frame may already be there: hash what it writes.
    same_target := r.settings.reuse_frames && target.texture == r.last_target && r.has_prev;

    gpu.hashing = same_target;
    gpu.upload_hash = HASH_SEED;
    defer gpu.hashing = false;

    sync_scene(*r.scene, gpu, game, view.position);
    gather_lights(r, game);
    prepare_frame(r, view, width, height, target);
    gather_overlay(r, game);
    gather_particles(r, game);
    update_gi(r, game);

    upload_frame(r);

    if r.built_bindings != bindings_key(r) rebuild_bind_groups(r, target);

    r.shadow_key = shadow_key(r);

    key := frame_key(r, target);
    unchanged := same_target && key == r.last_key;

    r.last_target = target.texture;
    r.last_key = key;

    if unchanged && r.gi.probes_this_frame == 0 {
        r.stats.frames_reused += 1;
        submit(gpu);
        poll_readbacks(r);
        return;
    }

    r.stats.draws = 0;
    encoder := wgpuDeviceCreateCommandEncoder(gpu.device, null);
    timed := begin_timing(*r.timer, gpu, r.graph.order.count, game.profiler.frame_index);

    execute(*r.graph, encoder, ifx timed then *r.timer else null);
    finish_timing(*r.timer, encoder);

    if !r.readback_state.pending {
        wgpuCommandEncoderCopyBufferToBuffer(encoder, r.cull_stats_buffer.buffer, 0, r.cull_stats_readback, 0, 16);
    }

    commands := wgpuCommandEncoderFinish(encoder, null);

    submit(gpu, .[commands]);
    wgpuCommandBufferRelease(commands);
    wgpuCommandEncoderRelease(encoder);

    if !r.readback_state.pending start_readback(r);

    start_timing_readback(*r.timer);

    // Only after the submit: in the browser, polling gives the page a turn, which ends the life of
    // a canvas texture that `target` may be.
    poll_readbacks(r);

    r.prev_view_proj = view_proj_of(view, width, height);
    r.has_prev = true;
    r.hiz_valid = true;
    r.stats.frames += 1;

    count(.DRAWS, r.stats.draws);
    count(.SHADOW_DRAWS, r.stats.shadow_draws);
    count(.LIGHTS_VISIBLE, r.stats.lights);
    set_counter(.CULLED_GPU, r.stats.frustum_culled + r.stats.occlusion_culled);
}

// Reads the GPU's counts of the last finished frame, waiting for the GPU. For tests.
sync_stats :: (r: *Renderer) {
    wait_idle(*r.gpu);
    if r.readback_state.pending webgpu_wait(r.gpu.instance, *r.readback_state.done);
    if r.timer.state.pending webgpu_wait(r.gpu.instance, *r.timer.state.done);
    poll_readbacks(r);
}

// Reads `target` back to the CPU (RGBA8 rows). For tests and screenshots.
read_pixels :: (r: *Renderer, target: Gpu_Texture) -> [] u8 {
    return webgpu_read_texture(r.gpu.instance, r.gpu.device, r.gpu.queue, target.texture, target.width, target.height, bytes_per_pixel(target.format));
}

#scope_module

Basic :: #import "Basic";

graph_settings_changed :: (r: *Renderer) -> bool {
    a := *r.settings;
    b := *r.built_settings;

    return a.shadows != b.shadows || a.shadow_size != b.shadow_size || a.ssao != b.ssao || a.ssr != b.ssr
        || a.fxaa != b.fxaa || a.resolution_scale != b.resolution_scale || a.gi != b.gi;
}

// The hash of everything a frame depends on: what it wrote to the GPU, the settings, the target,
// and the passes and bindings it was built with.
frame_key :: (r: *Renderer, target: Gpu_Texture) -> u64 {
    h := hash_bytes(r.gpu.upload_hash, *r.settings, size_of(Render_Settings));
    h = (h ^ cast(u64) target.view) * HASH_PRIME;
    h = (h ^ cast(u64) (target.width * 65536 + target.height)) * HASH_PRIME;
    h = (h ^ cast(u64) target.format) * HASH_PRIME;
    h = (h ^ cast,no_check(u64) bindings_key(r)) * HASH_PRIME;
    h = (h ^ cast,no_check(u64) r.graph.stats.compiles) * HASH_PRIME;

    return h;
}

// The hash of everything the shadow maps depend on: the cascades' views, the instances and their
// poses, the batches they are drawn in, the meshes, materials and textures, and the passes and
// bindings the maps are drawn with. 0 when every frame is to be drawn.
shadow_key :: (r: *Renderer) -> u64 {
    if !r.settings.reuse_frames return 0;

    scene := *r.scene;
    h: u64 = HASH_SEED;

    hash_items :: (h: *u64, items: [] $T) {
        h.* = hash_bytes(h.* ^ cast(u64) items.count, items.data, cast(u64) (items.count * size_of(T)));
    }

    views: [] Gpu_View;
    views.data = r.views.data + 1;
    views.count = r.view_count - 1;
    hash_items(*h, views);

    posed: [] u32 = scene.skin;
    posed.data += scene.skin_static;
    posed.count -= scene.skin_static;
    hash_items(*h, posed);

    hash_items(*h, scene.instances);
    hash_items(*h, scene.materials);
    hash_items(*h, scene.batches);
    hash_items(*h, scene.batch_counts);
    hash_items(*h, scene.batch_two_sided);

    versions := u64.[
        cast(u64) scene.stats.rebuilds, cast(u64) scene.stats.texture_uploads,
        cast(u64) r.graph.stats.compiles,
    ];

    hash_items(*h, versions);

    return h;
}

// Frames of an unchanged scene after which global illumination has converged: every probe
// updated `GI_SETTLE_UPDATES` times.
gi_settle_frames :: (r: *Renderer) -> s64 {
    if !r.gi.total return 0;

    per_frame := max(r.settings.gi_probes_per_frame, 1);
    rounds := (r.gi.total + per_frame - 1) / per_frame;
    return rounds * GI_SETTLE_UPDATES;
}

GI_SETTLE_UPDATES :: 64;

bindings_key :: (r: *Renderer) -> s64 {
    key := r.graph.stats.compiles * 1_000_003;
    buffers := (*Gpu_Buffer).[
        *r.scene.vertex_buffer, *r.scene.instance_buffer, *r.scene.material_buffer, *r.scene.batch_buffer,
        *r.view_buffer, *r.visible_buffer, *r.args_buffer, *r.draw_buffer, *r.light_buffer,
        *r.line_buffer, *r.sprite_buffer, *r.frame_buffer, *r.cull_buffer, *r.scene.skin_buffer, *r.particles.buffer,
    ];

    for buffers key = key * 31 + it.growths;

    key = key * 31 + cast(s64) r.scene.srgb_array.layers * 7 + r.scene.linear_array.layers;
    key = key * 31 + r.gi.version;

    return key;
}

view_proj_of :: (view: Render_View, width: s32, height: s32) -> Mat4 {
    proj := projection_of(view, width, height);
    return proj * view_matrix(view.position, view.rotation);
}

projection_of :: (view: Render_View, width: s32, height: s32) -> Mat4 {
    aspect := cast(float) width / max(height, 1);

    if view.projection == .ORTHOGRAPHIC {
        h := view.ortho_size;
        return orthographic_rh_zo(Mat4, -h * aspect, h * aspect, -h, h, 1000, view.near);
    }

    return perspective_infinite_reverse_rh_zo(Mat4, radians(view.fov), aspect, view.near);
}

prepare_frame :: (r: *Renderer, view: Render_View, width: s32, height: s32, target: Gpu_Texture) {
    s := *r.settings;
    f := *r.frame;

    proj := projection_of(view, width, height);
    v := view_matrix(view.position, view.rotation);
    vp := proj * v;

    r.frame_view_proj = vp;
    r.frame_camera_rotation = view.rotation;
    to_render := cast(float) width / target.width;

    r.frame_ui_origin = view.ui_origin * to_render;
    r.frame_ui_right = ifx view.ui_width > 0 then (view.ui_origin.x + view.ui_width) * to_render else cast(float) width;
    inv_vp := inverse(vp);
    inv_p := inverse(proj);

    f.view_proj = vp.e;
    f.view = v.e;
    f.proj = proj.e;
    f.inv_view_proj = inv_vp.e;
    f.inv_proj = inv_p.e;
    f.prev_view_proj = (ifx r.has_prev then r.prev_view_proj else vp).e;
    f.camera_pos = .{ view.position.x, view.position.y, view.position.z, 0 };
    f.screen = .{ cast(float) width, cast(float) height, 1.0 / width, 1.0 / height };
    f.cluster_dims = .[CLUSTER_X, CLUSTER_Y, CLUSTER_Z, cast(u32) r.lights.count];

    near := view.near;
    far := max(s.cluster_far, near * 2);
    log_ratio := log(far / near);

    f.cluster_params = .{ near, CLUSTER_Z / log_ratio, -CLUSTER_Z * log(near) / log_ratio, far };
    f.sky_top = .{ s.sky_top.r, s.sky_top.g, s.sky_top.b, s.exposure * view.exposure };
    f.sky_horizon = .{ s.sky_horizon.r, s.sky_horizon.g, s.sky_horizon.b, s.ambient };
    f.ground = .{ s.ground.r, s.ground.g, s.ground.b, 0 };
    f.effects = .{ ifx s.ssao then s.ssao_strength else 0, ifx s.ssr then s.ssr_strength else 0, ifx s.gi then s.gi_strength else 0, s.fog_density };
    f.debug = .[cast(u32) s.debug_view, 0, 0, 0];
    f.skinning = .[r.scene.skin_table, 0, 0, 0];

    // Big camera jumps make last frame's depth pyramid useless for occlusion.
    if r.has_prev {
        moved := length(view.position - r.frame_last_position);
        r.camera_moved_far = moved > 5;
    }

    r.frame_last_position = view.position;

    // Views for culling: the camera, then the cascades.
    r.view_count = 1;
    r.views[0] = make_view(vp, false, s.occlusion_culling && r.hiz_valid && r.has_prev && !r.camera_moved_far, r.hiz);

    if r.sun_found && r.sun_casts_shadows && s.shadows {
        fit_cascades(r, view, proj, width, height);
        f.sun_color.w = 1;
    } else {
        f.sun_color.w = 0;
        f.cascade_splits = .{ FLOAT_MAX, FLOAT_MAX, FLOAT_MAX, FLOAT_MAX };
    }

    f.shadow_params = .{ 1.0 / s.shadow_size, s.shadow_bias, s.shadow_normal_bias, cast(float) s.shadow_softness };
    gi_frame(r, f);
}

// The GPU view for a view-projection matrix: its frustum planes, flags and Hi-Z size.
make_view :: (vp: Mat4, shadow: bool, occlusion: bool, hiz: Gpu_Texture) -> Gpu_View {
    g: Gpu_View;
    g.view_proj = vp.e;
    // The shader keeps each plane as its normal and `w`, inside where `dot(normal, p) + w >= 0`.
    frustum := frustum_zo(Frustum, vp);
    for frustum.planes g.planes[it_index] = .{ it.normal.x, it.normal.y, it.normal.z, -it.offset };

    g.flags = .[cast(u32) shadow, cast(u32) occlusion, 0, 0];
    g.params = .{ cast(float) hiz.width, cast(float) hiz.height, cast(float) hiz.mips, 0 };

    return g;
}

// Splits the view distance into cascades and fits a stable orthographic projection around each
// slice: a bounding sphere, snapped to whole shadow texels so edges do not crawl as the camera
// moves.
fit_cascades :: (r: *Renderer, view: Render_View, proj: Mat4, width: s32, height: s32) {
    s := *r.settings;
    f := *r.frame;
    near := view.near;
    far := s.shadow_distance;
    aspect := cast(float) width / max(height, 1);
    tan_y := tan(radians(view.fov) * 0.5);
    tan_x := tan_y * aspect;

    splits: [CASCADES + 1] float;
    splits[0] = near;

    for i: 1..CASCADES {
        t := cast(float) i / CASCADES;
        log_split := near * pow(far / near, t);
        even_split := near + (far - near) * t;
        splits[i] = even_split + (log_split - even_split) * s.cascade_split;
    }

    sun := r.sun_direction; // towards the sun
    up := ifx abs(sun.y) > 0.99 then Vec3.{ 1, 0, 0 } else Vec3.{ 0, 1, 0 };
    rotation := quat_look(-sun, up);
    to_light := conjugate(rotation);

    for c: 0..CASCADES - 1 {
        a := splits[c];
        b := splits[c + 1];

        // The slice's bounding sphere, in view space then world space.
        center_depth: float;
        radius: float;

        if view.projection == .ORTHOGRAPHIC {
            h := view.ortho_size;
            center_depth = (a + b) * 0.5;
            radius = length(Vec3.{ h * aspect, h, (b - a) * 0.5 });
        } else {
            k := tan_x * tan_x + tan_y * tan_y;

            center_depth = min((a + b) * 0.5 * (1 + k), b);
            far_corner := Vec3.{ tan_x * b, tan_y * b, b - center_depth };
            near_corner := Vec3.{ tan_x * a, tan_y * a, a - center_depth };

            radius = max(length(far_corner), length(near_corner));
        }

        radius = ceil(radius * 16) / 16;

        center := view.position + view.rotation * .{ 0, 0, -center_depth };

        // Snap the centre to the shadow map's texel grid, in light space.
        texel := 2 * radius / s.shadow_size;
        light_center := to_light * center;
        light_center.x = floor(light_center.x / texel) * texel;
        light_center.y = floor(light_center.y / texel) * texel;
        center = rotation * light_center;

        depth_range := radius + 200; // casters behind the slice still cast into it
        eye := center + sun * depth_range;
        light_view := view_matrix(eye, rotation);
        light_proj := orthographic_rh_zo(Mat4, -radius, radius, -radius, radius, depth_range + radius, 0);
        light_vp := light_proj * light_view;

        f.cascades[c] = light_vp.e;
        r.views[1 + c] = make_view(light_vp, true, false, r.hiz);
        r.view_count += 1;
    }

    f.cascade_splits = .{ splits[1], splits[2], splits[3], splits[4] };
}

gather_lights :: (r: *Renderer, game: *Game) {
    array_reset_keeping_memory(*r.lights);
    r.sun_found = false;
    best_sun: float = -1;

    q := query(*game.world, .[Light, World_Matrix]);

    for view: q {
        lights := column(view, Light);
        matrices := column(view, World_Matrix);

        for light, i: lights {
            t := matrices[i].transform;
            dir := t.rotation * .{ 0, 0, -1 };
            color := Vec3.{ light.color.r, light.color.g, light.color.b } * light.intensity;

            if light.kind == .DIRECTIONAL {
                // The brightest directional light is the sun.
                if light.intensity > best_sun {
                    best_sun = light.intensity;
                    r.sun_found = true;
                    r.sun_direction = -dir;
                    r.frame.sun_dir = .{ -dir.x, -dir.y, -dir.z, 1 };
                    r.frame.sun_color = .{ color.x, color.y, color.z, 0 };
                    r.sun_casts_shadows = light.cast_shadows;
                }

                continue;
            }

            if r.lights.count >= MAX_LIGHTS continue;

            g: Gpu_Light;
            g.position = .{ t.position.x, t.position.y, t.position.z, light.range };
            g.color = .{ color.x, color.y, color.z, ifx light.kind == .SPOT then 2.0 else 1.0 };
            g.direction = .{ dir.x, dir.y, dir.z, cos(radians(light.outer_angle)) };
            g.params = .{ cos(radians(min(light.inner_angle, light.outer_angle - 0.01))), 0, 0, 0 };
            array_add(*r.lights, g);
        }
    }

    if !r.sun_found {
        r.frame.sun_dir = .{ 0, 1, 0, 0 };
        r.frame.sun_color = .{};
    }

    r.stats.lights = r.lights.count;
}

upload_frame :: (r: *Renderer) {
    gpu := *r.gpu;
    scene := *r.scene;

    upload_value(gpu, *r.frame_buffer, *r.frame, .Uniform, "frame");

    views: [] Gpu_View;
    views.data = r.views.data;
    views.count = r.view_count;
    upload(gpu, *r.view_buffer, views, .Storage, "views");

    // Indirect arguments: zero instances per batch and view; culling counts them up.
    batch_count := scene.batches.count;
    args := NewArray(max(batch_count * r.view_count * 5, 5), u32,, frame_allocator(r.frame_memory));

    for v: 0..r.view_count - 1 {
        for b, bi: scene.batches {
            base := (v * batch_count + bi) * 5;
            args[base + 0] = b.index_count;
            args[base + 1] = 0;
            args[base + 2] = b.first_index;
            args[base + 3] = cast,no_check(u32) b.base_vertex;
            args[base + 4] = 0;
        }
    }

    upload(gpu, *r.args_buffer, args, .Indirect | .Storage, "draw arguments");

    list_size := scene.instances.count;

    ensure(gpu, *r.visible_buffer, cast(u64) (max(list_size * r.view_count, 1) * size_of(u32)), .Storage, "visible");

    cull: Cull_Uniform;
    cull.prev_view_proj = r.frame.prev_view_proj;
    cull.instance_count = cast(u32) scene.instances.count;
    cull.batch_count = cast(u32) batch_count;
    cull.view_count = cast(u32) r.view_count;
    cull.list_size = cast(u32) list_size;
    upload_value(gpu, *r.cull_buffer, *cull, .Uniform, "cull");

    // One draw record per batch and view, then one per blended instance.
    draw_count := batch_count * r.view_count + scene.blended.count;
    draws := NewArray(max(draw_count, 1) * DRAW_STRIDE / 4, u32,, frame_allocator(r.frame_memory));

    for v: 0..r.view_count - 1 {
        for b, bi: scene.batches {
            base := (v * batch_count + bi) * DRAW_STRIDE / 4;
            draws[base + 0] = cast(u32) (v * list_size) + b.visible_offset;
            draws[base + 1] = cast(u32) v;
            draws[base + 2] = NO_TEXTURE;
        }
    }

    for scene.blended {
        base := (batch_count * r.view_count + it_index) * DRAW_STRIDE / 4;
        draws[base + 0] = 0;
        draws[base + 1] = 0;
        draws[base + 2] = cast(u32) it;
    }

    upload(gpu, *r.draw_buffer, draws, .Uniform, "draws");

    zero: [4] u32;

    upload(gpu, *r.cull_stats_buffer, zero, .Storage | .CopySrc, "cull stats");

    lights := r.lights;
    if !lights.count {
        empty: [1] Gpu_Light;
        upload(gpu, *r.light_buffer, empty, .Storage, "lights");
    } else {
        upload(gpu, *r.light_buffer, lights, .Storage, "lights");
    }

    line_count := r.line_vertices.count;
    if line_count {
        upload(gpu, *r.line_buffer, r.line_vertices, .Storage, "lines");
    } else {
        empty: [2] Line_Vertex;
        upload(gpu, *r.line_buffer, empty, .Storage, "lines");
    }

    if r.sprites.count {
        upload(gpu, *r.sprite_buffer, r.sprites, .Storage, "sprites");
    } else {
        empty: [1] Gpu_Sprite;
        upload(gpu, *r.sprite_buffer, empty, .Storage, "sprites");
    }

    ssao := Ssao_Uniform.{ r.settings.ssao_radius, r.settings.ssao_intensity, cast(u32) r.settings.ssao_samples, 0.02 };

    upload_value(gpu, *r.ssao_buffer, *ssao, .Uniform, "ssao");
    ssr := Ssr_Uniform.{ cast(u32) r.settings.ssr_steps, r.settings.ssr_thickness, r.settings.ssr_distance, r.settings.ssr_max_roughness };

    upload_value(gpu, *r.ssr_buffer, *ssr, .Uniform, "ssr");
    fxaa := Fxaa_Uniform.{ cast(u32) r.settings.fxaa, cast(u32) webgpu_format_is_srgb(r.output_format), 0, 0 };

    upload_value(gpu, *r.fxaa_buffer, *fxaa, .Uniform, "fxaa");

    r.stats.batches = batch_count;
    r.stats.instances = scene.instances.count;
}

Cull_Uniform :: struct {
    prev_view_proj: [16] float;
    instance_count: u32;
    batch_count: u32;
    view_count: u32;
    list_size: u32;
}

Ssao_Uniform :: struct {
    radius: float;
    intensity: float;
    samples: u32;
    bias: float;
}

Ssr_Uniform :: struct {
    steps: u32;
    thickness: float;
    max_distance: float;
    max_roughness: float;
}

Fxaa_Uniform :: struct {
    enabled: u32;
    output_srgb: u32;
    pad0: u32;
    pad1: u32;
}

start_readback :: (r: *Renderer) {
    r.readback_state = .{ pending = true };

    info: WGPUBufferMapCallbackInfo;
    info.mode = .AllowProcessEvents;
    info.callback = (status: WGPUMapAsyncStatus, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
        state := cast(*Readback_State) userdata1;
        state.status = status;
        state.done = true;
    };

    info.userdata1 = *r.readback_state;
    wgpuBufferMapAsync(r.cull_stats_readback, .Read, 0, 16, info);
}

poll_readbacks :: (r: *Renderer) {
    wgpuInstanceProcessEvents(r.gpu.instance);
    collect_timing(*r.timer, r.profiler);
    if !r.readback_state.pending || !r.readback_state.done return;

    if r.readback_state.status == .Success {
        counts := cast(*u32) wgpuBufferGetConstMappedRange(r.cull_stats_readback, 0, 16);
        if counts {
            r.stats.frustum_culled = counts[0];
            r.stats.occlusion_culled = counts[1];
            r.stats.visible = counts[2];
            r.stats.gpu_stats_frames += 1;
        }

        wgpuBufferUnmap(r.cull_stats_readback);
    }

    r.readback_state = .{};
}
