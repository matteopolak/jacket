// What a fiber that overflows its stack runs into: the guard pages at the low end of every stack
// (stacks.jai). Touching one is a SIGSEGV or SIGBUS, which the handler here recognises by the
// address and answers with a message that names the problem, instead of the bare "fatal runtime
// signal" the crash handler gives for any fault. A fault anywhere else is handed back to whatever
// handler was installed before.
//
// The handler must not run on the overflowing stack, so each scheduler thread gets an alternate
// signal stack. It starts with an `Alternate_Header` naming the thread's Scheduler, which is how the
// handler, knowing nothing else, finds the running fiber and its guard. A thread with no scheduler
// has no such stack (or another library's), so the header carries a mark. Windows runs a vectored exception handler
// on the overflowing stack itself, which stacks.jai leaves room for; the handler finds the
// Scheduler in a thread-local slot.

#scope_module

#if OS == .WINDOWS {
    // The page that ends the usable part of a fiber stack is a `PAGE_GUARD` page (stacks.jai), and
    // touching it raises this exception on the fiber's own stack, with room left to run a handler.
    STATUS_GUARD_PAGE_VIOLATION :: 0x80000001;
    STATUS_ACCESS_VIOLATION :: 0xC0000005;
    STATUS_STACK_OVERFLOW :: 0xC00000FD;

    EXCEPTION_CONTINUE_SEARCH :: 0;

    // The index of the thread-local slot that holds the thread's Scheduler, once the handler is
    // installed: 0 before anyone started, 1 while a thread installs it, 2 after.
    handler_state: s32;
    scheduler_slot: u32;

    // Installs the stack-overflow handler once and tells it which Scheduler runs on the calling thread.
    guard_overflow :: (scheduler: *Scheduler) {
        if compare_and_swap(*handler_state, 0, 1) {
            scheduler_slot = Windows_Api.TlsAlloc();
            Windows_Api.AddVectoredExceptionHandler(1, overflow_handler);
            atomic_store(*handler_state, cast(s32) 2);
        } else {
            // An atomic read: a plain one in a loop may be read once and the loop never end.
            while atomic_load(*handler_state) != 2 {}
        }

        Windows_Api.TlsSetValue(scheduler_slot, scheduler);
    }

    // Forgets the calling thread's Scheduler.
    unguard_overflow :: (scheduler: *Scheduler) {
        Windows_Api.TlsSetValue(scheduler_slot, null);
    }

    // Reports a fault in a fiber's guard region as a fiber stack overflow and ends the process; any
    // other exception goes on to the handlers behind this one.
    overflow_handler :: (info: *Windows_Api.EXCEPTION_POINTERS) -> s32 #c_call {
        record := info.ExceptionRecord;

        code := record.ExceptionCode;

        if code != STATUS_GUARD_PAGE_VIOLATION && code != STATUS_ACCESS_VIOLATION && code != STATUS_STACK_OVERFLOW {
            return EXCEPTION_CONTINUE_SEARCH;
        }

        scheduler := cast(*Scheduler) Windows_Api.TlsGetValue(scheduler_slot);

        if scheduler && scheduler.current {
            fiber := scheduler.current;
            low := cast(u64) fiber.stack.base;
            high := low + cast(u64) fiber.stack.size;
            hit := false;

            if code == STATUS_STACK_OVERFLOW {
                // The kernel gives no address for a guard page it takes for a stack that cannot grow.
                #if CPU == .X64 stack_pointer := info.ContextRecord.Rsp;
                else stack_pointer := info.ContextRecord.Sp;

                hit = stack_pointer >= low && stack_pointer < high;
            } else if record.NumberParameters >= 2 {
                address := record.ExceptionInformation[1];

                hit = address >= low && address < low + cast(u64) fiber.stack.guard;
            }

            if hit {
                write_text("fatal: fiber stack overflow: fiber ");
                write_number(fiber.id);
                write_text(" used up its ");
                write_number(cast(u64) (fiber.stack.size - fiber.stack.guard));
                write_text(" byte stack (the STACK_BYTES parameter of the Extensions/Io import sets it)\n");
                Windows_Api.TerminateProcess(Windows_Api.GetCurrentProcess(), 139);
            }
        }

        return EXCEPTION_CONTINUE_SEARCH;
    }

    // Writes `text` to standard error.
    write_text :: (text: string) #c_call {
        written: u32;

        Windows_Api.WriteFile(Windows_Api.GetStdHandle(Windows_Api.STD_ERROR_HANDLE), text.data, cast(u32) text.count, *written, null);
    }

    // Writes `number` in decimal to standard error.
    write_number :: (number: u64) #c_call {
        digits: [20] u8;
        position := digits.count;
        value := number;

        while true {
            position -= 1;
            digits[position] = cast(u8) (#char "0" + value % 10);
            value /= 10;
            if value == 0 break;
        }

        written: u32;

        Windows_Api.WriteFile(Windows_Api.GetStdHandle(Windows_Api.STD_ERROR_HANDLE), digits.data + position, cast(u32) (digits.count - position), *written, null);
    }
} else {
    POSIX_Files :: #import "internal/bindings/posix/files";
    POSIX_Signals :: #import "internal/bindings/posix/signals";
    POSIX_Types :: #import "internal/bindings/posix/types";

    // The call that sets the alternate signal stack; the Android header also names a struct `sigaltstack`.
    #if OS == .ANDROID set_alternate_stack :: POSIX_Signals.sigaltstack_;
    else set_alternate_stack :: POSIX_Signals.sigaltstack;

    ALT_STACK_BYTES :: 64 * 1024;
    // "JAIFIBER": the alternate signal stack is one of this module's.
    ALT_MARK :: 0x4A41_4946_4942_4552;

    Alternate_Header :: struct {
        mark: u64;
        scheduler: *Scheduler;
    }

    SIGNAL_SEGV :: 11;

    #if OS == .MACOS || OS == .IOS {
        SIGNAL_BUS :: 10;
        FLAG_SIGINFO :: 0x40;
        FLAG_ONSTACK :: 0x1;
    } else {
        SIGNAL_BUS :: 7;
        FLAG_SIGINFO :: 0x4;
        FLAG_ONSTACK :: 0x08000000;
    }

    previous_actions: [2] POSIX_Signals.sigaction_t;
    handler_installed: s32;

    // Installs the stack-overflow signal handler once, and gives the calling thread an alternate signal
    // stack to run it on.
    guard_overflow :: (scheduler: *Scheduler) {
        if compare_and_swap(*handler_installed, 0, 1) {
            action: POSIX_Signals.sigaction_t;

            action.sa_sigaction = overflow_handler;
            action.sa_flags = FLAG_SIGINFO | FLAG_ONSTACK;
            POSIX_Signals.sigemptyset(*action.sa_mask);

            POSIX_Signals.sigaction(SIGNAL_SEGV, *action, *previous_actions[0]);
            POSIX_Signals.sigaction(SIGNAL_BUS, *action, *previous_actions[1]);
        }

        scheduler.alt_memory = alloc(ALT_STACK_BYTES);
        header := cast(*Alternate_Header) scheduler.alt_memory;
        header.* = .{ ALT_MARK, scheduler };

        stack: POSIX_Signals.stack_t;
        stack.ss_sp = scheduler.alt_memory;
        stack.ss_size = ALT_STACK_BYTES;
        set_alternate_stack(*stack, *scheduler.alt_previous);
    }

    // Restores the thread's previous alternate signal stack and frees this one.
    unguard_overflow :: (scheduler: *Scheduler) {
        previous := *scheduler.alt_previous;

        // macOS turns an alternate stack off only when the size, which it does not use, is a valid one.
        if previous.ss_flags & POSIX_Signals.SS_DISABLE previous.ss_size = ALT_STACK_BYTES;

        set_alternate_stack(previous, null);
        (cast(*Alternate_Header) scheduler.alt_memory).mark = 0;
        free(scheduler.alt_memory);
        scheduler.alt_memory = null;
    }

    // The faulting address of a SIGSEGV or SIGBUS.
    fault_address :: (info: *POSIX_Signals.siginfo_t) -> u64 #c_call {
        #if OS == .MACOS || OS == .IOS return cast(u64) info.si_addr;
        else #if OS == .ANDROID return cast(u64) info._sifields._sigfault._addr;
        else return cast(u64) info._sifields._sigfault.si_addr;
    }

    // Reports a fault in a fiber's guard page as a fiber stack overflow and exits; other faults go to
    // the handler that was there before.
    overflow_handler :: (signal: s32, info: *POSIX_Signals.siginfo_t, secret: *void) #c_call {
        alternate: POSIX_Signals.stack_t;

        set_alternate_stack(null, *alternate);

        // macOS still names the last alternate stack, which is freed, on a thread that has none.
        header := ifx alternate.ss_flags & POSIX_Signals.SS_DISABLE then null else cast(*Alternate_Header) alternate.ss_sp;
        scheduler: *Scheduler;

        if header && header.mark == ALT_MARK scheduler = header.scheduler;

        if scheduler && scheduler.current {
            fiber := scheduler.current;
            address := fault_address(info);
            low := cast(u64) fiber.stack.base;

            // A little below the guard too: a frame can start past its first page.
            if address + 4096 >= low && address < low + cast(u64) fiber.stack.guard {
                write_text("fatal: fiber stack overflow: fiber ");
                write_number(fiber.id);
                write_text(" used up its ");
                write_number(cast(u64) (fiber.stack.size - fiber.stack.guard));
                write_text(" byte stack (the STACK_BYTES parameter of the Extensions/Io import sets it)\n");
                POSIX_Files._exit(139);
            }
        }

        // Not a fiber's guard: let the fault happen again under the handler that was there before.
        which := ifx signal == SIGNAL_SEGV then 0 else 1;

        POSIX_Signals.sigaction(signal, *previous_actions[which], null);
    }

    // Writes `text` to standard error from a signal handler.
    write_text :: (text: string) #c_call {
        POSIX_Files.write(2, text.data, cast(POSIX_Types.size_t) text.count);
    }

    // Writes `number` in decimal to standard error from a signal handler.
    write_number :: (number: u64) #c_call {
        digits: [20] u8;
        position := digits.count;
        value := number;

        while true {
            position -= 1;
            digits[position] = cast(u8) (#char "0" + value % 10);
            value /= 10;
            if value == 0 break;
        }

        POSIX_Files.write(2, digits.data + position, cast(POSIX_Types.size_t) (digits.count - position));
    }
}
