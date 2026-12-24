// test: skip_on(.WASM, reason = "needs Extensions/Io fibers, which wasm cannot run (no stack switching)")
// Timers and cancellation: sleeps end in deadline order without blocking other fibers, and
// cancel() ends a fiber's blocking call at once, whatever it waits on.
#import "Basic";
Io :: #import "Extensions/Io";

wake_order: [..] int;
// When each sleep was due, in the order the sleepers woke. A slow interpreter can take a while to
// start ten fibers, so the order is checked against these, not against the delays alone.
wake_deadlines: [..] s64;
group: Io.Wait_Group;

monotonic_nanoseconds :: () -> s64 {
    value, ok := to_nanoseconds(current_time_monotonic());
    assert(ok, "monotonic time must fit the duration calculation");

    return value;
}

sleeper :: (milliseconds: int) {
    deadline := monotonic_nanoseconds() + milliseconds * 1_000_000;
    error := Io.sleep(milliseconds);

    assert(error == .NONE);
    array_add(*wake_order, milliseconds);
    array_add(*wake_deadlines, deadline);
    Io.done(*group);
}

test_sleep_order :: () {
    started := current_time_monotonic();

    // Spawned out of order; they must wake in order of their deadlines.
    delays := int.[180, 60, 300, 120, 240, 30, 90, 210, 150, 270];

    Io.add(*group, delays.count);
    for delays Io.spawn(sleeper, it);

    // The same deadline wakes in the order the sleeps began.
    Io.add(*group, 3);
    for 1..3 Io.spawn(equal_sleeper, it);

    Io.wait(*group);

    start_ns, start_ok := to_nanoseconds(started);
    end_ns, end_ok := to_nanoseconds(current_time_monotonic());

    assert(start_ok && end_ok, "monotonic timestamps must fit the duration calculation");

    elapsed := (end_ns - start_ns) / 1_000_000;

    assert(elapsed >= 300, "everything ended after % ms", elapsed);
    assert(elapsed < 1500, "sleeping fibers overlap: % ms", elapsed);

    // The sleeper reads the clock just before `Io.sleep` reads it again, so its recorded deadline
    // can trail the scheduler's by the time between the two reads, which includes any preemption
    // of the thread (a whole scheduler quantum on a busy Windows machine). Two sleeps whose
    // deadlines fall that close may wake either way round, so a smaller gap is not a misorder; the
    // delays are spaced well beyond it.
    CLOCK_SKEW_NS :: 20_000_000;

    for 1..wake_deadlines.count - 1 {
        if wake_deadlines[it] < wake_deadlines[it - 1] - CLOCK_SKEW_NS {
            assert(false, "woke out of order: % ms after % ms", wake_order[it], wake_order[it - 1]);
        }
    }

    assert(wake_order.count == delays.count + 3);
    assert(equal_order.count == 3 && equal_order[0] == 1 && equal_order[1] == 2 && equal_order[2] == 3, "same-deadline order");

    // sleep(0) only yields.
    assert(Io.sleep(0) == .NONE);
    assert(Io.sleep(-5) == .NONE);
}

equal_order: [..] int;

equal_sleeper :: (index: int) {
    deadline := monotonic_nanoseconds() + 25_000_000;

    Io.sleep(25);
    array_add(*equal_order, index);
    array_add(*wake_order, 25);
    array_add(*wake_deadlines, deadline);
    Io.done(*group);
}

// A busy fiber is not held up by sleepers, and sleepers are not starved by it.
ticks: int;

busy :: () {
    while !Io.is_canceled() {
        ticks += 1;
        Io.yield();
    }
}

test_sleep_while_busy :: () {
    handle := Io.spawn(busy);

    assert(Io.sleep(30) == .NONE);
    assert(ticks > 10, "the busy fiber ran meanwhile: % ticks", ticks);

    Io.cancel(handle);
    Io.sleep(1);
}

// Cancellation.
results: [8] Io.Io_Error;
reached: [8] bool;

Blocked :: struct {
    index: int;
    channel: *Io.Channel(int);
    mutex: *Io.Fiber_Mutex;
    group: *Io.Wait_Group;
}

block_in_sleep :: (job: Blocked) {
    results[job.index] = Io.sleep(100_000);
    reached[job.index] = true;
}

block_in_recv :: (job: Blocked) {
    _, error := Io.recv(job.channel);
    results[job.index] = error;
    reached[job.index] = true;
}

block_in_send :: (job: Blocked) {
    results[job.index] = Io.send(job.channel, 1);
    reached[job.index] = true;
}

block_in_lock :: (job: Blocked) {
    results[job.index] = Io.lock(job.mutex);
    reached[job.index] = true;
}

block_in_wait :: (job: Blocked) {
    results[job.index] = Io.wait(job.group);
    reached[job.index] = true;
}

// Cancel before the fiber ever ran: every blocking call returns .CANCELED from then on.
late_start :: (job: Blocked) {
    results[job.index] = Io.sleep(100_000);
    reached[job.index] = true;
    // Still canceled afterwards.
    results[job.index + 1] = Io.yield();
    reached[job.index + 1] = true;
}

test_cancel :: () {
    unbuffered := Io.make_channel(int);
    full := Io.make_channel(int, 1);

    Io.try_send(full, 0);

    mutex: Io.Fiber_Mutex;

    assert(Io.lock(*mutex) == .NONE);
    never: Io.Wait_Group;

    Io.add(*never, 1);

    handles: [5] Io.Fiber_Handle;
    handles[0] = Io.spawn(block_in_sleep, Blocked.{ index = 0 });
    handles[1] = Io.spawn(block_in_recv, Blocked.{ index = 1, channel = unbuffered });
    handles[2] = Io.spawn(block_in_send, Blocked.{ index = 2, channel = full });
    handles[3] = Io.spawn(block_in_lock, Blocked.{ index = 3, mutex = *mutex });
    handles[4] = Io.spawn(block_in_wait, Blocked.{ index = 4, group = *never });

    // Let all five reach their blocking call.
    for 1..3 Io.yield();
    for reached assert(!it, "still blocked");

    for handles Io.cancel(it);
    for 1..3 Io.yield();

    for 0..4 {
        assert(reached[it], "fiber % did not return", it);
        assert(results[it] == .CANCELED, "fiber % got %", it, results[it]);
    }

    // A canceled receiver was taken off the channel's wait list: this value is not lost to it.
    assert(!Io.try_send(unbuffered, 1), "nobody is waiting any more");

    // The mutex still belongs to us, and a canceled waiter did not take it.
    assert(!Io.try_lock(*mutex));
    Io.unlock(*mutex);
    assert(Io.try_lock(*mutex));
    Io.unlock(*mutex);

    // Canceled before it first ran.
    late := Io.spawn(late_start, Blocked.{ index = 5 });

    Io.cancel(late);
    for 1..3 Io.yield();

    assert(reached[5] && results[5] == .CANCELED);
    assert(reached[6] && results[6] == .CANCELED);

    // A handle to a fiber that ended does nothing, even after its record is reused.
    Io.cancel(late);
    other := Io.spawn(block_in_sleep, Blocked.{ index = 7 });

    Io.cancel(late);
    for 1..3 Io.yield();

    assert(!reached[7], "a stale handle canceled somebody else");
    Io.cancel(other);
    for 1..3 Io.yield();

    assert(reached[7] && results[7] == .CANCELED);

    Io.free(unbuffered);
    Io.free(full);
}

// A fiber cancels itself, and a fiber can see that it was canceled.
self_result: Io.Io_Error;

self_cancel :: () {
    Io.cancel(Io.current());
    assert(Io.is_canceled());
    self_result = Io.sleep(10_000);
}

test_self_cancel :: () {
    Io.spawn(self_cancel);
    for 1..3 Io.yield();
    assert(self_result == .CANCELED);
    assert(!Io.is_canceled(), "this fiber was not canceled");
}

// with_grace runs cleanup past an expired deadline and a cancel, and a cancel that comes during
// it waits until it ends.
grace_results: [6] Io.Io_Error;
grace_canceled_after: bool;
grace_group: Io.Wait_Group;

graceful :: () {
    defer Io.done(*grace_group);
    Io.with_deadline(1, #code {
        grace_results[0] = Io.sleep(50);
        Io.with_grace(1000, #code {
            grace_results[1] = Io.sleep(1);
        });
        grace_results[2] = Io.sleep(1);
    });

    Io.cancel(Io.current());
    Io.with_grace(1000, #code {
        grace_results[3] = Io.sleep(1);
        Io.with_grace(1, #code {
            grace_results[4] = Io.sleep(50); // its own limit still holds
        });
    });
    grace_results[5] = Io.sleep(1);
    grace_canceled_after = Io.is_canceled();
}

held_result: Io.Io_Error;
held_done: bool;

held :: () {
    defer Io.done(*grace_group);
    Io.with_grace(1000, #code {
        held_result = Io.sleep(20); // canceled meanwhile, and still sleeps its full time
    });
    held_done = Io.is_canceled();
}

test_grace :: () {
    Io.add(*grace_group, 1);
    Io.spawn(graceful);
    // Wait for completion: a suspended CI worker can outlast any guessed sleep interval.
    assert(Io.wait(*grace_group) == .NONE);
    assert(grace_results[0] == .TIMED_OUT);
    assert(grace_results[1] == .NONE);
    assert(grace_results[2] == .TIMED_OUT);
    assert(grace_results[3] == .NONE);
    assert(grace_results[4] == .TIMED_OUT);
    assert(grace_results[5] == .CANCELED);
    assert(grace_canceled_after);

    Io.add(*grace_group, 1);
    handle := Io.spawn(held);

    Io.yield();
    Io.cancel(handle);
    assert(Io.wait(*grace_group) == .NONE);
    assert(held_result == .NONE, "a cancel during with_grace waited: %", held_result);
    assert(held_done, "the held cancel applied when with_grace ended");
}

// Fibers still running when io_run's first fiber returns are canceled and finish.
leftovers_finished: int;

leftover :: () {
    error := Io.sleep(1_000_000);
    assert(error == .CANCELED);
    leftovers_finished += 1;
}

// A canceled fiber's cleanup may start fibers while `io_run` is ending: they start canceled, so the
// run still ends.
late_finished: int;

late :: () {
    error := Io.sleep(1_000_000);
    assert(error == .CANCELED, "a fiber spawned during the end of io_run slept: %", error);
    late_finished += 1;
}

spawns_when_canceled :: () {
    Io.sleep(1_000_000);
    Io.spawn(late);
}

// A handle kept after its `io_run` returned names nothing: the run's memory is gone, and `cancel`
// must not look there (the sanitized run of this test reports it when it does).
test_cancel_after_the_run :: () {
    Kept :: struct {
        handle: Io.Fiber_Handle;
    }

    kept: Kept;

    Io.io_run((kept: *Kept) {
        kept.handle = Io.spawn(() {});
    }, *kept);

    Io.cancel(kept.handle);
    Io.io_run((kept: *Kept) {
        Io.cancel(kept.handle);
    }, *kept);
}

root :: () {
    test_sleep_order();
    test_sleep_while_busy();
    test_cancel();
    test_self_cancel();
    test_grace();

    for 1..5 Io.spawn(leftover);

    Io.spawn(spawns_when_canceled);

    Io.yield();
}

main :: () {
    Io.io_run(root);
    assert(leftovers_finished == 5, "leftovers ended: %", leftovers_finished);
    assert(late_finished == 1, "late fibers ended: %", late_finished);
    test_cancel_after_the_run();
    print("ok\n");
}

//= exit 0
