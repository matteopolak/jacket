// Small helpers over the WebGPU C API: devices, buffers that grow, textures, shaders, bind group
// layouts written as short lists, and error checks for tests.

// A WebGPU device and what it came from. The renderer borrows one (the editor shares the UI's) or
// makes its own for headless rendering.
Gpu_Device :: struct {
    instance: WGPUInstance;
    adapter: WGPUAdapter;
    device: WGPUDevice;
    queue: WGPUQueue;
    owned: bool; // made here, so `close` releases it
    has_timestamps: bool;
    has_indirect_first_instance: bool;
    adapter_name: string;
    hashing: bool; // `upload_hash` takes in every write to the GPU (see `note_write`)
    upload_hash: u64;
    // Written since the last `submit`: wgpu holds a staging copy of every write until the next one.
    unsubmitted_bytes: u64;
}

// Takes a write of `bytes` at `data` into `gpu.upload_hash`, with where it went, while
// `gpu.hashing` is on. Every write to a buffer or texture goes through here, so two frames with
// the same hash wrote the same things.
note_write :: (gpu: *Gpu_Device, destination: *void, offset: u64, data: *void, bytes: u64) {
    gpu.unsubmitted_bytes += bytes;

    if !gpu.hashing return;

    h := gpu.upload_hash;
    h = (h ^ cast(u64) destination) * HASH_PRIME;
    h = (h ^ offset) * HASH_PRIME;
    gpu.upload_hash = hash_bytes(h, data, bytes);
}

// Submits `commands` to the queue, with every write made since the last call. With no commands it
// hands over the writes alone, which frees their staging memory once the GPU has copied them.
submit :: (gpu: *Gpu_Device, commands: [] WGPUCommandBuffer = .[]) {
    wgpuQueueSubmit(gpu.queue, cast(Native_Size) commands.count, commands.data);
    gpu.unsubmitted_bytes = 0;
}

// `h` with `bytes` bytes at `data` folded in, a word at a time.
hash_bytes :: (h: u64, data: *void, bytes: u64) -> u64 {
    h = (h ^ bytes) * HASH_PRIME;

    words := cast(s64) (bytes / 8);
    word := cast(*u64) data;

    for 0..words - 1 h = (h ^ word[it]) * HASH_PRIME;

    tail := cast(*u8) data + words * 8;
    for 0..cast(s64) (bytes % 8) - 1 h = (h ^ tail[it]) * HASH_PRIME;

    return h;
}

HASH_SEED :: 14695981039346656037;
HASH_PRIME :: 1099511628211;

// Makes a device of its own. Returns false when no adapter is available. To present to a window,
// make the instance and the window's surface first, pass the surface in `options` and the instance
// as `instance`: the device then owns and releases it.
//
// ```jai,no_run
// gpu: Gpu_Device;
// if create_device(*gpu) {
//     defer close(*gpu);
// }
// ```
create_device :: (gpu: *Gpu_Device, options: *WGPURequestAdapterOptions = null, instance: WGPUInstance = null) -> bool {
    gpu.owned = true;
    gpu.instance = ifx instance then instance else wgpuCreateInstance(null);
    if !gpu.instance return false;

    gpu.adapter = webgpu_request_adapter(gpu.instance, options);
    if !gpu.adapter {
        close(gpu);
        return false;
    }

    features: [2] WGPUFeatureName;
    feature_count: Native_Size;

    if wgpuAdapterHasFeature(gpu.adapter, .TimestampQuery) {
        features[feature_count] = .TimestampQuery;
        feature_count += 1;
        gpu.has_timestamps = true;
    }

    if wgpuAdapterHasFeature(gpu.adapter, .IndirectFirstInstance) {
        features[feature_count] = .IndirectFirstInstance;
        feature_count += 1;
        gpu.has_indirect_first_instance = true;
    }

    desc: WGPUDeviceDescriptor;
    desc.requiredFeatureCount = feature_count;
    desc.requiredFeatures = features.data;
    gpu.device = webgpu_request_device(gpu.instance, gpu.adapter, *desc);

    if !gpu.device {
        close(gpu);
        return false;
    }

    gpu.queue = wgpuDeviceGetQueue(gpu.device);

    info: WGPUAdapterInfo;
    if wgpuAdapterGetInfo(gpu.adapter, *info) == .Success {
        gpu.adapter_name = copy_string(to_string(info.device));
        wgpuAdapterInfoFreeMembers(info);
    }

    return true;
}

// Borrows a device someone else made (the UI's): nothing is released on `close`.
borrow_device :: (instance: WGPUInstance, adapter: WGPUAdapter, device: WGPUDevice, queue: WGPUQueue) -> Gpu_Device {
    gpu: Gpu_Device;
    gpu.instance = instance;
    gpu.adapter = adapter;
    gpu.device = device;
    gpu.queue = queue;
    gpu.has_timestamps = adapter != null && wgpuDeviceHasFeature(device, .TimestampQuery) != 0;
    gpu.has_indirect_first_instance = wgpuDeviceHasFeature(device, .IndirectFirstInstance) != 0;

    return gpu;
}

// Releases a device made by `create_device`.
close :: (gpu: *Gpu_Device) {
    if gpu.owned {
        if gpu.queue wgpuQueueRelease(gpu.queue);
        if gpu.device wgpuDeviceRelease(gpu.device);
        if gpu.adapter wgpuAdapterRelease(gpu.adapter);
        if gpu.instance wgpuInstanceRelease(gpu.instance);
    }

    if gpu.adapter_name.count Basic.free(gpu.adapter_name);

    gpu.* = .{};
}

// A GPU buffer that grows to fit what is uploaded (by doubling, so growth is rare).
Gpu_Buffer :: struct {
    buffer: WGPUBuffer;
    size: u64;
    usage: WGPUBufferUsage;
    label: string;
    growths: s64; // how often it was reallocated: bind groups using it must be remade
}

// Makes sure the buffer holds `bytes`; returns true if it was (re)created.
ensure :: (gpu: *Gpu_Device, b: *Gpu_Buffer, bytes: u64, usage: WGPUBufferUsage, label := "") -> bool {
    needed := max(bytes, 256);
    if b.buffer && b.size >= needed return false;

    size := max(b.size, 256);
    while size < needed size *= 2;

    if b.buffer wgpuBufferRelease(b.buffer);

    desc: WGPUBufferDescriptor;
    desc.label = to_string_view(label);
    desc.size = (size + 3) & ~cast(u64) 3;
    desc.usage = usage | .CopyDst;
    b.buffer = wgpuDeviceCreateBuffer(gpu.device, *desc);
    b.size = desc.size;
    b.usage = desc.usage;
    b.label = label;
    b.growths += 1;

    return true;
}

// Uploads `data` to the start of the buffer, growing it first if needed. Returns true if the
// buffer was recreated.
upload :: (gpu: *Gpu_Device, b: *Gpu_Buffer, data: [] $T, usage: WGPUBufferUsage, label := "") -> bool {
    bytes := cast(u64) (data.count * size_of(T));
    grew := ensure(gpu, b, bytes, usage, label);

    if bytes {
        // Writes must be a multiple of 4 bytes.
        wgpuQueueWriteBuffer(gpu.queue, b.buffer, 0, data.data, cast(Native_Size) ((bytes + 3) & ~cast(u64) 3));
        note_write(gpu, b.buffer, 0, data.data, bytes);
        count(.BUFFER_UPLOAD_BYTES, cast(s64) bytes);
    }

    return grew;
}

// Uploads one value (a uniform block) to the buffer.
upload_value :: (gpu: *Gpu_Device, b: *Gpu_Buffer, value: *$T, usage: WGPUBufferUsage = .Uniform, label := "") -> bool {
    view: [] T;
    view.data = value;
    view.count = 1;

    return upload(gpu, b, view, usage, label);
}

// Releases the buffer.
release :: (b: *Gpu_Buffer) {
    if b.buffer wgpuBufferRelease(b.buffer);
    b.* = .{};
}

// A texture with its default view.
Gpu_Texture :: struct {
    texture: WGPUTexture;
    view: WGPUTextureView;
    width: s32;
    height: s32;
    layers: s32 = 1;
    mips: s32 = 1;
    format: WGPUTextureFormat;
}

// Makes a 2D texture (or 2D array when `layers` > 1).
create_texture :: (gpu: *Gpu_Device, width: s32, height: s32, format: WGPUTextureFormat, usage: WGPUTextureUsage, layers: s32 = 1, mips: s32 = 1, label := "", array_view := false) -> Gpu_Texture {
    t: Gpu_Texture;
    t.width = width;
    t.height = height;
    t.layers = layers;
    t.mips = mips;
    t.format = format;

    desc: WGPUTextureDescriptor;
    desc.label = to_string_view(label);
    desc.usage = usage;
    desc.dimension = ._2D;
    desc.size = .{ cast(u32) width, cast(u32) height, cast(u32) layers };
    desc.format = format;
    desc.mipLevelCount = cast(u32) mips;
    t.texture = wgpuDeviceCreateTexture(gpu.device, *desc);

    view_desc: WGPUTextureViewDescriptor;
    view_desc.dimension = ifx layers > 1 || array_view then WGPUTextureViewDimension._2DArray else ._2D;
    t.view = wgpuTextureCreateView(t.texture, *view_desc);

    return t;
}

// A view of one mip level (and optionally one layer) of a texture.
mip_view :: (t: *Gpu_Texture, mip: s32, layer: s32 = -1) -> WGPUTextureView {
    desc: WGPUTextureViewDescriptor;
    desc.baseMipLevel = cast(u32) mip;
    desc.mipLevelCount = 1;

    if layer >= 0 {
        desc.dimension = ._2D;
        desc.baseArrayLayer = cast(u32) layer;
        desc.arrayLayerCount = 1;
    } else {
        desc.dimension = ifx t.layers > 1 then WGPUTextureViewDimension._2DArray else ._2D;
    }

    return wgpuTextureCreateView(t.texture, *desc);
}

// Releases the texture and its view.
release :: (t: *Gpu_Texture) {
    if t.view wgpuTextureViewRelease(t.view);
    if t.texture wgpuTextureRelease(t.texture);
    t.* = .{};
}

// Uploads pixels to one mip level of one layer.
write_texture :: (gpu: *Gpu_Device, t: *Gpu_Texture, pixels: *void, width: s32, height: s32, bytes_per_pixel: s32, layer: s32 = 0, mip: s32 = 0) {
    destination: WGPUTexelCopyTextureInfo;
    destination.texture = t.texture;
    destination.mipLevel = cast(u32) mip;
    destination.origin = .{ 0, 0, cast(u32) layer };
    destination.aspect = .All;

    layout: WGPUTexelCopyBufferLayout;
    layout.bytesPerRow = cast(u32) (width * bytes_per_pixel);
    layout.rowsPerImage = cast(u32) height;
    extent := WGPUExtent3D.{ cast(u32) width, cast(u32) height, 1 };
    bytes := cast(u64) (width * height * bytes_per_pixel);

    wgpuQueueWriteTexture(gpu.queue, *destination, pixels, cast(Native_Size) bytes, *layout, *extent);
    note_write(gpu, t.texture, cast(u64) (layer * 64 + mip), pixels, bytes);
    count(.BUFFER_UPLOAD_BYTES, cast(s64) bytes);
}

// Compiles WGSL. Shader errors are reported by the device's error callback and by `check_errors`.
create_shader :: (gpu: *Gpu_Device, code: string, label := "") -> WGPUShaderModule {
    wgsl: WGPUShaderSourceWGSL;
    wgsl.chain.sType = .ShaderSourceWGSL;
    wgsl.code = to_string_view(code);

    desc: WGPUShaderModuleDescriptor;
    desc.nextInChain = *wgsl.chain;
    desc.label = to_string_view(label);

    return wgpuDeviceCreateShaderModule(gpu.device, *desc);
}

// One binding of a layout; make them with `bind`.
Binding :: struct {
    slot: u32;
    kind: Binding_Kind;
    stages: WGPUShaderStage = .Vertex | .Fragment;
    format: WGPUTextureFormat; // storage textures
    dimension: WGPUTextureViewDimension = ._2D;
    dynamic: bool;
}

// What a binding holds.
Binding_Kind :: enum u8 {
    UNIFORM;
    STORAGE; // read-write
    STORAGE_READ;
    TEXTURE; // filterable float
    TEXTURE_UNFILTERABLE;
    TEXTURE_DEPTH;
    TEXTURE_UINT;
    STORAGE_TEXTURE_WRITE;
    SAMPLER;
    SAMPLER_COMPARISON;
    SAMPLER_NONFILTERING;
}

// A binding, written compactly: `bind(0, .UNIFORM, .Fragment)`.
bind :: (slot: u32, kind: Binding_Kind, stages: WGPUShaderStage = .Vertex | .Fragment, format := WGPUTextureFormat.Undefined, dimension := WGPUTextureViewDimension._2D, dynamic := false) -> Binding {
    return .{ slot = slot, kind = kind, stages = stages, format = format, dimension = dimension, dynamic = dynamic };
}

// A bind group layout from a list of bindings.
create_layout :: (gpu: *Gpu_Device, label: string, bindings: ..Binding) -> WGPUBindGroupLayout {
    entries := NewArray(bindings.count, WGPUBindGroupLayoutEntry,, temp);

    for b, i: bindings {
        e := *entries[i];
        e.binding = b.slot;
        e.visibility = b.stages;
        // The C API's defaults mean "use the default", not "unused": mark the other kinds unused.
        e.buffer.type = .BindingNotUsed;
        e.sampler.type = .BindingNotUsed;
        e.texture.sampleType = .BindingNotUsed;
        e.storageTexture.access = .BindingNotUsed;

        if b.kind == {
            case .UNIFORM;
                e.buffer.type = .Uniform;
                e.buffer.hasDynamicOffset = xx b.dynamic;
            case .STORAGE;
                e.buffer.type = .Storage;
                e.buffer.hasDynamicOffset = xx b.dynamic;
            case .STORAGE_READ;
                e.buffer.type = .ReadOnlyStorage;
                e.buffer.hasDynamicOffset = xx b.dynamic;
            case .TEXTURE;
                e.texture.sampleType = .Float;
                e.texture.viewDimension = b.dimension;
            case .TEXTURE_UNFILTERABLE;
                e.texture.sampleType = .UnfilterableFloat;
                e.texture.viewDimension = b.dimension;
            case .TEXTURE_DEPTH;
                e.texture.sampleType = .Depth;
                e.texture.viewDimension = b.dimension;
            case .TEXTURE_UINT;
                e.texture.sampleType = .Uint;
                e.texture.viewDimension = b.dimension;
            case .STORAGE_TEXTURE_WRITE;
                e.storageTexture.access = .WriteOnly;
                e.storageTexture.format = b.format;
                e.storageTexture.viewDimension = b.dimension;
            case .SAMPLER;
                e.sampler.type = .Filtering;
            case .SAMPLER_COMPARISON;
                e.sampler.type = .Comparison;
            case .SAMPLER_NONFILTERING;
                e.sampler.type = .NonFiltering;
        }
    }

    desc: WGPUBindGroupLayoutDescriptor;
    desc.label = to_string_view(label);
    desc.entryCount = cast(Native_Size) entries.count;
    desc.entries = entries.data;

    return wgpuDeviceCreateBindGroupLayout(gpu.device, *desc);
}

// What a bind group entry points at: a buffer (whole or a window of it), a view or a sampler.
Bound :: struct {
    slot: u32;
    buffer: WGPUBuffer;
    offset: u64;
    size: u64; // 0: the whole buffer
    view: WGPUTextureView;
    sampler: WGPUSampler;
}

// A bind group for a layout.
create_bind_group :: (gpu: *Gpu_Device, layout: WGPUBindGroupLayout, items: [] Bound, label := "") -> WGPUBindGroup {
    entries := NewArray(items.count, WGPUBindGroupEntry,, temp);

    for item, i: items {
        e := *entries[i];
        e.binding = item.slot;
        e.buffer = item.buffer;
        e.offset = item.offset;
        e.size = ifx item.size then item.size else (ifx item.buffer then wgpuBufferGetSize(item.buffer) - item.offset else 0);
        e.textureView = item.view;
        e.sampler = item.sampler;
    }

    desc: WGPUBindGroupDescriptor;
    desc.label = to_string_view(label);
    desc.layout = layout;
    desc.entryCount = cast(Native_Size) entries.count;
    desc.entries = entries.data;

    return wgpuDeviceCreateBindGroup(gpu.device, *desc);
}

// A pipeline layout from bind group layouts in group order.
create_pipeline_layout :: (gpu: *Gpu_Device, layouts: ..WGPUBindGroupLayout) -> WGPUPipelineLayout {
    desc: WGPUPipelineLayoutDescriptor;
    desc.bindGroupLayoutCount = cast(Native_Size) layouts.count;
    desc.bindGroupLayouts = layouts.data;

    return wgpuDeviceCreatePipelineLayout(gpu.device, *desc);
}

// How a render pipeline is made, with defaults for the usual case (triangles, back faces culled,
// reversed depth test, no blending).
Pipeline_Options :: struct {
    label := "";
    shader: WGPUShaderModule;
    vertex_entry := "vs";
    fragment_entry := "fs"; // "": depth only
    layout: WGPUPipelineLayout;
    color_formats: [] WGPUTextureFormat;
    depth_format: WGPUTextureFormat = .Undefined;
    depth_write := true;
    depth_compare: WGPUCompareFunction = .GreaterEqual; // reversed depth: nearer is greater
    depth_bias: s32;
    depth_bias_slope: float;
    cull: WGPUCullMode = .Back;
    topology: WGPUPrimitiveTopology = .TriangleList;
    blend: Blend_Mode;
    unclipped_depth: bool;
}

// How colour targets blend.
Blend_Mode :: enum u8 {
    NONE;
    ALPHA; // premultiplied
    ADD;
}

// A render pipeline.
create_render_pipeline :: (gpu: *Gpu_Device, options: Pipeline_Options) -> WGPURenderPipeline {
    blend: WGPUBlendState;

    if options.blend == .ALPHA {
        blend.color = .{ .Add, .One, .OneMinusSrcAlpha };
        blend.alpha = .{ .Add, .One, .OneMinusSrcAlpha };
    } else if options.blend == .ADD {
        blend.color = .{ .Add, .One, .One };
        blend.alpha = .{ .Add, .One, .One };
    }

    targets := NewArray(options.color_formats.count, WGPUColorTargetState,, temp);

    for format, i: options.color_formats {
        targets[i].format = format;
        targets[i].writeMask = .All;
        if options.blend != .NONE targets[i].blend = *blend;
    }

    fragment: WGPUFragmentState;
    fragment.module = options.shader;
    fragment.entryPoint = to_string_view(options.fragment_entry);
    fragment.targetCount = cast(Native_Size) targets.count;
    fragment.targets = targets.data;

    depth: WGPUDepthStencilState;
    depth.format = options.depth_format;
    depth.depthWriteEnabled = ifx options.depth_write then WGPUOptionalBool.True else .False;
    depth.depthCompare = options.depth_compare;
    depth.depthBias = options.depth_bias;
    depth.depthBiasSlopeScale = options.depth_bias_slope;
    depth.stencilFront = .{ .Always, .Keep, .Keep, .Keep };
    depth.stencilBack = .{ .Always, .Keep, .Keep, .Keep };
    depth.stencilReadMask = 0xFFFF_FFFF;
    depth.stencilWriteMask = 0xFFFF_FFFF;

    desc: WGPURenderPipelineDescriptor;
    desc.label = to_string_view(options.label);
    desc.layout = options.layout;
    desc.vertex.module = options.shader;
    desc.vertex.entryPoint = to_string_view(options.vertex_entry);
    desc.primitive.topology = options.topology;
    desc.primitive.cullMode = options.cull;
    desc.primitive.frontFace = .CCW;
    desc.primitive.unclippedDepth = xx options.unclipped_depth;
    desc.multisample.count = 1;
    desc.multisample.mask = 0xFFFF_FFFF;
    if options.depth_format != .Undefined desc.depthStencil = *depth;
    if options.fragment_entry.count desc.fragment = *fragment;

    return wgpuDeviceCreateRenderPipeline(gpu.device, *desc);
}

// A compute pipeline.
create_compute_pipeline :: (gpu: *Gpu_Device, shader: WGPUShaderModule, entry: string, layout: WGPUPipelineLayout, label := "") -> WGPUComputePipeline {
    desc: WGPUComputePipelineDescriptor;
    desc.label = to_string_view(label);
    desc.layout = layout;
    desc.compute.module = shader;
    desc.compute.entryPoint = to_string_view(entry);

    return wgpuDeviceCreateComputePipeline(gpu.device, *desc);
}

// A sampler.
create_sampler :: (gpu: *Gpu_Device, filter: WGPUFilterMode = .Linear, address: WGPUAddressMode = .Repeat, compare: WGPUCompareFunction = .Undefined, anisotropy: u16 = 1) -> WGPUSampler {
    desc: WGPUSamplerDescriptor;
    desc.addressModeU = address;
    desc.addressModeV = address;
    desc.addressModeW = address;
    desc.magFilter = filter;
    desc.minFilter = filter;
    desc.mipmapFilter = ifx filter == .Linear then WGPUMipmapFilterMode.Linear else .Nearest;
    desc.lodMinClamp = 0;
    desc.lodMaxClamp = 32;
    desc.compare = compare;
    desc.maxAnisotropy = anisotropy;

    return wgpuDeviceCreateSampler(gpu.device, *desc);
}

// Starts catching validation errors; `check_errors` ends it. For tests and for setup code.
begin_error_scope :: (gpu: *Gpu_Device) {
    wgpuDevicePushErrorScope(gpu.device, .Validation);
}

// Ends the scope `begin_error_scope` started. Returns the first error's message, or "" for none.
check_errors :: (gpu: *Gpu_Device) -> string {
    type, message := webgpu_pop_error_scope(gpu.instance, gpu.device);
    if type == .NoError return "";
    return message;
}

// Waits until the GPU has finished all submitted work (tests and screenshots only).
wait_idle :: (gpu: *Gpu_Device) {
    done: bool;
    info: WGPUQueueWorkDoneCallbackInfo;
    info.mode = .AllowProcessEvents;
    info.callback = (status: WGPUQueueWorkDoneStatus, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
        (cast(*bool) userdata1).* = true;
    };

    info.userdata1 = *done;
    wgpuQueueOnSubmittedWorkDone(gpu.queue, info);
    webgpu_wait(gpu.instance, *done);
}

// The bytes of one pixel of a format the renderer reads back.
bytes_per_pixel :: (format: WGPUTextureFormat) -> s32 {
    if format == {
        case .RGBA16Float; return 8;
        case .RGBA32Float; return 16;
        case .R32Float; return 4;
        case .R8Unorm; return 1;
        case .RG16Float; return 4;
        case; return 4; // four 8-bit channels, like the swapchain formats
    }
}

#scope_file

Basic :: #import "Basic";
