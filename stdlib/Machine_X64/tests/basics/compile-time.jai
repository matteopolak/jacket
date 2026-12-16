// test: only(.X64, host = .X64, reason = "its #run executes CPUID, which needs an x86-64 compiler host")
// Actual x64 interpreter test, without linter-sandbox native file operations.
M :: #import "Machine_X64";

// Clears the bit of `flag` in `leaves`.
clear_feature :: (leaves: *[11] u32, flag: M.x86_Feature_Flag) {
    position := cast(u16) flag;
    leaves.*[position / 32] &= ~(cast(u32) 1 << (position % 32));
}

#assert #run verify();

verify :: () -> bool {
    cpu := M.get_cpu_info();
    a: u32 = 1;
    b: u32;
    c: u32 = 0;
    d: u32;

    #asm { cpuid a, b, c, d; }
    if cpu.feature_leaves[0] != d || cpu.feature_leaves[1] != c return false;

    masks: [11] u32;

    for position: 0..351 {
        flag := cast(M.x86_Feature_Flag) position;
        if M.check_feature(masks, flag) return false;

        M.enable_feature(*masks, flag);
        if !M.check_feature(masks, flag) return false;

        clear_feature(*masks, flag);
        if M.check_feature(masks, flag) return false;
    }

    return true;
}

main :: () {}

//= exit 0
