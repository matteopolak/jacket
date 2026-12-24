// test: skip_on(.WASM, reason = "Iprof has no clock for it")
// Ours: automatic zones on another thread are left out, so they don't disturb the profiling thread's open zones.
#import "Basic";
#import "Thread";
I :: #import "Iprof"(IMPORT_MODE = .CLIENT, MANUAL_MODE = true, USE_GRAPHICS = false);

worker :: () {
    I.Automatic_Zone(1);
}

worker_thread :: (thread: *Thread) -> s64 {
    for 1..100 worker();
    return 0;
}

main :: () {
    I.zones[0].initted = true;
    I.zones[1].initted = true;

    {
        I.Automatic_Zone(0);

        thread: Thread;

        assert(thread_init(*thread, worker_thread));
        thread_start(*thread);
        thread_is_done(*thread, -1);
        thread_deinit(*thread);
    }

    worker();
    I.update(true);
    report := I.create_report();

    assert(report.records.count == 2);
    for report.records assert(it.calls == 1);

    print("ok\n");
}

//= stdout
//| ok
