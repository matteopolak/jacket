// test: only(.LINUX,.MACOS)
#import "Basic";
BG :: #import "Bindings_Generator";

has :: (flags: BG.Mimic_Spacing_Flags, kind: BG.Mimic_Spacing_Flags) -> bool {
    return (flags & kind) != 0;
}

main :: () {
    flags: BG.Mimic_Spacing_Flags = .STRUCT | .GLOBAL;

    assert(has(flags, .GLOBAL));
    assert(!has(flags, .VTABLE));

    all := BG.Mimic_Spacing_Flags.ALL;

    assert(has(all, .VTABLE) && has(all, .GLOBAL), "the default keeps the gaps of vtables and globals");
    all &= ~BG.Mimic_Spacing_Flags.VTABLE;
    assert(!has(all, .VTABLE) && has(all, .GLOBAL) && has(all, .STRUCT));

    options: BG.Generate_Bindings_Options;

    assert(has(options.mimic_spacing_flags, .VTABLE));
    print("mimic spacing flags passed\n");
}

// Cites: [@happyplace/jolt-jai, generate.jai:365], [@gabrielmfern/forbear, build.jai:342]
//= exit 0
