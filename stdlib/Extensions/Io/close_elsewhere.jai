// A handle closed on another thread. The system does not wake what waits on a descriptor that is closed (epoll and
// kqueue forget it, io_uring keeps the file open until the request ends), so the closing thread tells the schedulers
// that used it, and each cancels its own operations: their fibers return `.CLOSED`.
//
// Every descriptor has a mark, the `io_run` that used it last or that several did. A close that finds only its own costs
// one load. Else the handle goes into the other scheduler's `Closed_Mail` and a byte into its pipe, which an internal READ
// waits for. A scheduler marks before it looks whether the handle is open, and a close retires the handle before it
// looks at the mark, so one of the two always sees the other.
//
// Windows needs none of this: closing a socket there ends the operations of every thread.

#scope_module

#if OS != .WINDOWS {
    Closed_Mail :: struct {
        run: u32;
        // Closed handles the scheduler has not looked at, guarded by `closed_mail_lock`.
        handles: [..] Handle;
        read_handle: Handle;
        write_fd: s32;
        op: *Op;
        buffer: [16] u8;
    }

    // The mark of a descriptor that several schedulers used.
    USED_BY_SEVERAL :: 0xffff_ffff;

    closed_mails: [..] *Closed_Mail;
    // 0 free, 1 taken: guards `closed_mails` and their `handles`.
    closed_mail_lock: s32;

    lock_closed_mail :: () {
        while !compare_and_swap(*closed_mail_lock, cast(s32) 0, cast(s32) 1) sleep_milliseconds(0);
    }

    unlock_closed_mail :: () {
        atomic_store(*closed_mail_lock, cast(s32) 0);
    }

    // Marks that the running scheduler uses `handle`. Comes before the look whether the handle is open.
    note_use :: (scheduler: *Scheduler, handle: Handle) {
        if handle.fd < 0 return;

        mark := user_slot(handle.fd);
        run := cast,trunc(u32) scheduler.run;
        used := atomic_load(mark);

        if used == run return;
        if !scheduler.closed_mail open_closed_mail(scheduler);

        while used != USED_BY_SEVERAL {
            swapped, now := compare_and_swap(mark, used, ifx used then cast(u32) USED_BY_SEVERAL else run);
            if swapped break;

            used = now;
        }
    }

    // Tells the other schedulers that used `handle`, which was just retired, that it is closed. `scheduler` is null
    // outside `io_run`.
    tell_others_closed :: (scheduler: *Scheduler, handle: Handle) {
        mark := user_slot(handle.fd);
        used := atomic_load(mark);

        if !used return;

        atomic_store(mark, cast(u32) 0);

        run := ifx scheduler then cast,trunc(u32) scheduler.run else 0;
        if used == run return;

        lock_closed_mail();
        defer unlock_closed_mail();

        for mail: closed_mails {
            if mail.run == run || (used != USED_BY_SEVERAL && mail.run != used) continue;

            array_add(*mail.handles, handle);

            // One byte is there until the scheduler takes the handles.
            if mail.handles.count == 1 {
                byte: u8 = 1;
                c_write(mail.write_fd, *byte, 1);
            }
        }
    }

    // Without a pipe to spare the scheduler goes on without being told.
    open_closed_mail :: (scheduler: *Scheduler) {
        pipe: [2] s32;

        if sys_pipe(*pipe, scheduler.engine.backend != .IO_URING) < 0 return;

        mail := allocate_owned(Closed_Mail, scheduler.allocator);

        mail.run = cast,trunc(u32) scheduler.run;
        mail.handles.allocator = context.default_allocator;
        mail.read_handle = handle_of(pipe[0], .STREAM);
        mail.write_fd = pipe[1];
        scheduler.closed_mail = mail;

        lock_closed_mail();
        closed_mails.allocator = context.default_allocator;
        array_add(*closed_mails, mail);
        this_allocation_is_not_a_leak(closed_mails.data);
        unlock_closed_mail();

        read_closed_mail(scheduler);
    }

    // Keeps the READ on the pipe outstanding. It does not count as pending: a scheduler that has nothing else to wait
    // for is in a deadlock.
    read_closed_mail :: (scheduler: *Scheduler) {
        mail := scheduler.closed_mail;

        while !mail.op {
            op := new_op(scheduler.engine, .READ, mail.read_handle);

            op.internal = true;
            op.tag = .CLOSED_MAIL;
            op.buffer = mail.buffer.data;
            op.length = mail.buffer.count;

            if engine_submit(scheduler, op) {
                failed := op.result < 0;

                free_op(scheduler.engine, op);
                if failed return;

                take_closed_mail(scheduler);
            } else {
                scheduler.pending -= 1;
                mail.op = op;
            }
        }
    }

    // The READ on the pipe completed.
    closed_mail_arrived :: (scheduler: *Scheduler, op: *Op) {
        scheduler.pending += 1; // `finish_op` took off what was never counted
        scheduler.closed_mail.op = null;

        failed := op.result < 0;

        free_op(scheduler.engine, op);
        if failed return;

        take_closed_mail(scheduler);
        read_closed_mail(scheduler);
    }

    // Cancels this scheduler's operations on the handles other threads closed.
    take_closed_mail :: (scheduler: *Scheduler) {
        lock_closed_mail();
        handles := scheduler.closed_mail.handles;

        scheduler.closed_mail.handles = [..] Handle.{ allocator = context.default_allocator };
        unlock_closed_mail();

        for handles {
            if scheduler.engine.backend == .IO_URING uring_closed_elsewhere(scheduler, scheduler.engine, it);

            fiber := scheduler.all;

            while fiber {
                next := fiber.all_next;
                op := fiber.op;

                // Its number may name another handle by now.
                if op && !op.slot && op.handle.fd == it.fd && op.handle.generation == it.generation engine_cancel(scheduler, op);

                fiber = next;
            }
        }

        array_reset(*handles);
    }

    close_closed_mail :: (scheduler: *Scheduler) {
        mail := scheduler.closed_mail;
        if !mail return;

        lock_closed_mail();
        array_unordered_remove_by_value(*closed_mails, mail);
        unlock_closed_mail();

        if mail.op {
            engine_cancel(scheduler, mail.op);

            while mail.op engine_wait(scheduler, -1);
        }

        sys_close(mail.read_handle.fd);
        sys_close(mail.write_fd);
        array_reset(*mail.handles);
        release_owned(mail, scheduler.allocator);
        scheduler.closed_mail = null;
    }
} else {
    Closed_Mail :: struct {}

    note_use :: (scheduler: *Scheduler, handle: Handle) {}
    tell_others_closed :: (scheduler: *Scheduler, handle: Handle) {}
    closed_mail_arrived :: (scheduler: *Scheduler, op: *Op) {}
    close_closed_mail :: (scheduler: *Scheduler) {}
}
