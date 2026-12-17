// test: skip_on(.WASM, reason = "needs the Thread module, which has no wasm target (no OS threads)")
// A worker thread has room for a few megabytes of stack on every host.
#import "Basic";
#import "Thread";

deep :: (n: s64) -> s64 {
    pad: [256] s64;
    pad[n % 256] = n;

    if n == 0 return 0;

    return deep(n - 1) + pad[n % 256] % 3;
}

worker :: (thread: *Thread) -> s64 {
    depth := cast(*s64, thread.data).*;
    cast(*s64, thread.data).* = deep(depth);
    return 0;
}

main :: () {
    value: s64 = 2000;
    thread: Thread;

    assert(thread_init(*thread, worker));
    thread.data = *value;
    thread_start(*thread);
    assert(thread_is_done(*thread, -1));
    thread_deinit(*thread);
    print("ok\n");
}

// Cites: [@arjenwitteveen/jai-midi, platforms/linux.jai:122], [@arjenwitteveen/jai-midi, platforms/linux.jai:117]
//= stdout
//| ok
