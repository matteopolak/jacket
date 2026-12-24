//! Compiles a recipe's library with this system's C compiler: `cc`, `c++` and `ar`, or on
//! Windows Microsoft's `cl.exe`, `lib.exe` and `link.exe`.
//!
//! On macOS and Linux the module holds `lib<name>.a` and the shared library. On Windows it holds
//! the static `lib<name>.lib`, `lib<name>.dll` for compile-time runs, and the DLL's import
//! library under `import/`, where it does not stand for the static one. A build for another
//! target holds the static library only.
use std::collections::BTreeSet;
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use jacket_config::env;
use jaic::c_runtime::discover::{self, Tool};
use jaic_toolchain::package::Need;

use super::build::INLINE;
use super::exports;
use super::{Fetched, Needed, Resolved, System};
use crate::parallel;
use crate::prerequisite::{missing, spawn_error};
use crate::staging::remove;

/// The command errors name.
const COMMAND: &str = "jacket dep sync";

/// A compiler driver with the arguments that point it at its target.
#[derive(Debug)]
pub(super) struct Driver {
    pub program: PathBuf,
    pub args: Vec<OsString>,
}

impl Driver {
    fn command(&self) -> Command {
        let mut command = Command::new(&self.program);

        command.args(&self.args);

        command
    }
}

/// Has `command` build for the oldest macOS that the library runs on, `minimum`, when `set`, the value of
/// `MACOSX_DEPLOYMENT_TARGET`, asks for an older one. Without a value the SDK's version is built for.
fn for_macos(command: &mut Command, minimum: Option<&str>, set: Option<&str>) {
    // The compiler reports a value that is no version.
    if let (Some(minimum), Some(set)) = (minimum, set)
        && let (Some(oldest), Some(asked)) = (numbers(minimum), numbers(set))
        && asked < oldest
    {
        command.env(env::MACOSX_DEPLOYMENT_TARGET.name, minimum);
    }
}

/// The numbers of a macOS version such as `10.15`.
pub(super) fn numbers(version: &str) -> Option<Vec<u32>> {
    version.split('.').map(|part| part.parse().ok()).collect()
}

/// The compilers of one target.
pub(super) enum Compilers {
    Cc {
        cc: Driver,
        cxx: Driver,
        ar: PathBuf,
    },
    Msvc {
        cl: Tool,
        lib: Tool,
        link: Tool,
    },
}

/// What `cl.exe` is told for every unit: optimised, the static C runtime without naming it in the
/// object (the program that links the library chooses it), and no warnings about code that is
/// not the user's.
const MSVC_FLAGS: [&str; 7] = [
    "/nologo",
    "/c",
    "/O2",
    "/MT",
    "/Zl",
    "/w",
    "/D_CRT_SECURE_NO_WARNINGS",
];

/// The way from the folder `from` to the folder `to`, both full paths, with `/` between its parts. It
/// holds wherever the two are moved together, and says nothing of the machine that built them.
fn relative(from: &Path, to: &Path) -> String {
    let shared = from
        .components()
        .zip(to.components())
        .take_while(|(a, b)| a == b)
        .count();
    let up = from.components().skip(shared).map(|_| "..".to_string());
    let down = to
        .components()
        .skip(shared)
        .map(|part| part.as_os_str().to_string_lossy().into_owned());

    up.chain(down).collect::<Vec<_>>().join("/")
}

/// Where a shared library in `folder` looks for the libraries at `needed`, each as what follows the
/// loader's name for that folder: where they were built, their module folders beside its own (as a
/// release holds them), and `folder` itself. Each once, since macOS refuses a library that lists a
/// folder twice.
fn search_paths(folder: &Path, needed: &[PathBuf]) -> Vec<String> {
    let mut paths = Vec::new();

    for to in needed.iter().filter_map(|library| library.parent()) {
        paths.push(format!("/{}", relative(folder, to)));

        if let Some(module) = to.file_name() {
            paths.push(format!("/../{}", module.to_string_lossy()));
        }
    }

    if !needed.is_empty() {
        paths.push(String::new());
    }

    let mut seen = BTreeSet::new();

    paths.retain(|path| seen.insert(path.clone()));
    paths
}

impl Compilers {
    /// The compilers of `system`, which is the one jacket runs on.
    pub(super) fn find(system: System) -> Result<Compilers, String> {
        if system != System::Windows {
            let driver = |program: &str| Driver {
                program: program.into(),
                args: Vec::new(),
            };

            return Ok(Compilers::Cc {
                cc: driver("cc"),
                cxx: driver("c++"),
                ar: "ar".into(),
            });
        }

        let cpu = if cfg!(target_arch = "aarch64") {
            "arm64"
        } else {
            "x64"
        };
        Self::msvc(cpu, discover::find_tool)
    }

    /// Microsoft's tools for `cpu`, as `find` locates each.
    pub(super) fn msvc(
        cpu: &str,
        find: impl Fn(&str, &str) -> Option<Tool>,
    ) -> Result<Compilers, String> {
        let tool =
            |name: &str| find(name, cpu).ok_or_else(|| missing(&Need::BuildTools, name, COMMAND));

        Ok(Compilers::Msvc {
            cl: tool("cl.exe")?,
            lib: tool("lib.exe")?,
            link: tool("link.exe")?,
        })
    }

    /// What the compilers say their versions are, which a build's cache key holds; `cpp` when
    /// the build has C++ units, so that a C library needs no C++ compiler.
    pub(super) fn version(&self, cpp: bool) -> Result<String, String> {
        match self {
            Compilers::Cc {
                cc,
                cxx,
                ..
            } => {
                let said = |driver: &Driver| {
                    let program = driver.program.to_string_lossy();
                    let arguments: Vec<_> =
                        driver.args.iter().map(|a| a.to_string_lossy()).collect();

                    Ok::<_, String>(format!("{}{}", version_of(&program)?, arguments.join(" ")))
                };

                let mut versions = said(cc)?;

                if cpp {
                    versions.push_str(&said(cxx)?);
                }

                Ok(versions)
            }
            // `cl` with nothing to compile prints its version and target on stderr.
            Compilers::Msvc {
                cl, ..
            } => {
                let output = tool(cl)
                    .output()
                    .map_err(|e| spawn_error(&e, &Need::BuildTools, "cl.exe", COMMAND))?;

                Ok(String::from_utf8_lossy(&output.stderr).into_owned())
            }
        }
    }

    /// The command that compiles `unit` of the source `tree` into `object`.
    fn compile(
        &self,
        resolved: &Resolved,
        system: System,
        source: &Fetched,
        unit: &str,
        object: &Path,
    ) -> Command {
        let build = &resolved.build;
        let cxx = is_cxx(unit);
        let mut command;
        let (include, define);

        match self {
            Compilers::Cc {
                cc,
                cxx: cpp,
                ..
            } => {
                command = if cxx {
                    cpp.command()
                } else {
                    cc.command()
                };

                // WebAssembly modules are not position independent.
                if system != System::Wasm {
                    command.arg("-fPIC");
                }

                command.args(["-O2", "-w"]);
                (include, define) = ("-I", "-D");

                if cxx {
                    // Without exceptions and RTTI a program needs little of the C++ runtime.
                    command.args([
                        "-std=c++14",
                        "-fno-exceptions",
                        "-fno-rtti",
                        "-fno-threadsafe-statics",
                    ]);
                }
            }
            Compilers::Msvc {
                cl, ..
            } => {
                command = tool(cl);
                command.args(MSVC_FLAGS);
                (include, define) = ("/I", "/D");

                if cxx {
                    command.args(["/std:c++14", "/EHs-c-", "/GR-", "/Zc:threadSafeInit-"]);
                }
            }
        }

        if cxx {
            command.args(&build.cxxflags);
        }

        // First, so that a header of the recipe's can stand for one of the library's.
        if !build.headers.is_empty() {
            command.arg(include).arg(source.place("@recipe"));
        }

        command.arg(include).arg(&source.tree);

        for folder in &build.include {
            command.arg(include).arg(source.place(folder));
        }

        command.args(build.defines.iter().map(|d| format!("{define}{d}")));

        for header in &build.forced_includes {
            match self {
                Compilers::Cc {
                    ..
                } => command.arg("-include").arg(header),
                Compilers::Msvc {
                    ..
                } => command.arg(format!("/FI{header}")),
            };
        }

        command.args(&build.cflags);

        if let Some(flags) = build.unit_flags.get(unit) {
            command.args(flags);
        }

        if matches!(self, Compilers::Cc { .. }) {
            command.arg("-c").arg(source.place(unit));
            command.arg("-o").arg(object);
        } else {
            command.arg(flag("/Fo", object)).arg(source.place(unit));
        }

        if system == System::Macos {
            let set = env::MACOSX_DEPLOYMENT_TARGET.get();

            for_macos(&mut command, build.minimum_macos.as_deref(), set.as_deref());
        }

        command
    }

    /// The arguments that name `objects` to the archiver and the linker: for Microsoft's tools a file in `folder` that
    /// lists them, because Windows runs no command of more than 32,767 characters.
    fn arguments(&self, objects: &[PathBuf], folder: &Path) -> Result<Vec<OsString>, String> {
        if matches!(self, Compilers::Cc { .. }) {
            return Ok(objects.iter().map(OsString::from).collect());
        }

        let list = folder.join("objects.rsp");

        std::fs::write(&list, response_file(objects)?)
            .map_err(|e| format!("{}: {e}", list.display()))?;

        Ok(vec![flag("@", &list)])
    }

    /// The command that puts `objects` into the static library of `name` in `folder`.
    fn archive(&self, name: &str, folder: &Path, objects: &[OsString]) -> Command {
        let mut command;

        match self {
            Compilers::Cc {
                ar, ..
            } => {
                command = Command::new(ar);
                command.arg("rcs").arg(folder.join(format!("lib{name}.a")));
            }
            Compilers::Msvc {
                lib, ..
            } => {
                command = tool(lib);
                command.arg("/nologo");
                command.arg(flag("/OUT:", &folder.join(format!("lib{name}.lib"))));
            }
        }

        command.args(objects);

        command
    }

    /// The command that links `objects` into the shared library in `folder`.
    fn link(
        &self,
        resolved: &Resolved,
        system: System,
        folder: &Path,
        objects: &[OsString],
        exported: Option<&Path>,
        needs: &[Needed],
    ) -> Command {
        let build = &resolved.build;
        let name = &resolved.name;
        let mut command;

        match self {
            Compilers::Cc {
                cc,
                cxx: cpp,
                ..
            } => {
                let cxx = resolved.has_cxx();
                let extension = if system == System::Macos {
                    "dylib"
                } else {
                    "so"
                };
                let shared = format!("lib{name}.{extension}");

                command = if cxx {
                    cpp.command()
                } else {
                    cc.command()
                };
                command.arg("-shared").arg("-o").arg(folder.join(&shared));
                command.args(objects);
                command.args(needs.iter().map(|need| need.shared(extension)));

                // A module that does not load what the library was linked to, such as `HarfBuzz/Core`,
                // leaves the loader to find it.
                let origin = if system == System::Macos {
                    "@loader_path"
                } else {
                    "$ORIGIN"
                };
                let needed: Vec<PathBuf> =
                    needs.iter().map(|need| need.shared(extension)).collect();

                for path in search_paths(folder, &needed) {
                    command.arg(format!("-Wl,-rpath,{origin}{path}"));
                }

                command.arg("-lm");
                command.args(build.libraries.iter().map(|l| format!("-l{l}")));

                for framework in &build.frameworks {
                    command.args(["-framework", framework]);
                }

                if let Some(list) = exported {
                    let option = if system == System::Macos {
                        "-Wl,-exported_symbols_list,"
                    } else {
                        "-Wl,--version-script="
                    };

                    command.arg(flag(option, list));
                }

                if system == System::Macos {
                    // Programs find it through their rpath, not the folder it was built in.
                    command.arg(format!("-Wl,-install_name,@rpath/{shared}"));

                    let set = env::MACOSX_DEPLOYMENT_TARGET.get();

                    for_macos(&mut command, build.minimum_macos.as_deref(), set.as_deref());
                } else {
                    // A library linked to this one finds it by this name when it is loaded already.
                    command.arg(format!("-Wl,-soname,{shared}"));
                    // Its own calls stay its own: the process that loads it (the compiler, running
                    // the program) may already hold another copy, such as the system's libzstd.
                    command.arg("-Wl,-Bsymbolic");
                }
            }
            Compilers::Msvc {
                link, ..
            } => {
                command = tool(link);
                command.args(["/nologo", "/DLL"]);
                command.arg(flag("/OUT:", &folder.join(format!("lib{name}.dll"))));
                command.arg(flag("/IMPLIB:", &import_library(name, folder)));

                if let Some(list) = exported {
                    command.arg(flag("/DEF:", list));
                }

                command
                    .args(objects)
                    .arg(jaic::c_runtime::MSVC_STATIC_RUNTIME);
                command.args(needs.iter().map(Needed::import_library));
                command.args(build.libraries.iter().map(|l| format!("{l}.lib")));

                // A module without a group, such as `HarfBuzz/Core`, does not load what only that
                // group needs, so the DLL asks for it at the first call that does.
                let late: Vec<String> = resolved
                    .bindings
                    .groups
                    .iter()
                    .filter(|group| !group.without.is_empty())
                    .flat_map(|group| &group.dependencies)
                    .map(|need| format!("/DELAYLOAD:lib{need}.dll"))
                    .collect();

                if !late.is_empty() {
                    command.args(late).arg("delayimp.lib");
                }
            }
        }

        command
    }

    /// The `cmake.exe` the Visual Studio build tools install beside their compiler.
    pub(super) fn bundled_cmake(&self) -> Option<PathBuf> {
        let Compilers::Msvc {
            cl, ..
        } = self
        else {
            return None;
        };

        cl.program.ancestors().find_map(|root| {
            let cmake =
                root.join("Common7/IDE/CommonExtensions/Microsoft/CMake/CMake/bin/cmake.exe");

            cmake.is_file().then_some(cmake)
        })
    }

    /// Compiles the units of `resolved` and the C files `extra` into `folder`, `jobs` at a time. The objects are in the
    /// order of the units, and the error is that of the first unit that fails, whichever finishes first.
    fn objects(
        &self,
        resolved: &Resolved,
        source: &Fetched,
        extra: &[PathBuf],
        system: System,
        folder: &Path,
        jobs: usize,
    ) -> Result<Vec<PathBuf>, String> {
        let extension = match self {
            Compilers::Cc {
                ..
            } => "o",
            Compilers::Msvc {
                ..
            } => "obj",
        };
        // A unit is relative to the source; a file of the recipe's has its whole path.
        let extra = extra.iter().map(|path| path.to_string_lossy().into_owned());
        let units: Vec<String> = resolved.build.units.iter().cloned().chain(extra).collect();

        parallel::try_map(&units, jobs, |number, unit| {
            let file = Path::new(unit)
                .file_name()
                .map_or_else(String::new, |n| n.to_string_lossy().into_owned());
            let object = folder.join(format!("{number}-{file}.{extension}"));

            run(
                &mut self.compile(resolved, system, source, unit, &object),
                &format!("compiling {unit}"),
            )?;

            Ok(object)
        })
    }

    /// Writes the static library of `resolved`, compiled from `tree` and the C files `extra`,
    /// into `folder`, and with `shared` also the shared one, linked to those libraries.
    pub(super) fn build(
        &self,
        resolved: &Resolved,
        source: &Fetched,
        extra: &[PathBuf],
        system: System,
        folder: &Path,
        shared: Option<&[Needed]>,
    ) -> Result<(), String> {
        let objects_dir = folder.join("objects");

        if matches!(self, Compilers::Msvc { .. }) {
            create(&folder.join("import"))?;
        }

        create(&objects_dir)?;
        let objects = self.objects(
            resolved,
            source,
            extra,
            system,
            &objects_dir,
            parallel::threads(),
        )?;

        // The objects of the recipe's own C files, which the declarations are read from too. What the unit for inline
        // functions defines is the library's, for the prefixes to say.
        let own: Vec<PathBuf> = objects[resolved.build.units.len()..]
            .iter()
            .zip(extra)
            .filter(|(_, file)| file.file_name().is_none_or(|name| name != INLINE))
            .map(|(object, _)| object.clone())
            .collect();

        let arguments = self.arguments(&objects, &objects_dir)?;

        run(
            &mut self.archive(&resolved.name, folder, &arguments),
            "archiving",
        )?;

        // Code that runs at compile time loads it, which only the machine's own target can do.
        if let Some(needs) = shared {
            let exported = if resolved.build.exports.is_empty() {
                None
            } else {
                let list = objects_dir.join("exports");
                let names = exports::names(resolved, &objects, &own)?;

                std::fs::write(&list, exports::list(system, &names))
                    .map_err(|e| format!("{}: {e}", list.display()))?;
                // `link` reads a module definition only by this name.
                let named = list.with_extension("def");

                std::fs::rename(&list, &named).map_err(|e| format!("{}: {e}", named.display()))?;

                Some(named)
            };

            run(
                &mut self.link(
                    resolved,
                    system,
                    folder,
                    &arguments,
                    exported.as_deref(),
                    needs,
                ),
                "linking",
            )?;

            if matches!(self, Compilers::Msvc { .. }) {
                finish_import_library(&resolved.name, folder)?;
            }
        }

        remove(&objects_dir)
    }
}

fn create(folder: &Path) -> Result<(), String> {
    std::fs::create_dir_all(folder).map_err(|e| format!("{}: {e}", folder.display()))
}

/// The import library of the DLL of `name`.
pub(super) fn import_library(name: &str, folder: &Path) -> PathBuf {
    folder.join("import").join(format!("lib{name}.lib"))
}

/// Refuses a DLL that exports nothing, for which `link` succeeds and writes no import library, and
/// removes the export file `link` writes beside that library, which no program links.
fn finish_import_library(name: &str, folder: &Path) -> Result<(), String> {
    let library = import_library(name, folder);

    if !library.is_file() {
        return Err(format!(
            "lib{name}.dll exports nothing: name the prefixes of the library's functions in `build.exports`"
        ));
    }

    let exports = library.with_extension("exp");

    match std::fs::remove_file(&exports) {
        Err(e) if e.kind() != std::io::ErrorKind::NotFound => {
            Err(format!("{}: {e}", exports.display()))
        }
        _ => Ok(()),
    }
}

pub(super) fn is_cxx(unit: &str) -> bool {
    Path::new(unit)
        .extension()
        .is_some_and(|e| e == "cpp" || e == "cc")
}

/// A command of `tool` with the variables its installation needs.
fn tool(tool: &Tool) -> Command {
    let mut command = Command::new(&tool.program);

    command.envs(tool.env.iter().map(|(name, value)| (name, value)));

    command
}

/// An option of MSVC's that carries its path in the same argument.
fn flag(option: &str, path: &Path) -> std::ffi::OsString {
    let mut argument = std::ffi::OsString::from(option);

    argument.push(path);

    argument
}

/// The text of a file that lists `paths` for Microsoft's tools, one in quotes on each line. They read a name that is
/// not ASCII only from UTF-16 with a byte order mark.
#[allow(
    clippy::disallowed_methods,
    reason = "the file is UTF-16 with the low byte first on every host"
)]
fn response_file(paths: &[PathBuf]) -> Result<Vec<u8>, String> {
    let mut text = String::from('\u{feff}');

    for path in paths {
        let path = path
            .to_str()
            .ok_or_else(|| format!("{}: the path is not valid Unicode", path.display()))?;

        text.push_str(&format!("\"{path}\"\r\n"));
    }

    Ok(text.encode_utf16().flat_map(u16::to_le_bytes).collect())
}

/// What `program --version` prints, or the error for the compiler missing.
pub(super) fn version_of(program: &str) -> Result<String, String> {
    let output = Command::new(program)
        .arg("--version")
        .output()
        .map_err(|e| spawn_error(&e, &Need::CDriver, program, COMMAND))?;

    if !output.status.success() {
        return Err(format!("`{program} --version` failed"));
    }

    Ok(String::from_utf8_lossy(&output.stdout).into_owned())
}

/// Runs `command`, which `what` names in an error.
pub(super) fn run(command: &mut Command, what: &str) -> Result<(), String> {
    let program = command.get_program().to_string_lossy().into_owned();
    // In English, whatever the system's language, because `packages::note` reads what is said.
    // `LC_ALL` is for gcc and clang, `VSLANG` for Microsoft's tools.
    let output = command
        .env("LC_ALL", "C")
        .env("VSLANG", "1033")
        .output()
        .map_err(|e| spawn_error(&e, &Need::CDriver, &program, COMMAND))?;

    if output.status.success() {
        return Ok(());
    }

    // Microsoft's tools report errors on stdout.
    Err(format!(
        "{what} failed\n{}{}",
        String::from_utf8_lossy(&output.stdout),
        String::from_utf8_lossy(&output.stderr).trim()
    ))
}

#[cfg(test)]
mod tests {
    use test_support::TempDir;

    use super::*;
    use crate::recipe::Recipe;

    fn arguments(command: &Command) -> Vec<String> {
        command
            .get_args()
            .map(|a| a.to_string_lossy().replace('\\', "/"))
            .collect()
    }

    fn msvc() -> Compilers {
        let tool = |name: &str| Tool {
            program: name.into(),
            env: Vec::new(),
        };

        Compilers::Msvc {
            cl: tool("cl.exe"),
            lib: tool("lib.exe"),
            link: tool("link.exe"),
        }
    }

    #[test]
    fn a_library_is_not_built_for_a_macos_older_than_its_own_oldest() {
        let built_for = |minimum, set| {
            let mut command = Command::new("cc");

            for_macos(&mut command, minimum, set);
            command
                .get_envs()
                .find_map(|(_, value)| value.map(|v| v.to_string_lossy().into_owned()))
        };

        assert_eq!(
            built_for(Some("10.15"), Some("10.12")).as_deref(),
            Some("10.15")
        );
        assert_eq!(built_for(Some("10.15"), Some("10.15")), None);
        assert_eq!(built_for(Some("10.15"), Some("11.0")), None);
        assert_eq!(built_for(Some("10.15"), None), None);
        assert_eq!(built_for(None, Some("10.12")), None);
        assert_eq!(built_for(Some("10.15"), Some("old")), None);
    }

    #[test]
    fn a_minimum_macos_that_is_no_version_is_an_error() {
        let resolve = |minimum: &str| {
            let text = format!(
                "module = \"Small\"\n[source]\ntag = \"v{{version}}\"\nurl = \"https://example.com/{{tag}}.tar.gz\"\n\
                 root = \"small\"\n[bindings]\nheaders = [\"small.h\"]\nlibrary = \"libsmall\"\n\
                 [build]\nunits = [\"a.c\"]\n[build.macos]\nminimum-macos = \"{minimum}\"\n"
            );

            Recipe::parse("small", &text, &[])
                .and_then(|recipe| recipe.resolve("1.0", System::Macos).map(|_| ()))
        };

        resolve("10.15").unwrap();

        let error = resolve("catalina").unwrap_err();

        assert!(
            error.contains("`build.minimum-macos` is `catalina`"),
            "{error}"
        );
    }

    #[test]
    fn a_dll_leaves_its_import_library_and_not_its_export_file() {
        let folder = TempDir::new("import-library");

        folder.write("import/libsmall.lib", "");
        folder.write("import/libsmall.exp", "");
        finish_import_library("small", &folder).unwrap();
        assert!(folder.join("import/libsmall.lib").is_file());
        assert!(!folder.join("import/libsmall.exp").exists());
        finish_import_library("small", &folder).unwrap();
    }

    #[test]
    fn a_dll_that_exports_nothing_is_an_error() {
        let folder = TempDir::new("recipe-exports-nothing");
        let error = finish_import_library("small", folder.path()).unwrap_err();

        assert!(
            error.contains("libsmall.dll exports nothing") && error.contains("`build.exports`"),
            "{error}"
        );

        let import = import_library("small", folder.path());

        std::fs::create_dir_all(import.parent().unwrap()).unwrap();
        std::fs::write(&import, "").unwrap();
        finish_import_library("small", folder.path()).unwrap();
    }

    #[test]
    fn msvc_builds_a_static_library_and_a_dll_that_exports() {
        let raylib = Recipe::shipped("raylib")
            .unwrap()
            .resolve("6.2", System::Windows)
            .unwrap();
        let compilers = msvc();
        let compile = arguments(&compilers.compile(
            &raylib,
            System::Windows,
            &Fetched {
                tree: "tree".into(),
                sha256: String::new(),
                others: Vec::new(),
                crates: None,
            },
            "src/rcore.c",
            Path::new("out/rcore.obj"),
        ));

        for expected in [
            "/c",
            "/MT",
            "/DPLATFORM_DESKTOP",
            "/DBUILD_LIBTYPE_SHARED",
            "tree/src",
            "/Foout/rcore.obj",
        ] {
            assert!(compile.iter().any(|a| a == expected), "{compile:?}");
        }

        let archive = arguments(&compilers.archive("raylib", Path::new("out"), &[]));

        assert_eq!(archive, ["/nologo", "/OUT:out/libraylib.lib"]);
        let link =
            arguments(&compilers.link(&raylib, System::Windows, Path::new("out"), &[], None, &[]));

        for expected in [
            "/DLL",
            "/OUT:out/libraylib.dll",
            "/IMPLIB:out/import/libraylib.lib",
            "gdi32.lib",
        ] {
            assert!(link.iter().any(|a| a == expected), "{link:?}");
        }
    }

    #[test]
    #[allow(
        clippy::disallowed_methods,
        reason = "the file is UTF-16 with the low byte first on every host"
    )]
    fn msvc_reads_the_objects_from_a_file_however_many_there_are() {
        let folder = TempDir::new("recipe-objects");
        let objects: Vec<PathBuf> = (0..1000)
            .map(|n| folder.join(format!("with space/{n}-ü.c.obj")))
            .collect();
        let given = msvc().arguments(&objects, folder.path()).unwrap();
        let length: usize = arguments(&msvc().archive("small", folder.path(), &given))
            .iter()
            .map(String::len)
            .sum();

        assert!(length < 32_767, "{length} characters");

        let list = std::fs::read(folder.join("objects.rsp")).unwrap();
        let units: Vec<u16> = list
            .as_chunks::<2>()
            .0
            .iter()
            .map(|pair| u16::from_le_bytes(*pair))
            .collect();
        let text = String::from_utf16(&units).unwrap();
        let listed: Vec<PathBuf> = text
            .strip_prefix('\u{feff}')
            .unwrap()
            .lines()
            .map(|line| line.trim_matches('"').into())
            .collect();

        assert_eq!(given, [flag("@", &folder.join("objects.rsp"))]);
        assert_eq!(listed, objects);
    }

    /// The first units take the longest, so that at four jobs a later one finishes before them.
    #[test]
    fn the_objects_and_the_error_do_not_depend_on_the_jobs() {
        let folder = TempDir::new("recipe-jobs");
        let lines = |number: usize| (8 - number) * 100;
        let unit = |number: usize, text: &str| {
            let functions: String = (0..lines(number))
                .map(|line| format!("int f{number}_{line}(int x) {{ return x * {line}; }}\n"))
                .collect();

            folder.write(&format!("u{number}.c"), format!("{functions}{text}"));
        };
        let units: Vec<String> = (0..8).map(|n| format!("\"u{n}.c\"")).collect();
        let recipe = Recipe::parse(
            "small",
            &format!(
                "module = \"Small\"\n[source]\ntag = \"v{{version}}\"\n\
                 url = \"https://example.com/{{tag}}/{{version}}.tar.gz\"\nroot = \"small\"\n\
                 [bindings]\nheaders = [\"small.h\"]\nlibrary = \"libsmall\"\n\
                 [build]\nunits = [{}]\n",
                units.join(", ")
            ),
            &[],
        )
        .unwrap();
        let system = System::host();
        let resolved = recipe.resolve("1.0", system).unwrap();
        let compilers = Compilers::find(system).unwrap();
        let source = Fetched {
            tree: folder.path().into(),
            sha256: String::new(),
            others: Vec::new(),
            crates: None,
        };
        let compile = |jobs: usize| {
            let out = folder.path().join(format!("out-{jobs}"));

            create(&out).unwrap();

            compilers
                .objects(&resolved, &source, &[], system, &out, jobs)
                .map(|objects| {
                    let names = objects
                        .iter()
                        .map(|object| object.file_name().unwrap().to_owned());

                    assert!(objects.iter().all(|object| object.is_file()));
                    names.collect::<Vec<_>>()
                })
        };

        for number in 0..8 {
            unit(number, "");
        }

        assert_eq!(compile(1).unwrap(), compile(4).unwrap());

        // Unit 3 fails long after unit 6.
        unit(3, "#error third\n");
        unit(6, "#error sixth\n");

        for jobs in [1, 4, 8] {
            let error = compile(jobs).unwrap_err();

            assert!(
                error.starts_with("compiling u3.c failed"),
                "{jobs} jobs: {error}"
            );
        }
    }

    #[test]
    fn a_dependency_is_reached_from_the_library_by_a_relative_path() {
        let from = Path::new("/cache/builds/harfbuzz/1/a-staging/Extensions/Bindings/HarfBuzz");
        let to = Path::new("/cache/builds/freetype/2/b/Extensions/Bindings/FreeType");

        assert_eq!(
            relative(from, to),
            "../../../../../../freetype/2/b/Extensions/Bindings/FreeType"
        );
    }

    #[test]
    fn a_library_of_a_release_reaches_its_dependency_in_the_module_folder_beside_its_own() {
        let folder = Path::new("/cache/a/Extensions/Bindings/HarfBuzz");
        let needed = [PathBuf::from(
            "/cache/b/Extensions/Bindings/FreeType/libfreetype.so",
        )];

        assert_eq!(
            search_paths(folder, &needed),
            [
                "/../../../../b/Extensions/Bindings/FreeType",
                "/../FreeType",
                ""
            ]
        );
    }
}
