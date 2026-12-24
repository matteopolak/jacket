#import "Basic";
#import "Thread";

Box :: struct {
    done: Semaphore;
    mutex: Mutex;
    cond: Condition_Variable;
    count: int;
}

work :: (thread: *Thread) -> s64 {
    box := cast(*Box) thread.data;

    lock(*box.mutex);
    box.count += 1;
    unlock(*box.mutex);
    signal(*box.done);

    return 0;
}

check :: () -> bool {
    box: Box;

    init(*box.done);
    init(*box.mutex);
    init(*box.cond);
    assert(wait_for(*box.done, 0) == .TIMEOUT);
    assert(wait_for(*box.done, 5) == .TIMEOUT);
    threads: [4] Thread;
    for *threads {
        assert(thread_init(it, work));
        it.data = *box;
        thread_start(it);
    }

    for 1..4 assert(wait_for(*box.done, 10000) == .SUCCESS);

    for *threads {
        assert(thread_is_done(it, -1));
        thread_deinit(it);
    }

    assert(box.count == 4);
    destroy(*box.done);
    destroy(*box.mutex);
    destroy(*box.cond);
    print("threads ok %\n", OS);

    return true;
}

#run check();

main :: () {
    check();
}
