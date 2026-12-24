// Deadlines, which backend is running, and one scheduler per thread.

// The one way to bound a wait. Limits every IO call (and `sleep`) in `body` to `milliseconds`
// from now: one that is still waiting then returns `.TIMED_OUT`, and so does a call made after the
// limit, even when data is ready. `0` is a limit that has already passed. Deadlines nest; the
// earlier one wins, and the previous deadline is back when `body` ends. A negative `milliseconds`
// adds no limit (`NO_DEADLINE`), so a timeout setting that may be off needs no second code path.
// Waiting on a channel, wait group, mutex or condition is limited too.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         client, server := Io.make_pipe();
//         buffer: [8] u8;
//         error: Io.Io_Error;
//
//         Io.with_deadline(20, #code {
//             _, error = Io.read(client, buffer); // nothing is ever sent
//         });
//
//         assert(error == .TIMED_OUT);
//     });
// }
// ```
with_deadline :: (milliseconds: s64, body: Code) #expand {
    previous_deadline := push_deadline(milliseconds);
    defer pop_deadline(previous_deadline);

    #insert body;
}

// Runs `body` clear of the running fiber's deadline and cancel, for cleanup that has to happen
// after one of them fired: telling a server to stop a query, a goodbye message. `body` has its own
// limit of `milliseconds` (negative: none), and `with_deadline` inside it nests as usual. When
// `body` ends, the outer deadline is back, and the fiber is canceled if it was before or a cancel
// came during `body`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// main :: () {
//     Io.io_run(() {
//         client, server := Io.make_pipe();
//         buffer: [8] u8;
//         error: Io.Io_Error;
//         sent: s64;
//
//         Io.with_deadline(0, #code {
//             _, error = Io.read(client, buffer); // .TIMED_OUT: the deadline has passed
//             Io.with_grace(1000, #code {
//                 sent, _ = Io.write(client, "stop");
//             });
//         });
//
//         assert(error == .TIMED_OUT);
//         assert(sent == 4);
//     });
// }
// ```
with_grace :: (milliseconds: s64, body: Code) #expand {
    previous_grace := push_grace(milliseconds);
    defer pop_grace(previous_grace);

    #insert body;
}

// A `with_deadline` argument that adds no limit.
NO_DEADLINE :: -1;

// The system facility a scheduler waits on: `IO_URING` or `EPOLL` on Linux, `KQUEUE` on macOS, `IOCP` or `IORING` on Windows. The
// scheduler picks the best one the machine offers; the `JAI_IO_BACKEND` environment variable names one (`io_uring`, `epoll`,
// `kqueue`, `iocp`, `ioring`), and a named backend the machine cannot give stops the program with the reason. `NONE` is a system with no IO, where every operation fails with `.UNSUPPORTED`. Behaviour seen
// through the API is the same on all of them; they differ in speed and in the kernel versions they need.
Backend :: enum u8 {
    // No IO on this system: every operation fails with `.UNSUPPORTED`.
    NONE;
    IO_URING;
    EPOLL;
    KQUEUE;
    // Windows: completion ports for sockets and files.
    IOCP;
    // Windows 11 22H2 and newer: completion ports for sockets, an IoRing for files.
    IORING;
}

// The name of a backend as `JAI_IO_BACKEND` spells it, such as `"epoll"`, or `"none"` for `.NONE`. The string is a constant.
//
// ```jai
// assert(name_of_backend(.EPOLL) == "epoll");
// assert(name_of_backend(.NONE) == "none");
// ```
name_of_backend :: (backend: Backend) -> string {
    if backend == {
        case .IO_URING; return "io_uring";
        case .EPOLL; return "epoll";
        case .KQUEUE; return "kqueue";
        case .IOCP; return "iocp";
        case .IORING; return "ioring";
        case; // Other members deliberately do nothing.
    }

    return "none";
}

// What the engine found it could use, from [capabilities]. Backends fill in what applies; every
// field is zero on the others.
Capabilities :: struct {
    // io_uring: the setup flags the kernel accepted.
    single_issuer: bool;
    defer_taskrun: bool;
    coop_taskrun: bool;
    // io_uring: waits with a timeout in one call (Linux 5.11).
    ext_arg: bool;
    // io_uring: how many operations the kernel's probe lists.
    kernel_ops: s64;
}

// The backend the running scheduler uses: `.IO_URING`, `.EPOLL`, `.KQUEUE`, `.IOCP`, `.IORING`, or
// `.NONE` where IO is not implemented. Set `JAI_IO_BACKEND` to `io_uring`, `epoll`, `kqueue`,
// `iocp` or `ioring` before `io_run` to ask for one; one the system cannot offer stops the program
// with the reason. With nothing asked for, the best backend is chosen, and `backend_reason` says why
// it is not the first choice when it is not.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     assert(Io.backend() != .NONE);
//     assert(Io.backend_name().count > 0);
// });
// ```
backend :: () -> Backend {
    scheduler := current_scheduler();

    return scheduler.engine.backend;
}

// [backend] as text: "io_uring", "epoll", "kqueue", "iocp", "ioring" or "none", the names
// `JAI_IO_BACKEND` takes. See [backend] for an example.
backend_name :: () -> string {
    return name_of_backend(backend());
}

// Why the running scheduler does not use the first choice on this system (for example "io_uring is
// disabled here" when it fell back to epoll). Empty when it does, and always empty when a backend
// was named in `JAI_IO_BACKEND`: a named backend that cannot be had stops the program instead.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     if Io.backend_reason().count print("using %: %\n", Io.backend_name(), Io.backend_reason());
// });
// ```
backend_reason :: () -> string {
    scheduler := current_scheduler();

    return scheduler.engine.fallback_reason;
}

// What the running scheduler's engine found it could use. See [Capabilities].
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     caps := Io.capabilities();
//     if Io.backend() != .IO_URING assert(caps.kernel_ops == 0);
// });
// ```
capabilities :: () -> Capabilities {
    scheduler := current_scheduler();

    return scheduler.engine.caps;
}

// The number of processors, for sizing `io_run_threads`.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// assert(Io.processor_count() >= 1);
// ```
processor_count :: () -> s64 {
    return sys_processors();
}

// Starts `count` schedulers, each on a thread of its own, runs `proc` as the first fiber of every
// one, and returns when all have finished. Fibers never move between them. With `reuse_port`
// listeners (`tcp_listen(..., reuse_port = true)`) each thread accepts its own connections.
//
// `count` 0 means one per processor. Call it from outside any `io_run`.
//
// ```jai
// Io :: #import "Extensions/Io";
// Atomics :: #import "Atomics";
//
// started: s32;
//
// main :: () {
//     Io.io_run_threads(2, () {
//         Atomics.atomic_add(*started, 1);
//     });
//
//     assert(started == 2);
// }
// ```
io_run_threads :: (count: s64, proc: $P) {
    Block :: struct {
        proc: P;
    }

    block: Block;
    block.proc = proc;

    entry :: (thread: *Thread.Thread) -> s64 {
        block := cast(*Block) thread.data;
        io_run(block.proc);

        return 0;
    }

    run_threads(count, entry, *block);
}

// [io_run_threads] for a procedure that takes one argument: `data` is copied for the first fiber
// of every scheduler.
//
// ```jai
// Io :: #import "Extensions/Io";
// Atomics :: #import "Atomics";
//
// main :: () {
//     total: s32;
//     Io.io_run_threads(2, (total: *s32) {
//         Atomics.atomic_add(total, 1);
//     }, *total);
//     assert(total == 2);
// }
// ```
io_run_threads :: (count: s64, proc: $P, data: $T) {
    Block :: struct {
        proc: P;
        data: T;
    }

    block: Block;
    block.proc = proc;
    block.data = data;

    entry :: (thread: *Thread.Thread) -> s64 {
        block := cast(*Block) thread.data;
        io_run(block.proc, block.data);

        return 0;
    }

    run_threads(count, entry, *block);
}

#scope_module

// Millisecond budgets can exceed the nanosecond clock's range (for example a
// valid gRPC hours timeout). Saturation preserves a future deadline rather than
// wrapping it into the past; callers handle their negative/no-budget sentinel.
deadline_after_ms :: (milliseconds: s64) -> s64 {
    now := now_nanoseconds();
    MAX_TIME :: 0x7fffffffffffffff;
    if milliseconds > (MAX_TIME - now) / 1_000_000 return MAX_TIME;
    return now + milliseconds * 1_000_000;
}

// Starts a deadline for the running fiber and returns what `pop_deadline` is given when the
// guarded work is over.
push_deadline :: (milliseconds: s64) -> s64 {
    fiber := current_fiber();
    previous := fiber.deadline;

    if milliseconds < 0 return previous;

    limit := deadline_after_ms(milliseconds);

    if previous == 0 || limit < previous fiber.deadline = limit;

    return previous;
}

pop_deadline :: (previous: s64) {
    fiber := current_fiber();

    fiber.deadline = previous;
}

Grace :: struct {
    deadline: s64;
    canceled: bool;
}

push_grace :: (milliseconds: s64) -> Grace {
    fiber := current_fiber();
    previous := Grace.{ fiber.deadline, fiber.canceled };

    fiber.grace_depth += 1;
    fiber.canceled = false;
    fiber.deadline = ifx milliseconds < 0 then 0 else deadline_after_ms(milliseconds);

    return previous;
}

pop_grace :: (previous: Grace) {
    fiber := current_fiber();

    fiber.grace_depth -= 1;
    fiber.deadline = previous.deadline;
    fiber.canceled = previous.canceled;

    if fiber.grace_depth == 0 && fiber.cancel_held {
        fiber.cancel_held = false;
        fiber.canceled = true;
    }
}

run_threads :: (count: s64, entry: Thread.Thread_Proc, data: *void) {
    count = ifx count <= 0 then processor_count() else count;

    threads, allocation := NewArray(count, Thread.Thread, initialize = false);
    if !threads.data fail_thread_lifecycle("Io: could not allocate thread records");

    defer free(allocation);
    for *threads Initialize(it);

    started := 0;

    for 0..count - 1 {
        thread := *threads[it];

        prepared := Thread.thread_init(thread, entry);

        assert(prepared, "Io: could not prepare a thread");
        if !prepared fail_thread_lifecycle("Io: could not prepare a thread");

        thread.data = data;

        Thread.thread_start(thread);
        started += 1;
    }

    for 0..started - 1 finish_thread(*threads[it]);
}

// Per-scheduler storage for libraries

#scope_export

// What `set_scheduler_local` is given to release a value when its scheduler ends. It runs on the
// scheduler's thread after every fiber has ended, so it must not block: close sockets with
// `close(stream, now = true)`.
Local_Drop :: #type (value: *void);

#scope_module

// One stored value of [set_scheduler_local]; the scheduler keeps a list of them.
Local_Entry :: struct {
    key: *void;
    value: *void;
    drop: Local_Drop;
}

#scope_export

// The value a library stored for `key` on the running scheduler, or null. Keys are addresses of
// something the library owns (a global works). This is the per-thread variable the language does
// not have: the Http client keeps its connection pool here.
//
// ```jai
// Io :: #import "Extensions/Io";
//
// Io.io_run(() {
//     counter: int;
//     Io.set_scheduler_local(*counter, *counter, null);
//     assert(Io.scheduler_local(*counter) == *counter);
// });
// ```
scheduler_local :: (key: *void) -> *void {
    scheduler := current_scheduler();

    for scheduler.locals if it.key == key return it.value;

    return null;
}

// Stores `value` for `key` on the running scheduler; `drop` (if not null) gets it when the
// scheduler ends. Replaces an earlier value for the key without dropping it. Read it back with
// [scheduler_local], which has an example.
set_scheduler_local :: (key: *void, value: *void, drop: Local_Drop) {
    scheduler := current_scheduler();

    for *scheduler.locals {
        if it.key == key {
            it.value = value;
            it.drop = drop;

            return;
        }
    }

    array_add(*scheduler.locals, Local_Entry.{ key, value, drop });
}

#scope_module

drop_locals :: (scheduler: *Scheduler) {
    previous := context.io_scheduler;

    context.io_scheduler = scheduler;

    defer context.io_scheduler = previous;

    while scheduler.locals.count > 0 {
        entry := scheduler.locals[scheduler.locals.count - 1];
        scheduler.locals.count -= 1;

        if entry.drop entry.drop(entry.value);
    }
}
