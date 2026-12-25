// The build's settings (the profile `jacket build --release` chose, or jaic's own flags) and the
// procedures that put them into `Build_Options`. It imports only `Compiler`; jaic compiles it into
// a build whose settings differ from the defaults, to give the main file's workspace the settings.
// `Extensions/Build_Profile` offers the same procedures with the rest of what a build program
// needs.

#import "Compiler";

// The code generator the settings ask for. It holds for the whole build, so
// [apply_build_profile] leaves it to jaic.
Build_Backend :: enum u8 {
    AUTO; // Cranelift for an unoptimized workspace, LLVM for an optimized one
    LLVM;
    CRANELIFT;
    DIRECT; // jaic IR written by the `direct` backend: only what it supports so far; AUTO never chooses it
}

// A build's settings: the values of the profile's `[profile.NAME]` keys (`debug`'s without one),
// with the command line's own flags (`-O3`, `-no_debug_info`, `-output_path`) in place of the
// settings they choose.
Build_Settings :: struct {
    profile: string; // the profile the settings started from; empty when jaic's flags chose them
    opt_level: s64; // 0 to 3
    runtime_checks := true; // bounds, null-pointer, overflow and cast checks, and stack traces
    debug_info := true;
    strip: bool; // symbols and debug information left out of the linked program; wins over `debug_info`
    backend: Build_Backend;
    jaic_flags: [] string; // the profile's `jaic-flags`, already on jaic's command line
    output_path: string; // the folder the program goes to (`-output_path`); empty when none was given
    intermediate_path: string; // the folder for its object files (`-intermediate_path`); empty when none was given
}

// Returns the build's settings. A build given no profile has `debug`'s values with its flags in
// place, and an empty `profile`.
//
// Compile-time only: call it from `#run` code or a metaprogram. The strings belong to the
// compiler and live for the whole build.
//
// ```jai
// LEVEL :: #run build_settings().opt_level;
// assert(LEVEL >= 0 && LEVEL <= 3);
// ```
build_settings :: () -> Build_Settings {
    settings: Build_Settings;

    fill_build_settings(*settings);
    return settings;
}

// Writes the build's settings into `options`: the optimization level, the runtime checks and stack
// traces, the debug information, [strip_symbols] for `strip` and, when the settings name them,
// `output_path` and `intermediate_path`. Only those fields change; the rest of `options` stays as
// it is. A workspace whose options are set from the calling workspace afterwards counts as
// receiving the settings, so the build ends without the `unapplied-build-profile` warning.
//
// Call it before setting the fields the metaprogram decides itself: a field written after it
// wins.
//
// ```jai
// #import "Compiler";
//
// chosen_level :: () -> Llvm_Bitcode_Optimization_Setting {
//     options: Build_Options;
//     apply_build_profile(*options);
//     options.llvm_options.bitcode_optimization_setting = .O3; // set after applying: this wins
//     return options.llvm_options.bitcode_optimization_setting;
// }
//
// assert(#run chosen_level() == .O3);
// ```
apply_build_profile :: (options: *Build_Options) {
    write_build_settings(options);
    note_build_settings_applied();
}

// [apply_build_profile] without counting the caller as a workspace that applied the settings:
// jaic's settings prelude gives the main file's workspace the settings this way, so the workspaces
// that workspace creates do not receive them unless it calls [apply_build_profile] itself.
write_build_settings :: (options: *Build_Options) {
    profile := build_settings();

    LEVELS :: Llvm_Bitcode_Optimization_Setting.[.O0, .O1, .O2, .O3];

    options.llvm_options.bitcode_optimization_setting = LEVELS[profile.opt_level];

    // A workspace starts with a debug build's switches, which keep every call. These are what
    // `-O<n>` uses, and the debug values again at level 0.
    optimized := profile.opt_level > 0;

    options.llvm_options.disable_inlining = !optimized;
    options.llvm_options.enable_tail_calls = optimized;
    options.llvm_options.enable_loop_unrolling = optimized;
    options.llvm_options.enable_loop_vectorization = optimized;

    if profile.runtime_checks {
        options.array_bounds_check = .ON;
        options.null_pointer_check = .ON;
        options.cast_bounds_check = .FATAL;
        options.stack_trace = true;
    } else {
        options.array_bounds_check = .OFF;
        options.null_pointer_check = .OFF;
        options.cast_bounds_check = .OFF;
        options.arithmetic_overflow_check = .OFF;
        options.stack_trace = false;
    }

    if profile.debug_info options.emit_debug_info = .DEFAULT;
    else options.emit_debug_info = .NONE;

    if profile.strip strip_symbols(options);

    if profile.output_path options.output_path = profile.output_path;
    if profile.intermediate_path options.intermediate_path = profile.intermediate_path;
}

// Leaves the symbol table and the debug information out of the program `options` builds. The
// debug information is turned off, so a Windows build writes no PDB, and the linker drops the
// symbols: `-s` on Linux, `-S -x` on macOS. Other targets only lose the debug information.
//
// A profile with `strip = true` calls it from [apply_build_profile].
//
// ```jai
// #import "Compiler";
//
// stripped :: () -> bool {
//     options: Build_Options;
//     options.os_target = .LINUX;
//     strip_symbols(*options);
//     return options.emit_debug_info == .NONE && options.additional_linker_arguments[0] == "-Wl,-s";
// }
//
// assert(#run stripped());
// ```
strip_symbols :: (options: *Build_Options) {
    options.emit_debug_info = .NONE;

    if options.os_target == .LINUX add_linker_arguments(options, "-Wl,-s");
    else if options.os_target == .MACOS add_linker_arguments(options, "-Wl,-S", "-Wl,-x");
}

// Adds `arguments` to the end of the linker arguments of `options`.
//
// ```jai
// #import "Compiler";
//
// arguments :: () -> s64 {
//     options: Build_Options;
//     add_linker_arguments(*options, "-lm");
//     add_linker_arguments(*options, "-lz", "-lpthread");
//     assert(options.additional_linker_arguments[2] == "-lpthread");
//     return options.additional_linker_arguments.count;
// }
//
// assert(#run arguments() == 3);
// ```
add_linker_arguments :: (options: *Build_Options, arguments: ..string) {
    before := options.additional_linker_arguments;
    count := before.count + arguments.count;
    combined: [] string;

    combined.data = context.allocator.proc(.ALLOCATE, count * size_of(string), 0, null, context.allocator.data);
    combined.count = count;

    if !combined.data && count {
        context.assertion_failed(#location(), "add_linker_arguments: out of memory");

        return;
    }

    for before combined[it_index] = it;
    for arguments combined[before.count + it_index] = it;

    options.additional_linker_arguments = combined;
}

#scope_file

// Fills `settings` with the build's settings and returns true; false, leaving it as it is, outside
// jaic.
fill_build_settings :: (settings: *Build_Settings) -> bool #compiler "jaic_build_settings" #no_context {
    return false;
}

note_build_settings_applied :: () #compiler "jaic_build_settings_applied" #no_context {}
