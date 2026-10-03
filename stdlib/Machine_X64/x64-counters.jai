// Reads the time-stamp counter and the `IA32_TSC_AUX` register with `rdtscp`, returning the counter as
// `timestamp` and the register as `msr`.
// Sources: [@tracemyers/ack, system.jai:47]
rdtscp :: () -> (timestamp: u64, msr: u32) #expand {
    high: u64;
    low: u64;
    auxiliary: u32;

    #asm { rdtscp high, low, auxiliary; }

    return (high << 32) | low, auxiliary;
}

// Reads the time-stamp counter with `rdtsc`. Unlike [rdtscp], it returns no auxiliary value.
// Sources: [@gufnz/jai, speed_tests.jai:110], [@tracemyers/ack, math/orientation.jai:218], [@cakez77/terraria_clone, terraria_clone.jai:276]
rdtsc :: () -> u64 #expand {
    high: u64;
    low: u64;
    #asm { rdtsc high, low; }
    return (high << 32) | low;
}

// Each wrapper makes exactly one hardware attempt and returns its carry flag.
// The caller owns feature checks and any application-specific retry policy.
// Sources: [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 3:45:28]
rdrand :: () -> (success: bool, value: u64) #expand {
    sample: u64;
    carry: u8;
    #asm { rdrand.q sample; setc carry; }
    return carry != 0, sample;
}

// Executes `rdseed` once and returns the carry flag as `success` with the 64-bit sample as `value`.
//
// `value` is only meaningful when `success` is true. A false result means the hardware had no entropy ready;
// the caller may try again.
// Sources: [@jblow-2019-04-07-compiler-programming-rant-polymorphic-intrinsics, 3:45:24], [@dbechrd/jai-simpler, utils.jai:6]
rdseed :: () -> (success: bool, value: u64) #expand {
    sample: u64;
    carry: u8;
    #asm { rdseed.q sample; setc carry; }
    return carry != 0, sample;
}
