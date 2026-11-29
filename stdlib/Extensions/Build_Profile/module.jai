// The build profile a build was started with (`jacket build --release`, `jaic -build_profile`),
// for a metaprogram that compiles the program in a workspace of its own.
//
// jaic gives the profile's settings to the top-level program only when that program writes
// output itself. A metaprogram turns its own output off, so the workspace it creates starts from
// the default settings until it calls [apply_build_profile]. [build_profile] reads the profile's
// name and settings. A build that never gives the profile to a workspace that writes output ends
// with the `unapplied-build-profile` warning.
//
// ```jai,ignore
// #import "Compiler";
// #import "Extensions/Build_Profile";
//
// #run {
//     set_build_options_dc(.{do_output = false});
//     w := compiler_create_workspace("program");
//     options := get_build_options(w);
//     options.output_executable_name = "game";
//     apply_build_profile(*options);
//     set_build_options(options, w);
//     add_build_file("main.jai", w);
// }
// ```

#import "Compiler";

// The code generator a profile asks for. It holds for the whole build, so [apply_build_profile]
// leaves it to jaic.
Profile_Backend :: enum u8 {
    AUTO; // Cranelift for an unoptimized workspace, LLVM for an optimized one
    LLVM;
    CRANELIFT;
}

// A build profile as jacket resolved it: the values of its `[profile.NAME]` keys, with the
// command line's own flags (`-O3`, `-no_debug_info`) in place of the settings they choose.
Build_Profile :: struct {
    name: string; // empty when the build was given no profile
    opt_level: s64; // 0 to 3
    runtime_checks := true; // bounds, null-pointer, overflow and cast checks, and stack traces
    debug_info := true;
    backend: Profile_Backend;
    jaic_flags: [] string; // the profile's `jaic-flags`, already on jaic's command line
    output_path: string; // the folder the program goes to; empty when none was given
    intermediate_path: string; // the folder for its object files; empty when none was given
}

// Returns the profile the build was given. Without one, `name` is empty and the settings are
// the defaults a new workspace has.
//
// Compile-time only: call it from `#run` code or a metaprogram. The strings belong to the
// compiler and live for the whole build.
//
// ```jai
// LEVEL :: #run build_profile().opt_level;
// assert(LEVEL >= 0 && LEVEL <= 3);
// ```
build_profile :: () -> Build_Profile {
    profile: Build_Profile;

    fill_build_profile(*profile);
    return profile;
}

// Writes the build profile's settings into `options`: the optimization level, the runtime checks
// and stack traces, the debug information and, when the profile names them, `output_path` and
// `intermediate_path`. Counts as the profile reaching a workspace, so the build ends without the
// `unapplied-build-profile` warning.
//
// Call it before setting the fields the metaprogram decides itself: a field written after it
// wins. Without a profile it changes nothing.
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
    profile := build_profile();

    if profile.name == "" return;

    LEVELS :: Llvm_Bitcode_Optimization_Setting.[.O0, .O1, .O2, .O3];

    options.llvm_options.bitcode_optimization_setting = LEVELS[profile.opt_level];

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

    if profile.output_path options.output_path = profile.output_path;
    if profile.intermediate_path options.intermediate_path = profile.intermediate_path;

    note_build_profile_applied();
}

#scope_file

// Fills `profile` and returns true when the build has one; false, leaving it as it is, when not.
fill_build_profile :: (profile: *Build_Profile) -> bool #compiler "jaic_build_profile" #no_context {
    return false;
}

note_build_profile_applied :: () #compiler "jaic_build_profile_applied" #no_context {}
