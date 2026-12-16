// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// A scheduler's locals are dropped before `io_run` and `io_run_threads` return, even when one
// scheduler's drop is slow: the code that waits sees every drop finished.
#import "Basic";
Io :: #import "Extensions/Io";
Atomics :: #import "Atomics";

key: s32;
dropped: s32;
tickets: s32;

drop :: (value: *void) {
    // The first drop to run is slow, so the other threads are long done when it ends.
    if Atomics.atomic_add(*tickets, 1) == 0 sleep_milliseconds(200);

    Atomics.atomic_add(*dropped, 1);
}

main :: () {
    Io.io_run(() {
        Io.set_scheduler_local(*key, *key, drop);
    });

    assert(dropped == 1, "io_run returned before the drop ran");

    dropped = 0;
    tickets = 0;

    Io.io_run_threads(4, () {
        Io.set_scheduler_local(*key, *key, drop);
    });

    assert(dropped == 4, "io_run_threads returned before every drop ran");
    print("ok\n");
}

//= stdout
//| ok
//= exit 0
