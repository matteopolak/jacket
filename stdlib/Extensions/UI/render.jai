// The WebGPU renderer: turns a frame's display list into one instanced draw per clip rectangle.
//
// One pipeline draws everything. Each display list entry becomes one instance of a quad; rounded
// rectangles are evaluated as a signed distance in the fragment shader and glyphs sample the atlas
// texture. The same renderer draws into a window's surface or, for tests and screenshots, into an
// offscreen texture it reads back.

// A renderer bound to one window or to an offscreen target.
Renderer :: struct {
    gpu: *Gpu; // the device it draws with: its own, or one shared with the app
    owns_gpu: bool;
    instance: WGPUInstance; // borrowed from `gpu`
    device: WGPUDevice; // borrowed from `gpu`: the device the app's textures must be made on
    queue: WGPUQueue; // borrowed from `gpu`
    surface: WGPUSurface; // null when rendering offscreen
    format: WGPUTextureFormat; // what the target is made of; pipelines and surfaces use it
    pipeline: WGPURenderPipeline;
    uniforms: WGPUBuffer;
    instances: WGPUBuffer;
    instance_capacity: int;
    bind_group: WGPUBindGroup;
    atlas: WGPUTexture;
    atlas_view: WGPUTextureView;
    sampler: WGPUSampler;
    linear_sampler: WGPUSampler; // for views the app renders to
    atlas_version: int;
    width: int; // target size in pixels
    height: int;
    target: WGPUTexture; // offscreen only
    target_view: WGPUTextureView;
    staged: [..] Instance_Data;
    batches: [..] Batch;
    sources: [..] Source_Ref; // the textures this encode draws from, as the batches name them
    images: [..] Cached_Image; // CPU images that stay on the GPU while they are drawn
    views: [..] Cached_View; // bind groups of the app's texture views
    instances_generation: int; // changes when `instances` is replaced, which drops every bind group
    frame_id: int;
    stats: Renderer_Stats;
    vsync := true; // a surface waits for the display before showing a frame; see `set_vsync`
    frames: Frame_Queue; // frames `present` submitted that the GPU has not finished
}

// What the renderer did, counted since the last `reset_stats`. Tests assert on these; they count
// work, not time.
//
// ```jai,no_run
// renderer := create_offscreen_renderer(64, 64);
// defer close(renderer);
// assert(renderer.stats.image_uploads == 0);
// ```
Renderer_Stats :: struct {
    encodes: int; // display lists drawn
    draw_calls: int;
    image_uploads: int; // CPU images copied to the GPU
    image_cache_hits: int; // CPU images drawn from the copy already there
    image_evictions: int; // copies dropped because no frame drew them
    view_groups_created: int; // bind groups made for the app's texture views
    view_groups_released: int;
}

#scope_module

// One entry of the instance buffer, as the shader reads it.
Instance_Data :: struct {
    rect: Vec4; // x, y, width, height in pixels
    uv: Vec4;
    color: Color;
    border_color: Color;
    params: Vec4; // radius, border width, what it is (see the shader), a gradient's angle
    color2: Color; // a gradient's end colour
}

#scope_export

#scope_module

// A run of instances drawn with one scissor rectangle.
Batch :: struct {
    first: int;
    count: int;
    x: int;
    y: int;
    w: int;
    h: int;
    source: int = -1; // the entry of `Renderer.sources` it samples, or -1 for the glyph atlas
}

#scope_export

// Pixels read back from an offscreen render: rows top to bottom, 4 bytes per pixel (R, G, B, A).
Rendered_Image :: struct {
    width: int;
    height: int;
    pixels: [..] u8;
}

// Create a renderer drawing into `window`'s surface. Returns null if no GPU or surface is available.
//
// - window: the window to draw into.
// - width: the drawable width in pixels.
// - height: the drawable height in pixels.
// - gpu: the GPU to share with the app and with other windows' renderers. Null makes one that the
//   renderer owns and releases. A shared one must outlive the renderer.
// - vsync: wait for the display before showing each frame (see `set_vsync`).
//
// ```jai,no_run,skip_on(android, ios)
// #import "Window_Creation";
//
// window := create_window(800, 600, "ui");
// renderer := create_window_renderer(window, 800, 600);
// ```
create_window_renderer :: (window: Window_Type, width: int, height: int, gpu: *Gpu = null, vsync := true) -> *Renderer {
    r := New(Renderer);
    r.vsync = vsync;

    if !borrow_gpu(r, gpu, window) {
        free(r);
        return null;
    }

    r.surface = webgpu_create_surface(r.instance, window);

    if !r.surface {
        close(r);
        return null;
    }

    r.format = webgpu_surface_format(r.surface, r.gpu.adapter);
    resize_target(r, width, height);
    create_pipeline(r);

    return r;
}

// Create a renderer drawing into an offscreen texture of `width` by `height` pixels, for tests and
// screenshots. Returns null if instance, adapter or device setup fails.
//
// - width: the target width in pixels.
// - height: the target height in pixels.
// - adapter_options: optional WebGPU adapter selection; null uses the default adapter. Ignored when `gpu` is given.
// - gpu: the GPU to share with the app. Null makes one that the renderer owns and releases.
//
// ```jai,no_run
// ui := headless();
// defer free(*ui);
// renderer := create_offscreen_renderer(640, 480);
// defer close(renderer);
// image := render_to_image(renderer, *ui, rgb(20, 20, 30));
// ```
create_offscreen_renderer :: (width: int, height: int, adapter_options: *WGPURequestAdapterOptions = null, gpu: *Gpu = null) -> *Renderer {
    r := New(Renderer);

    if gpu {
        r.gpu = gpu;
    } else {
        r.gpu = create_gpu(WT.INVALID_WINDOW, adapter_options);
        r.owns_gpu = true;
    }

    if !r.gpu {
        free(r);
        return null;
    }

    use_gpu(r);
    r.format = .RGBA8Unorm;
    resize_target(r, width, height);
    create_pipeline(r);

    return r;
}

// Release the renderer and its GPU objects. A GPU it borrowed stays open.
//
// - r: the renderer to release.
//
// ```jai,no_run
// renderer := create_offscreen_renderer(320, 200);
// close(renderer);
// ```
close :: (r: *Renderer) {
    // The GPU's callbacks write to `r.frames`: let them finish first.
    webgpu_frames_drain(*r.frames, r.instance);

    drop_cached(r);

    if r.target_view wgpuTextureViewRelease(r.target_view);
    if r.target wgpuTextureRelease(r.target);
    if r.bind_group wgpuBindGroupRelease(r.bind_group);
    if r.instances wgpuBufferRelease(r.instances);
    if r.uniforms wgpuBufferRelease(r.uniforms);
    if r.atlas_view wgpuTextureViewRelease(r.atlas_view);
    if r.atlas wgpuTextureRelease(r.atlas);
    if r.sampler wgpuSamplerRelease(r.sampler);
    if r.linear_sampler wgpuSamplerRelease(r.linear_sampler);
    if r.pipeline wgpuRenderPipelineRelease(r.pipeline);
    if r.surface wgpuSurfaceRelease(r.surface);
    if r.owns_gpu close(r.gpu);

    array_free(r.staged);
    array_free(r.batches);
    array_free(r.sources);
    array_free(r.images);
    array_free(r.views);
    free(r);
}

// Zero the counters in `r.stats`.
//
// ```jai,no_run
// renderer := create_offscreen_renderer(64, 64);
// defer close(renderer);
// reset_stats(renderer);
// ```
reset_stats :: (r: *Renderer) {
    r.stats = .{};
}

// Match the target to a new size in pixels (a window resize).
//
// - r: the renderer to resize.
// - width: the new width in pixels. Zero or less does nothing.
// - height: the new height in pixels. Zero or less does nothing.
//
// ```jai,no_run
// renderer := create_offscreen_renderer(320, 200);
// resize_target(renderer, 640, 400);
// ```
resize_target :: (r: *Renderer, width: int, height: int) {
    if width <= 0 || height <= 0 return;

    r.width = width;
    r.height = height;

    if r.surface {
        config: WGPUSurfaceConfiguration;
        config.device = r.device;
        config.format = r.format;
        config.usage = .RenderAttachment;
        config.width = cast(u32) width;
        config.height = cast(u32) height;
        config.presentMode = webgpu_present_mode(r.surface, r.gpu.adapter, r.vsync);
        config.alphaMode = .Auto;
        wgpuSurfaceConfigure(r.surface, *config);
    } else {
        if r.target_view wgpuTextureViewRelease(r.target_view);
        if r.target wgpuTextureRelease(r.target);

        desc: WGPUTextureDescriptor;
        desc.usage = .RenderAttachment | .CopySrc;
        desc.dimension = ._2D;
        desc.size = .{ cast(u32) width, cast(u32) height, 1 };
        desc.format = r.format;
        r.target = wgpuDeviceCreateTexture(r.device, *desc);
        r.target_view = wgpuTextureCreateView(r.target, null);
    }
}

// Turn waiting for the display on or off. With it on, showing a frame waits for the next refresh, so
// the app draws no faster than the display; off, frames show as soon as they are done (without
// tearing where the surface can). An offscreen renderer has nothing to wait for.
//
// - r: the window renderer.
// - on: whether to wait.
//
// ```jai,no_run
// renderer: *Renderer;
// set_vsync(renderer, false);
// ```
set_vsync :: (r: *Renderer, on: bool) {
    if r.vsync == on return;

    r.vsync = on;
    if r.surface resize_target(r, r.width, r.height);
}

// Draw the UI's display list into the window. Returns false when there was nothing to draw into
// (the window is hidden) and the frame should be tried again.
//
// - r: the window renderer.
// - ui: the UI whose display list to draw.
// - clear: the colour the window is cleared to first.
//
// ```jai,no_run,skip_on(android, ios)
// #import "Window_Creation";
//
// ui := headless();
// defer free(*ui);
// window := create_window(800, 600, "ui");
// renderer := create_window_renderer(window, 800, 600);
// present(renderer, *ui, rgb(20, 20, 30));
// ```
present :: (r: *Renderer, ui: *UI_State, clear: Color) -> bool {
    frame: WGPUSurfaceTexture;

    wgpuSurfaceGetCurrentTexture(r.surface, *frame);

    if frame.status == WEBGPU_SURFACE_OCCLUDED return false;

    if frame.status != .SuccessOptimal && frame.status != .SuccessSuboptimal {
        resize_target(r, r.width, r.height);
        return false;
    }

    view := wgpuTextureCreateView(frame.texture, null);

    encode(r, ui, view, clear);
    webgpu_frame_submitted(*r.frames, r.queue);
    webgpu_present(r.surface);
    wgpuTextureViewRelease(view);
    wgpuTextureRelease(frame.texture);

    return true;
}

// Draw the UI's display list offscreen and read the pixels back. Free `pixels` with `array_free`.
//
// - r: the offscreen renderer.
// - ui: the UI whose display list to draw.
// - clear: the colour the target is cleared to first.
//
// ```jai,no_run
// ui := headless();
// defer free(*ui);
// renderer := create_offscreen_renderer(320, 200);
// defer close(renderer);
// image := render_to_image(renderer, *ui, rgb(255, 255, 255));
// ```
render_to_image :: (r: *Renderer, ui: *UI_State, clear: Color) -> Rendered_Image {
    encode(r, ui, r.target_view, clear);

    image: Rendered_Image;
    image.width = r.width;
    image.height = r.height;

    pixels := webgpu_read_texture(r.instance, r.device, r.queue, r.target, cast(s32) r.width, cast(s32) r.height);

    image.pixels.data = pixels.data;
    image.pixels.count = pixels.count;
    image.pixels.allocated = pixels.count;

    return image;
}

// Draw the UI's last frame offscreen and write it to `path` as a PNG. Needs a GPU; build the UI
// with `system_fonts` for readable text. Returns false when there is no adapter or the file
// cannot be written.
//
// - ui: the UI whose last frame to draw.
// - path: where to write the PNG.
//
// ```jai,no_run
// ui := headless();
// defer free(*ui);
// write_screenshot(*ui, "frame.png");
// ```
write_screenshot :: (ui: *UI_State, path: string) -> bool {
    width := cast(int) round_half_up(ui.size.x * ui.text.scale);
    height := cast(int) round_half_up(ui.size.y * ui.text.scale);
    r := create_offscreen_renderer(width, height);

    if !r return false;

    defer close(r);

    image := render_to_image(r, ui, ui.theme_value.background);

    defer array_free(image.pixels);
    if !image.pixels.count return false;

    // Offscreen targets are premultiplied over an opaque clear colour, so alpha is already 255.
    picture := Image.{ cast(s32) image.width, cast(s32) image.height, .RGBA8, image.pixels };
    png := encode_image(picture, .PNG);

    defer array_free(png);

    return write_entire_file(path, string.{ png.count, png.data });
}

#scope_module

SHADER :: #string WGSL
struct Globals { size: vec2f, linear_target: f32, pad: f32 }
struct Inst { rect: vec4f, uv: vec4f, color: vec4f, border_color: vec4f, params: vec4f, color2: vec4f }

@group(0) @binding(0) var<uniform> g: Globals;
@group(0) @binding(1) var<storage, read> insts: array<Inst>;
@group(0) @binding(2) var atlas: texture_2d<f32>;
@group(0) @binding(3) var samp: sampler;

struct VOut {
    @builtin(position) pos: vec4f,
    @location(0) local: vec2f,
    @location(1) uv: vec2f,
    @location(2) @interpolate(flat) idx: u32,
}

@vertex fn vs(@builtin(vertex_index) vi: u32, @builtin(instance_index) ii: u32) -> VOut {
    let corner = vec2f(f32(vi & 1u), f32((vi >> 1u) & 1u));
    let inst = insts[ii];
    var out: VOut;
    if (inst.params.z > 97.0) {
        // Vertex data for the polygon before it: nothing to draw.
        out.pos = vec4f(2.0, 2.0, 2.0, 1.0);
        out.local = vec2f(0.0);
        out.uv = vec2f(0.0);
        out.idx = ii;
        return out;
    }
    let px = inst.rect.xy + corner * inst.rect.zw;
    out.pos = vec4f(px.x / g.size.x * 2.0 - 1.0, 1.0 - px.y / g.size.y * 2.0, 0.0, 1.0);
    out.local = corner * inst.rect.zw;
    out.uv = mix(inst.uv.xy, inst.uv.zw, corner);
    out.idx = ii;
    return out;
}

fn poly_vertex(base: u32, k: u32) -> vec2f {
    let d = insts[base + 1u + k / 8u];
    let s = k % 8u;
    var v: vec4f;
    switch (s / 2u) {
        case 0u: { v = d.rect; }
        case 1u: { v = d.uv; }
        case 2u: { v = d.color; }
        default: { v = d.border_color; }
    }
    return select(v.xy, v.zw, (s & 1u) == 1u);
}

// Signed distance in pixels to a vector shape (negative inside), by the kind in params.z.
fn shape_distance(inst: Inst, idx: u32, p: vec2f) -> f32 {
    let kind = inst.params.z;

    if (kind < 4.5) {
        // A segment with round ends.
        let a = inst.uv.xy;
        let ba = inst.uv.zw - a;
        let pa = p - a;
        let h = clamp(dot(pa, ba) / max(dot(ba, ba), 0.000001), 0.0, 1.0);
        return length(pa - ba * h) - inst.params.x;
    }

    if (kind < 5.5) {
        // A circle outline, or an arc of it with round ends.
        let q = p - inst.uv.xy;
        let r = inst.uv.z;
        let hw = inst.uv.w;
        let tau = 6.2831853;
        var t = atan2(q.y, q.x) - inst.params.x;
        t = t - tau * floor(t / tau);

        if (t <= inst.params.y) {
            return abs(length(q) - r) - hw;
        }

        let s0 = inst.params.x;
        let s1 = inst.params.x + inst.params.y;
        let e0 = vec2f(cos(s0), sin(s0)) * r;
        let e1 = vec2f(cos(s1), sin(s1)) * r;
        return min(length(q - e0), length(q - e1)) - hw;
    }

    if (kind < 6.5) {
        // An ellipse, filled or outlined inside.
        let q = p - inst.uv.xy;
        let radii = max(inst.uv.zw, vec2f(0.001));
        let k0 = length(q / radii);
        let k1 = length(q / (radii * radii));
        var d = -min(radii.x, radii.y);
        if (k1 > 0.000001) { d = k0 * (k0 - 1.0) / k1; }
        if (inst.params.w > 0.0) { d = max(d, -inst.params.w - d); }
        return d;
    }

    // A convex polygon, its vertices in the entries after this one.
    let n = u32(inst.params.x);
    var prev = poly_vertex(idx, n - 1u);
    var d = -1000000.0;

    for (var i = 0u; i < n; i = i + 1u) {
        let cur = poly_vertex(idx, i);
        let e = cur - prev;
        let nrm = vec2f(e.y, -e.x) / max(length(e), 0.000001);
        d = max(d, dot(p - prev, nrm));
        prev = cur;
    }

    return d;
}

@fragment fn fs(in: VOut) -> @location(0) vec4f {
    let inst = insts[in.idx];

    if (inst.params.z > 9.5 && inst.params.z < 10.5) {
        // A soft shadow: fades from the shape's edge outwards.
        let c = inst.uv.xy + inst.uv.zw * 0.5;
        let half = inst.uv.zw * 0.5;
        let p = inst.rect.xy + in.local - c;
        let r = min(inst.params.x, min(half.x, half.y));
        let q = abs(p) - (half - vec2f(r));
        let d = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
        let fade = 1.0 - smoothstep(-inst.params.y, inst.params.y, d);
        let alpha = inst.color.a * fade;
        return vec4f(inst.color.rgb * alpha, alpha);
    }

    if (inst.params.z > 8.5 && inst.params.z < 9.5) {
        // A rounded rectangle filled with a gradient.
        let half = inst.rect.zw * 0.5;
        let p = in.local - half;
        let r = min(inst.params.x, min(half.x, half.y));
        let q = abs(p) - (half - vec2f(r));
        let d = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
        let outer = clamp(0.5 - d, 0.0, 1.0);
        let dir = vec2f(sin(inst.params.w), cos(inst.params.w));
        let extent = max(abs(half.x * dir.x) + abs(half.y * dir.y), 0.0001);
        let t = clamp(dot(p, dir) / extent * 0.5 + 0.5, 0.0, 1.0);
        var fill = mix(premultiply(inst.color), premultiply(inst.color2), t);

        if (inst.params.y > 0.0) {
            let inner = clamp(0.5 - (d + inst.params.y), 0.0, 1.0);
            fill = mix(premultiply(inst.border_color), fill, inner);
        }

        return fill * outer;
    }

    if (inst.params.z > 3.5 && inst.params.z < 8.5) {
        let d = shape_distance(inst, in.idx, inst.rect.xy + in.local);
        let alpha = clamp(0.5 - d, 0.0, 1.0) * inst.color.a;
        return vec4f(inst.color.rgb * alpha, alpha);
    }

    if (inst.params.z > 2.5) {
        // A texture the app rendered: opaque but for its node's opacity, filtered.
        let c = textureSampleLevel(atlas, samp, in.uv, 0.0);
        return vec4f(c.rgb, 1.0) * inst.color.a;
    }

    if (inst.params.z > 1.5) {
        let c = textureSampleLevel(atlas, samp, in.uv, 0.0);
        let a = c.a * inst.color.a;
        return vec4f(c.rgb * a, a);
    }

    if (inst.params.z > 0.5) {
        let a = text_coverage(textureSampleLevel(atlas, samp, in.uv, 0.0).r, inst.color.rgb) * inst.color.a;
        return vec4f(inst.color.rgb * a, a);
    }

    let half = inst.rect.zw * 0.5;
    let p = in.local - half;
    let r = min(inst.params.x, min(half.x, half.y));
    let q = abs(p) - (half - vec2f(r));
    let d = length(max(q, vec2f(0.0))) + min(max(q.x, q.y), 0.0) - r;
    let outer = clamp(0.5 - d, 0.0, 1.0);
    var fill = premultiply(inst.color);

    // Blend border into fill premultiplied: a faint border colour must not lend its full rgb to the
    // pixels a curved edge shares with the fill, which would draw bright rims on rounded corners.
    if (inst.params.y > 0.0) {
        let inner = clamp(0.5 - (d + inst.params.y), 0.0, 1.0);
        fill = mix(premultiply(inst.border_color), fill, inner);
    }

    return fill * outer;
}

// Glyph coverage as the blend wants it. Light text on a dark background blended by encoded value looks
// thin, because a half-covered pixel is darker than half the light. The coverage becomes the one whose
// encoded blend equals the blend done in linear light, against the background of opposite brightness;
// dark text keeps its coverage. A target that encodes on write (`linear_target`) already blends in linear light.
fn text_coverage(coverage: f32, color: vec3f) -> f32 {
    if (g.linear_target > 0.5) {
        return coverage;
    }

    let l = clamp(dot(color, vec3f(0.2126, 0.7152, 0.0722)), 0.0, 1.0);
    let t = clamp((l - 0.5) * 2.0, 0.0, 1.0);
    let bg = 1.0 - l;
    let blended = pow(coverage * pow(l, 2.2) + (1.0 - coverage) * pow(bg, 2.2), 1.0 / 2.2);
    let linear = clamp((blended - bg) / max(l - bg, 0.01), 0.0, 1.0);

    return mix(coverage, linear, t);
}

fn premultiply(c: vec4f) -> vec4f {
    return vec4f(c.rgb * c.a, c.a);
}
WGSL

// Take the GPU `r` draws with: the app's, or a new one for `window`.
borrow_gpu :: (r: *Renderer, gpu: *Gpu, window: Window_Type) -> bool {
    if gpu {
        r.gpu = gpu;
    } else {
        r.gpu = create_gpu(window);
        r.owns_gpu = true;
    }

    if !r.gpu return false;

    use_gpu(r);

    return true;
}

use_gpu :: (r: *Renderer) {
    r.instance = r.gpu.instance;
    r.device = r.gpu.device;
    r.queue = r.gpu.queue;
}

create_pipeline :: (r: *Renderer) {
    wgsl: WGPUShaderSourceWGSL;
    wgsl.code = to_string_view(SHADER);
    shader_desc: WGPUShaderModuleDescriptor;
    shader_desc.nextInChain = *wgsl.chain;
    shader := wgpuDeviceCreateShaderModule(r.device, *shader_desc);

    blend: WGPUBlendState;
    blend.color = .{ .Add, .One, .OneMinusSrcAlpha };
    blend.alpha = .{ .Add, .One, .OneMinusSrcAlpha };

    target: WGPUColorTargetState;
    target.format = r.format;
    target.writeMask = .All;
    target.blend = *blend;

    fragment: WGPUFragmentState;
    fragment.module = shader;
    fragment.entryPoint = to_string_view("fs");
    fragment.targetCount = 1;
    fragment.targets = *target;

    desc: WGPURenderPipelineDescriptor;
    desc.label = to_string_view("ui");
    desc.vertex.module = shader;
    desc.vertex.entryPoint = to_string_view("vs");
    desc.primitive.topology = .TriangleStrip;
    desc.multisample.count = 1;
    desc.multisample.mask = 0xFFFF_FFFF;
    desc.fragment = *fragment;
    r.pipeline = wgpuDeviceCreateRenderPipeline(r.device, *desc);
    wgpuShaderModuleRelease(shader);

    buffer_desc: WGPUBufferDescriptor;
    buffer_desc.size = 16;
    buffer_desc.usage = .Uniform | .CopyDst;
    r.uniforms = wgpuDeviceCreateBuffer(r.device, *buffer_desc);

    sampler_desc: WGPUSamplerDescriptor;
    sampler_desc.addressModeU = .ClampToEdge;
    sampler_desc.addressModeV = .ClampToEdge;
    sampler_desc.addressModeW = .ClampToEdge;
    sampler_desc.magFilter = .Nearest;
    sampler_desc.minFilter = .Nearest;
    r.sampler = wgpuDeviceCreateSampler(r.device, *sampler_desc);

    sampler_desc.magFilter = .Linear;
    sampler_desc.minFilter = .Linear;
    r.linear_sampler = wgpuDeviceCreateSampler(r.device, *sampler_desc);

    atlas_desc: WGPUTextureDescriptor;
    atlas_desc.usage = .TextureBinding | .CopyDst;
    atlas_desc.dimension = ._2D;
    atlas_desc.size = .{ ATLAS_SIZE, ATLAS_SIZE, 1 };
    atlas_desc.format = .R8Unorm;
    r.atlas = wgpuDeviceCreateTexture(r.device, *atlas_desc);
    r.atlas_view = wgpuTextureCreateView(r.atlas, null);
    r.atlas_version = -1;
}

ATLAS_SIZE :: 1024;

// Make sure the instance buffer holds `count` instances, which invalidates the bind group.
ensure_instance_capacity :: (r: *Renderer, count: int) {
    if count <= r.instance_capacity && r.bind_group return;

    capacity := max(r.instance_capacity, 256);
    while capacity < count capacity *= 2;

    if capacity != r.instance_capacity || !r.instances {
        if r.instances wgpuBufferRelease(r.instances);

        desc: WGPUBufferDescriptor;
        desc.size = cast(u64) (capacity * size_of(Instance_Data));
        desc.usage = .Storage | .CopyDst;
        r.instances = wgpuDeviceCreateBuffer(r.device, *desc);
        r.instance_capacity = capacity;
        r.instances_generation += 1;
    }

    if r.bind_group wgpuBindGroupRelease(r.bind_group);

    r.bind_group = make_bind_group(r, r.atlas_view, r.sampler);
}

// A bind group that draws `texture` (the atlas, an image or an app's view) with the shared uniforms and instances.
make_bind_group :: (r: *Renderer, texture: WGPUTextureView, sampler: WGPUSampler) -> WGPUBindGroup {
    entries: [4] WGPUBindGroupEntry;
    entries[0].binding = 0;
    entries[0].buffer = r.uniforms;
    entries[0].size = 16;
    entries[1].binding = 1;
    entries[1].buffer = r.instances;
    entries[1].size = cast(u64) (r.instance_capacity * size_of(Instance_Data));
    entries[2].binding = 2;
    entries[2].textureView = texture;
    entries[3].binding = 3;
    entries[3].sampler = sampler;

    desc: WGPUBindGroupDescriptor;
    desc.layout = wgpuRenderPipelineGetBindGroupLayout(r.pipeline, 0);
    desc.entryCount = 4;
    desc.entries = entries.data;
    group := wgpuDeviceCreateBindGroup(r.device, *desc);

    wgpuBindGroupLayoutRelease(desc.layout);

    return group;
}

// A texture a batch samples instead of the atlas: a CPU image or one of the app's views.
Source_Ref :: struct {
    kind: Draw_Kind;
    image: Image;
    version: u64;
    view: WGPUTextureView;
    group: WGPUBindGroup; // chosen once the instance buffer is final
}

// A CPU image that lives on the GPU for as long as frames keep drawing it.
Cached_Image :: struct {
    pixels: *u8; // where the app's pixels are: with the size, what names the image
    width: s32;
    height: s32;
    stamp: u64; // the version, or a hash of the pixels, that the texture holds
    uploaded: bool;
    texture: WGPUTexture;
    view: WGPUTextureView;
    group: WGPUBindGroup;
    generation: int; // `instances_generation` when `group` was made
    used: int; // the last `frame_id` that drew it
}

// The bind group of one of the app's texture views.
Cached_View :: struct {
    view: WGPUTextureView;
    group: WGPUBindGroup;
    generation: int;
    used: int;
}

// `color` as the floats a target wants: a `*_SRGB` target encodes on write and takes linear light,
// any other takes the encoded values.
target_color :: (color: Color, srgb: bool) -> Color {
    v := ifx srgb then to_linear_floats(color) else to_encoded_floats(color);

    return .{ v.x, v.y, v.z, v.w };
}

// Turn the display list into instances and batches, upload them, and draw.
encode :: (r: *Renderer, ui: *UI_State, view: WGPUTextureView, clear: Color) {
    scale := ui.text.scale;

    r.frame_id += 1;
    r.stats.encodes += 1;
    array_reset(*r.staged);
    array_reset(*r.batches);
    array_reset(*r.sources);

    current := Batch.{ 0, 0, 0, 0, r.width, r.height, -1 };
    srgb := webgpu_format_is_srgb(r.format);

    for cmd: ui.draw.cmds {
        if cmd.kind == .CLIP {
            if current.count > 0 array_add(*r.batches, current);

            x0 := clamp(cast(int) floor(cmd.rect.x * scale), 0, r.width);
            y0 := clamp(cast(int) floor(cmd.rect.y * scale), 0, r.height);
            x1 := clamp(cast(int) ceil((cmd.rect.x + cmd.rect.w) * scale), 0, r.width);
            y1 := clamp(cast(int) ceil((cmd.rect.y + cmd.rect.h) * scale), 0, r.height);

            current = .{ r.staged.count, 0, x0, y0, x1 - x0, y1 - y0, -1 };
            continue;
        }

        textured := cmd.kind == .IMAGE || cmd.kind == .GPU_VIEW;

        if textured {
            // Each textured quad is its own batch: it binds its own texture.
            if current.count > 0 array_add(*r.batches, current);

            current.first = r.staged.count;
            current.count = 0;
            current.source = r.sources.count;
            array_add(*r.sources, .{ kind = cmd.kind, image = cmd.image, version = cmd.version, view = cmd.view });
        } else if current.source >= 0 {
            if current.count > 0 array_add(*r.batches, current);
            current.first = r.staged.count;
            current.count = 0;
            current.source = -1;
        }

        instance: Instance_Data;
        instance.rect = .{ cmd.rect.x * scale, cmd.rect.y * scale, cmd.rect.w * scale, cmd.rect.h * scale };
        instance.color = target_color(cmd.color, srgb);
        instance.border_color = target_color(cmd.border_color, srgb);

        if cmd.kind == .GPU_VIEW {
            instance.uv = .{ 0, 0, 1, 1 };
            instance.params = .{ 0, 0, 3, 0 };
        } else if cmd.kind == .IMAGE {
            instance.uv = cmd.uv;
            instance.params = .{ 0, 0, 2, 0 };
        } else if cmd.kind == .GLYPH {
            instance.uv = cmd.uv;
            instance.params = .{ 0, 0, 1, 0 };
        } else if cmd.kind == .LINE {
            instance.uv = cmd.uv * scale;
            instance.params = .{ cmd.radius * scale, 0, 4, 0 };
        } else if cmd.kind == .ARC {
            instance.uv = cmd.uv * scale;
            instance.params = .{ cmd.radius, cmd.border, 5, 0 };
        } else if cmd.kind == .ELLIPSE {
            instance.uv = cmd.uv * scale;
            instance.params = .{ 0, 0, 6, cmd.border * scale };
        } else if cmd.kind == .POLYGON {
            instance.params = .{ cmd.radius, 0, 7, 0 };
        } else if cmd.kind == .GRADIENT {
            instance.color2 = target_color(cmd.color2, srgb);
            instance.params = .{ cmd.radius * scale, cmd.border * scale, 9, cmd.uv.x };
        } else if cmd.kind == .SHADOW {
            instance.uv = cmd.uv * scale;
            instance.params = .{ cmd.radius * scale, cmd.border * scale, 10, 0 };
        } else if cmd.kind == .POLYGON_DATA {
            instance.uv = cmd.uv * scale;
            // Vertices, not colours: scaled to pixels, never encoded.
            instance.color = .{ cmd.color.r * scale, cmd.color.g * scale, cmd.color.b * scale, cmd.color.a * scale };
            instance.border_color = .{ cmd.border_color.r * scale, cmd.border_color.g * scale, cmd.border_color.b * scale, cmd.border_color.a * scale };
            instance.params = .{ 0, 0, 98, 0 };
        } else {
            instance.params = .{ cmd.radius * scale, cmd.border * scale, 0, 0 };
        }

        array_add(*r.staged, instance);
        current.count += 1;
    }

    if current.count > 0 array_add(*r.batches, current);

    ensure_instance_capacity(r, r.staged.count);

    for *r.sources {
        it.group = ifx it.kind == .IMAGE then image_group(r, it) else view_group(r, it.view);
    }

    if ui.text.atlas.version != r.atlas_version && ui.text.atlas.pixels.count == ATLAS_SIZE * ATLAS_SIZE {
        destination: WGPUTexelCopyTextureInfo;
        destination.texture = r.atlas;
        destination.aspect = .All;
        layout: WGPUTexelCopyBufferLayout;
        layout.bytesPerRow = ATLAS_SIZE;
        layout.rowsPerImage = ATLAS_SIZE;
        extent := WGPUExtent3D.{ ATLAS_SIZE, ATLAS_SIZE, 1 };

        wgpuQueueWriteTexture(r.queue, *destination, ui.text.atlas.pixels.data, cast(Native_Size) ui.text.atlas.pixels.count, *layout, *extent);
        r.atlas_version = ui.text.atlas.version;
    }

    globals := Vec4.{ cast(float) r.width, cast(float) r.height, ifx srgb then 1.0 else 0.0, 0 };

    wgpuQueueWriteBuffer(r.queue, r.uniforms, 0, *globals, 16);

    if r.staged.count {
        wgpuQueueWriteBuffer(r.queue, r.instances, 0, r.staged.data, cast(Native_Size) (r.staged.count * size_of(Instance_Data)));
    }

    color: WGPURenderPassColorAttachment;
    color.view = view;
    color.depthSlice = WGPU_DEPTH_SLICE_UNDEFINED;
    color.loadOp = .Clear;
    color.storeOp = .Store;
    clear_value := target_color(clear, srgb);

    color.clearValue = .{ clear_value.r, clear_value.g, clear_value.b, clear_value.a };
    pass_desc: WGPURenderPassDescriptor;
    pass_desc.colorAttachmentCount = 1;
    pass_desc.colorAttachments = *color;

    encoder := wgpuDeviceCreateCommandEncoder(r.device, null);
    pass := wgpuCommandEncoderBeginRenderPass(encoder, *pass_desc);

    wgpuRenderPassEncoderSetPipeline(pass, r.pipeline);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, r.bind_group, 0, null);

    for batch: r.batches {
        if batch.w <= 0 || batch.h <= 0 continue;

        binding := ifx batch.source >= 0 then r.sources[batch.source].group else r.bind_group;

        wgpuRenderPassEncoderSetBindGroup(pass, 0, binding, 0, null);
        wgpuRenderPassEncoderSetScissorRect(pass, cast(u32) batch.x, cast(u32) batch.y, cast(u32) batch.w, cast(u32) batch.h);
        wgpuRenderPassEncoderDraw(pass, 4, cast(u32) batch.count, 0, cast(u32) batch.first);
        r.stats.draw_calls += 1;
    }

    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
    commands := wgpuCommandEncoderFinish(encoder, null);

    wgpuQueueSubmit(r.queue, 1, *commands);
    wgpuCommandBufferRelease(commands);
    wgpuCommandEncoderRelease(encoder);

    sweep_cached(r);
}

// The bind group that draws `source`'s CPU image, uploading the pixels only when the texture does not already hold them.
image_group :: (r: *Renderer, source: *Source_Ref) -> WGPUBindGroup {
    picture := source.image;
    stamp := ifx source.version != 0 then source.version else hash_pixels(picture.pixels);
    entry: *Cached_Image;

    for *r.images {
        if it.pixels == picture.pixels.data && it.width == picture.width && it.height == picture.height {
            entry = it;
            break;
        }
    }

    if !entry {
        entry = array_add(*r.images);
        entry.pixels = picture.pixels.data;
        entry.width = picture.width;
        entry.height = picture.height;

        desc: WGPUTextureDescriptor;
        desc.usage = .TextureBinding | .CopyDst;
        desc.dimension = ._2D;
        desc.size = .{ cast(u32) picture.width, cast(u32) picture.height, 1 };
        desc.format = .RGBA8Unorm;
        entry.texture = wgpuDeviceCreateTexture(r.device, *desc);
        entry.view = wgpuTextureCreateView(entry.texture, null);
    }

    if entry.uploaded && entry.stamp == stamp {
        r.stats.image_cache_hits += 1;
    } else {
        destination: WGPUTexelCopyTextureInfo;
        destination.texture = entry.texture;
        destination.aspect = .All;
        layout: WGPUTexelCopyBufferLayout;
        layout.bytesPerRow = cast(u32) picture.width * 4;
        layout.rowsPerImage = cast(u32) picture.height;
        extent := WGPUExtent3D.{ cast(u32) picture.width, cast(u32) picture.height, 1 };

        wgpuQueueWriteTexture(r.queue, *destination, picture.pixels.data, cast(Native_Size) picture.pixels.count, *layout, *extent);
        entry.uploaded = true;
        entry.stamp = stamp;
        r.stats.image_uploads += 1;
    }

    if !entry.group || entry.generation != r.instances_generation {
        if entry.group wgpuBindGroupRelease(entry.group);

        entry.group = make_bind_group(r, entry.view, r.sampler);
        entry.generation = r.instances_generation;
    }

    entry.used = r.frame_id;

    return entry.group;
}

// The bind group that draws one of the app's texture views, made once per view and kept while frames draw it.
view_group :: (r: *Renderer, view: WGPUTextureView) -> WGPUBindGroup {
    entry: *Cached_View;

    for *r.views {
        if it.view == view {
            entry = it;
            break;
        }
    }

    if !entry {
        entry = array_add(*r.views);
        entry.view = view;
    }

    if !entry.group || entry.generation != r.instances_generation {
        if entry.group {
            wgpuBindGroupRelease(entry.group);
        } else {
            r.stats.view_groups_created += 1;
        }

        entry.group = make_bind_group(r, view, r.linear_sampler);
        entry.generation = r.instances_generation;
    }

    entry.used = r.frame_id;

    return entry.group;
}

// A hash of the bytes, a word at a time: cheap enough to run for every drawn image every frame.
hash_pixels :: (pixels: [] u8) -> u64 {
    hash: u64 = 14695981039346656037;
    words := pixels.count / 8;
    data := cast(*u64) pixels.data;

    for 0..words - 1 {
        hash = (hash ^ data[it]) * 1099511628211;
    }

    for words * 8..pixels.count - 1 {
        hash = (hash ^ pixels[it]) * 1099511628211;
    }

    return hash | 1; // never 0, which means "no version"
}

// Drop what no frame drew since the last one: the texture of an image that is gone, and the bind
// group of a view the app replaced.
sweep_cached :: (r: *Renderer) {
    index := r.images.count - 1;

    while index >= 0 {
        if r.images[index].used != r.frame_id {
            release_image(*r.images[index]);
            array_unordered_remove_by_index(*r.images, index);
            r.stats.image_evictions += 1;
        }

        index -= 1;
    }

    index = r.views.count - 1;

    while index >= 0 {
        if r.views[index].used != r.frame_id {
            if r.views[index].group wgpuBindGroupRelease(r.views[index].group);
            array_unordered_remove_by_index(*r.views, index);
            r.stats.view_groups_released += 1;
        }

        index -= 1;
    }
}

release_image :: (image: *Cached_Image) {
    if image.group wgpuBindGroupRelease(image.group);
    if image.view wgpuTextureViewRelease(image.view);
    if image.texture wgpuTextureRelease(image.texture);
}

// Release every cached texture and bind group.
drop_cached :: (r: *Renderer) {
    for *r.images release_image(it);
    for r.views if it.group wgpuBindGroupRelease(it.group);

    array_reset(*r.images);
    array_reset(*r.views);
}
