//! Builds a recipe's library with `CMake`, for a library whose configuration is found by its own
//! checks (SDL3).
//!
//! jacket writes a project that adds the source, puts the recipe's C files into its static and
//! shared targets, and runs the recipe's `CMake` script. The libraries it builds are copied into
//! the module under the names a unit build gives them.
use std::ffi::OsString;
use std::fmt::Write as _;
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic::target::{Target, TargetCpu, TargetOs};
use jaic_toolchain::package::Need;

use super::Fetched;
use super::compile::{Compilers, is_cxx, run};
use super::format::CMake;
use super::{Resolved, System};
use crate::prerequisite::{missing, spawn_error};

/// The command errors name.
const COMMAND: &str = "jacket dep sync";

/// The `CMake` a build runs, and what it says its version is.
#[derive(Debug)]
pub(super) struct Tool {
    program: PathBuf,
    pub(super) version: String,
}

impl Tool {
    /// `cmake` on `PATH`; on Windows also the one the Visual Studio build tools come with.
    pub(super) fn find(compilers: &Compilers) -> Result<Tool, String> {
        let mut program = PathBuf::from("cmake");
        let mut output = Command::new(&program).arg("--version").output();

        if output.is_err()
            && let Some(bundled) = compilers.bundled_cmake()
        {
            program = bundled;
            output = Command::new(&program).arg("--version").output();
        }

        let output = output.map_err(|e| {
            if e.kind() == std::io::ErrorKind::NotFound {
                missing(&Need::CMake, "cmake", COMMAND)
            } else {
                spawn_error(&e, &Need::CMake, "cmake", COMMAND)
            }
        })?;

        Ok(Tool {
            program,
            version: String::from_utf8_lossy(&output.stdout).into_owned(),
        })
    }
}

/// A path as `CMake` reads it inside a quoted argument.
fn quoted(path: &Path) -> String {
    path.to_string_lossy()
        .replace('\\', "/")
        .replace('"', "\\\"")
}

/// The project that builds `cmake`'s two targets of the source, with the C files `sources` in
/// both, `prelude` included before the source and `script` after it. With a `dll` name, for Windows, the shared library is built
/// under it: a DLL is loaded by the name it was linked with, so a library that needs this one finds
/// it only if the copy in the module has that name. It sees the source as `JACKET_SOURCE` and each of the
/// recipe's `[sources]` as `JACKET_SOURCE_<name>`.
fn project(
    cmake: &CMake,
    source: &Fetched,
    sources: &[PathBuf],
    prelude: Option<&Path>,
    script: Option<&Path>,
    dll: Option<&str>,
) -> String {
    let tree = &source.tree;
    let (fixed, shared) = (&cmake.static_target, &cmake.shared_target);
    let languages = if sources.iter().any(|unit| is_cxx(&unit.to_string_lossy())) {
        "C CXX"
    } else {
        "C"
    };
    let mut text = format!(
        "cmake_minimum_required(VERSION 3.18)\nproject(jacket_library {languages})\n\
         set(JACKET_SOURCE \"{tree}\")\n",
        tree = quoted(tree)
    );

    for (name, other) in &source.others {
        let _ = writeln!(text, "set(JACKET_SOURCE_{name} \"{}\")", quoted(other));
    }

    if let Some(prelude) = prelude {
        let _ = writeln!(text, "include(\"{}\")", quoted(prelude));
    }

    let added = match &cmake.folder {
        Some(folder) => tree.join(folder),
        None => tree.clone(),
    };
    let _ = writeln!(text, "add_subdirectory(\"{}\" library)", quoted(&added));

    if !sources.is_empty() {
        let files: Vec<String> = sources
            .iter()
            .map(|s| format!("\"{}\"", quoted(s)))
            .collect();
        let files = files.join(" ");

        // A precompiled header of the library's own does not fit a file that includes its API.
        let _ = writeln!(
            text,
            "set_source_files_properties({files} TARGET_DIRECTORY {fixed} {shared} PROPERTIES SKIP_PRECOMPILE_HEADERS ON)"
        );

        // The declarations name what these define, which a project that hides its symbols would keep from them.
        let _ = writeln!(
            text,
            "set_source_files_properties({files} TARGET_DIRECTORY {fixed} {shared} PROPERTIES COMPILE_OPTIONS \
             \"$<$<NOT:$<C_COMPILER_ID:MSVC>>:-fvisibility=default;-fno-visibility-inlines-hidden>\")"
        );

        for target in [fixed, shared] {
            let _ = writeln!(text, "target_sources({target} PRIVATE {files})");
        }
    }

    // The static library names no C runtime: the program that links it chooses one.
    let _ = writeln!(
        text,
        "if(MSVC)\n  target_compile_options({fixed} PRIVATE /Zl)\nendif()"
    );

    if let Some(script) = script {
        let _ = writeln!(text, "include(\"{}\")", quoted(script));
    }

    if let Some(dll) = dll {
        let _ = writeln!(
            text,
            "set_target_properties({shared} PROPERTIES PREFIX \"\" OUTPUT_NAME \"{dll}\")"
        );
    }

    // As the direct build links its shared library: see `Compilers::link`.
    let _ = writeln!(
        text,
        "if(UNIX AND NOT APPLE)\n  target_link_options({shared} PRIVATE -Wl,-Bsymbolic)\nendif()"
    );

    let _ = writeln!(
        text,
        "file(GENERATE OUTPUT \"${{CMAKE_BINARY_DIR}}/outputs.txt\" CONTENT \
         \"$<TARGET_FILE:{fixed}>\\n$<TARGET_FILE:{shared}>\\n$<TARGET_LINKER_FILE:{shared}>\\n\" \
         CONDITION \"$<CONFIG:Release>\")"
    );

    text
}

/// The end of what a failed step printed, which is where `CMake` and compilers say why, after
/// the first errors from before it: a parallel build goes on printing past the file that failed.
fn tail(error: String) -> String {
    let lines: Vec<&str> = error.lines().collect();
    let (before, end) = lines.split_at(lines.len().saturating_sub(60));
    let errors = before
        .iter()
        .filter(|l| l.contains(": error") || l.contains(": fatal error"))
        .take(10);

    errors.chain(end).copied().collect::<Vec<_>>().join("\n")
}

/// The configure arguments that build for `target`, another machine's than this one, with
/// `compilers`.
pub(super) fn cross_arguments(target: Target, compilers: &Compilers) -> Vec<OsString> {
    let system = match target.os {
        TargetOs::MacOS => "Darwin",
        TargetOs::Windows => "Windows",
        _ => "Linux",
    };
    let processor = match target.cpu {
        TargetCpu::Arm64 if target.os == TargetOs::MacOS => "arm64",
        TargetCpu::Arm64 => "aarch64",
        _ => "x86_64",
    };
    let mut arguments = vec![
        format!("-DCMAKE_SYSTEM_NAME={system}").into(),
        format!("-DCMAKE_SYSTEM_PROCESSOR={processor}").into(),
    ];

    if target.os == TargetOs::MacOS {
        arguments.push(format!("-DCMAKE_OSX_ARCHITECTURES={processor}").into());

        return arguments;
    }

    let Compilers::Cc {
        cc,
        cxx,
        ar,
    } = compilers
    else {
        return arguments;
    };
    let define = |name: &str, value: &std::ffi::OsStr| {
        let mut argument = OsString::from(format!("-D{name}="));

        argument.push(value);

        argument
    };
    let flags = cc.args.join(std::ffi::OsStr::new(" "));

    arguments.push(define("CMAKE_C_COMPILER", cc.program.as_os_str()));
    arguments.push(define("CMAKE_CXX_COMPILER", cxx.program.as_os_str()));
    arguments.push(define("CMAKE_AR", ar.as_os_str()));

    if !flags.is_empty() {
        for name in ["CMAKE_C_FLAGS", "CMAKE_CXX_FLAGS", "CMAKE_EXE_LINKER_FLAGS"] {
            arguments.push(define(name, &flags));
        }
    }

    arguments
}

/// One library to build with `CMake`.
pub(super) struct Job<'a> {
    pub tool: &'a Tool,
    pub resolved: &'a Resolved,
    pub cmake: &'a CMake,
    pub system: System,
    /// The unpacked sources.
    pub source: &'a Fetched,
    /// The C files that go into the library beside the source's own.
    pub sources: &'a [PathBuf],
    /// Where the libraries are written.
    pub folder: &'a Path,
    /// The configure arguments of another target, for which only the static one is built.
    pub cross: Option<&'a [OsString]>,
}

/// Writes the job's static library into its folder, and for this machine its shared one.
pub(super) fn build(job: &Job) -> Result<(), String> {
    // Short, because CMake's trees are deep and Windows limits a path's length.
    let work = std::env::temp_dir().join(format!(
        "jacket-{}-{}-{}",
        job.resolved.name,
        job.resolved.version,
        std::process::id()
    ));
    let result = build_in(job, &work);
    let _ = std::fs::remove_dir_all(&work);

    result
}

fn build_in(job: &Job, work: &Path) -> Result<(), String> {
    let &Job {
        tool,
        resolved,
        cmake,
        system,
        source,
        sources,
        folder,
        cross,
    } = job;
    let create =
        |dir: &Path| std::fs::create_dir_all(dir).map_err(|e| format!("{}: {e}", dir.display()));
    let builddir = work.join("build");

    create(&builddir)?;
    let prelude = cmake.prelude.as_ref().map(|name| folder.join(name));
    let script = cmake.script.as_ref().map(|name| folder.join(name));
    let file = work.join("CMakeLists.txt");

    let dll = (system == System::Windows).then(|| format!("lib{}", resolved.name));
    let text = project(
        cmake,
        source,
        sources,
        prelude.as_deref(),
        script.as_deref(),
        dll.as_deref(),
    );

    std::fs::write(&file, text).map_err(|e| format!("{}: {e}", file.display()))?;

    let mut configure = Command::new(&tool.program);

    configure.arg("-S").arg(work).arg("-B").arg(&builddir);
    configure.args([
        "-DCMAKE_BUILD_TYPE=Release",
        "-DCMAKE_POSITION_INDEPENDENT_CODE=ON",
    ]);

    if let Some(cross) = cross {
        configure.args(cross);
    } else if system == System::Windows {
        configure.arg("-DCMAKE_MSVC_RUNTIME_LIBRARY=MultiThreaded");

        // Visual Studio's generators, the default, take the CPU as `-A`; others refuse it.
        let chosen = jacket_config::env::CMAKE_GENERATOR.non_empty();

        if chosen.is_none_or(|g| g.to_string_lossy().starts_with("Visual Studio")) {
            let cpu = if cfg!(target_arch = "aarch64") {
                "ARM64"
            } else {
                "x64"
            };

            configure.args(["-A", cpu]);
        }
    }

    configure.args(&cmake.options);
    run(&mut configure, "configuring with CMake").map_err(tail)?;

    let jobs = crate::parallel::threads();
    let mut compile = Command::new(&tool.program);

    compile.arg("--build").arg(&builddir);
    compile.args(["--config", "Release", "--parallel", &jobs.to_string()]);

    if cross.is_some() {
        compile.args(["--target", &cmake.static_target]);
    }

    run(&mut compile, "building with CMake").map_err(tail)?;

    let outputs = builddir.join("outputs.txt");
    let text =
        std::fs::read_to_string(&outputs).map_err(|e| format!("{}: {e}", outputs.display()))?;
    let mut built = text.lines().map(PathBuf::from);
    let (Some(fixed), Some(shared), Some(linker)) = (built.next(), built.next(), built.next())
    else {
        return Err(format!("CMake named no libraries in {}", outputs.display()));
    };
    let name = &resolved.name;
    let copy = |from: &Path, to: PathBuf| {
        std::fs::copy(from, &to)
            .map(|_| ())
            .map_err(|e| format!("{}: {e}", from.display()))
    };
    // MinGW names its archives as the other systems do.
    let archive = fixed
        .extension()
        .map_or_default(|e| e.to_string_lossy().into_owned());
    let extension = match system {
        System::Macos => "dylib",
        System::Windows => "dll",
        _ => "so",
    };

    copy(&fixed, folder.join(format!("lib{name}.{archive}")))?;

    if cross.is_some() {
        return Ok(());
    }

    copy(&shared, folder.join(format!("lib{name}.{extension}")))?;

    if system == System::Windows {
        let import = folder.join("import");

        create(&import)?;
        copy(&linker, import.join(format!("lib{name}.lib")))?;
    }

    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_failed_build_keeps_the_errors_that_its_end_leaves_out() {
        let warnings = "a.h:1:1: warning: macro redefined\n".repeat(70);
        let error = "parser.cpp:2:3: error: no such name";
        let shown = tail(format!("{error}\n{warnings}make: *** Error 2"));

        assert!(shown.starts_with(error), "{shown}");
        assert!(shown.ends_with("make: *** Error 2"), "{shown}");
        assert_eq!(shown.lines().count(), 61);
    }

    #[test]
    fn the_project_in_a_folder_of_the_source_is_the_one_added() {
        let cmake = CMake {
            folder: Some("core".into()),
            ..CMake::default()
        };
        let source = Fetched {
            tree: "/src/x".into(),
            sha256: String::new(),
            others: Vec::new(),
            crates: None,
        };
        let text = project(&cmake, &source, &[], None, None, None);

        for expected in [
            "set(JACKET_SOURCE \"/src/x\")",
            "add_subdirectory(\"/src/x/core\" library)",
        ] {
            assert!(text.contains(expected), "{expected}\n{text}");
        }
    }

    #[test]
    fn the_project_adds_the_source_and_puts_the_c_files_into_both_libraries() {
        let cmake = CMake {
            static_target: "X-static".into(),
            shared_target: "X-shared".into(),
            options: Vec::new(),
            folder: None,
            prelude: None,
            script: None,
        };
        let text = project(
            &cmake,
            &Fetched {
                tree: "C:\\src\\x".into(),
                sha256: String::new(),
                others: vec![("headers".into(), "/h".into())],
                crates: None,
            },
            &[PathBuf::from("/m/extra.c")],
            Some(Path::new("/m/before.cmake")),
            Some(Path::new("/m/x.cmake")),
            Some("libx"),
        );

        for expected in [
            // The prelude is read before the source, whose `find_package` calls it can answer.
            "include(\"/m/before.cmake\")\nadd_subdirectory(\"C:/src/x\" library)",
            "set(JACKET_SOURCE_headers \"/h\")",
            "target_sources(X-static PRIVATE \"/m/extra.c\")",
            "target_sources(X-shared PRIVATE \"/m/extra.c\")",
            // What they define is the declarations' to name, so the shared library exports it even where the project
            // hides its own symbols.
            "set_source_files_properties(\"/m/extra.c\" TARGET_DIRECTORY X-static X-shared PROPERTIES COMPILE_OPTIONS \"$<$<NOT:$<C_COMPILER_ID:MSVC>>:-fvisibility=default;-fno-visibility-inlines-hidden>\")",
            "include(\"/m/x.cmake\")",
            "set_target_properties(X-shared PROPERTIES PREFIX \"\" OUTPUT_NAME \"libx\")",
            "$<TARGET_FILE:X-static>\\n$<TARGET_FILE:X-shared>",
            // A Visual Studio project has every configuration: one of them writes the file.
            "CONDITION \"$<CONFIG:Release>\"",
        ] {
            assert!(text.contains(expected), "{expected}\n{text}");
        }
    }
}
