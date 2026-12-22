// The renderer's pipelines, its frame graph and the procedures that record each pass.

create_fixed_resources :: (r: *Renderer) {
    gpu := *r.gpu;

    r.samplers.material = create_sampler(gpu, .Linear, .Repeat, anisotropy = 8);
    r.samplers.linear_clamp = create_sampler(gpu, .Linear, .ClampToEdge);
    r.samplers.nearest = create_sampler(gpu, .Nearest, .ClampToEdge);
    r.samplers.shadow = create_sampler(gpu, .Linear, .ClampToEdge, compare = .GreaterEqual);

    usage := WGPUTextureUsage.TextureBinding | .CopyDst;

    r.white = create_texture(gpu, 1, 1, .RGBA8Unorm, usage, label = "white");
    white_pixel := u8.[255, 255, 255, 255];

    write_texture(gpu, *r.white, white_pixel.data, 1, 1, 4);

    r.black = create_texture(gpu, 1, 1, .RGBA8Unorm, usage, label = "black");
    black_pixel := u8.[0, 0, 0, 0];

    write_texture(gpu, *r.black, black_pixel.data, 1, 1, 4);

    r.no_shadows = create_texture(gpu, 1, 1, .Depth32Float, .TextureBinding | .RenderAttachment, label = "no shadows", array_view = true);

    pixels, width, height := font_pixels();

    defer array_free(pixels);
    r.font = create_texture(gpu, width, height, .RGBA8Unorm, usage, label = "font");
    write_texture(gpu, *r.font, pixels.data, width, height, 4);

    // Filled by `upload_sdf_atlas` as text needs glyphs.
    r.sdf = create_texture(gpu, Font_Module.SDF_ATLAS_SIZE, Font_Module.SDF_ATLAS_SIZE, .R8Unorm, usage, label = "sdf glyphs");

    r.cull_stats_readback = create_readback(gpu, 16);
}

create_readback :: (gpu: *Gpu_Device, size: u64) -> WGPUBuffer {
    desc: WGPUBufferDescriptor;
    desc.size = size;
    desc.usage = .MapRead | .CopyDst;
    return wgpuDeviceCreateBuffer(gpu.device, *desc);
}

HDR_FORMAT :: WGPUTextureFormat.RGBA16Float;
DEPTH_FORMAT :: WGPUTextureFormat.Depth32Float;
NORMAL_FORMAT :: WGPUTextureFormat.RGBA16Float;

create_pipelines :: (r: *Renderer) {
    gpu := *r.gpu;
    VF :: WGPUShaderStage.Vertex | .Fragment;
    F :: WGPUShaderStage.Fragment;
    V :: WGPUShaderStage.Vertex;
    C :: WGPUShaderStage.Compute;

    r.scene_layout = create_layout(gpu, "scene",
        bind(0, .UNIFORM, VF | C),
        bind(1, .STORAGE_READ, VF),
        bind(2, .STORAGE_READ, V),
        bind(3, .STORAGE_READ, V),
        bind(4, .STORAGE_READ, F),
        bind(5, .TEXTURE, F, dimension = ._2DArray),
        bind(6, .TEXTURE, F, dimension = ._2DArray),
        bind(7, .SAMPLER, F),
        bind(8, .STORAGE_READ, V),
        bind(9, .STORAGE_READ, V));
    r.draw_layout = create_layout(gpu, "draw", bind(0, .UNIFORM, VF, dynamic = true));
    r.lighting_layout = create_layout(gpu, "lighting",
        bind(0, .STORAGE_READ, F),
        bind(1, .STORAGE_READ, F),
        bind(2, .STORAGE_READ, F),
        bind(3, .TEXTURE_DEPTH, F, dimension = ._2DArray),
        bind(4, .SAMPLER_COMPARISON, F),
        bind(5, .TEXTURE, F),
        bind(6, .SAMPLER, F),
        bind(7, .TEXTURE, F),
        bind(8, .TEXTURE, F));

    scene_code := tprint("%\n%\n%", COMMON_WGSL, SCENE_BINDINGS_WGSL, DEPTH_WGSL);
    depth_shader := create_shader(gpu, scene_code, "depth");
    forward_code := tprint("%\n%\n%", COMMON_WGSL, SCENE_BINDINGS_WGSL, FORWARD_WGSL);
    forward_shader := create_shader(gpu, forward_code, "forward");

    defer wgpuShaderModuleRelease(depth_shader);
    defer wgpuShaderModuleRelease(forward_shader);

    geometry_layout := create_pipeline_layout(gpu, r.scene_layout, r.draw_layout);
    lit_layout := create_pipeline_layout(gpu, r.scene_layout, r.draw_layout, r.lighting_layout);

    defer wgpuPipelineLayoutRelease(geometry_layout);
    defer wgpuPipelineLayoutRelease(lit_layout);

    normal_formats := WGPUTextureFormat.[NORMAL_FORMAT];
    hdr_formats := WGPUTextureFormat.[HDR_FORMAT];

    for cull: WGPUCullMode.[.Back, .None] {
        depth := create_render_pipeline(gpu, .{
            label = "depth prepass",
            shader = depth_shader,
            layout = geometry_layout,
            color_formats = normal_formats,
            depth_format = DEPTH_FORMAT,
            depth_compare = .Greater,
            cull = cull,
        });
        forward := create_render_pipeline(gpu, .{
            label = "forward",
            shader = forward_shader,
            layout = lit_layout,
            color_formats = hdr_formats,
            depth_format = DEPTH_FORMAT,
            depth_write = false,
            depth_compare = .Equal,
            cull = cull,
        });

        if cull == .Back {
            r.depth_pipeline = depth;
            r.forward_pipeline = forward;
        } else {
            r.depth_pipeline_two_sided = depth;
            r.forward_pipeline_two_sided = forward;
        }
    }

    // Shadows: front and back faces, pushed away from the light by a slope-scaled bias.
    r.shadow_pipeline = create_render_pipeline(gpu, .{
        label = "shadows",
        shader = depth_shader,
        fragment_entry = "fs_shadow",
        layout = geometry_layout,
        depth_format = DEPTH_FORMAT,
        depth_compare = .Greater,
        cull = .None,
        depth_bias = -2,
        depth_bias_slope = -2,
    });

    r.blend_pipeline = create_render_pipeline(gpu, .{
        label = "blended",
        shader = forward_shader,
        fragment_entry = "fs_blend",
        layout = lit_layout,
        color_formats = hdr_formats,
        depth_format = DEPTH_FORMAT,
        depth_write = false,
        cull = .None,
        blend = .ALPHA,
    });

    // Frame-only layout for the sky and the compute passes that only need the frame.
    r.frame_layout = create_layout(gpu, "frame", bind(0, .UNIFORM, VF | C));
    sky_layout := create_pipeline_layout(gpu, r.frame_layout);

    defer wgpuPipelineLayoutRelease(sky_layout);
    sky_shader := create_shader(gpu, tprint("%\n%", COMMON_WGSL, SKY_WGSL), "sky");

    defer wgpuShaderModuleRelease(sky_shader);
    r.sky_pipeline = create_render_pipeline(gpu, .{
        label = "sky",
        shader = sky_shader,
        layout = sky_layout,
        color_formats = hdr_formats,
        depth_format = DEPTH_FORMAT,
        depth_write = false,
        depth_compare = .Equal,
        cull = .None,
    });

    // Culling.
    r.cull_layout = create_layout(gpu, "cull",
        bind(0, .UNIFORM, C),
        bind(1, .STORAGE_READ, C),
        bind(2, .STORAGE_READ, C),
        bind(3, .STORAGE, C),
        bind(4, .STORAGE, C),
        bind(5, .STORAGE_READ, C),
        bind(6, .TEXTURE_UNFILTERABLE, C),
        bind(7, .STORAGE, C));
    r.cull_pipeline = compute_pipeline(r, tprint("%\n%", COMMON_WGSL, CULL_WGSL), "main", r.cull_layout, "cull");

    // Depth pyramid.
    r.hiz_layout = create_layout(gpu, "hi-z copy",
        bind(0, .TEXTURE_DEPTH, C),
        bind(1, .STORAGE_TEXTURE_WRITE, C, format = .R32Float));
    r.hiz_down_layout = create_layout(gpu, "hi-z down",
        bind(0, .TEXTURE_UNFILTERABLE, C),
        bind(1, .STORAGE_TEXTURE_WRITE, C, format = .R32Float));
    r.hiz_copy_pipeline = compute_pipeline(r, HIZ_WGSL, "copy", r.hiz_layout, "hi-z copy");
    r.hiz_down_pipeline = compute_pipeline(r, HIZ_DOWN_WGSL, "down", r.hiz_down_layout, "hi-z down");

    // Clusters.
    r.cluster_layout = create_layout(gpu, "clusters",
        bind(0, .UNIFORM, C),
        bind(1, .STORAGE_READ, C),
        bind(2, .STORAGE, C),
        bind(3, .STORAGE, C));
    r.cluster_pipeline = compute_pipeline(r, tprint("%\n%", COMMON_WGSL, CLUSTER_WGSL), "main", r.cluster_layout, "clusters");

    // Screen-space passes.
    r.ssao_layout = create_layout(gpu, "ssao",
        bind(0, .UNIFORM, F),
        bind(1, .TEXTURE_DEPTH, F),
        bind(2, .TEXTURE_UNFILTERABLE, F),
        bind(3, .UNIFORM, F));
    r.ssao_pipeline = fullscreen_pipeline(r, SSAO_WGSL, r.ssao_layout, .R8Unorm, "ssao");

    r.ssao_blur_layout = create_layout(gpu, "ssao blur",
        bind(0, .UNIFORM, F),
        bind(1, .TEXTURE_DEPTH, F),
        bind(2, .TEXTURE_UNFILTERABLE, F));
    r.ssao_blur_pipeline = fullscreen_pipeline(r, SSAO_BLUR_WGSL, r.ssao_blur_layout, .R8Unorm, "ssao blur");

    r.ssr_layout = create_layout(gpu, "ssr",
        bind(0, .UNIFORM, F),
        bind(1, .TEXTURE_DEPTH, F),
        bind(2, .TEXTURE_UNFILTERABLE, F),
        bind(3, .TEXTURE, F),
        bind(4, .SAMPLER, F),
        bind(5, .UNIFORM, F));
    r.ssr_pipeline = fullscreen_pipeline(r, SSR_WGSL, r.ssr_layout, HDR_FORMAT, "ssr");

    r.tonemap_layout = create_layout(gpu, "tonemap",
        bind(0, .UNIFORM, F),
        bind(1, .TEXTURE_UNFILTERABLE, F),
        bind(2, .TEXTURE_UNFILTERABLE, F));
    r.tonemap_pipeline = fullscreen_pipeline(r, TONEMAP_WGSL, r.tonemap_layout, .RGBA8Unorm, "tonemap");

    r.fxaa_layout = create_layout(gpu, "fxaa",
        bind(0, .TEXTURE, F),
        bind(1, .SAMPLER, F),
        bind(2, .UNIFORM, F));
    r.fxaa_pipeline = fullscreen_pipeline(r, FXAA_WGSL, r.fxaa_layout, r.output_format, "fxaa");

    // Lines and sprites.
    r.lines_layout = create_layout(gpu, "lines", bind(0, .UNIFORM, VF), bind(1, .STORAGE_READ, V));
    lines_shader := create_shader(gpu, tprint("%\n%", COMMON_WGSL, LINES_WGSL), "lines");

    defer wgpuShaderModuleRelease(lines_shader);
    lines_pipeline_layout := create_pipeline_layout(gpu, r.lines_layout);

    defer wgpuPipelineLayoutRelease(lines_pipeline_layout);
    r.lines_pipeline = create_render_pipeline(gpu, .{
        label = "lines",
        shader = lines_shader,
        layout = lines_pipeline_layout,
        topology = .LineList,
        color_formats = hdr_formats,
        depth_format = DEPTH_FORMAT,
        depth_write = false,
        cull = .None,
        blend = .ALPHA,
    });

    r.sprite_layout = create_layout(gpu, "sprites",
        bind(0, .UNIFORM, VF),
        bind(1, .STORAGE_READ, V),
        bind(2, .TEXTURE, F, dimension = ._2DArray),
        bind(3, .TEXTURE, F),
        bind(4, .SAMPLER, F),
        bind(5, .SAMPLER, F),
        bind(6, .TEXTURE, F));
    sprite_shader := create_shader(gpu, tprint("%\n%", COMMON_WGSL, SPRITE_WGSL), "sprites");

    defer wgpuShaderModuleRelease(sprite_shader);
    sprite_pipeline_layout := create_pipeline_layout(gpu, r.sprite_layout);

    defer wgpuPipelineLayoutRelease(sprite_pipeline_layout);
    r.world_sprite_pipeline = create_render_pipeline(gpu, .{
        label = "world sprites",
        shader = sprite_shader,
        layout = sprite_pipeline_layout,
        color_formats = hdr_formats,
        depth_format = DEPTH_FORMAT,
        depth_write = false,
        cull = .None,
        blend = .ALPHA,
    });

    output_formats := WGPUTextureFormat.[r.output_format];

    r.overlay_sprite_pipeline = create_render_pipeline(gpu, .{
        label = "overlay sprites",
        shader = sprite_shader,
        layout = sprite_pipeline_layout,
        color_formats = output_formats,
        cull = .None,
        blend = .ALPHA,
    });

    create_gi_pipelines(r);
    create_particle_pipelines(r);
}

release_pipelines :: (r: *Renderer) {
    render_pipelines := WGPURenderPipeline.[
        r.depth_pipeline, r.depth_pipeline_two_sided, r.shadow_pipeline, r.forward_pipeline, r.forward_pipeline_two_sided,
        r.blend_pipeline, r.sky_pipeline, r.ssao_pipeline, r.ssao_blur_pipeline, r.ssr_pipeline, r.tonemap_pipeline,
        r.fxaa_pipeline, r.lines_pipeline, r.world_sprite_pipeline, r.overlay_sprite_pipeline,
    ];
    for render_pipelines if it wgpuRenderPipelineRelease(it);

    compute_pipelines := WGPUComputePipeline.[r.cull_pipeline, r.hiz_copy_pipeline, r.hiz_down_pipeline, r.cluster_pipeline];
    for compute_pipelines if it wgpuComputePipelineRelease(it);

    layouts := WGPUBindGroupLayout.[
        r.scene_layout, r.draw_layout, r.lighting_layout, r.frame_layout, r.cull_layout, r.hiz_layout, r.hiz_down_layout,
        r.cluster_layout, r.ssao_layout, r.ssao_blur_layout, r.ssr_layout, r.tonemap_layout, r.fxaa_layout, r.lines_layout,
        r.sprite_layout,
    ];
    for layouts if it wgpuBindGroupLayoutRelease(it);

    samplers := WGPUSampler.[r.samplers.material, r.samplers.linear_clamp, r.samplers.nearest, r.samplers.shadow];
    for samplers if it wgpuSamplerRelease(it);

    release(*r.no_shadows);
    release_gi_pipelines(r);
}

compute_pipeline :: (r: *Renderer, code: string, entry: string, layout: WGPUBindGroupLayout, label: string) -> WGPUComputePipeline {
    shader := create_shader(*r.gpu, code, label);

    defer wgpuShaderModuleRelease(shader);
    pipeline_layout := create_pipeline_layout(*r.gpu, layout);

    defer wgpuPipelineLayoutRelease(pipeline_layout);

    return create_compute_pipeline(*r.gpu, shader, entry, pipeline_layout, label);
}

fullscreen_pipeline :: (r: *Renderer, code: string, layout: WGPUBindGroupLayout, format: WGPUTextureFormat, label: string) -> WGPURenderPipeline {
    shader := create_shader(*r.gpu, tprint("%\n%\n%", COMMON_WGSL, FULLSCREEN_WGSL, code), label);

    defer wgpuShaderModuleRelease(shader);
    pipeline_layout := create_pipeline_layout(*r.gpu, layout);

    defer wgpuPipelineLayoutRelease(pipeline_layout);

    formats := WGPUTextureFormat.[format];

    return create_render_pipeline(*r.gpu, .{ label = label, shader = shader, layout = pipeline_layout, color_formats = formats, cull = .None });
}

// Declares every pass for the current size and settings and compiles the graph.
build_graph :: (r: *Renderer, width: s32, height: s32, target: Gpu_Texture) {
    graph := *r.graph;
    s := *r.settings;

    reset(graph);

    r.width = width;
    r.height = height;
    r.built_width = width;
    r.built_height = height;
    r.built_settings = s.*;
    r.shadows_drawn_key = 0; // the maps may be new textures

    // The depth pyramid lives across frames: it is last frame's depth when culling reads it.
    if r.hiz.width != width || r.hiz.height != height {
        for r.hiz_views if it wgpuTextureViewRelease(it);

        array_reset(*r.hiz_views);
        release(*r.hiz);

        mips: s32 = 1;
        while (max(width, height) >> mips) > 0 mips += 1;

        r.hiz = create_texture(*r.gpu, width, height, .R32Float, .StorageBinding | .TextureBinding, mips = mips, label = "hi-z");
        for mip: 0..mips - 1 array_add(*r.hiz_views, mip_view(*r.hiz, mip));

        r.hiz_valid = false;
    }

    sampled := WGPUTextureUsage.RenderAttachment | .TextureBinding;

    r.res_output = import_texture(graph, "output", target);
    r.res_hiz = import_texture(graph, "hi-z", r.hiz);
    r.res_depth = declare(graph, "depth", .{ width = width, height = height, format = DEPTH_FORMAT, usage = sampled });
    r.res_normals = declare(graph, "normals", .{ width = width, height = height, format = NORMAL_FORMAT, usage = sampled });
    r.res_hdr = declare(graph, "hdr", .{ width = width, height = height, format = HDR_FORMAT, usage = sampled });
    r.res_ldr = declare(graph, "ldr", .{ width = width, height = height, format = .RGBA8Unorm, usage = sampled });
    r.res_shadow = .{};
    r.res_ao_raw = .{};
    r.res_ao = .{};
    r.res_ssr = .{};

    if s.shadows {
        r.res_shadow = declare(graph, "shadow map", .{ width = s.shadow_size, height = s.shadow_size, format = DEPTH_FORMAT, layers = CASCADES, usage = sampled });
    }

    if s.ssao {
        r.res_ao_raw = declare(graph, "ao raw", .{ width = width, height = height, format = .R8Unorm, usage = sampled });
        r.res_ao = declare(graph, "ao", .{ width = width, height = height, format = .R8Unorm, usage = sampled });
    }

    if s.ssr {
        r.res_ssr = declare(graph, "ssr", .{ width = width, height = height, format = HDR_FORMAT, usage = sampled });
    }

    p := add_pass(graph, "cull", cull_pass, r, side_effects = true);

    reads(graph, p, r.res_hiz);

    if s.shadows {
        p = add_pass(graph, "shadows", shadow_pass, r);
        writes(graph, p, r.res_shadow);
    }

    p = add_pass(graph, "depth prepass", depth_pass, r);
    writes(graph, p, r.res_depth, r.res_normals);

    p = add_pass(graph, "hi-z", hiz_pass, r, side_effects = true);
    reads(graph, p, r.res_depth);
    writes(graph, p, r.res_hiz);

    add_pass(graph, "clusters", cluster_pass, r, side_effects = true);
    add_gi_passes(r);

    if s.ssao {
        p = add_pass(graph, "ssao", ssao_pass, r);
        reads(graph, p, r.res_depth, r.res_normals);
        writes(graph, p, r.res_ao_raw);

        p = add_pass(graph, "ssao blur", ssao_blur_pass, r);
        reads(graph, p, r.res_depth, r.res_ao_raw);
        writes(graph, p, r.res_ao);
    }

    p = add_pass(graph, "forward", forward_pass, r);
    reads(graph, p, r.res_depth, r.res_shadow, r.res_ao);
    writes(graph, p, r.res_hdr);

    if s.ssr {
        p = add_pass(graph, "ssr", ssr_pass, r);
        reads(graph, p, r.res_depth, r.res_normals, r.res_hdr);
        writes(graph, p, r.res_ssr);
    }

    p = add_pass(graph, "tonemap", tonemap_pass, r);
    reads(graph, p, r.res_hdr, r.res_ssr);
    writes(graph, p, r.res_ldr);

    p = add_pass(graph, "fxaa", fxaa_pass, r);
    reads(graph, p, r.res_ldr);
    writes(graph, p, r.res_output);

    p = add_pass(graph, "overlay", overlay_pass, r);
    reads(graph, p, r.res_output);
    writes(graph, p, r.res_output);

    output(graph, r.res_output);
    compile(graph, *r.gpu);
}

release_bind_groups :: (r: *Renderer) {
    groups := (*WGPUBindGroup).[
        *r.scene_group, *r.draw_group, *r.lighting_group, *r.frame_group, *r.cull_group, *r.hiz_copy_group,
        *r.cluster_group, *r.ssao_group, *r.ssao_blur_group, *r.ssr_group, *r.tonemap_group, *r.fxaa_group,
        *r.lines_group, *r.sprite_group,
    ];
    for groups {
        if it.* wgpuBindGroupRelease(it.*);
        it.* = null;
    }

    for r.hiz_down_groups if it wgpuBindGroupRelease(it);

    array_reset(*r.hiz_down_groups);

    for *r.shadow_layer_views {
        if it.* wgpuTextureViewRelease(it.*);
        it.* = null;
    }

    release_gi_bind_groups(r);
    release_particle_bind_group(r);
}

rebuild_bind_groups :: (r: *Renderer, target: Gpu_Texture) {
    release_bind_groups(r);
    gpu := *r.gpu;
    graph := *r.graph;
    scene := *r.scene;

    // Every buffer a group points at must exist, even when empty.
    ensure(gpu, *r.cluster_lights_buffer, CLUSTER_X * CLUSTER_Y * CLUSTER_Z * CLUSTER_MAX_LIGHTS * 4, .Storage, "cluster lights");
    ensure(gpu, *r.cluster_counts_buffer, CLUSTER_X * CLUSTER_Y * CLUSTER_Z * 4, .Storage, "cluster counts");
    ensure(gpu, *scene.vertex_buffer, 256, .Storage, "vertices");
    ensure(gpu, *scene.index_buffer, 256, .Index | .Storage, "indices");
    ensure(gpu, *scene.instance_buffer, 256, .Storage, "instances");
    ensure(gpu, *scene.batch_buffer, 256, .Storage, "batches");

    frame := *r.frame_buffer;

    r.scene_group = create_bind_group(gpu, r.scene_layout, .[
        .{ slot = 0, buffer = frame.buffer },
        .{ slot = 1, buffer = scene.instance_buffer.buffer },
        .{ slot = 2, buffer = r.visible_buffer.buffer },
        .{ slot = 3, buffer = scene.vertex_buffer.buffer },
        .{ slot = 4, buffer = scene.material_buffer.buffer },
        .{ slot = 5, view = scene.srgb_array.view },
        .{ slot = 6, view = scene.linear_array.view },
        .{ slot = 7, sampler = r.samplers.material },
        .{ slot = 8, buffer = r.view_buffer.buffer },
        .{ slot = 9, buffer = scene.skin_buffer.buffer },
    ], "scene");

    r.draw_group = create_bind_group(gpu, r.draw_layout, .[.{ slot = 0, buffer = r.draw_buffer.buffer, size = 16 }], "draw");
    r.frame_group = create_bind_group(gpu, r.frame_layout, .[.{ slot = 0, buffer = frame.buffer }], "frame");

    shadow_view := r.no_shadows.view;

    if r.res_shadow.index >= 0 {
        shadow_texture := texture_of(graph, r.res_shadow);
        shadow_view = shadow_texture.view;
        for c: 0..CASCADES - 1 r.shadow_layer_views[c] = mip_view(shadow_texture, 0, cast(s32) c);
    }

    ao_view := ifx r.res_ao.index >= 0 then view_of(graph, r.res_ao) else r.white.view;
    irradiance_view, depth_view := gi_views(r);

    r.lighting_group = create_bind_group(gpu, r.lighting_layout, .[
        .{ slot = 0, buffer = r.light_buffer.buffer },
        .{ slot = 1, buffer = r.cluster_lights_buffer.buffer },
        .{ slot = 2, buffer = r.cluster_counts_buffer.buffer },
        .{ slot = 3, view = shadow_view },
        .{ slot = 4, sampler = r.samplers.shadow },
        .{ slot = 5, view = ao_view },
        .{ slot = 6, sampler = r.samplers.linear_clamp },
        .{ slot = 7, view = irradiance_view },
        .{ slot = 8, view = depth_view },
    ], "lighting");

    r.cull_group = create_bind_group(gpu, r.cull_layout, .[
        .{ slot = 0, buffer = r.cull_buffer.buffer },
        .{ slot = 1, buffer = scene.instance_buffer.buffer },
        .{ slot = 2, buffer = scene.batch_buffer.buffer },
        .{ slot = 3, buffer = r.args_buffer.buffer },
        .{ slot = 4, buffer = r.visible_buffer.buffer },
        .{ slot = 5, buffer = r.view_buffer.buffer },
        .{ slot = 6, view = r.hiz.view },
        .{ slot = 7, buffer = r.cull_stats_buffer.buffer },
    ], "cull");

    r.hiz_copy_group = create_bind_group(gpu, r.hiz_layout, .[
        .{ slot = 0, view = view_of(graph, r.res_depth) },
        .{ slot = 1, view = r.hiz_views[0] },
    ], "hi-z copy");

    for mip: 1..r.hiz_views.count - 1 {
        group := create_bind_group(gpu, r.hiz_down_layout, .[
            .{ slot = 0, view = r.hiz_views[mip - 1] },
            .{ slot = 1, view = r.hiz_views[mip] },
        ], "hi-z down");

        array_add(*r.hiz_down_groups, group);
    }

    r.cluster_group = create_bind_group(gpu, r.cluster_layout, .[
        .{ slot = 0, buffer = frame.buffer },
        .{ slot = 1, buffer = r.light_buffer.buffer },
        .{ slot = 2, buffer = r.cluster_lights_buffer.buffer },
        .{ slot = 3, buffer = r.cluster_counts_buffer.buffer },
    ], "clusters");

    if r.res_ao.index >= 0 {
        r.ssao_group = create_bind_group(gpu, r.ssao_layout, .[
            .{ slot = 0, buffer = frame.buffer },
            .{ slot = 1, view = view_of(graph, r.res_depth) },
            .{ slot = 2, view = view_of(graph, r.res_normals) },
            .{ slot = 3, buffer = r.ssao_buffer.buffer },
        ], "ssao");
        r.ssao_blur_group = create_bind_group(gpu, r.ssao_blur_layout, .[
            .{ slot = 0, buffer = frame.buffer },
            .{ slot = 1, view = view_of(graph, r.res_depth) },
            .{ slot = 2, view = view_of(graph, r.res_ao_raw) },
        ], "ssao blur");
    }

    if r.res_ssr.index >= 0 {
        r.ssr_group = create_bind_group(gpu, r.ssr_layout, .[
            .{ slot = 0, buffer = frame.buffer },
            .{ slot = 1, view = view_of(graph, r.res_depth) },
            .{ slot = 2, view = view_of(graph, r.res_normals) },
            .{ slot = 3, view = view_of(graph, r.res_hdr) },
            .{ slot = 4, sampler = r.samplers.linear_clamp },
            .{ slot = 5, buffer = r.ssr_buffer.buffer },
        ], "ssr");
    }

    r.tonemap_group = create_bind_group(gpu, r.tonemap_layout, .[
        .{ slot = 0, buffer = frame.buffer },
        .{ slot = 1, view = view_of(graph, r.res_hdr) },
        .{ slot = 2, view = ifx r.res_ssr.index >= 0 then view_of(graph, r.res_ssr) else r.black.view },
    ], "tonemap");

    r.fxaa_group = create_bind_group(gpu, r.fxaa_layout, .[
        .{ slot = 0, view = view_of(graph, r.res_ldr) },
        .{ slot = 1, sampler = r.samplers.linear_clamp },
        .{ slot = 2, buffer = r.fxaa_buffer.buffer },
    ], "fxaa");

    r.lines_group = create_bind_group(gpu, r.lines_layout, .[
        .{ slot = 0, buffer = frame.buffer },
        .{ slot = 1, buffer = r.line_buffer.buffer },
    ], "lines");

    r.sprite_group = create_bind_group(gpu, r.sprite_layout, .[
        .{ slot = 0, buffer = frame.buffer },
        .{ slot = 1, buffer = r.sprite_buffer.buffer },
        .{ slot = 2, view = scene.srgb_array.view },
        .{ slot = 3, view = r.font.view },
        .{ slot = 4, sampler = r.samplers.material },
        .{ slot = 5, sampler = r.samplers.nearest },
        .{ slot = 6, view = r.sdf.view },
    ], "sprites");

    create_gi_bind_groups(r);
    create_particle_bind_group(r);

    r.built_bindings = bindings_key(r);
    r.stats.bind_group_rebuilds += 1;
}

// --- Passes ---------------------------------------------------------------------------------

cull_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    n := r.scene.instances.count;

    if !n return;

    pass := wgpuCommandEncoderBeginComputePass(encoder, null);

    wgpuComputePassEncoderSetPipeline(pass, r.cull_pipeline);
    wgpuComputePassEncoderSetBindGroup(pass, 0, r.cull_group, 0, null);
    wgpuComputePassEncoderDispatchWorkgroups(pass, cast(u32) ((n + 63) / 64), cast(u32) r.view_count, 1);
    wgpuComputePassEncoderEnd(pass);
    wgpuComputePassEncoderRelease(pass);
}

// Draws every batch through its indirect arguments for one view.
draw_batches :: (r: *Renderer, pass: WGPURenderPassEncoder, view: s32, single_sided: WGPURenderPipeline, two_sided: WGPURenderPipeline) -> s64 {
    scene := *r.scene;
    batch_count := scene.batches.count;
    draws := 0;
    current: WGPURenderPipeline;

    wgpuRenderPassEncoderSetBindGroup(pass, 0, r.scene_group, 0, null);
    wgpuRenderPassEncoderSetIndexBuffer(pass, scene.index_buffer.buffer, .Uint32, 0, scene.index_buffer.size);

    for b: 0..batch_count - 1 {
        if scene.batch_counts[b] == 0 continue;

        pipeline := ifx scene.batch_two_sided[b] then two_sided else single_sided;
        if pipeline != current {
            wgpuRenderPassEncoderSetPipeline(pass, pipeline);
            count(.PIPELINE_SWITCHES);
            current = pipeline;
        }

        entry := view * batch_count + b;
        offset := cast(u32) (entry * DRAW_STRIDE);

        wgpuRenderPassEncoderSetBindGroup(pass, 1, r.draw_group, 1, *offset);
        wgpuRenderPassEncoderDrawIndexedIndirect(pass, r.args_buffer.buffer, cast(u64) (entry * 5 * 4));
        draws += 1;
    }

    return draws;
}

shadow_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    r.stats.shadow_draws = 0;

    // The maps live in a texture of their own shape, so they are still there from the last frame.
    if r.shadow_key && r.shadow_key == r.shadows_drawn_key return;

    r.shadows_drawn_key = r.shadow_key;

    if r.view_count < 1 + CASCADES {
        // No sun this frame: clear the map so nothing reads stale shadows.
        for c: 0..CASCADES - 1 end_render_pass(begin_depth_only(encoder, r.shadow_layer_views[c]));
        return;
    }

    for c: 0..CASCADES - 1 {
        pass := begin_depth_only(encoder, r.shadow_layer_views[c]);
        r.stats.shadow_draws += draw_batches(r, pass, cast(s32) (1 + c), r.shadow_pipeline, r.shadow_pipeline);
        end_render_pass(pass);
    }

    r.stats.draws += r.stats.shadow_draws;
}

begin_depth_only :: (encoder: WGPUCommandEncoder, view: WGPUTextureView) -> WGPURenderPassEncoder {
    depth: WGPURenderPassDepthStencilAttachment;
    depth.view = view;
    depth.depthLoadOp = .Clear;
    depth.depthStoreOp = .Store;
    depth.depthClearValue = 0;

    desc: WGPURenderPassDescriptor;
    desc.depthStencilAttachment = *depth;

    return wgpuCommandEncoderBeginRenderPass(encoder, *desc);
}

end_render_pass :: (pass: WGPURenderPassEncoder) {
    wgpuRenderPassEncoderEnd(pass);
    wgpuRenderPassEncoderRelease(pass);
}

// A render pass to one colour target, optionally with depth (cleared, loaded or read-only).
Depth_Use :: enum u8 {
    NONE;
    CLEAR;
    READ_ONLY;
}

begin_color :: (encoder: WGPUCommandEncoder, target: WGPUTextureView, clear: bool, clear_color := WGPUColor.{ 0, 0, 0, 1 }, depth_view: WGPUTextureView = null, depth_use := Depth_Use.NONE) -> WGPURenderPassEncoder {
    color: WGPURenderPassColorAttachment;
    color.view = target;
    color.loadOp = ifx clear then WGPULoadOp.Clear else .Load;
    color.storeOp = .Store;
    color.clearValue = clear_color;

    depth: WGPURenderPassDepthStencilAttachment;
    depth.view = depth_view;

    if depth_use == .CLEAR {
        depth.depthLoadOp = .Clear;
        depth.depthStoreOp = .Store;
        depth.depthClearValue = 0;
    } else {
        depth.depthReadOnly = 1;
    }

    desc: WGPURenderPassDescriptor;
    desc.colorAttachmentCount = 1;
    desc.colorAttachments = *color;
    if depth_use != .NONE desc.depthStencilAttachment = *depth;

    return wgpuCommandEncoderBeginRenderPass(encoder, *desc);
}

depth_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    pass := begin_color(encoder, view_of(graph, r.res_normals), true, .{ 0.5, 0.5, 1, 1 }, view_of(graph, r.res_depth), .CLEAR);
    r.stats.draws += draw_batches(r, pass, 0, r.depth_pipeline, r.depth_pipeline_two_sided);
    end_render_pass(pass);
}

hiz_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    pass := wgpuCommandEncoderBeginComputePass(encoder, null);

    wgpuComputePassEncoderSetPipeline(pass, r.hiz_copy_pipeline);
    wgpuComputePassEncoderSetBindGroup(pass, 0, r.hiz_copy_group, 0, null);
    wgpuComputePassEncoderDispatchWorkgroups(pass, cast(u32) (r.width + 7) / 8, cast(u32) (r.height + 7) / 8, 1);

    wgpuComputePassEncoderSetPipeline(pass, r.hiz_down_pipeline);

    for group, i: r.hiz_down_groups {
        mip := i + 1;
        w := max(r.width >> mip, 1);
        h := max(r.height >> mip, 1);

        wgpuComputePassEncoderSetBindGroup(pass, 0, group, 0, null);
        wgpuComputePassEncoderDispatchWorkgroups(pass, cast(u32) (w + 7) / 8, cast(u32) (h + 7) / 8, 1);
    }

    wgpuComputePassEncoderEnd(pass);
    wgpuComputePassEncoderRelease(pass);
}

cluster_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    pass := wgpuCommandEncoderBeginComputePass(encoder, null);

    wgpuComputePassEncoderSetPipeline(pass, r.cluster_pipeline);
    wgpuComputePassEncoderSetBindGroup(pass, 0, r.cluster_group, 0, null);
    wgpuComputePassEncoderDispatchWorkgroups(pass, (CLUSTER_X + 3) / 4, (CLUSTER_Y + 3) / 4, (CLUSTER_Z + 3) / 4);
    wgpuComputePassEncoderEnd(pass);
    wgpuComputePassEncoderRelease(pass);
}

fullscreen :: (encoder: WGPUCommandEncoder, target: WGPUTextureView, pipeline: WGPURenderPipeline, group: WGPUBindGroup, clear := true) {
    pass := begin_color(encoder, target, clear, .{ 0, 0, 0, 0 });

    wgpuRenderPassEncoderSetPipeline(pass, pipeline);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, group, 0, null);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    end_render_pass(pass);
}

ssao_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    fullscreen(encoder, view_of(graph, r.res_ao_raw), r.ssao_pipeline, r.ssao_group);
}

ssao_blur_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    fullscreen(encoder, view_of(graph, r.res_ao), r.ssao_blur_pipeline, r.ssao_blur_group);
}

forward_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    scene := *r.scene;

    pass := begin_color(encoder, view_of(graph, r.res_hdr), true, .{ 0, 0, 0, 1 }, view_of(graph, r.res_depth), .READ_ONLY);

    // Opaque surfaces: the depth prepass already decided what is visible, so this pass only
    // shades pixels whose depth matches.
    wgpuRenderPassEncoderSetBindGroup(pass, 2, r.lighting_group, 0, null);
    r.stats.draws += draw_batches(r, pass, 0, r.forward_pipeline, r.forward_pipeline_two_sided);

    // The sky where nothing was drawn.
    wgpuRenderPassEncoderSetPipeline(pass, r.sky_pipeline);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, r.frame_group, 0, null);
    wgpuRenderPassEncoderDraw(pass, 3, 1, 0, 0);
    r.stats.draws += 1;

    // Blended surfaces, back to front, one draw each.
    if scene.blended.count {
        wgpuRenderPassEncoderSetPipeline(pass, r.blend_pipeline);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, r.scene_group, 0, null);
        wgpuRenderPassEncoderSetBindGroup(pass, 2, r.lighting_group, 0, null);
        wgpuRenderPassEncoderSetIndexBuffer(pass, scene.index_buffer.buffer, .Uint32, 0, scene.index_buffer.size);

        for index, i: scene.blended {
            batch := scene.batches[scene.instances[index].batch];
            offset := cast(u32) ((scene.batches.count * r.view_count + i) * DRAW_STRIDE);

            wgpuRenderPassEncoderSetBindGroup(pass, 1, r.draw_group, 1, *offset);
            wgpuRenderPassEncoderDrawIndexed(pass, batch.index_count, 1, batch.first_index, batch.base_vertex, 0);
            r.stats.draws += 1;
        }
    }

    // Particles: transparent, tested against the opaque depth, drawn over the blended surfaces.
    draw_particles(r, pass);

    // World sprites.
    if r.world_sprite_count {
        wgpuRenderPassEncoderSetPipeline(pass, r.world_sprite_pipeline);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, r.sprite_group, 0, null);
        wgpuRenderPassEncoderDraw(pass, cast(u32) r.world_sprite_count * 6, 1, 0, 0);
        r.stats.draws += 1;
    }

    // Debug lines.
    if r.line_vertices.count {
        wgpuRenderPassEncoderSetPipeline(pass, r.lines_pipeline);
        wgpuRenderPassEncoderSetBindGroup(pass, 0, r.lines_group, 0, null);
        wgpuRenderPassEncoderDraw(pass, cast(u32) r.line_vertices.count, 1, 0, 0);
        r.stats.draws += 1;
    }

    end_render_pass(pass);
}

ssr_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    fullscreen(encoder, view_of(graph, r.res_ssr), r.ssr_pipeline, r.ssr_group);
}

tonemap_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    fullscreen(encoder, view_of(graph, r.res_ldr), r.tonemap_pipeline, r.tonemap_group);
}

fxaa_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    fullscreen(encoder, view_of(graph, r.res_output), r.fxaa_pipeline, r.fxaa_group);
}

overlay_pass :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void) {
    r := cast(*Renderer) data;
    overlay := r.sprites.count - r.world_sprite_count;

    if overlay <= 0 return;

    pass := begin_color(encoder, view_of(graph, r.res_output), false);

    wgpuRenderPassEncoderSetPipeline(pass, r.overlay_sprite_pipeline);
    wgpuRenderPassEncoderSetBindGroup(pass, 0, r.sprite_group, 0, null);
    wgpuRenderPassEncoderDraw(pass, cast(u32) overlay * 6, 1, cast(u32) r.world_sprite_count * 6, 0);
    end_render_pass(pass);
    r.stats.draws += 1;
}
