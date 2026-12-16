// Counting the instructions a benchmark retires, for `count_instructions` (see bench.jai).
//
// Linux gives a process its own CPU performance counters through `perf_event_open`. The count is
// of user-space instructions only, and a clock-free number: the same work gives nearly the same
// count on a quiet or a busy machine. A machine with no counter to give (a virtual machine without
// a virtual PMU, a kernel that forbids it) says so, and the bench report carries the reason.

#scope_module

// Whether this target can count instructions at all.
INSTRUCTIONS_SUPPORTED :: OS == .LINUX && (CPU == .X64 || CPU == .ARM64);

// A counter of the instructions this thread retires, opened and read by file descriptor.
Instruction_Counter :: struct {
    fd: s32 = -1;
    error: string; // why `fd` is not open
}

#if INSTRUCTIONS_SUPPORTED {
    // Open the counter, stopped. On failure `error` says why and what to try.
    open_instruction_counter :: (counter: *Instruction_Counter) {
        attr: Perf_Attr;
        attr.type = PERF_TYPE_HARDWARE;
        attr.size = size_of(Perf_Attr);
        attr.config = PERF_COUNT_HW_INSTRUCTIONS;
        attr.flags = PERF_DISABLED | PERF_EXCLUDE_KERNEL | PERF_EXCLUDE_HV;

        fd := perf_event_open(*attr, 0, -1, -1, 0);

        if fd < 0 {
            code := c_errno().*;
            counter.error = tprint("perf_event_open failed (errno %): %", code, why_not(code));
            return;
        }

        counter.fd = fd;
    }

    close_instruction_counter :: (counter: *Instruction_Counter) {
        if counter.fd >= 0 c_close(counter.fd);
        counter.fd = -1;
    }

    resume_instruction_counter :: (counter: *Instruction_Counter) {
        if counter.fd >= 0 c_ioctl(counter.fd, PERF_EVENT_IOC_ENABLE, 0);
    }

    pause_instruction_counter :: (counter: *Instruction_Counter) {
        if counter.fd >= 0 c_ioctl(counter.fd, PERF_EVENT_IOC_DISABLE, 0);
    }

    // Instructions counted while the counter ran, since it was opened.
    read_instruction_counter :: (counter: *Instruction_Counter) -> s64 {
        value: u64;

        if counter.fd < 0 || c_read(counter.fd, *value, 8) != 8 return 0;

        return cast(s64) value;
    }

    #scope_file

    libc :: #system_library "libc"; @native(external)

    // `syscall` takes its arguments after the number; the kernel reads six registers.
    syscall :: (number: s64, a: *void, b: s32, c: s32, d: s32, e: u64) -> s64 #foreign libc;
    c_ioctl :: (fd: s32, request: u64, argument: u64) -> s32 #foreign libc "ioctl";
    c_read :: (fd: s32, buffer: *void, count: u64) -> s64 #foreign libc "read";
    c_close :: (fd: s32) -> s32 #foreign libc "close";
    c_errno :: () -> *s32 #foreign libc "__errno_location";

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

        return cast(s32) syscall(number, attr, pid, cpu, group, flags);
    }

    why_not :: (code: s32) -> string {
        if code == ENOENT || code == ENODEV return "this machine gives no hardware instruction counter, as in a virtual machine without a virtual PMU; run on hardware or turn the virtual PMU on";
        if code == EACCES || code == EPERM return "the kernel forbids it; lower /proc/sys/kernel/perf_event_paranoid to 2 or less, or grant CAP_PERFMON";

        return "see perf_event_open(2)";
    }
} else {
    open_instruction_counter :: (counter: *Instruction_Counter) {
        counter.error = "counting instructions needs Linux on x86-64 or ARM64";
    }

    close_instruction_counter :: (counter: *Instruction_Counter) {}
    resume_instruction_counter :: (counter: *Instruction_Counter) {}
    pause_instruction_counter :: (counter: *Instruction_Counter) {}

    read_instruction_counter :: (counter: *Instruction_Counter) -> s64 {
        return 0;
    }
}
