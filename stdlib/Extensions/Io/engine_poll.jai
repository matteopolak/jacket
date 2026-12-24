// The readiness backends: epoll (Linux) and kqueue (macOS). They share everything but the calls
// that register interest and wait.
//
// A readiness API does not do the IO, so these backends try each operation at once, without
// blocking. If the system says "not now" (EAGAIN), the operation waits in a queue on its
// descriptor, one queue for readers and one for writers, and the descriptor is armed in the kernel
// for one notification (kqueue EV_ONESHOT) or watched for good (epoll EPOLLET, see below). When it
// fires, the queue is served in order until an operation would block again, and a oneshot
// descriptor is armed again if anyone is left. Two fibers waiting on one descriptor therefore never
// lose each other's wake-up.
//
// epoll registers a descriptor once, edge-triggered, when its first operation has to wait, so a
// request/response connection costs no `epoll_ctl` per request. The price is that the kernel no
// longer says "still readable": the backend remembers per descriptor and direction that a try
// found nothing (`read_blocked`, `write_blocked`) and tries again only after an event. A receive
// that returns less than it asked for has also emptied the socket, so it counts as a try that
// found nothing; that spares the failing `recv` an idle connection would otherwise make.
//
// Regular files never report "not ready", so they cannot wait in the poller. A short read or write
// on a file runs at once (blocking the thread for the page cache's few microseconds); a longer one
// goes to the file thread pool (files_pool.jai) and only its fiber waits. Closing a descriptor fails
// every operation still waiting on it with the cancel error (`.CLOSED` for its fiber).

#scope_module

// Descriptor numbers above this are not tracked.
MAX_POLLED_FDS :: 1 << 22;

poll_submit :: (scheduler: *Scheduler, engine: *Engine, op: *Op) -> bool {
    fd := op.handle.fd;

    if op.kind == .CLOSE {
        // A pool worker may be using the file.
        if op.handle.kind == .FILE pool_drain(scheduler, engine);

        poll_close(scheduler, engine, fd);
        op.result = sys_close_handle(op.handle);
        op.state = .DONE;

        return true;
    }

    if (op.kind == .READ || op.kind == .WRITE) && op.handle.kind == .FILE && engine.file_threads > 0 && op.length > engine.file_inline {
        if pool_submit(scheduler, engine, op) return false;
    }

    if fd < 0 || fd >= MAX_POLLED_FDS {
        if poll_attempt(op) {
            op.state = .DONE;

            return true;
        }

        op.result = -E_MFILE;
        op.state = .DONE;

        return true;
    }

    if fd >= engine.fds.count {
        old := engine.fds.count;
        array_resize(*engine.fds, max(fd + 1, old * 2));
    }

    state := *engine.fds[fd];

    if op.handle.generation && op.handle.generation != state.generation {
        // The descriptor this remembers was closed elsewhere, which also ended what the kernel knew of it.
        poll_fail(scheduler, engine, fd, -E_CANCELED, true, true);
        state.* = .{ generation = op.handle.generation };
    }

    if engine.backend == .EPOLL && state.registered && op.handle.kind != .FILE && op.kind != .CONNECT {
        // Nothing has changed since the last try found nothing: wait without another system call.
        if ifx poll_wants_write(op) then state.write_blocked else state.read_blocked {
            op.wants_write = poll_wants_write(op);
            wait_append(state, op);

            return poll_wait(scheduler, engine, fd, op);
        }
    }

    if poll_attempt_noted(engine, state, op) {
        op.state = .DONE;

        return true;
    }

    wait_append(state, op);

    return poll_wait(scheduler, engine, fd, op);
}

// Puts the kernel in charge of waking `op`, which is queued on `fd`. True if that failed and the
// operation finished with the error; false if it waits.
poll_wait :: (scheduler: *Scheduler, engine: *Engine, fd: s64, op: *Op) -> bool {

    failure := poll_arm(scheduler, engine, fd);
    if failure != 0 {
        // The kernel will not watch the descriptor. The running fiber owns this operation, so it
        // reports through its result like a call that fails at once; it is not woken. The others
        // waiting on the descriptor fail with the same error.
        wait_unlink(*engine.fds[fd], op);
        poll_fail(scheduler, engine, fd, failure, true, true);

        op.result = failure;
        op.state = .DONE;

        return true;
    }

    if engine.backend == .KQUEUE && op.named_pipe array_add_if_unique(*engine.named_pipes, fd);

    return false;
}

// The epoll event bits the backend keeps in `Fd_State.mask`. Defined on every OS: the code that
// reads the mask is shared with kqueue, which leaves it 0.
EPOLLIN :: 0x1;
EPOLLOUT :: 0x4;

// Whether `op` waits for the descriptor to become writable.
poll_wants_write :: (op: *Op) -> bool {
    return op.kind == .SEND || op.kind == .SEND_TO || op.kind == .WRITE || op.kind == .CONNECT;
}

// `poll_attempt` plus what epoll remembers about the result (see the header).
poll_attempt_noted :: (engine: *Engine, state: *Fd_State, op: *Op, ready := false) -> bool {
    finished := poll_attempt(op, ready);

    if engine.backend != .EPOLL return finished;

    if !finished {
        if op.wants_write state.write_blocked = true;
        else state.read_blocked = true;

        return false;
    }

    if op.kind == .RECV {
        if op.result == 0 {
            state.hup = true;
        } else if op.result > 0 {
            if op.result < op.length && !state.hup && state.registered && (state.mask & EPOLLIN) != 0 state.read_blocked = true;
        }
    } else if op.kind == .SEND {
        if op.result >= 0 && op.result < op.length && state.registered && (state.mask & EPOLLOUT) != 0 state.write_blocked = true;
    }

    return true;
}

// One non-blocking try. True: finished, `op.result` is set. False: it must wait for readiness
// (`op.wants_write` says which).
poll_attempt :: (op: *Op, ready := false) -> bool {
    fd := op.handle.fd;
    result: s64;

    if op.kind == {
        case .ACCEPT;
            op.wants_write = false;

            while true {
                result = sys_accept(fd, *op.address, *op.address_length);
                if result != -E_CONNABORTED break;
            }

        case .CONNECT;
            op.wants_write = true;

            if op.phase == 0 {
                result = sys_connect(fd, *op.address, op.address_length);
                if result == -E_INPROGRESS {
                    op.phase = 1;

                    return false;
                }
            } else {
                result = -sys_socket_error(fd);
            }

        case .RECV;
            op.wants_write = false;
            result = sys_recv(fd, op.buffer, op.length);

        case .WAIT_READABLE;
            op.wants_write = false;

            // The descriptor was reported readable: nothing to look at.
            result = ifx ready then 0 else sys_peek(fd);

        case .SEND;
            op.wants_write = true;
            result = sys_send(fd, op.buffer, op.length);

        case .SEND_TO;
            op.wants_write = true;
            result = sys_send_datagram(fd, cast(*Datagram) op.buffer);

        case .RECV_FROM;
            op.wants_write = false;
            result = sys_receive_datagram(fd, cast(*Datagram) op.buffer);

        case .READ;
            op.wants_write = false;
            result = sys_read(fd, op.buffer, op.length, ifx op.handle.kind == .FILE then op.offset else -1);

        case .WRITE;
            op.wants_write = true;
            result = sys_write(fd, op.buffer, op.length, ifx op.handle.kind == .FILE then op.offset else -1);

        case .CLOSE;
            result = ifx op.handle.kind == .FILE && pool_close(fd) then 0 else sys_close(fd);
    }

    if result == -E_AGAIN {
        if op.kind == .READ op.had_writer = true;

        return false;
    }

    op.result = result;

    return true;
}

// Serves the operations waiting on `fd` now that it may be ready, then arms it again if any remain.
poll_ready :: (scheduler: *Scheduler, engine: *Engine, fd: s64, readable: bool, writable: bool) {
    if fd >= engine.fds.count return;

    state := *engine.fds[fd];

    if readable state.read_blocked = false;
    if writable state.write_blocked = false;

    // The first reader in line was reported ready; the ones behind it have to look, since an
    // operation ahead of them may have taken what there was. (epoll checks a descriptor again when
    // it reports it, so an edge about data that was taken in the meantime does not come.)
    reported := true;

    while readable && state.read_head {
        op := state.read_head;
        if !poll_attempt_noted(engine, state, op, reported) break;

        reported = false;

        wait_unlink(state, op);
        finish_op(scheduler, op, op.result);
    }

    while writable && state.write_head {
        op := state.write_head;
        if !poll_attempt_noted(engine, state, op) break;

        wait_unlink(state, op);
        finish_op(scheduler, op, op.result);
    }

    failure := poll_arm(scheduler, engine, fd);
    if failure != 0 poll_fail(scheduler, engine, fd, failure, true, true);
}

poll_cancel :: (scheduler: *Scheduler, engine: *Engine, op: *Op) {
    // A pool worker has it and will report it.
    if op.uncancelable return;

    wait_unlink(*engine.fds[op.handle.fd], op);
    finish_op(scheduler, op, -E_CANCELED);
}

// Ends every operation waiting on `fd` with `result`.
poll_fail :: (scheduler: *Scheduler, engine: *Engine, fd: s64, result: s64, readers: bool, writers: bool) {
    if fd >= engine.fds.count return;

    state := *engine.fds[fd];

    while readers && state.read_head {
        op := state.read_head;
        wait_unlink(state, op);
        finish_op(scheduler, op, result);
    }

    while writers && state.write_head {
        op := state.write_head;
        wait_unlink(state, op);
        finish_op(scheduler, op, result);
    }
}

// `fd` is about to be closed: fail what waits on it and forget what the kernel was told.
poll_close :: (scheduler: *Scheduler, engine: *Engine, fd: s64) {
    if fd < 0 || fd >= engine.fds.count return;

    poll_fail(scheduler, engine, fd, -E_CANCELED, true, true);

    state := *engine.fds[fd];

    if engine.backend == .KQUEUE kqueue_flush(engine);
    if engine.backend == .EPOLL && state.registered epoll_remove(engine, fd);

    state.* = .{};
}

wait_append :: (state: *Fd_State, op: *Op) {
    op.next = null;

    if op.wants_write {
        op.previous = state.write_tail;
        if state.write_tail state.write_tail.next = op;
        else state.write_head = op;

        state.write_tail = op;
    } else {
        op.previous = state.read_tail;
        if state.read_tail state.read_tail.next = op;
        else state.read_head = op;

        state.read_tail = op;
    }
}

wait_unlink :: (state: *Fd_State, op: *Op) {
    if op.previous op.previous.next = op.next;
    else if op.wants_write state.write_head = op.next;
    else state.read_head = op.next;

    if op.next op.next.previous = op.previous;
    else if op.wants_write state.write_tail = op.previous;
    else state.read_tail = op.previous;

    op.next = null;
    op.previous = null;
}

// Makes sure the kernel will report `fd` when someone is waiting on it. 0, or the negative error
// number if the kernel refused (the waiters are left for the caller to fail).
poll_arm :: (scheduler: *Scheduler, engine: *Engine, fd: s64) -> s64 {
    state := *engine.fds[fd];

    if engine.backend == .KQUEUE {
        if state.read_head && !state.read_armed {
            kqueue_change(engine, fd, KQ_READ);
            state.read_armed = true;
        }

        if state.write_head && !state.write_armed {
            kqueue_change(engine, fd, KQ_WRITE);
            state.write_armed = true;
        }
    } else {
        return epoll_arm(scheduler, engine, fd);
    }

    return 0;
}

// kqueue

Kevent :: struct {
    ident: u64;
    filter: s16;
    flags: u16;
    fflags: u32;
    data: s64;
    udata: *void;
}

Timespec :: struct {
    seconds: s64;
    nanoseconds: s64;
}

KQ_READ :: -1;
KQ_WRITE :: -2;

#if OS == .MACOS || OS == .IOS {
    EV_ADD :: 0x1;
    EV_ONESHOT :: 0x10;
    EV_ERROR :: 0x4000;

    Posix_Poll :: #import "internal/bindings/posix/poll";

    c_kqueue :: Posix_Poll.kqueue;

    // `Kevent` and `Timespec` have the layout of the header's `kevent` and `timespec`.
    c_kevent :: inline (kq: s32, changes: *Kevent, change_count: s32, events: *Kevent, event_count: s32, timeout: *Timespec) -> s32 {
        return Posix_Poll.kevent_(kq, cast(*Posix_Poll.kevent) changes, change_count, cast(*Posix_Poll.kevent) events, event_count,
                                  cast(*Posix_Types.timespec) timeout);
    }

    kqueue_start :: (engine: *Engine) {
        engine.backend = .KQUEUE;
        engine.poll_fd = c_kqueue();
        assert(engine.poll_fd >= 0, "Io: could not create a kqueue");
        c_fcntl(engine.poll_fd, F_SETFD, cast(s32) FD_CLOEXEC);
    }

    kqueue_change :: (engine: *Engine, fd: s64, filter: s16) {
        change: Kevent;
        change.ident = cast(u64) fd;
        change.filter = filter;
        change.flags = EV_ADD | EV_ONESHOT;

        array_add(*engine.changes, change);
    }

    // Hands the changes queued so far to the kernel.
    kqueue_flush :: (engine: *Engine) {
        if engine.changes.count == 0 return;

        c_kevent(engine.poll_fd, engine.changes.data, cast(s32) engine.changes.count, null, 0, null);
        engine.changes.count = 0;
    }

    kqueue_wait_events :: (scheduler: *Scheduler, engine: *Engine, timeout: s64) {
        events: [64] Kevent;
        limit: Timespec;
        limit_pointer: *Timespec;

        NAMED_PIPE_LOOK_NS :: 5_000_000;
        wait := timeout;

        if engine.named_pipes.count && (wait < 0 || wait > NAMED_PIPE_LOOK_NS) wait = NAMED_PIPE_LOOK_NS;

        if wait >= 0 {
            limit.seconds = wait / 1_000_000_000;
            limit.nanoseconds = wait % 1_000_000_000;
            limit_pointer = *limit;
        }

        // The queued changes and the wait go in one call. A change that fails comes back as an
        // event with EV_ERROR.
        count := c_kevent(engine.poll_fd, engine.changes.data, cast(s32) engine.changes.count, events.data, 64, limit_pointer);

        engine.changes.count = 0;

        if count < 0 {
            error := errno_now();
            assert(error == E_INTR, "Io: kevent failed (errno %, timeout % ns)", error, timeout);

            return;
        }

        for 0..count - 1 {
            event := *events[it];
            fd := cast(s64) event.ident;

            if event.filter == EVFILT_USER {
                pool_collect(scheduler, engine);

                continue;
            }

            if fd >= engine.fds.count continue;

            if event.flags & EV_ERROR {
                if event.data != 0 poll_fail(scheduler, engine, fd, -event.data, event.filter == KQ_READ, event.filter == KQ_WRITE);

                continue;
            }

            if event.filter == KQ_READ {
                engine.fds[fd].read_armed = false;
                poll_ready(scheduler, engine, fd, true, false);
            } else if event.filter == KQ_WRITE {
                engine.fds[fd].write_armed = false;
                poll_ready(scheduler, engine, fd, false, true);
            }
        }

        for < engine.named_pipes {
            state := *engine.fds[it];

            if !state.read_head || !state.read_head.named_pipe {
                remove it;
            } else {
                poll_ready(scheduler, engine, it, true, false);
            }
        }
    }
} else {
    kqueue_start :: (engine: *Engine) {}
    kqueue_change :: (engine: *Engine, fd: s64, filter: s16) {}
    kqueue_flush :: (engine: *Engine) {}
    kqueue_wait_events :: (scheduler: *Scheduler, engine: *Engine, timeout: s64) {}
}

// epoll

// The kernel's `struct epoll_event` is 12 bytes on x86-64 (packed) and on i386 (where a 64-bit
// integer is 4-aligned) and naturally aligned elsewhere (16 bytes); the 64-bit user data is used as
// the descriptor.
#if CPU == .X64 || ARCHITECTURE == .X86 {
    Epoll_Event :: struct {
        events: u32;
        fd: u32;
        extra: u32;
    }
} else {
    Epoll_Event :: struct {
        events: u32;
        padding: u32;
        fd: u32;
        extra: u32;
    }
}

#if OS == .LINUX {
    EPOLLERR :: 0x8;
    EPOLLHUP :: 0x10;
    EPOLLRDHUP :: 0x2000;
    EPOLLET :: 0x8000_0000;
    EPOLL_CTL_ADD :: 1;
    EPOLL_CTL_DEL :: 2;
    EPOLL_CTL_MOD :: 3;
    EPOLL_CLOEXEC :: 0x80000;

    Posix_Poll :: #import "internal/bindings/posix/poll";

    c_epoll_create1 :: Posix_Poll.epoll_create1;

    // `Epoll_Event` has the layout of the header's `epoll_event`, with the data split into the descriptor and a word.
    c_epoll_ctl :: inline (epfd: s32, operation: s32, fd: s32, event: *Epoll_Event) -> s32 {
        return Posix_Poll.epoll_ctl(epfd, operation, fd, cast(*Posix_Poll.epoll_event) event);
    }

    c_epoll_wait :: inline (epfd: s32, events: *Epoll_Event, max_events: s32, milliseconds: s32) -> s32 {
        return Posix_Poll.epoll_wait(epfd, cast(*Posix_Poll.epoll_event) events, max_events, milliseconds);
    }

    // `epoll_pwait2` (Linux 5.11) takes the timeout in nanoseconds; `epoll_wait` rounds it up to a
    // whole millisecond, which delays a timer 100 us away by up to 1 ms. The raw system call: libc
    // before 2.35 has no wrapper. The number is the same on x86-64, arm64, i386 and arm.
    SYS_epoll_pwait2 :: 441;

    Poll_Timespec :: struct {
        seconds: s64;
        nanoseconds: s64;
    }

    // C's `long`, which `syscall` takes for the number and every argument.
    #if size_of(*void) == 8 {
        Long :: s64;
    } else {
        Long :: s32;
    }

    raw_syscall :: (number: Long, a1: Long, a2: Long, a3: Long, a4: Long, a5: Long, a6: Long) -> Long {
        return Posix_Files.syscall(number, a1, a2, a3, a4, a5, a6);
    }

    // Set when the kernel answers ENOSYS (or a sandbox refuses the call): `epoll_wait` from then on.
    epoll_pwait2_missing: bool;

    // Whether epoll can be had at all; it always can on a Linux this module supports.
    epoll_start :: (engine: *Engine) {
        engine.backend = .EPOLL;
        engine.poll_fd = c_epoll_create1(EPOLL_CLOEXEC);
        assert(engine.poll_fd >= 0, "Io: could not create an epoll descriptor");
    }

    epoll_remove :: (engine: *Engine, fd: s64) {
        event: Epoll_Event;
        c_epoll_ctl(engine.poll_fd, EPOLL_CTL_DEL, cast(s32) fd, *event);
    }

    // Registers `fd` for what its waiters need, once and edge-triggered: the registration stays
    // and only grows (a MOD to add a direction, which also reports the descriptor if it is ready
    // already, so nothing is missed between the failed try and here).
    epoll_arm :: (scheduler: *Scheduler, engine: *Engine, fd: s64) -> s64 {
        state := *engine.fds[fd];

        wanted := state.mask;

        if state.read_head wanted |= EPOLLIN | EPOLLRDHUP;
        if state.write_head wanted |= EPOLLOUT;

        // A socket that is connecting will be read from next: one registration, not two.
        if !state.registered && state.write_head && state.write_head.kind == .CONNECT wanted |= EPOLLIN | EPOLLRDHUP;

        if state.registered && wanted == state.mask return 0;

        event: Epoll_Event;
        event.events = wanted | EPOLLET;
        event.fd = cast(u32) fd;

        operation := ifx state.registered then EPOLL_CTL_MOD else EPOLL_CTL_ADD;
        result := c_epoll_ctl(engine.poll_fd, cast(s32) operation, cast(s32) fd, *event);

        // Our bookkeeping and the kernel's disagree (the descriptor number was reused): do the other.
        if result < 0 && operation == EPOLL_CTL_MOD && errno_now() == E_NOENT {
            result = c_epoll_ctl(engine.poll_fd, EPOLL_CTL_ADD, cast(s32) fd, *event);
        } else if result < 0 && operation == EPOLL_CTL_ADD && errno_now() == E_EXIST {
            result = c_epoll_ctl(engine.poll_fd, EPOLL_CTL_MOD, cast(s32) fd, *event);
        }

        if result < 0 return -cast(s64) errno_now();

        state.registered = true;
        state.mask = wanted;

        return 0;
    }

    epoll_wait_events :: (scheduler: *Scheduler, engine: *Engine, timeout: s64) {
        events: [64] Epoll_Event;

        milliseconds: s32 = -1;

        if timeout >= 0 milliseconds = cast(s32) min((timeout + NANOSECONDS_PER_MILLISECOND - 1) / NANOSECONDS_PER_MILLISECOND, 0x7fff_ffff);

        count: s32;

        // A wait that is not a whole number of milliseconds is worth the finer call.
        if timeout > 0 && timeout % 1_000_000 != 0 && !epoll_pwait2_missing {
            limit: Poll_Timespec;
            limit.seconds = timeout / 1_000_000_000;
            limit.nanoseconds = timeout % 1_000_000_000;

            result := raw_syscall(SYS_epoll_pwait2, engine.poll_fd, cast(Long) events.data, 64, cast(Long) *limit, 0, 0);

            if result < 0 {
                code := errno_now();

                if code == E_NOSYS || code == E_PERM || code == E_INVAL {
                    epoll_pwait2_missing = true;
                    count = c_epoll_wait(engine.poll_fd, events.data, 64, milliseconds);
                } else {
                    count = -1;
                }
            } else {
                count = cast(s32) result;
            }
        } else {
            count = c_epoll_wait(engine.poll_fd, events.data, 64, milliseconds);
        }

        if count < 0 {
            assert(errno_now() == E_INTR, "Io: epoll_wait failed");

            return;
        }

        for 0..count - 1 {
            event := *events[it];
            fd := cast(s64) event.fd;

            if fd >= engine.fds.count continue;

            problem := (event.events & (EPOLLERR | EPOLLHUP)) != 0;
            shutdown := (event.events & EPOLLRDHUP) != 0;

            // A socket that is hung up or has an error has things to say whenever asked: the end
            // of the stream is not an edge that comes again.
            if problem || shutdown engine.fds[fd].hup = true;

            poll_ready(scheduler, engine, fd, problem || shutdown || (event.events & EPOLLIN) != 0, problem || (event.events & EPOLLOUT) != 0);
        }
    }
} else {
    epoll_start :: (engine: *Engine) {}
    epoll_remove :: (engine: *Engine, fd: s64) {}

    epoll_arm :: (scheduler: *Scheduler, engine: *Engine, fd: s64) -> s64 {
        return 0;
    }

    epoll_wait_events :: (scheduler: *Scheduler, engine: *Engine, timeout: s64) {}
}
