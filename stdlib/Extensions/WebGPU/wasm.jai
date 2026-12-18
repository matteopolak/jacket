// The browser playground. Every wgpu* procedure is a host call the sandbox forwards to
// crates/jai-wasm/js/webgpu_host.mjs, except the two that run callbacks: JavaScript cannot call
// a Jai procedure, so the host queues finished requests and these call them
// (webgpu_dispatch_record in generated_wasm.jai).
//
// Callback modes, as far as the browser allows (docs/extensions/webgpu.md):
// - .AllowProcessEvents: in wgpuInstanceProcessEvents, or in wgpuInstanceWaitAny on its future.
// - .WaitAnyOnly: only in wgpuInstanceWaitAny on its future.
// - .AllowSpontaneous: in either, and also when webgpu_present waited for a frame. JavaScript
//   cannot interrupt the program, so "spontaneous" means at those points only.
//
// A wait suspends the whole module (JSPI). When other Jai threads could run, the waiting thread
// first lets them (jai_sched_yield_for_wait) and then waits in short slices, so they keep going
// while it waits for the GPU or the next frame.

// Runs the callbacks of requests that have finished, after letting the page settle its promises.
// Callbacks in `.AllowProcessEvents` and `.AllowSpontaneous` mode run here.
wgpuInstanceProcessEvents :: (instance: WGPUInstance) {
    // Give the page a turn so its promises settle, then run what finished.
    jai_sched_yield_for_wait();
    jai_webgpu_wait(null, 0, 0);
    webgpu_dispatch(null, 0, .PROCESS_EVENTS);
}

// Waits until one of `futures` completes or `timeoutNS` passes, then runs the callbacks of the
// finished futures, whatever their mode. Other Jai threads keep running while it waits.
wgpuInstanceWaitAny :: (instance: WGPUInstance, futureCount: u64, futures: *WGPUFutureWaitInfo, timeoutNS: u64) -> WGPUWaitStatus {
    status := webgpu_wasm_wait(futures, futureCount, timeoutNS);
    webgpu_dispatch(futures, futureCount, .WAIT_ANY);
    return status;
}

#scope_module

// Which finished callbacks a dispatch runs (the `how` of jai_webgpu_poll).
Dispatch :: enum u32 {
    PROCESS_EVENTS :: 0; // modes AllowProcessEvents and AllowSpontaneous
    WAIT_ANY :: 1; // the futures waited on (any mode), and AllowSpontaneous
    SPONTANEOUS :: 2; // AllowSpontaneous only
}

// While other threads run, a wait for the page lasts at most this long before they get a turn.
WAIT_SLICE_NS :: 2_000_000;
// A timeout that never ends.
WAIT_FOREVER :: 0xFFFF_FFFF_FFFF_FFFF;

webgpu_dispatch :: (futures: *WGPUFutureWaitInfo, count: u64, how: Dispatch) {
    record: Webgpu_Callback_Record;
    while jai_webgpu_poll(*record, futures, count, xx how) webgpu_dispatch_record(*record);
}

// Wait until one of `futures` completed or `timeout_ns` passed, letting other threads run.
webgpu_wasm_wait :: (futures: *WGPUFutureWaitInfo, count: u64, timeout_ns: u64) -> WGPUWaitStatus {
    left := timeout_ns;

    while true {
        if !jai_sched_yield_for_wait() return cast(WGPUWaitStatus) jai_webgpu_wait(futures, count, left);

        slice := ifx left < WAIT_SLICE_NS then left else WAIT_SLICE_NS;
        status := cast(WGPUWaitStatus) jai_webgpu_wait(futures, count, slice);

        if status != .TimedOut || left == slice return status;
        if left != WAIT_FOREVER left -= slice;
    }

    return .TimedOut;
}

// webgpu_present: wait for the page's next animation frame, then run spontaneous callbacks.
webgpu_wasm_next_frame :: () {
    frame: WGPUFutureWaitInfo;
    frame.future.id = jai_webgpu_request_frame();
    webgpu_wasm_wait(*frame, 1, WAIT_FOREVER);
    webgpu_dispatch(null, 0, .SPONTANEOUS);
}

// Host procedures (no library: the sandbox resolves them by name).
// Whether the page provides the host procedure `name` (0 when it has no host at all).
jai_host_provides :: (name: *u8, count: u64) -> u32 #foreign;
// Whether the page has WebGPU.
jai_webgpu_available :: () -> u32 #foreign;
// Write the next finished callback that `how` allows into `record`; 0 when none is ready. Also
// marks which of `futures` completed.
jai_webgpu_poll :: (record: *Webgpu_Callback_Record, futures: *WGPUFutureWaitInfo, count: u64, how: u32) -> u32 #foreign;
// Suspend until one of `futures` completed or `timeout_ns` passed (count 0: one turn of the page).
jai_webgpu_wait :: (futures: *WGPUFutureWaitInfo, count: u64, timeout_ns: u64) -> u32 #foreign;
// A future that completes at the page's next animation frame.
jai_webgpu_request_frame :: () -> u64 #foreign;
// The canvas size in pixels.
jai_canvas_size :: (width: *u32, height: *u32) #foreign;
// The interpreter's thread scheduler (not the page): let the other threads that can run now run
// first; returns whether any other thread may still run, so the caller should wait in slices.
jai_sched_yield_for_wait :: () -> u32 #foreign;

// Memory for the page. A program compiled to WebAssembly exports these two so the page can hand it
// strings, mapped buffer ranges and callback messages (the interpreter answers the same calls itself).
// The block is zeroed and 16-byte aligned.
#program_export "jai_host_alloc"
host_alloc :: (size: u64) -> *void #c_call {
    new_context: #Context;

    push_context new_context {
        block := alloc(cast(s64) max(size, 1));

        if block memset(block, 0, cast(s64) max(size, 1));

        return block;
    }
}

// Releases a block `jai_host_alloc` returned. It takes the address as 64 bits, so the page calls it the same way
// whatever the program's pointer size.
#program_export "jai_host_free"
host_free :: (block: u64) #c_call {
    new_context: #Context;

    push_context new_context {
        free(cast(*void) block);
    }
}
