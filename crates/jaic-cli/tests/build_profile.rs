//! `-build_settings`: jaic's generated metaprogram and `Default_Metaprogram` apply the profile to
//! the main file's workspace through `Extensions/Build_Profile`, a build metaprogram carries it
//! into the workspaces it creates with `apply_build_profile`, and a profile no output received is
//! a warning (`docs/tools/build-profiles.md`).
#![cfg(feature = "llvm")]
use std::env::consts::EXE_SUFFIX;
use std::path::Path;
use std::process::{Command, Output};

use test_support::TempDir;

const RELEASE: &str = r#"{ profile = "release", opt-level = 2, runtime-checks = false, debug-info = true, backend = "auto", jaic-flags = [] }"#;

/// A program whose cast fails its range check: with checks it stops, without them it prints the
/// low byte (44).
const NARROWING: &str = r#"#import "Basic";
big: s64 = 300;
main :: () { small := cast(u8) big; print("%\n", small); }
"#;

fn jaic(dir: &Path, args: &[&str]) -> Output {
    test_support::jaic!()
        .args(args)
        .current_dir(dir)
        .env("JAIC_PROGRESS", "plain")
        .env_remove("JACKET_PROJECT")
        .env_remove("JAIC_REPORT_EXE")
        .output()
        .unwrap()
}

fn succeeded(output: &Output) -> String {
    let stderr = String::from_utf8_lossy(&output.stderr).into_owned();

    assert!(
        output.status.success(),
        "{:?}: {stderr}",
        output.status.code()
    );
    stderr
}

fn run(exe: &Path) -> Output {
    Command::new(exe).output().unwrap()
}

#[test]
fn a_plain_program_gets_the_profile() {
    let dir = TempDir::new("build-profile-plain");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    let stderr = succeeded(&jaic(&dir, &["main.jai", "-build_settings", RELEASE]));

    assert!(stderr.contains("+ built optimized"), "{stderr}");
    let ran = run(&dir.join("main"));

    assert!(ran.status.success(), "{ran:?}");
    assert_eq!(String::from_utf8_lossy(&ran.stdout), "44\n");

    // Without a profile the same program keeps its checks.
    succeeded(&jaic(&dir, &["main.jai"]));
    assert!(!run(&dir.join("main")).status.success());
}

#[test]
fn command_line_flags_win_over_the_profile() {
    let dir = TempDir::new("build-profile-flags-win");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    let stderr = succeeded(&jaic(
        &dir,
        &["main.jai", "-build_settings", RELEASE, "-very_debug"],
    ));

    assert!(stderr.contains("+ built debug [unoptimized]"), "{stderr}");
    assert!(!run(&dir.join("main")).status.success());
}

/// A build metaprogram given as the main file is compiled with the profile too; the workspaces
/// it creates get the profile only through `apply_build_profile`.
#[test]
fn a_build_metaprogram_is_compiled_with_the_profile() {
    let dir = TempDir::new("build-profile-metaprogram");
    let build = r#"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    options := get_build_options();
    assert(options.llvm_options.bitcode_optimization_setting == .O2);
    assert(options.array_bounds_check == .OFF);
    assert(!options.stack_trace);
    created := get_build_options(compiler_create_workspace("unused"));
    assert(created.array_bounds_check == .ON);
}
"#;

    std::fs::write(dir.join("build.jai"), build).unwrap();
    succeeded(&jaic(&dir, &["build.jai", "-build_settings", RELEASE]));
}

/// `compiler_create_workspace` starts with a debug build's LLVM switches, which keep every call:
/// an optimized profile has to replace them, as `-O2` does on the command line.
#[test]
fn an_optimized_profile_lets_a_created_workspace_inline() {
    let dir = TempDir::new("build-profile-inlining");
    let build = r#"#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";
#run {
    set_build_options_dc(.{do_output = false});
    options := get_build_options(compiler_create_workspace("unused"));
    apply_build_profile(*options);
    llvm := options.llvm_options;
    assert(!llvm.disable_inlining);
    assert(llvm.enable_tail_calls);
    assert(llvm.enable_loop_unrolling);
    assert(llvm.enable_loop_vectorization);
}
"#;

    std::fs::write(dir.join("build.jai"), build).unwrap();
    succeeded(&jaic(&dir, &["build.jai", "-build_settings", RELEASE]));
}

#[test]
fn default_metaprogram_applies_the_profile_to_its_target() {
    let dir = TempDir::new("build-profile-default-metaprogram");

    std::fs::write(
        dir.join("meta.jai"),
        "D :: #import \"Default_Metaprogram\";\n#run,stallable D.build();\n",
    )
    .unwrap();
    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    let stderr = succeeded(&jaic(
        &dir,
        &[
            "meta.jai",
            "-build_settings",
            RELEASE,
            "-",
            "-no_check",
            "main.jai",
        ],
    ));

    assert!(!stderr.contains("warning"), "{stderr}");
    let ran = run(&dir.join("main"));

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "44\n", "{ran:?}");
}

/// A `build.jai` that compiles `main.jai` into `out/`, calling `apply_build_profile` when `apply`
/// says so. `after` runs on the options after that call.
fn builder(dir: &Path, apply: bool, after: &str) -> String {
    let out = dir.join("out");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    // An import the program does not use is a warning of its own, so each is written only when
    // something below reads it.
    let basic = if after.is_empty() {
        ""
    } else {
        "#import \"Basic\";"
    };
    let profile = if apply || !after.is_empty() {
        "#import \"Extensions/Build_Profile\";"
    } else {
        ""
    };

    format!(
        r#"{basic}
#import "Compiler";
{profile}
#run {{
    set_build_options_dc(.{{do_output = false}});
    w := compiler_create_workspace("program");
    options := get_build_options(w);
    options.output_path = {out:?};
    options.output_executable_name = "main";
    {apply}
    {after}
    set_build_options(options, w);
    add_build_file({main:?}, w);
}}
"#,
        out = out.to_str().unwrap(),
        main = dir.join("main.jai").to_str().unwrap(),
        apply = if apply {
            "apply_build_profile(*options);"
        } else {
            ""
        },
    )
}

#[test]
fn apply_build_profile_carries_the_profile_into_a_created_workspace() {
    let dir = TempDir::new("build-profile-apply");
    let check = r#"assert(options.llvm_options.bitcode_optimization_setting == .O2);
    assert(options.array_bounds_check == .OFF);
    assert(!options.stack_trace);
    settings := build_settings();
    assert(settings.profile == "release");
    assert(settings.opt_level == 2);
    assert(!settings.runtime_checks);"#;

    std::fs::write(dir.join("build.jai"), builder(&dir, true, check)).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai", "-build_settings", RELEASE]));

    assert!(!stderr.contains("warning"), "{stderr}");
    let ran = run(&dir.join("out/main"));

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "44\n", "{ran:?}");
}

#[test]
fn fields_the_metaprogram_sets_after_applying_win() {
    let dir = TempDir::new("build-profile-later-wins");
    let after = "options.cast_bounds_check = .FATAL;";

    std::fs::write(dir.join("build.jai"), builder(&dir, true, after)).unwrap();
    succeeded(&jaic(&dir, &["build.jai", "-build_settings", RELEASE]));
    assert!(!run(&dir.join("out/main")).status.success());
}

#[test]
fn the_profile_fills_the_output_folder() {
    let dir = TempDir::new("build-profile-output-path");
    let folder = dir.join("profile-out");
    let profile = format!(
        r#"{{ profile = "release", opt-level = 2, runtime-checks = false, output-path = {:?} }}"#,
        folder.to_str().unwrap()
    );

    std::fs::write(dir.join("build.jai"), builder(&dir, true, "")).unwrap();
    succeeded(&jaic(&dir, &["build.jai", "-build_settings", &profile]));
    assert!(folder.join(format!("main{EXE_SUFFIX}")).is_file());
}

/// Without `-build_settings` the settings are `debug`'s with jaic's flags in place, and no
/// profile name.
#[test]
fn the_flags_make_the_settings_without_a_profile() {
    let dir = TempDir::new("build-profile-none");
    let check = r#"settings := build_settings();
    assert(settings.profile == "");
    assert(settings.opt_level == 2 && !settings.runtime_checks);
    assert(options.llvm_options.bitcode_optimization_setting == .O2);
    assert(options.array_bounds_check == .OFF);"#;

    std::fs::write(dir.join("build.jai"), builder(&dir, true, check)).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai", "-o"]));

    assert!(!stderr.contains("warning"), "{stderr}");
    let plain = r#"settings := build_settings();
    assert(settings.profile == "" && settings.opt_level == 0 && settings.runtime_checks);"#;

    std::fs::write(dir.join("build.jai"), builder(&dir, true, plain)).unwrap();
    succeeded(&jaic(&dir, &["build.jai"]));
    // Flags a build metaprogram does not apply are a warning too.
    std::fs::write(dir.join("build.jai"), builder(&dir, false, "")).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai", "-o"]));

    assert!(
        stderr.contains("warning[unapplied-build-profile]: the build settings the command line chose reached no workspace that wrote output"),
        "{stderr}"
    );
}

/// A build that keeps the default settings compiles no settings prelude, so the main file's
/// workspace must start with the options `write_build_settings` would give it, and with the
/// command line's output folder. The prelude would write `O0` where a fresh workspace has
/// `UNSET`; both build unoptimized.
#[test]
fn default_settings_are_the_options_a_workspace_starts_with() {
    let dir = TempDir::new("build-profile-default-options");
    let source = r#"#import "Basic";
#import "Compiler";
Settings :: #import "Extensions/Build_Profile";
#run {
    o := get_build_options();
    w := o;
    Settings.apply_build_profile(*w);
    level := o.llvm_options.bitcode_optimization_setting;
    assert(level == .UNSET || level == .O0);
    assert(o.array_bounds_check == w.array_bounds_check && o.null_pointer_check == w.null_pointer_check);
    assert(o.cast_bounds_check == w.cast_bounds_check && o.arithmetic_overflow_check == w.arithmetic_overflow_check);
    assert(o.stack_trace == w.stack_trace && o.emit_debug_info == w.emit_debug_info);
    assert(o.additional_linker_arguments.count == w.additional_linker_arguments.count);
    print("%\n", o.output_path);
}
main :: () {}
"#;

    std::fs::write(dir.join("main.jai"), source).unwrap();
    let output = jaic(&dir, &["main.jai", "-exe", "out/app"]);
    let stderr = succeeded(&output);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(stdout.trim_end().ends_with("out"), "{stdout}{stderr}");
    assert!(dir.join(format!("out/app{EXE_SUFFIX}")).is_file());
}

/// Compile-time code keeps every runtime check; the settings turn them off in the written
/// program only.
#[test]
fn compile_time_code_keeps_its_checks() {
    let dir = TempDir::new("build-profile-compile-time-checks");
    let source = r#"#import "Basic";
big: s64 = 300;
#run { small := cast(u8) big; }
main :: () {}
"#;

    std::fs::write(dir.join("main.jai"), source).unwrap();
    let output = jaic(&dir, &["main.jai", "-build_settings", RELEASE]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert_eq!(output.status.code(), Some(1), "{stderr}");
    assert!(stderr.contains("cast"), "{stderr}");
}

#[test]
fn a_profile_no_output_received_is_a_warning() {
    let dir = TempDir::new("build-profile-unapplied");

    std::fs::write(dir.join("build.jai"), builder(&dir, false, "")).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai", "-build_settings", RELEASE]));

    assert!(
        stderr.contains("warning[unapplied-build-profile]: build profile `release` reached no workspace that wrote output"),
        "{stderr}"
    );
    assert!(
        stderr.contains("`apply_build_profile(*options)`"),
        "{stderr}"
    );
    assert!(stderr.contains("`Extensions/Build_Profile`"), "{stderr}");
    // The program was still written, with its checks on.
    assert!(!run(&dir.join("out/main")).status.success());

    let denied = jaic(
        &dir,
        &[
            "build.jai",
            "-build_settings",
            RELEASE,
            "-D",
            "unapplied-build-profile",
        ],
    );
    let stderr = String::from_utf8_lossy(&denied.stderr);

    assert_eq!(denied.status.code(), Some(1), "{stderr}");
    assert!(
        stderr.contains("error[unapplied-build-profile]"),
        "{stderr}"
    );
}

#[test]
fn a_profile_that_changes_nothing_needs_no_applying() {
    let dir = TempDir::new("build-profile-debug");
    let debug = r#"{ profile = "debug" }"#;

    std::fs::write(dir.join("build.jai"), builder(&dir, false, "")).unwrap();
    let stderr = succeeded(&jaic(&dir, &["build.jai", "-build_settings", debug]));

    assert!(!stderr.contains("warning"), "{stderr}");
}

/// A build program that keeps its own output already has the settings, and changes its options
/// with the module's procedures.
#[test]
fn a_build_program_that_writes_itself_has_the_settings() {
    let dir = TempDir::new("build-profile-simple");
    let source = r#"#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";
big: s64 = 300;
#run {
    options := get_build_options();
    assert(options.llvm_options.bitcode_optimization_setting == .O2);
    strip_symbols(*options);
    set_build_options(options);
}
main :: () { small := cast(u8) big; print("%\n", small); }
"#;

    std::fs::write(dir.join("main.jai"), source).unwrap();
    let stderr = succeeded(&jaic(&dir, &["main.jai", "-build_settings", RELEASE]));

    assert!(!stderr.contains("warning"), "{stderr}");
    let ran = run(&dir.join("main"));

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "44\n", "{ran:?}");
}

#[test]
fn a_malformed_profile_is_a_command_line_mistake() {
    let dir = TempDir::new("build-profile-malformed");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();

    for (profile, expected) in [
        ("release", "`-build_settings` takes a TOML inline table"),
        ("{ name = \"x\" }", "unknown field `name`"),
        (
            r#"{ profile = "x", opt-level = 9 }"#,
            "opt-level must be 0, 1, 2 or 3",
        ),
        (
            r#"{ profile = "x", inherits = "release" }"#,
            "unknown field `inherits`",
        ),
    ] {
        let output = jaic(&dir, &["main.jai", "-build_settings", profile]);
        let stderr = String::from_utf8_lossy(&output.stderr);

        assert_eq!(output.status.code(), Some(2), "{profile}: {stderr}");
        assert!(stderr.contains(expected), "{profile}: {stderr}");
    }
}

/// Windows keeps its debug information in a separate PDB, so the program's size says nothing
/// there.
#[cfg(not(windows))]
#[test]
fn strip_leaves_the_symbols_out() {
    let dir = TempDir::new("build-profile-strip");

    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    let size = |profile: &str, exe: &str| {
        succeeded(&jaic(
            &dir,
            &["main.jai", "-build_settings", profile, "-exe", exe],
        ));
        std::fs::metadata(dir.join(exe)).unwrap().len()
    };
    let kept = size(r#"{ profile = "kept" }"#, "kept");
    let stripped = size(r#"{ profile = "small", strip = true }"#, "small");

    assert!(stripped < kept, "{stripped} >= {kept}");
}

/// The folders in the options a metaprogram reads are still there after the settings prelude set
/// and freed its own copy of them, and the options can be handed to another workspace.
#[test]
fn the_import_path_read_after_the_settings_prelude_is_intact() {
    let dir = TempDir::new("build-profile-import-path");
    let build = r#"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    options := get_build_options();
    w := compiler_create_workspace("Other");
    set_build_options(options, w);
    print("folders: %\n", options.import_path.count);
    for options.import_path print("%\n", it);
}
"#;

    std::fs::write(dir.join("build.jai"), build).unwrap();
    let output = jaic(&dir, &["build.jai", "-build_settings", RELEASE]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "{output:?}");
    assert!(stdout.contains("folders: 2"), "{stdout}");
    assert!(stdout.contains("stdlib"), "{stdout}");
}

/// The files `build_program` is given start from the folder of the build program that calls it,
/// as they would for `add_build_file` written there.
#[test]
fn build_program_reads_relative_files_from_the_callers_folder() {
    let dir = TempDir::new("build-profile-relative");
    let out = dir.join("out");

    std::fs::create_dir_all(dir.join("app")).unwrap();
    std::fs::write(dir.join("app/main.jai"), NARROWING).unwrap();
    let build = format!(
        r#"#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";
#run {{
    set_build_options_dc(.{{do_output = false}});
    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_path = {out:?};
    options.output_executable_name = "main";
    assert(build_program(.["app/main.jai"], options));
}}
"#,
        out = out.to_str().unwrap(),
    );

    std::fs::write(dir.join("build.jai"), build).unwrap();
    succeeded(&jaic(&dir, &["build.jai", "-build_settings", RELEASE]));
    let ran = run(&out.join("main"));

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "44\n", "{ran:?}");
}

/// The `import` hook receives each import of the workspace, with the module's name.
#[test]
fn wait_for_build_passes_imports_to_their_hook() {
    let dir = TempDir::new("build-profile-import-hook");
    let build = r#"#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";

on_import :: (message: *Message_Import, data: *void) {
    if message.module_name == "Math" then (cast(*int) data).* += 1;
}

#run {
    set_build_options_dc(.{do_output = false});
    options := get_build_options();
    options.output_type = .NO_OUTPUT;
    seen := 0;
    assert(build_program(.["main.jai"], options, .{ data = *seen, import = on_import }));
    print("imports of Math: %\n", seen);
}
"#;

    std::fs::write(dir.join("main.jai"), "#import \"Math\";\nmain :: () {}\n").unwrap();
    std::fs::write(dir.join("build.jai"), build).unwrap();
    let output = jaic(&dir, &["build.jai"]);
    let stdout = String::from_utf8_lossy(&output.stdout);

    assert!(output.status.success(), "{output:?}");
    assert!(stdout.contains("imports of Math: 1"), "{stdout}");
}

/// `build_program` builds the program and `copy_next_to_output` puts a folder of assets next to
/// it.
#[test]
fn a_build_program_copies_its_assets_next_to_the_output() {
    let dir = TempDir::new("build-profile-helpers");
    let out = dir.join("out");

    std::fs::create_dir_all(dir.join("assets/sounds")).unwrap();
    std::fs::write(dir.join("assets/sounds/beep.wav"), "beep").unwrap();
    std::fs::write(dir.join("main.jai"), NARROWING).unwrap();
    let build = format!(
        r#"#import "Basic";
#import "Compiler";
#import "Extensions/Build_Profile";
#run {{
    set_build_options_dc(.{{do_output = false}});
    options := get_build_options();
    apply_build_profile(*options);
    options.output_type = .EXECUTABLE;
    options.output_path = {out:?};
    options.output_executable_name = "main";
    assert(build_program(.[{main:?}], options));
    assert(copy_next_to_output(options, {assets:?}));
    assert(!copy_next_to_output(options, "missing.txt", "x"));
}}
"#,
        out = out.to_str().unwrap(),
        main = dir.join("main.jai").to_str().unwrap(),
        assets = dir.join("assets").to_str().unwrap(),
    );

    std::fs::write(dir.join("build.jai"), build).unwrap();
    let output = jaic(&dir, &["build.jai", "-build_settings", RELEASE]);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(stderr.contains("Cannot copy 'missing.txt'"), "{stderr}");
    assert!(!stderr.contains("unapplied-build-profile"), "{stderr}");
    assert_eq!(
        std::fs::read_to_string(out.join("assets/sounds/beep.wav")).unwrap(),
        "beep"
    );
    let ran = run(&out.join("main"));

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "44\n", "{ran:?}");
}

/// An optimized build's settings prelude reads the options and sets them again, which must not
/// turn `-shared` back into an executable.
#[test]
fn an_optimized_shared_library_needs_no_main() {
    let dir = TempDir::new("build-profile-shared");
    let library = r#"#import "Basic";
#import "Compiler";
#run assert(get_build_options().output_type == .DYNAMIC_LIBRARY);
#program_export "answer"
answer :: () -> s32 #c_call { return 42; }
"#;

    std::fs::write(dir.join("lib.jai"), library).unwrap();

    for flag in ["-O2", "-o"] {
        succeeded(&jaic(&dir, &["lib.jai", "-shared", flag]));
    }

    succeeded(&jaic(
        &dir,
        &["lib.jai", "-shared", "-build_settings", RELEASE],
    ));
}
