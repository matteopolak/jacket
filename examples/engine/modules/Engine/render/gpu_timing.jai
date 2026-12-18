// GPU time per frame-graph pass, from timestamp queries, for the profiler's GPU zones.
//
// WebGPU writes timestamps only at the start or end of a pass, so the timer puts one empty compute
// pass with a single timestamp before every graph pass and one after the last: a pass's GPU time
// is the difference between the marks around it, and no pass needs to know it is timed. The
// results reach the CPU through a mapped buffer a frame or more later and are filed into the frame
// they belong to with `add_gpu_zone`. Devices without the TimestampQuery feature record nothing.

Gpu_Timer :: struct {
    query_set: WGPUQuerySet;
    resolve: WGPUBuffer; // the queries as u64 nanoseconds, on the GPU
    readback: WGPUBuffer;
    capacity: s32; // marks the query set holds

    marks: s32; // written this frame
    names: [..] string; // the pass that follows each mark, for the frame being read back
    frame: s64; // the profiler frame the marks belong to
    state: Readback_State;

    zones_reported: s64; // GPU zones handed to the profiler, for tests
}

// Starts timing a frame of `pass_count` passes. Returns false (and the frame is not timed) when
// the device has no timestamps or the last frame's times are still on their way back.
begin_timing :: (timer: *Gpu_Timer, gpu: *Gpu_Device, pass_count: s64, frame: s64) -> bool {
    timer.marks = 0;
    if !gpu.has_timestamps || timer.state.pending return false;

    needed := cast(s32) pass_count + 1;
    if needed > timer.capacity {
        release_timer_buffers(timer);
        timer.capacity = max(needed, 32);

        desc: WGPUQuerySetDescriptor;
        desc.type = .Timestamp;
        desc.count = cast(u32) timer.capacity;
        timer.query_set = wgpuDeviceCreateQuerySet(gpu.device, *desc);

        size := cast(u64) timer.capacity * 8;
        resolve: WGPUBufferDescriptor;
        resolve.size = size;
        resolve.usage = .QueryResolve | .CopySrc;
        timer.resolve = wgpuDeviceCreateBuffer(gpu.device, *resolve);
        timer.readback = create_readback(gpu, size);
    }

    array_reset_keeping_memory(*timer.names);
    timer.frame = frame;

    return true;
}

// Writes the next timestamp. `next_pass` names the pass that follows it ("" after the last).
timer_mark :: (timer: *Gpu_Timer, encoder: WGPUCommandEncoder, next_pass: string) {
    if timer.marks >= timer.capacity return;

    writes: WGPUPassTimestampWrites;
    writes.querySet = timer.query_set;
    writes.beginningOfPassWriteIndex = cast(u32) timer.marks;

    desc: WGPUComputePassDescriptor;
    desc.timestampWrites = *writes;
    pass := wgpuCommandEncoderBeginComputePass(encoder, *desc);

    wgpuComputePassEncoderEnd(pass);
    wgpuComputePassEncoderRelease(pass);

    array_add(*timer.names, next_pass);
    timer.marks += 1;
}

// Copies the frame's timestamps to the readback buffer; record it after the last pass.
finish_timing :: (timer: *Gpu_Timer, encoder: WGPUCommandEncoder) {
    if timer.marks < 2 return;
    wgpuCommandEncoderResolveQuerySet(encoder, timer.query_set, 0, cast(u32) timer.marks, timer.resolve, 0);
    wgpuCommandEncoderCopyBufferToBuffer(encoder, timer.resolve, 0, timer.readback, 0, cast(u64) timer.marks * 8);
}

// Asks for the frame's timestamps once the commands that write them are submitted.
start_timing_readback :: (timer: *Gpu_Timer) {
    if timer.marks < 2 return;

    timer.state = .{ pending = true };

    info: WGPUBufferMapCallbackInfo;
    info.mode = .AllowProcessEvents;
    info.callback = (status: WGPUMapAsyncStatus, message: WGPUStringView, userdata1: *void, userdata2: *void) #c_call {
        state := cast(*Readback_State) userdata1;
        state.status = status;
        state.done = true;
    };

    info.userdata1 = *timer.state;
    wgpuBufferMapAsync(timer.readback, .Read, 0, cast(Native_Size) timer.marks * 8, info);
}

// Files the times that came back into the profiler (if any). Call after wgpuInstanceProcessEvents.
collect_timing :: (timer: *Gpu_Timer, profiler: *Profiler) {
    if !timer.state.pending || !timer.state.done return;

    size := cast(Native_Size) timer.names.count * 8;

    if timer.state.status == .Success {
        ticks := cast(*u64) wgpuBufferGetConstMappedRange(timer.readback, 0, size);
        if ticks && profiler {
            origin := ticks[0];

            for i: 0..timer.names.count - 2 {
                // Timestamps may not be monotonic across passes on every GPU; a backwards step reads as zero.
                start := ifx ticks[i] > origin then ticks[i] - origin else 0;
                duration := ifx ticks[i + 1] > ticks[i] then ticks[i + 1] - ticks[i] else 0;

                add_gpu_zone(profiler, timer.frame, timer.names[i], cast(float64) start * 1.0e-9, cast(float64) duration * 1.0e-9);
                timer.zones_reported += 1;
            }
        }

        wgpuBufferUnmap(timer.readback);
    }

    timer.state = .{};
}

// Releases the timer's GPU objects and memory.
free :: (timer: *Gpu_Timer) {
    if timer.state.pending wgpuBufferUnmap(timer.readback);
    release_timer_buffers(timer);
    array_free(timer.names);
    timer.* = .{};
}

#scope_file

release_timer_buffers :: (timer: *Gpu_Timer) {
    if timer.query_set wgpuQuerySetRelease(timer.query_set);
    if timer.resolve wgpuBufferRelease(timer.resolve);
    if timer.readback wgpuBufferRelease(timer.readback);

    timer.query_set = null;
    timer.resolve = null;
    timer.readback = null;
    timer.capacity = 0;
}
