// The fiber scheduler: one per OS thread, started by `io_run`.
//
// Fibers do not switch directly to each other. The scheduler runs on the thread's own stack and
// resumes one ready fiber at a time; a fiber that blocks, yields or ends switches back to it.
// Blocking is always the same three steps: put the fiber on whatever will wake it (a timer, a
// channel's wait list, ...), `park` it, and report what woke it. `wake` makes a parked fiber ready
// again, `cancel` wakes it with `.CANCELED`.

// Why a blocking call returned early or failed. [last_platform_code] gives the system's own error
// number for the last failure of the running fiber, which is how `OTHER` stays useful.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     error: Io.Io_Error;
//     Io.with_deadline(10, #code {
//         error = Io.sleep(60_000);
//     });
//     assert(error == .TIMED_OUT);
// });
// ```
Io_Error :: Io_Errors.Io_Error;

// One line describing `error`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// assert(Io.error_text(.TIMED_OUT) == "the deadline passed");
// assert(Io.error_text(.NONE) == "no error");
// ```
error_text :: (error: Io_Error) -> string {
    if error == {
        case .NONE; return "no error";
        case .CANCELED; return "the fiber was canceled";
        case .CLOSED; return "the channel or handle was closed";
        case .TIMED_OUT; return "the deadline passed";
        case .END_OF_FILE; return "the stream ended";
        case .CONNECTION_RESET; return "the connection was reset by the peer";
        case .CONNECTION_REFUSED; return "the connection was refused";
        case .CONNECTION_ABORTED; return "the connection was aborted";
        case .BROKEN_PIPE; return "the other end of the pipe is closed";
        case .NOT_CONNECTED; return "the socket is not connected";
        case .ADDRESS_IN_USE; return "the address is already in use";
        case .ADDRESS_UNAVAILABLE; return "the address is not available";
        case .NETWORK_UNREACHABLE; return "the network is unreachable";
        case .HOST_UNREACHABLE; return "the host is unreachable";
        case .NOT_FOUND; return "not found";
        case .ALREADY_EXISTS; return "already exists";
        case .PERMISSION_DENIED; return "permission denied";
        case .INVALID; return "invalid argument";
        case .NO_SPACE; return "no space left";
        case .TOO_MANY_OPEN_FILES; return "too many open files";
        case .IS_A_DIRECTORY; return "is a directory";
        case .UNSUPPORTED; return "not supported on this system";
        case .RESOLVE_FAILED; return "the name could not be resolved";
        case .TRUNCATED; return "the datagram was larger than the buffer";
        case .OTHER; return "an operating system error";
        case .OUT_OF_MEMORY; return "out of memory";
    }

    return "unknown error";
}

#scope_module

// The procedure a spawned fiber starts with. It gets the `data` that was passed to the spawn.
Spawn_Entry :: #type (data: *void);

// Where a fiber is in its life: waiting in the pool, ready, running, blocked on a timer, channel or mutex, or finished. It is the
// scheduler's own bookkeeping; programs rarely need it.
Fiber_State :: enum u8 {
    // Waiting in the pool for `spawn` to reuse it.
    FREE;
    // In the ready queue.
    READY;
    RUNNING;
    // Parked: waiting for a timer, a channel, a mutex...
    BLOCKED;
    // Its entry procedure finished.
    DEAD;
}

// One fiber. Treat it as opaque: use `Fiber_Handle` to refer to one from outside the scheduler.
Fiber :: struct {
    ctx: Fiber_Context;
    stack: Stack;
    state: Fiber_State;
    // Set by `cancel`; makes every blocking call return `.CANCELED`.
    canceled: bool;
    scheduler: *Scheduler;
    id: u64;
    // Bumped each time the fiber ends, so a stale `Fiber_Handle` is recognised.
    generation: u64;
    // Ready queue and pool links.
    next: *Fiber;
    // All live fibers.
    all_previous: *Fiber;
    all_next: *Fiber;
    entry: Spawn_Entry;
    data: *void;
    // What `park` returns when the fiber is woken.
    wake_reason: Io_Error;
    // What the fiber is queued on while it is blocked, to take it off again when it is canceled.
    waiter: *Waiter;
    timer_slot: s64 = -1;
    // The engine operation this fiber is blocked in, and the name lookup, if any.
    op: *Op;
    job: *Resolve_Waiter;
    // Absolute `now_nanoseconds()` limit for every IO call (0: none), set by `with_deadline`.
    deadline: s64;
    // How many `with_grace` blocks are running; a cancel that comes meanwhile waits in
    // `cancel_held` until the outermost one ends.
    grace_depth: s32;
    cancel_held: bool;
    // The system's error number behind the last failed IO call.
    platform_code: s32;
    fiber_context: #Context;
    temporary_storage: Temporary_Storage;
    temporary_ready: bool;
}

#scope_export

// A name for one fiber, returned by [spawn]. It stays safe to use after the fiber has ended: the
// `generation` tells a reused fiber slot from the one the handle named, so [cancel] on a stale
// handle does nothing.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     quick := Io.spawn(() {});
//     Io.yield(); // it runs and ends
//     Io.cancel(quick); // a handle to an ended fiber is safe
// });
// ```
Fiber_Handle :: struct {
    fiber: *Fiber;
    generation: u64;
    // The `io_run` the fiber belongs to, and its thread. The fiber's memory goes when that returns.
    run: u64;
    thread: u32;
}

#scope_module

Timer :: struct {
    deadline: s64;
    sequence: u64;
    fiber: *Fiber;
}

// How many schedulers the process has started.
runs: u64;

Scheduler :: struct {
    // Which `io_run` of the process this is, counted from 1.
    run: u64;
    // The thread's own stack, which the scheduler loop runs on.
    ctx: Fiber_Context;
    thread_index: u32;
    allocator: Allocator;
    current: *Fiber;
    ready_head: *Fiber;
    ready_tail: *Fiber;
    // Ended fibers waiting for `spawn` to reuse them, and how many of those still hold a stack.
    pool: *Fiber;
    pooled_stacks: s64;
    all: *Fiber;
    // Fibers that have not ended.
    live: s64;
    timers: [..] Timer;
    timer_sequence: u64;
    next_id: u64;
    root: *Fiber;
    root_done: bool;
    draining: bool;
    switches: u64;
    // Operations the completion engine has in flight, and name lookups under way; a scheduler
    // with none, no timers and nothing ready has nothing left to wait for.
    pending: s64;
    engine: *Engine;
    // Helper threads and the pipe they wake the scheduler through (resolver.jai).
    waker: *Wake_State;
    // Where other threads leave the handles they closed (close_elsewhere.jai).
    closed_mail: *Closed_Mail;
    // What libraries keep per scheduler (`scheduler_local`), dropped when the scheduler ends.
    locals: [..] Local_Entry;
    // The alternate signal stack the stack overflow report runs on (overflow.jai).
    #if OS != .WINDOWS {
        alt_memory: *void;
        alt_previous: POSIX_Signals.stack_t;
    }
}

#add_context io_scheduler: *Scheduler;

#scope_export

// Runs `proc` as the first fiber of a new scheduler on this thread and returns when it has
// returned. Fibers it started that are still alive then are canceled, and run until they end; a
// fiber that a canceled one starts meanwhile is canceled from the start.
// Everything that waits (`sleep`, `accept`, `read`, channels) runs inside it, and only the calling
// fiber waits, never the thread. The scheduler's memory is released when the call returns; the
// caller keeps what `proc` allocated. Do not call it from inside another `io_run` on the same
// thread.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// finished: bool;
//
// main :: () {
//     Io.io_run(() {
//         Io.sleep(1);
//         finished = true;
//     });
//
//     assert(finished);
// }
// ```
io_run :: (proc: $P) {
    run_scheduler(spawn_block(proc));
}

// The `io_run` for a procedure that takes one argument: `data` is copied and handed to `proc`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run((n: int) {
//     assert(n == 3);
// }, 3);
// ```
io_run :: (proc: $P, data: $T) {
    run_scheduler(spawn_block(proc, data));
}

// Starts `proc` as a new fiber on the current scheduler and returns its handle. It first runs when
// the calling fiber blocks or yields; one that has not run when the root fiber returns runs then,
// already canceled. The new fiber
// starts with a copy of the caller's `context` and temporary storage of its own. Fibers share one
// OS thread, so they can use shared data without locks as long as they do not block in the middle
// of updating it.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         results := Io.make_channel(int, 1);
//         defer Io.free(results);
//
//         Io.spawn((out: *Io.Channel(int)) {
//             Io.send(out, 42);
//         }, results);
//
//         value, error := Io.recv(results); // waits for the spawned fiber
//         assert(error == .NONE && value == 42);
//     });
// }
// ```
spawn :: (proc: $P) -> Fiber_Handle {
    return start_fiber(current_scheduler(), spawn_block(proc));
}

// [spawn] for a procedure that takes one argument: `data` is copied for the new fiber, so a pointer
// in it must stay valid until the fiber is done with it.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     seen: int;
//     Io.spawn((out: *int) {
//         out.* = 7;
//     }, *seen);
//     Io.yield();
//     assert(seen == 7);
// });
// ```
spawn :: (proc: $P, data: $T) -> Fiber_Handle {
    return start_fiber(current_scheduler(), spawn_block(proc, data));
}

// Lets the other ready fibers run first. `.CANCELED` if this fiber was canceled.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     log: [..] int;
//     Io.spawn((out: *[..] int) {
//         array_add(out, 2);
//     }, *log);
//     array_add(*log, 1);
//     Io.yield(); // the spawned fiber runs now
//     array_add(*log, 3);
//     assert(log[0] == 1 && log[1] == 2 && log[2] == 3);
// });
// ```
yield :: () -> Io_Error {
    fiber, scheduler := current_fiber();
    if fiber.canceled return .CANCELED;

    fiber.state = .READY;
    push_ready(scheduler, fiber);
    fiber_switch(*fiber.ctx, *scheduler.ctx);

    return ifx fiber.canceled then Io_Error.CANCELED else .NONE;
}

// Blocks this fiber, not the thread, for at least `milliseconds`. Ends early with `.TIMED_OUT`
// when a `with_deadline` limit comes first.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     error := Io.sleep(5);
//     assert(error == .NONE);
// });
// ```
sleep :: (milliseconds: s64) -> Io_Error {
    fiber, scheduler := current_fiber();
    if fiber.canceled return .CANCELED;
    if milliseconds <= 0 return yield();

    end := deadline_after_ms(milliseconds);
    limited := fiber.deadline != 0 && fiber.deadline <= end;

    if limited end = fiber.deadline;

    timer_add(scheduler, fiber, end);

    error := park(scheduler, fiber);
    if error == .NONE && limited return .TIMED_OUT;

    return error;
}

// Makes the blocking calls of `fiber` return `.CANCELED`, now and from now on. The call it is
// blocked in, if any, returns at once. Does nothing for a fiber that has ended.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     sleeper := Io.spawn(() {
//         error := Io.sleep(60_000);
//         assert(error == .CANCELED);
//     });
//
//     Io.yield(); // let it start sleeping
//     Io.cancel(sleeper);
// });
// ```
cancel :: (handle: Fiber_Handle) {
    fiber := handle.fiber;
    if !fiber return;

    assert(handle.thread == context.thread_index, "Io: a fiber can only be canceled from its own thread");

    // Once the run that made the handle has returned, there is no fiber to look at.
    scheduler := context.io_scheduler;

    if !scheduler || scheduler.run != handle.run return;
    if fiber.generation != handle.generation || fiber.state == .FREE || fiber.state == .DEAD return;

    cancel_fiber(fiber);
}

// Whether the running fiber was canceled, for loops that do not block.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     assert(!Io.is_canceled());
// });
// ```
is_canceled :: () -> bool {
    fiber := current_fiber();

    return fiber.canceled;
}

// Whether the calling code runs on a fiber of a scheduler, that is inside `io_run`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// assert(!Io.in_scheduler());
// Io.io_run(() {
//     assert(Io.in_scheduler());
// });
// ```
in_scheduler :: () -> bool {
    scheduler := context.io_scheduler;

    return scheduler != null && scheduler.thread_index == context.thread_index && scheduler.current != null;
}

// The handle of the running fiber.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     me := Io.current();
//     assert(me.fiber != null);
// });
// ```
current :: () -> Fiber_Handle {
    fiber := current_fiber();

    return .{ fiber, fiber.generation, fiber.scheduler.run, fiber.scheduler.thread_index };
}

// Gives the memory of the running fiber's stack that no frame uses any more back to the system: the
// pages below the current frames that earlier, deeper calls touched. Call it before a long wait
// (an idle connection) so those pages do not stay resident; it costs a system call, so not in a
// hot path. The stack's contents below the caller are lost, which nothing can rely on anyway.
// Does nothing outside a fiber or on a platform without a way to discard pages.
release_unused_stack :: no_inline () {
    if !in_scheduler() return;

    fiber := current_fiber();
    marker: u8;

    // The calls made from here, and the system call, run just below this frame.
    stack_discard_below(fiber.stack, *marker);
}

#scope_module

// A procedure and its argument, copied to the heap for the new fiber to take.
spawn_block :: (proc: $P) -> Spawn_Block {
    Block :: struct {
        proc: P;
    }

    block := New(Block);
    block.proc = proc;

    thunk :: (raw: *void) {
        block := cast(*Block) raw;
        proc := block.proc;
        free(block);

        proc();
    }

    return .{ thunk, block };
}

spawn_block :: (proc: $P, data: $T) -> Spawn_Block {
    Block :: struct {
        proc: P;
        data: T;
    }

    block := New(Block);
    block.proc = proc;
    block.data = data;

    thunk :: (raw: *void) {
        block := cast(*Block) raw;
        proc := block.proc;
        data := block.data;

        free(block);

        proc(data);
    }

    return .{ thunk, block };
}

Spawn_Block :: struct {
    entry: Spawn_Entry;
    data: *void;
}

current_scheduler :: () -> *Scheduler {
    scheduler := context.io_scheduler;
    assert(scheduler != null && scheduler.thread_index == context.thread_index && scheduler.current != null, "Io: this must run on a fiber, inside io_run");

    return scheduler;
}

current_fiber :: () -> *Fiber, *Scheduler {
    scheduler := current_scheduler();

    return scheduler.current, scheduler;
}

now_nanoseconds :: () -> s64 {
    nanoseconds, _ := to_nanoseconds(current_time_monotonic());

    return nanoseconds;
}

// Starting and ending fibers

start_fiber :: (scheduler: *Scheduler, block: Spawn_Block) -> Fiber_Handle {
    fiber := scheduler.pool;
    if fiber {
        scheduler.pool = fiber.next;
        if fiber.stack.base scheduler.pooled_stacks -= 1;
    } else {
        // Only allocation uses the scheduler's owner. The new fiber below must
        // still inherit the spawning context, including its allocator.
        {
            push_allocator(scheduler.allocator);
            fiber = New(Fiber);
        }

        fiber.scheduler = scheduler;
    }

    if !fiber.stack.base {
        fiber.stack = stack_allocate(STACK_BYTES);
        assert(fiber.stack.base != null, "Io: could not allocate a fiber stack");
    }

    if !fiber.temporary_ready {
        prepare_scratch(*fiber.temporary_storage, scheduler.allocator);
        fiber.temporary_ready = true;
    }

    scheduler.next_id += 1;
    fiber.id = scheduler.next_id;

    // While `io_run` is ending every fiber is canceled, and so is one that such a fiber starts. A
    // spawn inside `with_grace` is part of the cleanup and starts clear, like the block itself.
    fiber.canceled = scheduler.draining && scheduler.current.canceled;
    fiber.wake_reason = .NONE;
    fiber.waiter = null;
    fiber.timer_slot = -1;
    fiber.op = null;
    fiber.job = null;
    fiber.deadline = 0;
    fiber.grace_depth = 0;
    fiber.cancel_held = false;
    fiber.platform_code = 0;
    fiber.entry = block.entry;
    fiber.data = block.data;

    // A copy of the spawner's context, as a new thread gets: with its own temporary storage and
    // stack trace.
    fiber.fiber_context = context;
    fiber.fiber_context.temporary_storage = *fiber.temporary_storage;
    fiber.fiber_context.stack_trace = null;
    fiber.fiber_context.io_scheduler = scheduler;

    fiber_init(*fiber.ctx, fiber.stack.base, fiber.stack.size, fiber_main, fiber);

    fiber.all_previous = null;
    fiber.all_next = scheduler.all;
    if scheduler.all scheduler.all.all_previous = fiber;

    scheduler.all = fiber;
    scheduler.live += 1;

    fiber.state = .READY;
    push_ready(scheduler, fiber);

    return .{ fiber, fiber.generation, scheduler.run, scheduler.thread_index };
}

// The first code of every fiber, on its own stack and without a context.
fiber_main :: (raw: *void) #c_call {
    fiber := cast(*Fiber) raw;

    push_context fiber.fiber_context {
        fiber.entry(fiber.data);
        reset_temporary_storage();
    }

    fiber.state = .DEAD;
    fiber_switch(*fiber.ctx, *fiber.scheduler.ctx);

    // Nothing switches to a fiber that ended.
    while true {}
}

// The scheduler's side of a fiber that ended: take it out of the live list and keep it for reuse.
retire_fiber :: (scheduler: *Scheduler, fiber: *Fiber) {
    if fiber.all_previous fiber.all_previous.all_next = fiber.all_next;
    else scheduler.all = fiber.all_next;
    if fiber.all_next fiber.all_next.all_previous = fiber.all_previous;

    if fiber == scheduler.root scheduler.root_done = true;

    scheduler.live -= 1;
    fiber.generation += 1;

    // A handle to this fiber may still exist, so the record stays; only a stack beyond the pool
    // limit goes back to the OS.
    if scheduler.pooled_stacks >= POOL_LIMIT release_stack(scheduler, fiber);
    else scheduler.pooled_stacks += 1;

    fiber.state = .FREE;
    fiber.next = scheduler.pool;
    scheduler.pool = fiber;
}

release_stack :: (scheduler: *Scheduler, fiber: *Fiber) {
    fiber_free(*fiber.ctx);
    stack_release(fiber.stack);
    fiber.stack = .{};

    if fiber.temporary_ready {
        release_scratch(*fiber.temporary_storage, scheduler.allocator);
        fiber.temporary_ready = false;
    }
}

// Ready queue, parking and waking

push_ready :: (scheduler: *Scheduler, fiber: *Fiber) {
    fiber.next = null;
    if scheduler.ready_tail scheduler.ready_tail.next = fiber;
    else scheduler.ready_head = fiber;
    scheduler.ready_tail = fiber;
}

pop_ready :: (scheduler: *Scheduler) -> *Fiber {
    fiber := scheduler.ready_head;
    if !fiber return null;

    scheduler.ready_head = fiber.next;
    if !scheduler.ready_head scheduler.ready_tail = null;

    fiber.next = null;

    return fiber;
}

// Suspends the running fiber until something calls `wake` (or `cancel`) for it, and says which.
park :: (scheduler: *Scheduler, fiber: *Fiber) -> Io_Error {
    fiber.state = .BLOCKED;
    fiber.wake_reason = .NONE;
    fiber_switch(*fiber.ctx, *scheduler.ctx);

    return fiber.wake_reason;
}

wake :: (fiber: *Fiber, reason := Io_Error.NONE) {
    assert(fiber.state == .BLOCKED, "Io: woke a fiber that is not blocked");

    if fiber.timer_slot >= 0 timer_remove(fiber.scheduler, fiber.timer_slot);

    fiber.wake_reason = reason;
    fiber.state = .READY;
    push_ready(fiber.scheduler, fiber);
}

cancel_fiber :: (fiber: *Fiber) {
    if fiber.canceled return;

    if fiber.grace_depth > 0 {
        fiber.cancel_held = true;
        return;
    }

    fiber.canceled = true;
    if fiber.state != .BLOCKED return;

    // An operation in the engine owns its buffer until it completes, so the fiber stays blocked
    // until the engine reports the canceled operation (see `cancel_op`).
    if fiber.op {
        cancel_op(fiber, .CANCELED);

        return;
    }

    if fiber.job {
        abandon_job(fiber);
        wake(fiber, .CANCELED);

        return;
    }

    if fiber.waiter {
        waiter_unlink(fiber.waiter);
        fiber.waiter = null;
    }

    if fiber.timer_slot >= 0 timer_remove(fiber.scheduler, fiber.timer_slot);

    wake(fiber, .CANCELED);
}

// Timers: a binary heap ordered by deadline, then by creation order. A fiber knows its slot, so
// a canceled sleep leaves the heap at once.
timer_less :: (a: Timer, b: Timer) -> bool {
    if a.deadline != b.deadline return a.deadline < b.deadline;

    return a.sequence < b.sequence;
}

timer_place :: (scheduler: *Scheduler, slot: s64, timer: Timer) {
    scheduler.timers[slot] = timer;
    timer.fiber.timer_slot = slot;
}

timer_up :: (scheduler: *Scheduler, slot: s64) {
    timer := scheduler.timers[slot];

    while slot > 0 {
        parent := (slot - 1) / 2;
        if !timer_less(timer, scheduler.timers[parent]) break;

        timer_place(scheduler, slot, scheduler.timers[parent]);
        slot = parent;
    }

    timer_place(scheduler, slot, timer);
}

timer_down :: (scheduler: *Scheduler, slot: s64) {
    timer := scheduler.timers[slot];
    count := scheduler.timers.count;

    while true {
        child := slot * 2 + 1;
        if child >= count break;
        if child + 1 < count && timer_less(scheduler.timers[child + 1], scheduler.timers[child]) child += 1;
        if !timer_less(scheduler.timers[child], timer) break;

        timer_place(scheduler, slot, scheduler.timers[child]);
        slot = child;
    }

    timer_place(scheduler, slot, timer);
}

timer_add :: (scheduler: *Scheduler, fiber: *Fiber, deadline: s64) {
    scheduler.timer_sequence += 1;

    array_add(*scheduler.timers, .{ deadline, scheduler.timer_sequence, fiber });
    timer_up(scheduler, scheduler.timers.count - 1);
}

timer_remove :: (scheduler: *Scheduler, slot: s64) {
    removed := scheduler.timers[slot];
    removed.fiber.timer_slot = -1;

    last := scheduler.timers[scheduler.timers.count - 1];

    scheduler.timers.count -= 1;
    if slot == scheduler.timers.count return;

    timer_place(scheduler, slot, last);
    timer_up(scheduler, slot);
    timer_down(scheduler, last.fiber.timer_slot);
}

// Wakes every fiber whose sleep is over.
fire_timers :: (scheduler: *Scheduler) {
    if scheduler.timers.count == 0 return;

    now := now_nanoseconds();
    while scheduler.timers.count > 0 && scheduler.timers[0].deadline <= now {
        fiber := scheduler.timers[0].fiber;

        timer_remove(scheduler, 0);

        // A limit that passes while the fiber waits for the engine or a lookup ends that call only.
        if fiber.op {
            cancel_op(fiber, .TIMED_OUT);
        } else if fiber.job {
            abandon_job(fiber);
            wake(fiber, .TIMED_OUT);
        } else {
            // A fiber queued on a list (a pipe read with a limit) leaves it now: until it runs, a
            // producer must not find it there and wake it a second time.
            if fiber.waiter {
                waiter_unlink(fiber.waiter);
                fiber.waiter = null;
                wake(fiber, .TIMED_OUT);
            } else {
                wake(fiber);
            }
        }
    }
}

// The scheduler loop

run_scheduler :: (block: Spawn_Block) {
    previous := context.io_scheduler;

    assert(previous == null || previous.thread_index != context.thread_index, "Io: io_run cannot be nested on one thread");

    scheduler := New(Scheduler);
    scheduler.thread_index = context.thread_index;
    scheduler.run = cast(u64) Atomics.atomic_add(*runs, 1) + 1;
    scheduler.allocator = context.allocator;
    scheduler.timers.allocator = scheduler.allocator;
    scheduler.locals.allocator = scheduler.allocator;

    guard_overflow(scheduler);
    engine_start(scheduler);

    handle := start_fiber(scheduler, block);

    scheduler.root = handle.fiber;

    schedule(scheduler);

    drop_locals(scheduler);
    engine_stop(scheduler);
    unguard_overflow(scheduler);

    pooled := scheduler.pool;
    while pooled {
        next := pooled.next;
        release_stack(scheduler, pooled);
        release_owned(pooled, scheduler.allocator);
        pooled = next;
    }

    array_reset(*scheduler.timers);
    array_reset(*scheduler.locals);
    free(scheduler);
}

schedule :: (scheduler: *Scheduler) {
    while true {
        if scheduler.root_done && !scheduler.draining {
            scheduler.draining = true;
            cancel_all(scheduler);
        }

        if scheduler.live == 0 break;

        // Timers are read from the clock when there is nothing else to do, and now and then
        // while fibers keep each other busy.
        if scheduler.ready_head == null || scheduler.switches % 64 == 0 fire_timers(scheduler);

        // Fibers that keep each other busy still see their IO complete now and then.
        if scheduler.ready_head != null && scheduler.pending > 0 && scheduler.switches % 64 == 0 engine_wait(scheduler, 0);

        fiber := pop_ready(scheduler);
        if !fiber {
            wait_step(scheduler);
            continue;
        }

        scheduler.switches += 1;
        scheduler.current = fiber;
        fiber.state = .RUNNING;
        fiber_switch(*scheduler.ctx, *fiber.ctx);
        scheduler.current = null;

        if fiber.state == .DEAD retire_fiber(scheduler, fiber);
    }
}

cancel_all :: (scheduler: *Scheduler) {
    fiber := scheduler.all;
    while fiber {
        cancel_fiber(fiber);
        fiber = fiber.all_next;
    }
}

// The wait step: what the scheduler does when no fiber is ready. It hands the operations the
// fibers queued to the engine, waits for completions for at most the time to the next timer
// (forever when there is none), and lets the engine `wake` the fibers they belong to.
wait_step :: (scheduler: *Scheduler) {
    if scheduler.ready_head return;

    timeout := -1;
    if scheduler.timers.count > 0 timeout = max(scheduler.timers[0].deadline - now_nanoseconds(), 0);

    if timeout < 0 && scheduler.pending == 0 {
        print("Io: deadlock: every fiber is blocked and nothing can wake them\n", to_standard_error = true);
        exit(1);
    }

    engine_wait(scheduler, timeout);
    fire_timers(scheduler);
}
