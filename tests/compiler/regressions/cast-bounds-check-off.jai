// Build_Options.cast_bounds_check = .OFF takes the cast check out of the program a workspace
// writes: a cast that does not fit keeps the low bits silently. Compile-time code keeps the check
// (crates/jaic-cli/tests/build_profile.rs), so the casts run in `main`.
#import "Basic";
#import "Compiler";

#run {
    options := get_build_options();
    options.cast_bounds_check = .OFF;
    set_build_options(options);
}

main :: () {
    w := 300;

    assert(cast(u8) w == 44);
    n: s32 = -1;

    assert(cast(u16) n == 65535);
    // cast.34: `xx` to a narrower type is checked like `cast`.
    big := 70000;
    // jailint: allow(lossy_xx): the case checks that `xx` narrows like `cast`.
    c: s16 = xx big;

    assert(c == 4464);
    // cast.32: a change of sign is checked at any width.
    minus_one := -1;

    assert(cast(u64) minus_one == 0xffff_ffff_ffff_ffff);
    small: s8 = -1;

    assert(cast(u32) small == 0xffff_ffff);
    u: u64 = 0xffff_ffff_ffff_fff4;

    assert(cast(s64) u == -12);
    print("ok\n");
}
// Cites: [@jblow-stream-2019-09-04-compiler-pro-gramming-important-safety-features, 0:28:41]
