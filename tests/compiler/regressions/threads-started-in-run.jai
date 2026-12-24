// Threads started by compile-time code. The creator goes on to run code (the rest of
// `thread_init`, the waiting loop, `check_results`) that it reaches only after a thread is live.
#import "Basic";
#import "Thread";

results: [4] int;
slots: [4] int;

work :: (thread: *Thread) -> s64 {
    slot := cast(*int) thread.data;
    results[slot.*] = slot.* * 10;
    return 0;
}

start_all :: () -> [4] *Thread {
    threads: [4] *Thread;

    for i: 0..3 {
        slots[i] = i;
        threads[i] = New(Thread);
        threads[i].data = *slots[i];
        assert(thread_init(threads[i], work));
        thread_start(threads[i]);
    }

    return threads;
}

check_results :: () -> int {
    total := 0;

    for i: 0..3 {
        assert(results[i] == i * 10);
        total += results[i];
    }

    return total;
}

TOTAL :: #run,host -> int {
    threads := start_all();

    for threads {
        while !thread_is_done(it) sleep_milliseconds(1);
        thread_deinit(it);
        free(it);
    }

    return check_results();
}

main :: () {
    #assert TOTAL == 60;
    print("ok\n");
}

// test.unsupported_modes: ["wasm-interp", "wasm-native"]
// test.required_capabilities: ["native Thread public module guard and synchronization"]
// Cites: [@judah-2023-04-14-jai-w-judah-001-insert-run, 0:01:02], [@arjenwitteveen/jai-midi, platforms/linux.jai:123]
