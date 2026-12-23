//! What a build for one target needs from this machine: the headers libclang reads, and the
//! programs that compile the library. A missing piece is an error that says how to get it, and
//! the machine's own headers never stand in for another target's.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};

use jaic::target::{Target, TargetAbi, TargetCpu, TargetOs};
use jaic_toolchain::libclang::Libclang;
use jaic_toolchain::linker::{SysrootUse, find_linker, find_sysroot};
use jaic_toolchain::package::Need;
use jaic_toolchain::{Lookup, Missing, Overrides, System as ThisMachine, android, apple, pins};

use super::System;
use super::compile::{Compilers, Driver};

macro_rules! wasm_headers {
    ($($name:literal)*) => {
        [$((
            $name,
            include_str!(concat!("../../../../tools/native_libs/wasm/cxx/", $name)),
        )),*]
    };
}

/// The headers of the functions jaic's WebAssembly runtime defines, which stand for a C and a C++
/// library there. The stdlib's own WebAssembly libraries are built against the same files.
const WASM_HEADERS: [(&str, &str); 29] = wasm_headers!(
    "algorithm"
    "assert.h"
    "cassert"
    "cctype"
    "cerrno"
    "cfloat"
    "climits"
    "cmath"
    "cstdarg"
    "cstddef"
    "cstdint"
    "cstdio"
    "cstdlib"
    "cstring"
    "ctype.h"
    "errno.h"
    "functional"
    "initializer_list"
    "inttypes.h"
    "limits"
    "math.h"
    "memory"
    "new"
    "setjmp.h"
    "stdio.h"
    "stdlib.h"
    "string.h"
    "type_traits"
    "utility"
);

/// The exception and setjmp encoding jaic's WebAssembly output runs with
/// (docs/targets/wasm-target.md).
const WASM_FLAGS: [&str; 7] = [
    "-ffreestanding",
    "-nostdlibinc",
    "-mexception-handling",
    "-mllvm",
    "-wasm-enable-sjlj",
    "-mllvm",
    "-wasm-use-legacy-eh=true",
];

/// The C file every WebAssembly library is built with: what `setjmp` and `longjmp` become there. The linker
/// leaves it out of a program that does not jump.
const WASM_JUMPS: (&str, &str) = (
    "sjlj.c",
    include_str!("../../../../tools/native_libs/wasm/sjlj.c"),
);

/// The folder in `scratch` of the headers and the C file jacket carries for WebAssembly, named after their
/// contents, so that a build is keyed by them.
fn wasm_folder(scratch: &Path) -> PathBuf {
    let whole: String = WASM_HEADERS
        .iter()
        .chain([&WASM_JUMPS])
        .flat_map(|(name, text)| [*name, *text])
        .collect();

    scratch.join(format!(
        "libc-{}",
        &crate::sha256::hex_of(whole.as_bytes())[..12]
    ))
}

/// The recipe tables a build for `target` takes.
pub(crate) fn system_of(target: Target) -> Result<System, String> {
    Ok(match target.os {
        TargetOs::MacOS => System::Macos,
        TargetOs::Linux => System::Linux,
        TargetOs::Windows => System::Windows,
        TargetOs::IOS => System::Ios,
        TargetOs::Android => System::Android,
        TargetOs::Wasm => System::Wasm,
        TargetOs::None => return Err(format!("jacket builds no libraries for {target}")),
    })
}

/// The target of the machine jacket runs on, with the C compiler its programs are built with.
pub(crate) fn host() -> Target {
    jaic_toolchain::linker::host_target(&ThisMachine)
}

/// How `target` differs from the machine `lookup` searches, as the generator and the compilers
/// take it.
#[derive(Debug)]
pub(super) struct Headers {
    /// The arguments clang reads the target's headers with.
    pub args: Vec<String>,
    /// The folders it searches for them, in order.
    pub include: Vec<String>,
    /// The C files a library for the target is built with beside its own.
    pub units: Vec<PathBuf>,
}

fn lacks(target: Target, missing: &Missing) -> String {
    format!("the headers of {target} are not on this machine: {missing}")
}

fn need(lookup: &Lookup, what: String, need: Need) -> Missing {
    let manager = jaic_toolchain::package::PackageManager::detect(lookup);

    Missing::new(what, vec![need.note(lookup.host.os(), manager)])
}

fn text(path: &Path) -> String {
    path.to_string_lossy().into_owned()
}

/// The arguments that point clang at `target`'s system, without the list of folders.
/// `scratch` is a folder where headers jacket carries itself can be written.
fn system_arguments(
    lookup: &Lookup,
    target: Target,
    overrides: &Overrides,
    scratch: &Path,
) -> Result<Vec<String>, Missing> {
    let this = jaic_toolchain::linker::host_target(lookup.host);
    let mut args = vec![format!("--target={target}")];

    match target.os {
        TargetOs::MacOS => {
            if this.os != TargetOs::MacOS {
                return Err(need(lookup, "there is no macOS SDK".into(), Need::AppleSdk));
            }

            let sdk = apple::Xcode::find(lookup.host)?.sdk;

            args.extend(["-isysroot".into(), text(&sdk)]);
        }
        TargetOs::IOS => {
            if this.os != TargetOs::MacOS {
                return Err(need(lookup, "there is no iOS SDK".into(), Need::AppleSdk));
            }

            let sdk = apple::ios_sdk(lookup.host, target.is_ios_simulator())?;

            args.extend(["-isysroot".into(), text(&sdk)]);
        }
        TargetOs::Android => {
            let sysroot = android::find_ndk(lookup)?.sysroot();

            args.push(format!("--sysroot={}", text(&sysroot)));
        }
        TargetOs::Linux => {
            let native =
                this.os == TargetOs::Linux && this.cpu == target.cpu && this.abi == target.abi;

            if let Some(sysroot) = find_sysroot(lookup, target, overrides, SysrootUse::Link)? {
                if !native || overrides.sysroot.is_some() {
                    args.push(format!("--sysroot={}", text(&sysroot.program)));
                }
            } else if !native {
                // Debian's cross packages, which clang finds by itself.
                let installed = pins::gnu_triple(target).is_some_and(|gnu| {
                    this.os == TargetOs::Linux
                        && lookup
                            .host
                            .is_file(&Path::new("/usr").join(gnu).join("include/stdlib.h"))
                });

                if !installed {
                    return Err(need(
                        lookup,
                        format!("there is no Linux C library for {target}"),
                        Need::CrossLinux {
                            target,
                        },
                    ));
                }
            }
        }
        TargetOs::Windows if target.abi == TargetAbi::Msvc => {
            if this.os != TargetOs::Windows {
                return Err(Missing::new(
                    "there is no Windows SDK",
                    vec![format!(
                        "it comes with the Visual Studio build tools on Windows; build for {} here, \
                         whose headers come with MinGW-w64",
                        Target::windows(target.cpu, false)
                    )],
                ));
            }
        }
        TargetOs::Windows => {
            let driver = find_linker(lookup, Some(target), overrides)?;

            if jaic_toolchain::names::is_clang(&text(&driver.program)) {
                // llvm-mingw keeps the system beside its compiler's folder.
                let program = lookup
                    .host
                    .canonicalize(&driver.program)
                    .unwrap_or_else(|| driver.program.clone());

                if let Some(root) = program.parent().and_then(Path::parent) {
                    args.push(format!("--sysroot={}", text(root)));
                }
            } else {
                let said = lookup
                    .host
                    .run(&driver.program, &["-print-sysroot"])
                    .unwrap_or_default();

                if !said.trim().is_empty() {
                    args.push(format!("--sysroot={}", said.trim()));
                }
            }
        }
        TargetOs::Wasm => {
            let folder = wasm_folder(scratch);
            let fail =
                |e: std::io::Error| Missing::new(format!("{}: {e}", folder.display()), Vec::new());

            std::fs::create_dir_all(&folder).map_err(fail)?;

            for (name, header) in WASM_HEADERS.into_iter().chain([WASM_JUMPS]) {
                std::fs::write(folder.join(name), header).map_err(fail)?;
            }

            args.extend(WASM_FLAGS.map(String::from));
            args.extend(["-isystem".into(), text(&folder)]);
        }
        TargetOs::None => {
            return Err(Missing::new(
                format!("{target} is freestanding and has no system headers"),
                Vec::new(),
            ));
        }
    }

    Ok(args)
}

/// The folders `clang -E -v` says it searches for `<...>` headers, without the framework ones.
fn search_list(said: &str) -> Vec<String> {
    said.lines()
        .skip_while(|line| *line != "#include <...> search starts here:")
        .skip(1)
        .take_while(|line| *line != "End of search list.")
        .filter(|line| !line.ends_with(" (framework directory)"))
        .map(|line| line.trim().to_string())
        .collect()
}

/// How `libclang`'s clang reads `target`'s headers on this machine. For C++ headers (`cplusplus`) it
/// searches the C++ library's folders before the C library's.
pub(super) fn headers(
    libclang: &Libclang,
    target: Target,
    cplusplus: bool,
    overrides: &Overrides,
    scratch: &Path,
) -> Result<Headers, String> {
    let lookup = lookup();
    let args = system_arguments(&lookup, target, overrides, scratch)
        .map_err(|missing| lacks(target, &missing))?;
    let output = Command::new(&libclang.clang)
        .args(&args)
        .args([
            "-E",
            "-v",
            "-x",
            if cplusplus {
                "c++"
            } else {
                "c"
            },
            "-",
        ])
        .stdin(Stdio::null())
        .output()
        .map_err(|e| format!("could not run {}: {e}", libclang.clang.display()))?;
    let said = String::from_utf8_lossy(&output.stderr);
    let include = search_list(&said);

    if !output.status.success() || include.is_empty() {
        return Err(format!(
            "asking {} for the headers of {target} failed\n{}",
            libclang.clang.display(),
            said.trim()
        ));
    }

    let units = if target.is_wasm() {
        vec![wasm_folder(scratch).join(WASM_JUMPS.0)]
    } else {
        Vec::new()
    };

    Ok(Headers {
        args,
        include,
        units,
    })
}

/// How `target`'s headers are read when a recipe has its own in `folder`, which needs no SDK.
pub(super) fn own_headers(target: Target, folder: &Path) -> Headers {
    Headers {
        args: vec![
            format!("--target={target}"),
            "-nostdinc".into(),
            "-nostdinc++".into(),
        ],
        include: vec![text(folder)],
        units: Vec::new(),
    }
}

/// The targets of `system` that a release has declarations for when they are read and written the
/// same on every machine.
pub(super) fn targets(system: System) -> Vec<Target> {
    let triples: &[&str] = match system {
        System::Macos => &["aarch64-apple-macosx", "x86_64-apple-macosx"],
        System::Ios => &[
            "aarch64-apple-ios",
            "aarch64-apple-ios-simulator",
            "x86_64-apple-ios-simulator",
        ],
        System::Linux => &["aarch64-unknown-linux-gnu", "x86_64-unknown-linux-gnu"],
        System::Windows => &["aarch64-pc-windows-msvc", "x86_64-pc-windows-msvc"],
        System::Android => &["aarch64-linux-android", "x86_64-linux-android"],
        System::Wasm => &["wasm32-unknown-unknown", "wasm64-unknown-unknown"],
    };

    triples
        .iter()
        .filter_map(|t| Target::parse(t).ok())
        .collect()
}

/// A lookup of this machine that knows its LLVM installs.
pub(super) fn lookup() -> Lookup<'static> {
    Lookup::new(&ThisMachine)
        .with_llvm_bins(|| jacket_config::llvm::bin_dirs(None))
        .with_llvm_prefixes(|| jacket_config::llvm::prefixes(None))
}

/// The C++ driver that comes with the C driver `program` (`gcc` and `g++`, `clang` and
/// `clang++`, `cc` and `c++`).
fn cxx_of(program: &Path) -> PathBuf {
    let name = program
        .file_name()
        .map_or_default(|n| n.to_string_lossy().into_owned());
    let (stem, suffix) = name
        .strip_suffix(".exe")
        .map_or((name.as_str(), ""), |stem| (stem, ".exe"));
    let cxx = if let Some(prefix) = stem.strip_suffix("gcc") {
        format!("{prefix}g++")
    } else if let Some(prefix) = stem.strip_suffix("cc") {
        format!("{prefix}c++")
    } else {
        format!("{stem}++")
    };

    program.with_file_name(format!("{cxx}{suffix}"))
}

/// The programs that compile and archive a library for `target`, another machine's than the
/// one jacket runs on. `headers` are the arguments that point clang at its system.
pub(super) fn cross_compilers(
    target: Target,
    headers: &Headers,
    overrides: &Overrides,
) -> Result<Compilers, String> {
    let lookup = lookup();
    let fail = |missing: Missing| format!("no C compiler for {target}: {missing}");
    let llvm = |name: &str| {
        lookup.llvm_tool(name).ok_or_else(|| {
            fail(need(
                &lookup,
                format!("`{name}` was not found"),
                Need::Clang,
            ))
        })
    };
    let this = jaic_toolchain::linker::host_target(lookup.host);

    if target.abi == TargetAbi::Msvc && target.os == TargetOs::Windows {
        if this.os != TargetOs::Windows {
            return Err(fail(need(
                &lookup,
                "there is no MSVC".into(),
                Need::BuildTools,
            )));
        }

        let cpu = if target.cpu == TargetCpu::Arm64 {
            "arm64"
        } else {
            "x64"
        };

        return Compilers::msvc(cpu, jaic::c_runtime::discover::find_tool);
    }

    let (driver, arguments, archiver) = if target.is_wasm() {
        // The headers' arguments carry the target and the exception encoding.
        (
            llvm("clang")?,
            headers.args.iter().map(OsString::from).collect(),
            llvm("llvm-ar")?,
        )
    } else {
        let driver = find_linker(&lookup, Some(target), overrides).map_err(fail)?;
        let elf_elsewhere = matches!(target.os, TargetOs::Linux) && this.os != TargetOs::Linux;
        let archiver = if let Some(given) = &overrides.archiver {
            PathBuf::from(&given.value)
        } else if target.os == TargetOs::Android {
            android::find_ndk(&lookup)
                .map_err(fail)?
                .llvm
                .join("bin/llvm-ar")
        } else if elf_elsewhere {
            // Another system's `ar` writes no symbol index for these objects.
            llvm("llvm-ar")?
        } else {
            jaic_toolchain::linker::find_archiver(&lookup, Some(target), overrides)
                .map_err(fail)?
                .program
        };

        (driver.program, driver.args, archiver)
    };

    Ok(Compilers::Cc {
        cxx: Driver {
            program: cxx_of(&driver),
            args: arguments.clone(),
        },
        cc: Driver {
            program: driver,
            args: arguments,
        },
        ar: archiver,
    })
}

#[cfg(test)]
mod tests {
    use jaic_toolchain::testing::FakeHost;

    use super::*;

    fn arguments(host: &FakeHost, triple: &str) -> Result<Vec<String>, Missing> {
        system_arguments(
            &Lookup::new(host),
            Target::parse(triple).unwrap(),
            &Overrides::default(),
            Path::new("unused"),
        )
    }

    #[test]
    fn a_missing_system_says_how_to_get_it() {
        let mac = FakeHost::mac();
        let linux = FakeHost::debian();

        for (host, triple, expected) in [
            (&linux, "aarch64-apple-darwin", "on a Mac"),
            (&linux, "aarch64-apple-ios16.0", "on a Mac"),
            (&mac, "aarch64-linux-android24", "ANDROID_NDK_HOME"),
            (&mac, "x86_64-pc-windows-msvc", "x86_64-pc-windows-gnu"),
            (&mac, "x86_64-pc-windows-gnu", "mingw"),
            (
                &mac,
                "aarch64-unknown-linux-gnu",
                "toolchain add aarch64-unknown-linux-gnu",
            ),
        ] {
            let error = arguments(host, triple).unwrap_err().to_string();

            assert!(error.contains(expected), "{triple}: {error}");
        }
    }

    #[test]
    fn a_fetched_sysroot_and_debians_cross_packages_are_another_cpus_headers() {
        let mut mac = FakeHost::mac();

        mac.dir("/cache/mac/jacket/toolchains/aarch64-unknown-linux-gnu/sysroot/usr");

        assert!(
            arguments(&mac, "aarch64-unknown-linux-gnu")
                .unwrap()
                .iter()
                .any(|a| a.starts_with("--sysroot=")),
        );

        let mut linux = FakeHost::debian();

        linux.file("/usr/aarch64-linux-gnu/include/stdlib.h");

        assert_eq!(
            arguments(&linux, "aarch64-unknown-linux-gnu").unwrap(),
            ["--target=aarch64-unknown-linux-gnu"]
        );
        assert_eq!(
            arguments(&linux, "x86_64-unknown-linux-gnu").unwrap(),
            ["--target=x86_64-unknown-linux-gnu"]
        );
    }

    #[test]
    fn the_search_list_leaves_frameworks_out() {
        let said = "#include \"...\" search starts here:\n#include <...> search starts here:\n \
                    /a/include\n /S/Frameworks (framework directory)\n /b\nEnd of search list.\n";

        assert_eq!(search_list(said), ["/a/include", "/b"]);
    }

    #[test]
    fn each_c_driver_has_its_cpp_driver() {
        for (cc, cxx) in [
            ("/usr/bin/cc", "/usr/bin/c++"),
            ("/b/x86_64-w64-mingw32-gcc", "/b/x86_64-w64-mingw32-g++"),
            ("/n/clang", "/n/clang++"),
            (
                "/b/x86_64-w64-mingw32-gcc.exe",
                "/b/x86_64-w64-mingw32-g++.exe",
            ),
        ] {
            assert_eq!(cxx_of(Path::new(cc)), Path::new(cxx));
        }
    }
}
