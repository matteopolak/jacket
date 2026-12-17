// test: skip_on(.ANDROID, .WASM, reason = "the memory viewer has no transport on this target, so the first call logs that once")
// With no viewer running the channel does not exist, which is the normal case: connecting
// fails quietly and nothing is logged.
B :: #import "Basic"()(MEMORY_DEBUGGER = true);

calls: int;

capture :: (message: string, data: *void, info: Log_Info) {
    calls += 1;
}

main :: () {
    push_context {
        context.logger = capture;
        B.vis_init();
        B.vis_update();
        B.vis_update_if_it_has_been_long_enough();
        block := B.alloc(64);

        B.free(block);
        B.vis_update();
    }

    B.assert(calls == 0);
    B.print("ok\n");
}

// Ours: Jacket allocation visualizer channel
//= stdout
//| ok
