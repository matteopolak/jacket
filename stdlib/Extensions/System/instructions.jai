// Counting the instructions this thread retires, a clock-free measure of work: the same work gives
// nearly the same count on a quiet or a busy machine. User-space instructions only.
//
// Linux on x86-64 or ARM64 gives a process its own CPU counters through `perf_event_open`. A
// machine with no counter to give (a virtual machine without a virtual PMU, a kernel that forbids
// it, another system) fails to open one, and `error` says why and what to try.
//
// ```jai,skip_on(wasm)
// counter: Instruction_Counter;
// if open_instruction_counter(*counter) {
//     defer close(*counter);
//     resume_counting(*counter);
//     // ... the work ...
//     pause_counting(*counter);
//     print("% instructions\n", instructions_counted(*counter));
// } else {
//     print("cannot count instructions: %\n", counter.error);
// }
// ```

// Whether this target can count instructions at all (a given machine may still not).
INSTRUCTIONS_SUPPORTED :: OS == .LINUX && (CPU == .X64 || CPU == .ARM64);

// A counter of the instructions the thread that opened it retires.
Instruction_Counter :: struct {
    fd: s32 = -1;
    error: string; // why it could not open: a constant string, "" once open
    errno: s32; // the system's code for the failure, 0 when there is none
}

// Opens the counter, paused, for the calling thread. Returns false, with `error` set, when this
// machine cannot count. Pair with `close`.
open_instruction_counter :: (counter: *Instruction_Counter) -> bool {
    counter.* = .{};

    #if INSTRUCTIONS_SUPPORTED {
        attr: Perf_Attr;
        attr.type = PERF_TYPE_HARDWARE;
        attr.size = size_of(Perf_Attr);
        attr.config = PERF_COUNT_HW_INSTRUCTIONS;
        attr.flags = PERF_DISABLED | PERF_EXCLUDE_KERNEL | PERF_EXCLUDE_HV;

        fd := perf_event_open(*attr, 0, -1, -1, 0);
        if fd < 0 {
            counter.errno = errno();
            counter.error = why_not(counter.errno);
            return false;
        }

        counter.fd = fd;

        return true;
    } else {
        counter.error = "counting instructions needs Linux on x86-64 or ARM64";
        return false;
    }
}

// Closes the counter. Safe on one that failed to open or is already closed.
close :: (counter: *Instruction_Counter) {
    #if INSTRUCTIONS_SUPPORTED {
        if counter.fd >= 0 perf_close(counter.fd);
    }

    counter.fd = -1;
}

// Starts or continues counting.
resume_counting :: (counter: *Instruction_Counter) {
    #if INSTRUCTIONS_SUPPORTED {
        if counter.fd >= 0 perf_ioctl(counter.fd, PERF_EVENT_IOC_ENABLE, 0);
    }
}

// Stops counting until `resume_counting`; the count so far is kept.
pause_counting :: (counter: *Instruction_Counter) {
    #if INSTRUCTIONS_SUPPORTED {
        if counter.fd >= 0 perf_ioctl(counter.fd, PERF_EVENT_IOC_DISABLE, 0);
    }
}

// The instructions counted while the counter ran, since it was opened; 0 for a closed counter.
instructions_counted :: (counter: *Instruction_Counter) -> s64 {
    #if INSTRUCTIONS_SUPPORTED {
        value: u64;
        if counter.fd < 0 || perf_read(counter.fd, *value, 8) != 8 return 0;
        return cast(s64) value;
    } else {
        return 0;
    }
}

#scope_file

#if INSTRUCTIONS_SUPPORTED {
    Posix_Errno :: #import "internal/bindings/posix/errno";
    Posix_Files :: #import "internal/bindings/posix/files";
    Posix_Terminal :: #import "internal/bindings/posix/terminal";

    // `syscall` takes its arguments after the number, each as wide as a register; the kernel reads six.
    perf_syscall :: (number: s64, a: *void, b: s32, c: s32, d: s32, e: u64) -> s64 {
        return Posix_Files.syscall(number, a, cast(s64) b, cast(s64) c, cast(s64) d, e);
    }

    perf_ioctl :: Posix_Terminal.ioctl;
    perf_read :: Posix_Files.read;
    perf_close :: Posix_Files.close;

    errno :: () -> s32 {
        return Posix_Errno.__errno_location().*;
    }

    ENOENT :: 2;
    EPERM :: 1;
    EACCES :: 13;
    ENODEV :: 19;

    PERF_TYPE_HARDWARE :: 0;
    PERF_COUNT_HW_INSTRUCTIONS :: 1;
    PERF_DISABLED :: 1;
    PERF_EXCLUDE_KERNEL :: 1 << 5;
    PERF_EXCLUDE_HV :: 1 << 6;
    PERF_EVENT_IOC_ENABLE :: 0x2400;
    PERF_EVENT_IOC_DISABLE :: 0x2401;

    // The start of `struct perf_event_attr`, padded to the size the kernel has accepted since 2013.
    Perf_Attr :: struct {
        type: u32;
        size: u32;
        config: u64;
        sample_period: u64;
        sample_type: u64;
        read_format: u64;
        flags: u64;
        rest: [9] u64;
    }

    perf_event_open :: (attr: *Perf_Attr, pid: s32, cpu: s32, group: s32, flags: u64) -> s32 {
        number: s64 = ifx CPU == .X64 then 298 else 241;
        return cast(s32) perf_syscall(number, attr, pid, cpu, group, flags);
    }

    why_not :: (code: s32) -> string {
        if code == ENOENT || code == ENODEV return "this machine gives no hardware instruction counter, as in a virtual machine without a virtual PMU; run on hardware or turn the virtual PMU on";
        if code == EACCES || code == EPERM return "the kernel forbids it; lower /proc/sys/kernel/perf_event_paranoid to 2 or less, or grant CAP_PERFMON";
        return "perf_event_open failed; see perf_event_open(2)";
    }
}
