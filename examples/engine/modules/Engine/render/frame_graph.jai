// The frame graph: passes declare which textures they read and write, and the graph orders them,
// drops passes whose output nobody reads, and gives transient textures memory only for as long as
// they are used, so two textures whose lifetimes do not overlap share one GPU texture.
//
// The graph is compiled when its shape changes (size, settings), not every frame: compiling
// allocates textures; executing only records commands.
//
// ```jai,no_run
// graph: Frame_Graph;
// defer free(*graph);
// color := declare(*graph, "color", .{ width = 640, height = 480, format = .RGBA16Float });
// pass := add_pass(*graph, "draw", draw_proc, null);
// writes(*graph, pass, color);
// output(*graph, color);
// compile(*graph, *gpu);
// ```

// A texture the graph manages (transient) or is handed (imported).
Graph_Texture_Desc :: struct {
    width: s32;
    height: s32;
    format: WGPUTextureFormat = .RGBA8Unorm;
    layers: s32 = 1;
    mips: s32 = 1;
    usage: WGPUTextureUsage = .RenderAttachment | .TextureBinding;
}

// An id for a texture in the graph.
Graph_Resource :: struct {
    index: s32 = -1;
}

// What a pass records: it receives the graph (to look up textures) and its own data.
Graph_Pass_Proc :: #type (graph: *Frame_Graph, encoder: WGPUCommandEncoder, data: *void);

Graph_Pass :: struct {
    name: string;
    execute: Graph_Pass_Proc;
    data: *void;
    reads: [..] s32;
    writes: [..] s32;
    side_effects: bool; // writes something outside the graph (a buffer, the screen): never culled
    enabled := true;
    culled: bool;
}

Graph_Texture :: struct {
    name: string;
    desc: Graph_Texture_Desc;
    imported: bool;
    external: Gpu_Texture; // imported textures
    first_use: s32 = -1;
    last_use: s32 = -1;
    physical: s32 = -1; // index into the pool, for transient textures
    is_output: bool;
}

// A pooled texture: transient textures with the same description and no overlapping lifetimes
// share one.
Pooled_Texture :: struct {
    desc: Graph_Texture_Desc;
    texture: Gpu_Texture;
    busy_until: s32;
}

// Numbers that show the graph does its job; the frame-graph test checks them.
Frame_Graph_Stats :: struct {
    passes: s64;
    culled_passes: s64;
    transient_textures: s64; // declared
    physical_textures: s64; // actually created: fewer when lifetimes do not overlap
    compiles: s64;
    executions: s64;
}

Frame_Graph :: struct {
    passes: [..] Graph_Pass;
    textures: [..] Graph_Texture;
    pool: [..] Pooled_Texture;
    order: [..] s32; // passes that run, in order
    compiled: bool;
    stats: Frame_Graph_Stats;
}

// Declares a transient texture. Its GPU memory exists only between its first and last use.
declare :: (graph: *Frame_Graph, name: string, desc: Graph_Texture_Desc) -> Graph_Resource {
    texture: Graph_Texture;
    texture.name = name;
    texture.desc = desc;
    array_add(*graph.textures, texture);
    graph.compiled = false;

    return .{ cast(s32) graph.textures.count - 1 };
}

// Hands the graph a texture it does not own (the output target, history buffers).
import_texture :: (graph: *Frame_Graph, name: string, texture: Gpu_Texture) -> Graph_Resource {
    t: Graph_Texture;
    t.name = name;
    t.imported = true;
    t.external = texture;
    t.desc = .{ width = texture.width, height = texture.height, format = texture.format, layers = texture.layers, mips = texture.mips };
    array_add(*graph.textures, t);
    graph.compiled = false;

    return .{ cast(s32) graph.textures.count - 1 };
}

// Replaces what an imported texture points at (the swapchain image changes every frame), without
// recompiling.
set_import :: (graph: *Frame_Graph, resource: Graph_Resource, texture: Gpu_Texture) {
    graph.textures[resource.index].external = texture;
}

// Adds a pass. Passes run in the order they are added, after culling.
add_pass :: (graph: *Frame_Graph, name: string, execute: Graph_Pass_Proc, data: *void, side_effects := false) -> s32 {
    pass: Graph_Pass;
    pass.name = name;
    pass.execute = execute;
    pass.data = data;
    pass.side_effects = side_effects;
    array_add(*graph.passes, pass);
    graph.compiled = false;

    return cast(s32) graph.passes.count - 1;
}

// Declares that `pass` reads `resources`.
reads :: (graph: *Frame_Graph, pass: s32, resources: ..Graph_Resource) {
    for resources if it.index >= 0 array_add(*graph.passes[pass].reads, it.index);
}

// Declares that `pass` writes `resources`.
writes :: (graph: *Frame_Graph, pass: s32, resources: ..Graph_Resource) {
    for resources if it.index >= 0 array_add(*graph.passes[pass].writes, it.index);
}

// Marks a texture as a result of the frame, so the passes that make it are kept.
output :: (graph: *Frame_Graph, resource: Graph_Resource) {
    graph.textures[resource.index].is_output = true;
    graph.compiled = false;
}

// Turns a pass on or off (a quality setting); needs a recompile.
enable_pass :: (graph: *Frame_Graph, pass: s32, enabled: bool) {
    if graph.passes[pass].enabled == enabled return;
    graph.passes[pass].enabled = enabled;
    graph.compiled = false;
}

// Orders and culls passes and gives transient textures their memory.
compile :: (graph: *Frame_Graph, gpu: *Gpu_Device) {
    // Cull backwards: a pass is needed if it has side effects or writes something that is an
    // output or read by a needed pass later on.
    needed := NewArray(graph.textures.count, bool,, temp);
    for graph.textures if it.is_output needed[it_index] = true;

    for < *graph.passes {
        pass := it;
        pass.culled = true;
        if !pass.enabled continue;

        keep := pass.side_effects;
        for pass.writes if needed[it] keep = true;
        if !keep continue;

        pass.culled = false;
        for pass.reads needed[it] = true;
    }

    // Order and lifetimes.
    array_reset_keeping_memory(*graph.order);

    for *graph.textures {
        it.first_use = -1;
        it.last_use = -1;
        it.physical = -1;
    }

    for pass, index: graph.passes {
        if pass.culled continue;

        step := cast(s32) graph.order.count;

        array_add(*graph.order, cast(s32) index);

        for pass.reads touch_texture(graph, it, step);
        for pass.writes touch_texture(graph, it, step);
    }

    // Outputs live to the end.
    for *graph.textures if it.is_output && it.first_use >= 0 it.last_use = cast(s32) graph.order.count;

    // Assign pooled textures in order of first use; a pooled texture is free once the step after
    // its last user has begun.
    for *graph.pool it.busy_until = -1;

    transient := 0;

    for step: 0..graph.order.count - 1 {
        for *texture, index: graph.textures {
            if texture.imported || texture.first_use != step continue;

            transient += 1;

            chosen := -1;

            for *pooled, pooled_index: graph.pool {
                if pooled.busy_until < step && same_desc(pooled.desc, texture.desc) {
                    chosen = pooled_index;
                    break;
                }
            }

            if chosen < 0 {
                pooled: Pooled_Texture;
                pooled.desc = texture.desc;
                pooled.texture = create_texture(gpu, texture.desc.width, texture.desc.height, texture.desc.format, texture.desc.usage, texture.desc.layers, texture.desc.mips, texture.name);
                array_add(*graph.pool, pooled);
                chosen = graph.pool.count - 1;
            }

            graph.pool[chosen].busy_until = texture.last_use;
            texture.physical = cast(s32) chosen;
        }
    }

    // Drop pooled textures nothing uses any more (after a resize).
    used := NewArray(graph.pool.count, bool,, temp);
    for graph.textures if it.physical >= 0 used[it.physical] = true;

    remap := NewArray(graph.pool.count, s32,, temp);
    kept := 0;

    for *graph.pool {
        if !used[it_index] {
            release(*it.texture);
            remap[it_index] = -1;
            continue;
        }

        remap[it_index] = cast(s32) kept;
        graph.pool[kept] = it.*;
        kept += 1;
    }

    graph.pool.count = kept;
    for *graph.textures if it.physical >= 0 it.physical = remap[it.physical];

    culled := 0;
    for graph.passes if it.culled culled += 1;

    graph.stats.passes = graph.order.count;
    graph.stats.culled_passes = culled;
    graph.stats.transient_textures = transient;
    graph.stats.physical_textures = graph.pool.count;
    graph.stats.compiles += 1;
    graph.compiled = true;
}

// The GPU texture behind a graph texture (valid after `compile`).
texture_of :: (graph: *Frame_Graph, resource: Graph_Resource) -> *Gpu_Texture {
    t := *graph.textures[resource.index];
    if t.imported return *t.external;
    if t.physical < 0 return null;

    return *graph.pool[t.physical].texture;
}

// The view of a graph texture.
view_of :: (graph: *Frame_Graph, resource: Graph_Resource) -> WGPUTextureView {
    t := texture_of(graph, resource);
    return ifx t then t.view else null;
}

// Whether a pass will run.
pass_runs :: (graph: *Frame_Graph, pass: s32) -> bool {
    return pass >= 0 && !graph.passes[pass].culled && graph.passes[pass].enabled;
}

// Records every pass that runs into the encoder. With a `timer` that `begin_timing` started, each
// pass is bracketed by timestamps.
execute :: (graph: *Frame_Graph, encoder: WGPUCommandEncoder, timer: *Gpu_Timer = null) {
    assert(graph.compiled, "compile the frame graph before executing it");

    for graph.order {
        pass := *graph.passes[it];
        if timer timer_mark(timer, encoder, pass.name);
        pass.execute(graph, encoder, pass.data);
    }

    if timer timer_mark(timer, encoder, "");

    graph.stats.executions += 1;
}

// Forgets every pass and texture but keeps pooled GPU textures for the next build.
reset :: (graph: *Frame_Graph) {
    for *graph.passes {
        array_free(it.reads);
        array_free(it.writes);
    }

    array_reset_keeping_memory(*graph.passes);
    array_reset_keeping_memory(*graph.textures);
    array_reset_keeping_memory(*graph.order);
    graph.compiled = false;
}

// Releases the graph and its pooled textures.
free :: (graph: *Frame_Graph) {
    reset(graph);
    for *graph.pool release(*it.texture);

    array_free(graph.pool);
    array_free(graph.passes);
    array_free(graph.textures);
    array_free(graph.order);
}

#scope_file

touch_texture :: (graph: *Frame_Graph, index: s32, step: s32) {
    t := *graph.textures[index];
    if t.first_use < 0 t.first_use = step;
    t.last_use = max(t.last_use, step);
}

same_desc :: (a: Graph_Texture_Desc, b: Graph_Texture_Desc) -> bool {
    return a.width == b.width && a.height == b.height && a.format == b.format && a.layers == b.layers && a.mips == b.mips && a.usage == b.usage;
}
