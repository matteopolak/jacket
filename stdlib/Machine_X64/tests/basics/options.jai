// test: only(.X64)
#import "Basic";
M :: #import "Machine_X64";
Options :: #import "internal/machine-options";

// Clears the bit of `flag` in `leaves`.
clear_feature :: (leaves: *[11] u32, flag: M.x86_Feature_Flag) {
    position := cast(u16) flag;
    leaves.*[position / 32] &= ~(cast(u32) 1 << (position % 32));
}

C :: #import "Compiler";

main :: () {
    options: C.Build_Options;

    memset(options.machine_options.data, 0xa5, MACHINE_OPTIONS_SIZE);
    machine := M.get_machine_options_x86(*options);

    assert(cast(*void) machine == cast(*void) options.machine_options.data);
    M.enable_feature(*machine.features.leaves, .SSE2);
    assert(M.check_feature(M.get_machine_options_x86(*options).features.leaves, .SSE2));
    clear_feature(*machine.features.leaves, .SSE2);
    assert(!M.check_feature(M.get_machine_options_x86(*options).features.leaves, .SSE2));
    assert((options.machine_options[3] & 4) == 0);
    for i: size_of(Options.Words)..MACHINE_OPTIONS_SIZE - 1 assert(options.machine_options[i] == 0xa5);

    options.machine_options[0] = 0x7b;
    assert((machine.features.leaves[0] & 255) == 0x7b);
    print("ok\n");
}

//= exit 0
