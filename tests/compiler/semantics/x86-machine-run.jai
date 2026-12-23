// test: only(.X64, reason = "x86-64 `#asm`")
// Runs each x86-64 machine instruction from `main` and exits with the number of the first check
// that fails (0 when all pass); optional instructions run only after their CPUID feature bit.
#import "Basic";

cpuid_leaf :: (leaf: u32, subleaf: u32) -> u64, u64, u64, u64 {
    a: u64 = leaf;
    b: u64;
    c: u64 = subleaf;
    d: u64;

    #asm { cpuid a, b, c, d; }

    return a & 0xffffffff, b & 0xffffffff, c & 0xffffffff, d & 0xffffffff;
}

timestamp :: () -> u64 {
    hi: u64;
    lo: u64;

    #asm { rdtsc hi, lo; }
    return (hi << 32) | lo;
}

timestamp_aux :: () -> u64, u32 {
    hi: u64;
    lo: u64;
    aux: u64;

    #asm { rdtscp hi, lo, aux; }

    return (hi << 32) | lo, cast(u32) aux;
}

random16 :: () -> u64, u8 {
    value: u64 = 0x123456789abc0000;
    carry: u8;

    #asm { rdrand.w value; setc carry; }
    return value, carry;
}

random32 :: () -> u64, u8 {
    value: u64 = 0x123456789abc0000;
    carry: u8;

    #asm { rdrand.d value; setc carry; }
    return value, carry;
}

random64 :: () -> u64, u8 {
    value: u64;
    carry: u8;

    #asm { rdrand.q value; setc carry; }
    return value, carry;
}

seed16 :: () -> u64, u8 {
    value: u64 = 0x123456789abc0000;
    carry: u8;

    #asm { rdseed.w value; setc carry; }
    return value, carry;
}

seed32 :: () -> u64, u8 {
    value: u64 = 0x123456789abc0000;
    carry: u8;

    #asm { rdseed.d value; setc carry; }
    return value, carry;
}

seed64 :: () -> u64, u8 {
    value: u64;
    carry: u8;

    #asm { rdseed.q value; setc carry; }
    return value, carry;
}

#if OS == .LINUX {
    libc :: #system_library "libc";
    getpid :: () -> s32 #foreign libc;

    getpid_by_syscall :: () -> s64 {
        result: s64 = ---;

        #asm SYSCALL_SYSRET {
            mov.q call: gpr === a, 39;
            syscall t1:, t2:, call;
            mov result, call;
        }

        return result;
    }

    write_by_syscall :: (data: *u8, count: s64) -> s64 {
        result: s64 = ---;

        #asm SYSCALL_SYSRET {
            clobber_c:  gpr === c;
            clobber_11: gpr === 11;
            mov.q number: gpr === a, 1;
            mov.q third:  gpr === d, count;
            mov.q second: gpr === si, data;
            mov.q first:  gpr === di, 1;
            syscall clobber_c, clobber_11, number, third, first, second;
            mov result, number;
        }

        return result;
    }
}

main :: () {
    value: u64 = 0x123456789abcdef0;
    address := *value;

    #asm { pause; mfence; lfence; sfence; }
    #asm { prefetcht0 [address]; prefetcht1 [address]; prefetcht2 [address]; prefetchnta [address]; }
    if value != 0x123456789abcdef0 exit(1);

    max_leaf, _, _, _ := cpuid_leaf(0, 0);
    _, _, c1, d1 := cpuid_leaf(1, 0);
    has_tsc := ((d1 >> 4) & 1) != 0;
    has_rdrand := ((c1 >> 30) & 1) != 0;
    has_rdseed := false;
    has_rdtscp := false;

    if max_leaf >= 7 {
        _, b7, _, _ := cpuid_leaf(7, 0);
        has_rdseed = ((b7 >> 18) & 1) != 0;
    }

    extended, _, _, _ := cpuid_leaf(0x80000000, 0);

    if extended >= 0x80000001 {
        _, _, _, dx := cpuid_leaf(0x80000001, 0);
        has_rdtscp = ((dx >> 27) & 1) != 0;
    }

    if has_tsc {
        before := timestamp();
        after := timestamp();

        if before == 0 || after == 0 exit(2);
        if after < before && before - after > 1000000 exit(3);
    }

    if has_rdtscp {
        before, _ := timestamp_aux();
        after, _ := timestamp_aux();

        if before == 0 || after == 0 exit(4);
        if after < before && before - after > 1000000 exit(5);
    }

    // A success sets the flag to 1; a failed attempt gives the value 0 and the flag 0.
    if has_rdrand {
        successes := 0;

        for 0..255 {
            v16, c16 := random16();
            v32, c32 := random32();
            v64, c64 := random64();

            if c16 > 1 || c32 > 1 || c64 > 1 exit(7);
            if c16 == 0 && (v16 & 0xffff) != 0 exit(8);
            if c32 == 0 && (v32 & 0xffffffff) != 0 exit(9);
            if c16 == 1 && (v16 >> 16) != 0x123456789abc exit(10);
            if c32 == 1 && (v32 >> 32) != 0 exit(11);
            if c64 == 0 && v64 != 0 exit(12);

            successes += c16 + c32 + c64;
        }

        if successes == 0 exit(13);
    }

    if has_rdseed {
        for 0..255 {
            v16, c16 := seed16();
            v32, c32 := seed32();
            v64, c64 := seed64();

            if c16 > 1 || c32 > 1 || c64 > 1 exit(14);
            if c16 == 0 && (v16 & 0xffff) != 0 exit(15);
            if c32 == 0 && (v32 & 0xffffffff) != 0 exit(16);
            if c64 == 0 && v64 != 0 exit(17);
        }
    }

    #if OS == .LINUX {
        if getpid_by_syscall() != getpid() exit(18);

        text := "x86 syscall write\n";
        if write_by_syscall(text.data, text.count) != text.count exit(19);
    }

    print("x86 machine ok\n");
}
// Ours: jaic's x86-64 machine instruction encoding
