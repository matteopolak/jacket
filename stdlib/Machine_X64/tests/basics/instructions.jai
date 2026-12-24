// test: only(.X64)
// Reviewed machine-x64.md macros; hardware prerequisites from actual CPUID.
#import "Basic";
M :: #import "Machine_X64";
F :: #import "internal/numerics/load-fence";

// Keep optional instructions visible for disassembly without executing them on
// incapable CPUs. A capable CI machine exercises the same public wrappers.
#program_export "public_rdrand"
random_attempt :: (value: *u64) -> bool #c_call {
    success, sample := M.rdrand();
    value.* = sample;
    return success;
}

#program_export "public_rdseed"
seed_attempt :: (value: *u64) -> bool #c_call {
    success, sample := M.rdseed();
    value.* = sample;
    return success;
}

main :: () {
    cpu := M.get_cpu_info();

    assert(M.check_feature(cpu.feature_leaves, .TSC));
    memory: [64] u8;
    memory[0] = 73;
    M.prefetch(memory.data, .T0);
    M.prefetch(memory.data, .T1);
    M.prefetch(memory.data, .T2);
    M.prefetch(memory.data, .NTA);
    M.mfence();
    F.fence_loads();
    M.pause();
    assert(memory[0] == 73);
    // LFENCE brackets each sample: counter values are not wall-clock time.
    F.fence_loads();
    first := M.rdtsc();

    // Some hypervisors hide RDTSCP, so fall back to a second RDTSC sample there.
    second: u64;

    if M.check_feature(cpu.feature_leaves, .RDTSCP) {
        F.fence_loads();
        value, auxiliary := M.rdtscp();
        #assert type_of(auxiliary) == u32;
        second = value;
    } else {
        F.fence_loads();
        second = M.rdtsc();
    }

    F.fence_loads();
    assert(first > 0 && second >= first);

    if M.check_feature(cpu.feature_leaves, .RDRAND) {
        value: u64;
        success := random_attempt(*value);
        if !success assert(value == 0);
    }

    if M.check_feature(cpu.feature_leaves, .RDSEED) {
        value: u64;
        success := seed_attempt(*value);
        if !success assert(value == 0);
    }

    print("ok\n");
}

//= exit 0
