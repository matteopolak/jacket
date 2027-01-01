//! Plugins, custom link steps and workspace output.
use std::process::Command;

use test_support::TempDir;
#[cfg(unix)]
use test_support::toolchain;

use super::{build_and_run, corpus_cases, exe_path, jaic, matches, repo_root};

/// `jaic file.jai +Name` writes the program the plugin's workspace compiled, to `-exe` or,
/// without it, next to the source under the source's name.
#[test]
fn plug_builds_the_plugin_workspace() {
    let dir = TempDir::new("native-plug");
    let source = test_support::plugin::write_program(&dir);
    let exe = dir.join("uses_plugin_exe");
    let _ = std::fs::remove_file(&exe);
    let build = jaic!()
        .arg(&source)
        .args(["-exe"])
        .arg(&exe)
        .arg("+Echo_Plugin")
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    assert_eq!(
        String::from_utf8_lossy(&build.stdout),
        "finished, typechecked: true\n"
    );
    let run = Command::new(&exe).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&run.stdout), "42\n");

    let default_exe = dir.join(if cfg!(windows) {
        "uses_plugin.exe"
    } else {
        "uses_plugin"
    });
    let _ = std::fs::remove_file(&default_exe);
    let build = jaic!().arg(&source).arg("+Echo_Plugin").output().unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let run = Command::new(&default_exe).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&run.stdout), "42\n");
}

/// A `#library,system,link_always "x"` declaration inside a static `#if` is linked although no foreign procedure names it.
#[cfg(target_os = "macos")]
#[test]
fn link_always_library_in_a_static_if_is_linked() {
    let dir = TempDir::new("native-link-always");
    let source = dir.join("link_always.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n#if true {\n    link_cxx :: #library,system,link_always \"libc++\";\n}\nmain :: () { print(\"ok\\n\"); }\n",
    )
    .unwrap();
    let output = build_and_run(&source, &dir, "link_always").unwrap();

    assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n");
    let libs = Command::new("otool")
        .arg("-L")
        .arg(dir.join("link_always"))
        .output()
        .unwrap();

    assert!(String::from_utf8_lossy(&libs.stdout).contains("libc++"));
}

/// A C++ function marked `#cpp_return_type_is_non_pod` returns even a small class (one `int`)
/// through the hidden result pointer, as C++ does for types with constructors. Found by
/// `tools/differential/jaic_diff.py`: the native build expected it in registers while the callee
/// wrote through x8.
#[test]
fn cpp_non_pod_return_uses_the_native_hidden_result_pointer() {
    let dir = TempDir::new("native-cpp-non-pod");
    let cpp = dir.join("small.cpp");

    std::fs::write(&cpp, "#ifdef _WIN32\n#define API __declspec(dllexport)\n#else\n#define API\n#endif\nstruct Small { int value; explicit Small(int v): value(v) {} Small(const Small& v): value(v.value) {} ~Small() {} };\nextern \"C\" API Small make_small(int value) { return Small(value); }\n").unwrap();
    let library = dir.join(if cfg!(windows) {
        "small.dll"
    } else if cfg!(target_os = "macos") {
        "libsmall.dylib"
    } else {
        "libsmall.so"
    });
    let mut cc = Command::new("clang++");

    cc.args(["-shared", "-Wno-return-type-c-linkage"]);

    if !cfg!(windows) {
        cc.arg("-fPIC");
    }

    let compiled = cc.arg(cpp).arg("-o").arg(&library).output().unwrap();

    assert!(
        compiled.status.success(),
        "{}",
        String::from_utf8_lossy(&compiled.stderr)
    );
    let source = dir.join("main.jai");

    std::fs::write(&source, "#import \"Basic\";\nlib :: #library \"small\";\nSmall :: struct { value: s32; }\nmake_small :: (value: s32) -> Small #foreign lib #cpp_return_type_is_non_pod;\nmain :: () { result := make_small(41); assert(result.value == 41); print(\"ok\\n\"); }\n").unwrap();

    for level in ["-O0", "-O2"] {
        let executable = exe_path(&dir, &format!("small{level}"));
        let build = jaic!()
            .arg(&source)
            .arg(level)
            .arg("-exe")
            .arg(&executable)
            .env("JAIC_NATIVE_LIBS", &dir)
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let output = Command::new(executable).output().unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        assert_eq!(output.stdout, b"ok\n");
    }
}

/// A `#compiler` primitive called from compiled code says why the program stops.
#[test]
fn compiler_primitive_at_run_time_explains_the_trap() {
    let dir = TempDir::new("native-compiler-primitive");
    let source = dir.join("primitive.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\n#import \"Compiler\";\nmain :: () {\n    print(\"before\\n\");\n    compiler_create_workspace(\"late\");\n    print(\"after\\n\");\n}\n",
    )
    .unwrap();
    let output = build_and_run(&source, &dir, "primitive").unwrap();

    assert!(!output.status.success());
    assert_eq!(String::from_utf8_lossy(&output.stdout), "before\n");
    assert!(
        String::from_utf8_lossy(&output.stderr)
            .contains("is a compiler primitive; it runs only at compile time"),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// `a -= b` in a loop of run-time length survives `-O2`: LLVM 22's runtime unroller recombined
/// the per-copy accumulators of a `sub` recurrence wrongly (llvm/llvm-project#201065, fixed in
/// LLVM 23.1.0), which jaic worked around until it moved to LLVM 23. Reduced from a
/// tools/differential/jaigen.py program.
#[test]
fn optimized_sub_recurrence_matches_the_interpreter() {
    let dir = TempDir::new("native-sub-recurrence");
    let case = corpus_cases()
        .into_iter()
        .find(|c| c.id == "unrolled-sub-reduction")
        .unwrap();
    let exe = exe_path(&dir, "unrolled-sub-reduction");
    let build = jaic!()
        .arg(&case.source)
        .args(["-O2", "-exe"])
        .arg(&exe)
        .current_dir(case.source.parent().unwrap())
        .output()
        .unwrap();

    assert!(
        build.status.success(),
        "{}",
        String::from_utf8_lossy(&build.stderr)
    );
    let output = Command::new(&exe).output().unwrap();

    assert!(
        matches(&case, &output),
        "stdout {:?}, expected {:?}",
        String::from_utf8_lossy(&output.stdout),
        case.stdout
    );
}

/// Builds the stdlib's native Debug helper (`libdeveloper_tools_debug`, gitignored) with
/// `tools/developer_checks/build_developer_debug.py` when it is missing; the error says why it
/// could not be built (no Python or C compiler).
fn ensure_debug_helper() -> Result<(), String> {
    let folder = repo_root().join("stdlib/Debug/debug-native");

    if ["dylib", "so", "a"].iter().any(|ext| {
        folder
            .join(format!("libdeveloper_tools_debug.{ext}"))
            .is_file()
    }) {
        return Ok(());
    }

    let script = repo_root().join("tools/developer_checks/build_developer_debug.py");

    match Command::new("python3").arg(script).output() {
        Ok(out) if out.status.success() => Ok(()),
        Ok(out) => Err(String::from_utf8_lossy(&out.stderr).trim().to_string()),
        Err(error) => Err(format!(
            "python3 could not be started ({error}); install Python 3"
        )),
    }
}

/// Compiled procedures keep frame records, so a frame-pointer stack walk (macOS libc
/// `backtrace`, behind Debug's `backtrace`) sees the callers. Without them it found no frames and
/// Native assertion failures retain stack information (independent compiler regression).
#[test]
fn backtrace_sees_compiled_callers() {
    if !cfg!(unix) {
        return;
    }

    if let Err(reason) = ensure_debug_helper() {
        test_support::toolchain::unavailable("the native Debug helper is not built", &reason);
        return;
    }

    let dir = TempDir::new("native-backtrace");
    let source = dir.join("backtrace.jai");

    std::fs::write(
        &source,
        "#import \"Basic\";\nDebug :: #import \"Debug\";\n\
         inner :: () -> int {\n    frames := Debug.backtrace();\n    n := frames.count;\n    Debug.free_backtrace(frames);\n    return n;\n}\n\
         outer :: () -> int {\n    return inner() + 1;\n}\n\
         main :: () {\n    print(\"%\\n\", ifx outer() > 3 then \"ok\" else \"short\");\n}\n",
    )
    .unwrap();

    for opt in ["-O0", "-O2"] {
        let exe = exe_path(&dir, &format!("backtrace{opt}"));
        let build = jaic!()
            .arg(&source)
            .args([opt, "-exe"])
            .arg(&exe)
            .output()
            .unwrap();

        assert!(
            build.status.success(),
            "{}",
            String::from_utf8_lossy(&build.stderr)
        );
        let output = Command::new(&exe).output().unwrap();

        assert_eq!(String::from_utf8_lossy(&output.stdout), "ok\n", "{opt}");
    }
}

/// `jaic -interp` writes what a metaprogram's workspace asks for, as `jaic` does: only the
/// top-level program is interpreted instead of compiled.
#[test]
fn run_writes_workspace_output() {
    let dir = TempDir::new("native-run-workspace-output");
    let source = dir.join("meta.jai");

    std::fs::write(
        &source,
        r##"#import "Basic";
#import "Compiler";
#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("target");
    options := get_build_options(w);
    options.output_type = .EXECUTABLE;
    options.output_executable_name = "target-prog";
    options.output_path = ".";
    set_build_options(options, w);
    add_build_string("#import \"Basic\";\nmain :: () { print(\"built\\n\"); }\n", w);
}
"##,
    )
    .unwrap();
    let output = jaic!()
        .arg("-interp")
        .arg(&source)
        .current_dir(&dir)
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    assert!(!stderr.contains("does not write"), "{stderr}");
    let exe = dir.join(if cfg!(windows) {
        "target-prog.exe"
    } else {
        "target-prog"
    });
    let ran = Command::new(&exe).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "built\n");
}

/// A metaprogram that adds linker arguments to a workspace with `set_build_options_dc` after
/// naming its output still gets the executable, written under that name and folder with the
/// platform's extension, by the time the workspace is complete. focus's build does this and then
/// edits `build_release/focus.exe`.
#[test]
fn linker_arguments_added_during_compile_keep_the_output() {
    let dir = TempDir::new("native-dc-keeps-output");
    let source = dir.join("meta.jai");
    let argument = if cfg!(windows) {
        "kernel32.lib"
    } else {
        "-lm"
    };

    std::fs::write(
        &source,
        format!(
            r##"#import "Basic";
#import "Compiler";
#import "File";
#run {{
    set_build_options_dc(.{{do_output = false}});
    options := get_build_options();
    options.output_executable_name = "prog";
    options.output_path = "outdir";
    make_directory_if_it_does_not_exist("outdir");
    w := compiler_create_workspace("prog");
    set_build_options(options, w);
    set_build_options_dc(.{{append_linker_arguments = .["{argument}"]}}, w);
    compiler_begin_intercept(w);
    add_build_string("#import \"Basic\";\nmain :: () {{ print(\"built\\n\"); }}\n", w);

    while true {{
        message := compiler_wait_for_message();
        if message.workspace != w continue;
        if message.kind == .COMPLETE break;
    }}

    compiler_end_intercept(w);
}}
"##
        ),
    )
    .unwrap();
    let output = jaic!().arg(&source).current_dir(&dir).output().unwrap();
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    let exe = dir.join("outdir").join(if cfg!(windows) {
        "prog.exe"
    } else {
        "prog"
    });

    assert!(exe.exists(), "{} was not written\n{stderr}", exe.display());
    let ran = Command::new(&exe).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "built\n");
}

/// A metaprogram that builds a workspace with `use_custom_link_command`, with `@LINK@` in place of
/// what it does on `READY_FOR_CUSTOM_LINK_COMMAND` and `@OPTIONS@` in place of more options.
#[cfg(unix)]
const CUSTOM_LINK: &str = r#"#import "Basic";
#import "Compiler";
#import "Process";

SOURCE :: #string END
#import "Basic";
P :: #import "POSIX";
libc :: #system_library "libc";
raise_signal :: (signal: s32) -> s32 #foreign libc "raise";
start :: () {
    print("started at start\n");
    if get_command_line_arguments().count > 1 {
        raise_signal(P.SIGSEGV);
    }
}
END

#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("prog");
    options := get_build_options(w);
    options.output_executable_name = "linked";
    options.output_path = "out";
    options.intermediate_path = "obj";
    options.use_custom_link_command = true;
    options.entry_point_name = "start";
    options.llvm_options.output_llvm_ir = true;
    @OPTIONS@
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string(SOURCE, w);
    while true {
        message := compiler_wait_for_message();
        if message.kind == .PHASE {
            phase := cast(*Message_Phase) message;
            if phase.phase == .READY_FOR_CUSTOM_LINK_COMMAND {
                print("objects %\n", phase.compiler_generated_object_files.count);
                args: [..] string;
                array_add(*args, "cc", "-o", phase.executable_name);
                array_add(*args, ..phase.compiler_generated_object_files);
                array_add(*args, ..phase.system_libraries);
                array_add(*args, ..phase.user_libraries);
                @LINK@
            }
            if phase.phase == .POST_WRITE_EXECUTABLE {
                print("written: failed %, linker exit code %\n", phase.executable_write_failed, phase.linker_exit_code);
            }
        }
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
}
"#;

/// With `use_custom_link_command` the metaprogram links the objects jaic wrote (to
/// `intermediate_path`, with the LLVM IR asked for) and says how its link went; a metaprogram
/// that never says, or whose linker fails, fails the build. The program starts in the procedure
/// `entry_point_name` names.
#[cfg(unix)]
#[test]
fn custom_link_command() {
    let units = Some("1");
    let linked = "result := run_command(..args); phase.linker_exit_code = result.exit_code; compiler_custom_link_command_is_complete(w);";
    let (dir, output) = build_custom_link("linked", linked, "", units);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "objects 1\nwritten: failed false, linker exit code 0\n"
    );
    assert!(dir.join("obj/linked.o").exists() && !dir.join("out/linked.o").exists());
    let ir = std::fs::read_to_string(dir.join("obj/linked.ll")).unwrap();

    // `enable_frame_pointers` (true unless set_optimization says otherwise) keeps every frame.
    assert!(ir.contains("\"frame-pointer\"=\"all\""), "{ir}");
    let ran = Command::new(dir.join("out/linked")).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "started at start\n");

    let (_, output) = build_custom_link("unlinked", "", "", units);
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        !output.status.success()
            && stderr.contains("error: the metaprogram did not link")
            && stderr.contains("and call `compiler_custom_link_command_is_complete(workspace)`"),
        "{stderr}"
    );

    let (_, output) = build_custom_link(
        "failed",
        "result := run_command(\"sh\", \"-c\", \"exit 3\"); phase.linker_exit_code = result.exit_code; compiler_custom_link_command_is_complete(w);",
        "",
        units,
    );
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(
        !output.status.success() && stderr.contains("failed with exit code 3"),
        "{stderr}"
    );
    assert!(
        String::from_utf8_lossy(&output.stdout)
            .ends_with("written: failed true, linker exit code 3\n")
    );
}

/// Builds `CUSTOM_LINK` as `meta.jai` in its own directory. `units` pins `-codegen_units`
/// for the build, so a test about the objects of one module does not depend on the environment.
#[cfg(unix)]
fn build_custom_link(
    name: &str,
    link: &str,
    options: &str,
    units: Option<&str>,
) -> (TempDir, std::process::Output) {
    let dir = TempDir::new(&format!("native-custom-link-{name}"));
    let source = CUSTOM_LINK
        .replace("@LINK@", link)
        .replace("@OPTIONS@", options);

    std::fs::write(dir.join("meta.jai"), source).unwrap();
    let mut command = jaic!();

    // Every caller reads the LLVM IR the metaprogram asks for.
    command
        .args(["-backend", "llvm", "meta.jai"])
        .current_dir(&dir);

    if let Some(units) = units {
        command.args(["-codegen_units", units]);
    }

    let output = command.output().unwrap();
    (dir, output)
}

/// A program divided into several codegen units (`-codegen_units 3`) hands the metaprogram
/// every object, which it links into a program that runs; the IR it asked for is written once per
/// unit, each file defining its own part.
#[cfg(unix)]
#[test]
fn custom_link_command_with_several_codegen_units() {
    let linked = "result := run_command(..args); phase.linker_exit_code = result.exit_code; compiler_custom_link_command_is_complete(w);";
    let (dir, output) = build_custom_link("split", linked, "", Some("3"));
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    assert_eq!(
        String::from_utf8_lossy(&output.stdout),
        "objects 3\nwritten: failed false, linker exit code 0\n"
    );

    for object in ["obj/linked.o", "obj/linked.o.1.o", "obj/linked.o.2.o"] {
        assert!(dir.join(object).exists(), "{object} is missing");
    }

    for ir in ["obj/linked.ll", "obj/linked.1.ll", "obj/linked.2.ll"] {
        let text = std::fs::read_to_string(dir.join(ir)).unwrap_or_else(|e| panic!("{ir}: {e}"));

        assert!(
            text.contains("\"frame-pointer\"=\"all\""),
            "{ir} has no function with the frame-pointer attribute"
        );
    }

    let ran = Command::new(dir.join("out/linked")).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&ran.stdout), "started at start\n");
}

/// A program that imports `Clipboard` without using it starts on a machine without X11. One that
/// uses it is linked with libX11, which only the C code behind `Clipboard` calls.
#[cfg(target_os = "linux")]
#[test]
fn only_a_program_that_uses_the_clipboard_needs_x11() {
    let dir = TempDir::new("native-clipboard-x11");

    for (name, main, needed) in [
        ("unused", "", false),
        ("used", "os_clipboard_set_text(\"copied\");", true),
    ] {
        let source = dir.join(format!("{name}.jai"));
        let exe = dir.join(name);

        std::fs::write(
            &source,
            format!("#import \"Clipboard\";\nmain :: () {{ {main} }}\n"),
        )
        .unwrap();
        let output = jaic!().arg(&source).arg("-exe").arg(&exe).output().unwrap();

        assert!(
            output.status.success(),
            "{name}: {}",
            String::from_utf8_lossy(&output.stderr)
        );
        let program = std::fs::read(&exe).unwrap();

        assert_eq!(
            program.windows(9).any(|bytes| bytes == b"libX11.so"),
            needed,
            "{name}"
        );
    }
}

/// `backtrace_on_crash` decides whether the program installs the crash handler, and
/// `minimum_os_version` is the oldest macOS the program says it runs on.
#[cfg(unix)]
#[test]
fn backtrace_on_crash_and_minimum_os_version() {
    for on in [true, false] {
        let name = if on {
            "crash-on"
        } else {
            "crash-off"
        };
        let dir = TempDir::new(&format!("native-{name}"));
        let options = format!(
            "options.use_custom_link_command = false; options.minimum_os_version = .{{12, 0}}; \
             options.backtrace_on_crash = .{};",
            if on {
                "ON"
            } else {
                "OFF"
            }
        );
        let source = CUSTOM_LINK
            .replace("@OPTIONS@", &options)
            .replace("@LINK@", "");

        std::fs::write(dir.join("meta.jai"), source).unwrap();
        let output = jaic!()
            .args(["meta.jai"])
            .current_dir(&dir)
            .output()
            .unwrap();

        assert!(
            output.status.success(),
            "{}",
            String::from_utf8_lossy(&output.stderr)
        );
        let exe = dir.join("out/linked");
        let crashed = Command::new(&exe).arg("crash").output().unwrap();

        assert!(!crashed.status.success());
        let stderr = String::from_utf8_lossy(&crashed.stderr);

        assert_eq!(stderr.contains("native stack:"), on, "{name}: {stderr}");

        if on {
            assert!(stderr.contains("crash signal"), "{name}: {stderr}");
            assert!(
                stderr
                    .lines()
                    .skip_while(|line| *line != "native stack:")
                    .skip(1)
                    .any(|line| line.contains("0x")),
                "{name}: no native frame addresses: {stderr}"
            );
        }

        if cfg!(target_os = "macos") {
            let load = Command::new("otool").arg("-l").arg(&exe).output().unwrap();
            let load = String::from_utf8_lossy(&load.stdout);

            assert!(load.contains("minos 12.0"), "{load}");
        }
    }
}

/// `compiler_add_library_search_directory` makes a `#library` in an unlisted directory load, for
/// compile-time calls and in `jaic -interp`. Unix only: the fixture is a shared library built with `cc`.
#[cfg(unix)]
#[test]
fn library_search_directory_added_by_a_metaprogram() {
    let fixture = repo_root().join("tests/compiler/native/library-search-dir");
    let dir = TempDir::new("native-library-search-dir");

    std::fs::create_dir_all(dir.join("lib")).unwrap();

    for name in ["probe.c", "probe.jai"] {
        std::fs::copy(fixture.join(name), dir.join(name)).unwrap();
    }

    let lib = if cfg!(target_os = "macos") {
        "lib/libsearchprobe.dylib"
    } else {
        "lib/libsearchprobe.so"
    };
    let Ok(built) = toolchain::command("cc")
        .args(["-shared", "-fPIC", "-o", lib, "probe.c"])
        .current_dir(&dir)
        .output()
    else {
        test_support::toolchain::unavailable(
            "no C compiler",
            "install `cc` (Debian: `apt install clang`)",
        );
        return;
    };

    assert!(built.status.success());
    let output = jaic!()
        .args(["-interp", "probe.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert_eq!(String::from_utf8_lossy(&output.stdout), "4242 4242\n");

    // The built program finds the library again at run time, without the loader's search path.
    let built = jaic!()
        .args(["probe.jai", "-exe", "probe"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        built.status.success(),
        "{}",
        String::from_utf8_lossy(&built.stderr)
    );

    let run = Command::new(dir.join("probe"))
        .current_dir(&dir)
        .env_remove("LD_LIBRARY_PATH")
        .env_remove("DYLD_LIBRARY_PATH")
        .output()
        .unwrap();

    assert_eq!(String::from_utf8_lossy(&run.stdout), "4242 4242\n");
}

/// `function_sections` puts each function of an ELF program in a `.text.<name>` section; an
/// object format without function sections takes the option and ignores it.
#[cfg(unix)]
#[test]
fn function_sections_name_a_section_per_function() {
    let link = "compiler_custom_link_command_is_complete(w);";
    let (dir, output) = build_custom_link(
        "sections-elf",
        link,
        "options.os_target = .LINUX; options.cpu_target = .X64; options.llvm_options.function_sections = true;",
        Some("1"),
    );
    let stderr = String::from_utf8_lossy(&output.stderr);

    assert!(output.status.success(), "{stderr}");
    let ir = std::fs::read_to_string(dir.join("obj/linked.ll")).unwrap();

    assert!(ir.contains("section \".text.start"), "{ir}");

    let (dir, output) = build_custom_link(
        "sections-plain",
        link,
        "options.os_target = .LINUX; options.cpu_target = .X64;",
        Some("1"),
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let ir = std::fs::read_to_string(dir.join("obj/linked.ll")).unwrap();

    assert!(!ir.contains("section \".text."), "{ir}");

    let (_, output) = build_custom_link(
        "sections-host",
        "result := run_command(..args); phase.linker_exit_code = result.exit_code; compiler_custom_link_command_is_complete(w);",
        "options.llvm_options.function_sections = true;",
        Some("1"),
    );

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
}

/// A metaprogram that builds a workspace and prints the `executable_name` of the write messages,
/// with `@OPTIONS@` in place of more options. It links nothing.
const REPORTED_NAME: &str = r#"#import "Basic";
#import "Compiler";

#run {
    set_build_options_dc(.{do_output = false});
    w := compiler_create_workspace("prog");
    options := get_build_options(w);
    options.output_executable_name = "prog";
    options.output_path = "out";
    options.use_custom_link_command = true;
    @OPTIONS@
    set_build_options(options, w);
    compiler_begin_intercept(w);
    add_build_string("main :: () {}", w);
    while true {
        message := compiler_wait_for_message();
        if message.workspace != w continue;
        if message.kind == .PHASE {
            phase := cast(*Message_Phase) message;
            if phase.phase == .PRE_WRITE_EXECUTABLE print("pre %\n", phase.executable_name);
            if phase.phase == .READY_FOR_CUSTOM_LINK_COMMAND {
                print("ready %\n", phase.executable_name);
                phase.linker_exit_code = 0;
                compiler_custom_link_command_is_complete(w);
            }
            if phase.phase == .POST_WRITE_EXECUTABLE print("post %\n", phase.executable_name);
        }
        if message.kind == .COMPLETE break;
    }
    compiler_end_intercept(w);
}
"#;

fn reported_names(options: &str) -> String {
    let dir = TempDir::new("native-reported-name");

    std::fs::write(
        dir.join("meta.jai"),
        REPORTED_NAME.replace("@OPTIONS@", options),
    )
    .unwrap();
    let output = jaic!()
        .args(["meta.jai"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    String::from_utf8_lossy(&output.stdout).replace('\\', "/")
}

/// The `executable_name` of the write messages is the file that gets written: `prog.exe` on
/// Windows, `prog` elsewhere, and as named when the metaprogram turns
/// `append_executable_filename_extension` off.
#[test]
fn write_messages_name_the_file_with_its_extension() {
    let written = if cfg!(windows) {
        "prog.exe"
    } else {
        "prog"
    };

    assert_eq!(
        reported_names(""),
        format!("pre out/{written}\nready out/{written}\npost out/{written}\n")
    );
    assert_eq!(
        reported_names("options.append_executable_filename_extension = false;"),
        "pre out/prog\nready out/prog\npost out/prog\n"
    );
}

/// The file a dynamic library workspace named `made` writes: the platform's shared library
/// extension is appended (`made.so`, `made.dylib`) with no `lib` prefix, as programs that load
/// the result by name expect.
#[cfg(unix)]
const MADE: &str = if cfg!(target_os = "macos") {
    "made.dylib"
} else {
    "made.so"
};

/// A metaprogram that builds `lib.jai` as the dynamic library `made`, then a program from
/// `main.jai` in a second workspace.
#[cfg(unix)]
const BUILD_LIBRARY_THEN_PROGRAM: &str = "#import \"Basic\";\n#import \"Compiler\";\n\n\
     build :: () {\n\
     \x20   w := compiler_create_workspace();\n\
     \x20   options := get_build_options(w);\n\
     \x20   options.output_type = .DYNAMIC_LIBRARY;\n\
     \x20   options.output_executable_name = \"made\";\n\
     \x20   set_build_options(options, w);\n\
     \x20   compiler_begin_intercept(w);\n\
     \x20   add_build_file(\"lib.jai\", w);\n\
     \x20   for 0..100000 {\n\
     \x20       message := compiler_wait_for_message();\n\
     \x20       if !message break;\n\
     \x20       if message.kind == .COMPLETE break;\n\
     \x20   }\n\
     \x20   compiler_end_intercept(w);\n\
     \x20   MAIN_WORKSPACE\n\
     \x20   set_build_options_dc(.{do_output = false});\n\
     }\n\n#run build();\n";

/// A workspace that asks for a dynamic library gets a shared object named `made.so` (`made.dylib`
/// on a Mac), built with the default (unoptimized) code generator: on Linux the unwind table
/// names the exported procedure without a position-dependent relocation, which a linker refuses
/// in a shared object.
#[cfg(unix)]
#[test]
fn a_dynamic_library_workspace_links_as_a_shared_object() {
    let dir = TempDir::new("native-dynamic-library");

    std::fs::write(
        dir.join("lib.jai"),
        "#program_export\nexported :: () -> s32 #no_context { return 42; }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("meta.jai"),
        BUILD_LIBRARY_THEN_PROGRAM.replace("MAIN_WORKSPACE\n", ""),
    )
    .unwrap();
    let output = jaic!()
        .args(["meta.jai", "-interp"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let library = std::fs::read(dir.join(MADE)).unwrap();

    if cfg!(target_os = "macos") {
        assert_eq!(&library[..4], &[0xcf, 0xfa, 0xed, 0xfe]);
    } else {
        assert_eq!(&library[..4], b"\x7fELF");
    }

    assert!(!dir.join("made").exists(), "the bare name is not written");
}

/// A later workspace links the library an earlier one built by its `#library` name, the way the
/// Way to Jai's dynamic library example does, and the program runs it.
#[cfg(unix)]
#[test]
fn a_later_workspace_links_the_dynamic_library_by_library_name() {
    let dir = TempDir::new("native-dynamic-library-link");

    std::fs::write(
        dir.join("lib.jai"),
        "#program_export\nlib_hello :: () #no_context { write_string(\"Hello Sailor!\\n\"); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("main.jai"),
        "made :: #library,no_static_library \"made\";\n\
         lib_hello :: () #no_context #elsewhere made;\n\n\
         main :: () { lib_hello(); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("meta.jai"),
        BUILD_LIBRARY_THEN_PROGRAM.replace(
            "MAIN_WORKSPACE",
            "w2 := compiler_create_workspace();\n\
             \x20   options2 := get_build_options(w2);\n\
             \x20   options2.output_executable_name = \"program\";\n\
             \x20   set_build_options(options2, w2);\n\
             \x20   add_build_file(\"main.jai\", w2);",
        ),
    )
    .unwrap();
    let output = jaic!()
        .args(["meta.jai", "-interp"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    let run = Command::new(dir.join("program")).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&run.stdout), "Hello Sailor!\n");
}

/// A static library named `alpha` is written as `alpha.a`, so a later workspace's
/// `#library "alpha"` finds it.
#[cfg(unix)]
#[test]
fn a_later_workspace_links_the_static_library_by_library_name() {
    let dir = TempDir::new("native-static-library-link");

    std::fs::write(
        dir.join("lib.jai"),
        "#program_export\nanswer :: () -> s32 #c_call { return 42; }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("main.jai"),
        "#import \"Basic\";\nalpha :: #library \"alpha\";\n\
         answer :: () -> s32 #foreign alpha;\n\n\
         main :: () { print(\"%\\n\", answer()); }\n",
    )
    .unwrap();
    std::fs::write(
        dir.join("meta.jai"),
        BUILD_LIBRARY_THEN_PROGRAM
            .replace(".DYNAMIC_LIBRARY", ".STATIC_LIBRARY")
            .replace("\"made\"", "\"alpha\"")
            .replace(
                "MAIN_WORKSPACE",
                "w2 := compiler_create_workspace();\n\
                 \x20   options2 := get_build_options(w2);\n\
                 \x20   options2.output_executable_name = \"program\";\n\
                 \x20   set_build_options(options2, w2);\n\
                 \x20   add_build_file(\"main.jai\", w2);",
            ),
    )
    .unwrap();
    let output = jaic!()
        .args(["meta.jai", "-interp"])
        .current_dir(&dir)
        .output()
        .unwrap();

    assert!(
        output.status.success(),
        "{}",
        String::from_utf8_lossy(&output.stderr)
    );
    assert!(dir.join("alpha.a").is_file());
    let run = Command::new(dir.join("program")).output().unwrap();

    assert_eq!(String::from_utf8_lossy(&run.stdout), "42\n");
}

/// A linker that succeeds without writing anything is an error, and an earlier build's program
/// stays.
#[cfg(unix)]
#[test]
fn a_linker_that_writes_no_output_is_an_error() {
    let dir = TempDir::new("native-silent-linker");
    let source = dir.join("a.jai");
    let exe = dir.join("o");

    std::fs::write(&source, "main :: () {}\n").unwrap();
    std::fs::write(&exe, "the earlier build").unwrap();
    let build = jaic!()
        .arg(&source)
        .arg("-exe")
        .arg(&exe)
        .args(["-linker", "true"])
        .output()
        .unwrap();
    let stderr = String::from_utf8_lossy(&build.stderr);

    assert!(!build.status.success(), "{stderr}");
    assert!(stderr.contains("the linker wrote no output"), "{stderr}");
    assert_eq!(std::fs::read(&exe).unwrap(), b"the earlier build");
    assert_eq!(
        std::fs::read_dir(dir.path())
            .unwrap()
            .filter(|e| {
                let name = e.as_ref().unwrap().file_name();

                name.to_string_lossy().starts_with(".jaic-link-")
            })
            .count(),
        0,
        "the private folder is removed"
    );
}

/// A `+Name` that cannot be used says which argument is wrong.
#[test]
fn plugin_argument_errors_name_the_argument() {
    let dir = TempDir::new("native-plugin-arguments");

    std::fs::create_dir(dir.join("modules")).unwrap();
    std::fs::write(
        dir.join("modules/Quiet.jai"),
        "#import \"Compiler\";\n#import \"Basic\";\n\
         get_plugin :: () -> *Metaprogram_Plugin { return New(Metaprogram_Plugin); }\n",
    )
    .unwrap();
    std::fs::write(dir.join("m.jai"), "main :: () {}\n").unwrap();

    for (arguments, message) in [
        (
            &["+Basic"][..],
            "`+Basic`: module `Basic` is not a plugin, as it has no `get_plugin`",
        ),
        (
            &["+Quiet", "bogus"],
            "`+Quiet` takes no options, but `bogus` follows it",
        ),
    ] {
        let build = jaic!()
            .arg("m.jai")
            .args(["-import_dir", "modules"])
            .args(arguments)
            .current_dir(dir.path())
            .output()
            .unwrap();
        let stderr = String::from_utf8_lossy(&build.stderr);

        assert!(!build.status.success(), "{stderr}");
        assert!(stderr.contains(message), "{stderr}");
    }
}

/// An output that is a link is written through, as the linker itself would, and one that is a
/// device or a pipe is written to and left as it is.
#[cfg(unix)]
#[test]
fn an_output_that_is_not_a_plain_file_is_not_replaced() {
    use std::os::unix::fs::{FileTypeExt, symlink};

    let dir = TempDir::new("native-output-links");

    std::fs::write(
        dir.join("a.jai"),
        "#import \"Basic\";\nmain :: () { print(\"ran\\n\"); }\n",
    )
    .unwrap();
    std::fs::create_dir(dir.join("real")).unwrap();
    std::fs::write(dir.join("real/old"), "the earlier build").unwrap();
    symlink("real/old", dir.join("to-file")).unwrap();
    symlink("real/new", dir.join("to-nothing")).unwrap();
    symlink("/dev/null", dir.join("to-device")).unwrap();
    let made = std::process::Command::new("mkfifo")
        .arg(dir.join("pipe"))
        .status()
        .unwrap();

    assert!(made.success());
    let build = |output: &str| {
        let out = jaic!()
            .arg("a.jai")
            .args(["-exe", output])
            .current_dir(dir.path())
            .output()
            .unwrap();

        (
            out.status.success(),
            String::from_utf8_lossy(&out.stderr).into_owned(),
        )
    };
    let kind = |name: &str| {
        std::fs::symlink_metadata(dir.join(name))
            .unwrap()
            .file_type()
    };

    for (link, target) in [("to-file", "real/old"), ("to-nothing", "real/new")] {
        let (ok, stderr) = build(link);

        assert!(ok, "{stderr}");
        assert!(kind(link).is_symlink(), "{link}");
        let ran = std::process::Command::new(dir.join(target))
            .output()
            .unwrap();

        assert_eq!(ran.stdout, b"ran\n", "{link}");
    }

    let (ok, stderr) = build("to-device");

    assert!(ok, "{stderr}");
    assert!(kind("to-device").is_symlink());
    // A reader, so a linker that opens the pipe to write does not wait for one.
    let pipe = dir.join("pipe");
    let reader = std::thread::spawn(move || std::fs::read(pipe));
    let (ok, stderr) = build("pipe");

    assert!(ok, "{stderr}");
    assert!(kind("pipe").is_fifo(), "the pipe was replaced");
    let written = reader.join().unwrap().unwrap();

    assert!(written.len() > 1000, "{} bytes", written.len());
}
