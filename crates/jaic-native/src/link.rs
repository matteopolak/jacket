//! The link driver and its inputs.
use std::ffi::OsString;
use std::path::{Path, PathBuf};
use std::process::Command;

use jaic::c_runtime::{Driver, Linker, Toolchain};
use jaic::ir::Library;
use jaic::target::Target as BuildTarget;
use jaic_toolchain::Overrides;
use jaic_toolchain::linker::{find_linker, find_sanitizer_driver};
use jaic_toolchain::lookup::Lookup;

use super::c_libraries;
use super::link_options;
use super::linker::{
    SearchDirs, check_sanitizer_target, library_args, link_failure, linker_not_run, pdb_args,
    remove_old_pdb, render_link_arg,
};
use super::options::Sanitize;
use super::toolchain::{command, lookup};

/// The toolchain of `target` (`None`: the host).
pub(super) fn toolchain_for(target: Option<BuildTarget>) -> &'static Toolchain {
    target.unwrap_or_else(BuildTarget::host).toolchain()
}

/// One linker input, rendered per linker style.
#[derive(Clone, PartialEq, Eq, Debug)]
pub(super) enum LinkArg {
    /// A library by name (`-lname`, `name.lib`).
    Lib(String),
    /// A library file by path.
    File(String),
    /// An Apple framework.
    Framework(String),
    /// Runtime search directory for a shared library next to the source.
    Rpath(String),
    /// Link-time search directory.
    SearchDir(String),
    /// An option for the linker driver, passed as it is.
    Option(String),
}

/// Puts the library files (built archives such as `libstb_vorbis.a`) ahead of libraries linked
/// by name, keeping each kind's order. GNU `ld` resolves an archive's references only against
/// the inputs after it, and with `--as-needed` (Ubuntu's default) a `-lm` that comes first is
/// dropped before the archive needs it; system libraries never need our archives.
///
/// Archives may need each other in any order, so with `groups_archives` two or more of them are
/// one group, which the linker searches until nothing new resolves.
pub(super) fn order_link_groups(groups: &mut Vec<Vec<LinkArg>>, groups_archives: bool) {
    let has_file = |group: &[LinkArg]| group.iter().any(|arg| matches!(arg, LinkArg::File(_)));

    groups.sort_by_key(|group| !has_file(group));

    let files = groups.partition_point(|group| has_file(group));

    if groups_archives && files > 1 {
        groups.insert(files, vec![LinkArg::Option("-Wl,--end-group".into())]);
        groups.insert(0, vec![LinkArg::Option("-Wl,--start-group".into())]);
    }
}

/// Whether the linker of a build for `target` (`None`: the host) reads each archive once, in order,
/// unless `--start-group` says otherwise. Apple's and Microsoft's search every archive again.
fn groups_archives(linker: Linker, target: Option<BuildTarget>) -> bool {
    match linker {
        Linker::Unix => !target.unwrap_or_else(BuildTarget::host).is_apple(),
        Linker::MinGw => true,
        Linker::Msvc => false,
    }
}

/// Whether a build for `target` (`None`: the host) links the helper libraries the compiler
/// carries (`native/portable_watch`), which are found by file name in its library folders.
/// They are built for the host, and on a Mac as universal binaries, so any Mac target can use
/// them (crates/jaic-cli/build.rs).
pub(crate) fn uses_compiler_helpers(target: Option<BuildTarget>, host: BuildTarget) -> bool {
    target.is_none_or(|t| t == host || (t.is_apple() && host.is_apple()))
}

/// Adds a library's arguments unless the same files are passed already: modules spell one
/// library's path in different ways (`lib`, `../folder/lib`), and each spelling would be another
/// input of the linker.
fn add_group(seen: &mut Vec<Vec<LinkArg>>, args: Vec<LinkArg>) {
    let identity = |group: &[LinkArg]| -> Vec<LinkArg> {
        let real = |path: &String| {
            jaic::paths::canonicalize(path)
                .map_or_else(|_| path.clone(), |real| real.display().to_string())
        };

        group
            .iter()
            .map(|arg| match arg {
                LinkArg::File(path) => LinkArg::File(real(path)),
                LinkArg::Rpath(path) => LinkArg::Rpath(real(path)),
                other => other.clone(),
            })
            .collect()
    };

    if args.is_empty() {
        return;
    }

    let new = identity(&args);

    if !seen.iter().any(|group| identity(group) == new) {
        seen.push(args);
    }
}

/// `library_args`, kept in the link when nothing references the library: with `--as-needed`
/// (Ubuntu's default) the linker drops a shared library no symbol needs, and a
/// `#library,link_always` one exists for its constructor.
fn library_group(
    lib: &Library,
    toolchain: &Toolchain,
    cross: bool,
    helpers: bool,
    cross_dirs: &[PathBuf],
    frameworks: Option<&Path>,
) -> Result<Vec<LinkArg>, String> {
    let mut args = library_args(
        lib,
        toolchain,
        cross,
        helpers,
        cross_dirs,
        frameworks,
        &SearchDirs::current(),
    )?;

    if lib.link_always
        && toolchain.linker == Linker::Unix
        && !args.is_empty()
        && !cfg!(target_os = "macos")
    {
        args.insert(0, LinkArg::Option("-Wl,--push-state,--no-as-needed".into()));
        args.push(LinkArg::Option("-Wl,--pop-state".into()));
    }

    Ok(args)
}

/// The folder whose `<name>.framework` folders are the Apple frameworks a build for `target` (`None`:
/// the host) links: the Mac's own for either of its CPUs, or the iOS SDK's for an iOS target. `None` when there are none to
/// link (another OS, or an iOS target whose SDK is missing, which the linker lookup reports).
fn framework_dir(target: Option<BuildTarget>) -> Option<PathBuf> {
    let target = target.unwrap_or_else(BuildTarget::host);

    if target.is_ios() {
        return jaic_toolchain::apple::ios_sdk(
            crate::toolchain::system(),
            target.is_ios_simulator(),
        )
        .ok()
        .map(|sdk| sdk.join("System/Library/Frameworks"));
    }

    (cfg!(target_os = "macos") && target.is_macos())
        .then(|| PathBuf::from("/System/Library/Frameworks"))
}

/// What [`link`] joins into one output.
#[derive(Clone, Copy)]
pub struct LinkRequest<'a> {
    pub objects: &'a [PathBuf],
    pub libraries: &'a [Library],
    pub output: &'a Path,
    /// Produce a shared library rather than an executable.
    pub dynamic_library: bool,
    pub extra_args: &'a [std::ffi::OsString],
    /// `None`: the host.
    pub target: Option<BuildTarget>,
    pub sanitize: Sanitize,
    pub debug_info: bool,
    /// Where libraries built for `target` are, for a cross build.
    pub cross_library_dirs: &'a [PathBuf],
    /// `#program_export` names the objects do not mark, passed as `/EXPORT:` arguments
    /// (`Target::exports_through_linker`).
    pub exports: &'a [String],
    /// The program has a `#program_export`, in an object or in `exports`.
    pub exports_symbols: bool,
    /// The build is unoptimized, so its link is a large share of it: on Linux lld links it when
    /// found (`faster_link::lld_arguments`).
    pub unoptimized: bool,
}

/// Link object files into an executable (or shared library) for `target` (`None`: the
/// host). macOS and Linux use the system `cc`; Windows uses a MinGW or MSVC toolchain,
/// see [`Toolchain`] and `docs/targets/windows.md`. With `debug_info`, MSVC targets also get
/// a PDB next to the output (`foo.exe` -> `foo.pdb`).
pub fn link(request: &LinkRequest) -> Result<(), String> {
    let LinkRequest {
        objects,
        libraries,
        output,
        dynamic_library,
        extra_args,
        target,
        sanitize,
        debug_info,
        cross_library_dirs,
        exports,
        exports_symbols,
        unoptimized,
    } = *request;
    let toolchain = toolchain_for(target);
    let linker = toolchain.linker;
    let cross = target.is_some_and(|t| t != BuildTarget::host());
    let helpers = uses_compiler_helpers(target, BuildTarget::host());
    let frameworks = framework_dir(target);

    if sanitize.any() {
        check_sanitizer_target(target)?;
    }

    // Each library's argument group is added once (`-framework X` is two arguments).
    let mut seen: Vec<Vec<LinkArg>> = Vec::new();

    for lib in libraries {
        let args = library_group(
            lib,
            toolchain,
            cross,
            helpers,
            cross_library_dirs,
            frameworks.as_deref(),
        )?;

        add_group(&mut seen, args);
    }

    // LLVM lowers float rounding (`llvm.trunc`, `floor`, `ceil`, `round`, from `#asm` and
    // casts) to libm calls on CPUs without SSE4.1 (baseline x86-64), so libm is always linked;
    // on macOS it is part of libSystem and `-lm` is a no-op.
    for name in toolchain.implicit_libraries {
        let implicit = vec![LinkArg::Lib((*name).into())];

        if !seen.contains(&implicit) {
            seen.push(implicit);
        }
    }

    order_link_groups(&mut seen, groups_archives(linker, target));
    let overrides = Overrides::from_env();
    let lookup = lookup()?;
    let (linker_found, mut cmd) = if sanitize.any() {
        let found = find_sanitizer_driver(&lookup, &overrides).map_err(|m| m.to_string())?;
        let mut cmd = command(&found);

        cmd.args(sanitize.driver_flag());

        (found, cmd)
    } else {
        let found = find_linker(&lookup, target, &overrides).map_err(|m| m.to_string())?;
        let cmd = command(&found);

        (found, cmd)
    };

    // The engine is an archive: a GNU-style linker takes members only for symbols that are already
    // undefined where it reads the archive, so it goes after the objects.
    let fuzzer_engine = if sanitize.fuzzer {
        Some(fuzzer_runtime(&linker_found.program)?)
    } else {
        None
    };
    let mut coverage_source = None;
    let mut natvis = None;
    // The driver is told by the program's name, which is ASCII when it is one jaic knows.
    let driver =
        link_options::driver_for_command(&linker_found.program.to_string_lossy(), extra_args);
    let apple = target.unwrap_or_else(BuildTarget::host).is_apple();
    let extra_args = link_options::render(
        &link_options::translate(extra_args, linker, driver, apple)?,
        linker,
        driver,
    )?;
    let msvc_style = driver != Driver::C;
    let runtime = toolchain.runtime_args(driver);

    if apple {
        // Apple's `ld` writes each object's modification time into the debug map, so two builds
        // of the same program a second apart would differ; with this it writes 0.
        cmd.env("ZERO_AR_DATE", "1");
    }

    if driver == Driver::ClangCl {
        // CL's /link consumes everything after it. Keep compiler options and
        // actual driver inputs before the delimiter; the rest uses LINK syntax.
        cmd.args(objects)
            .args(&runtime.compile)
            .args(&extra_args.driver)
            .arg("/link");
    }

    if msvc_style {
        // The image's time stamp is a hash of its contents, not the time of the link, so two
        // links of one program are the same bytes (as ZERO_AR_DATE does for Apple's `ld`).
        cmd.arg("/NOLOGO")
            .arg("/Brepro")
            .arg(format!("/OUT:{}", output.display()));

        if driver == Driver::MsvcLink {
            cmd.args(objects);
        }

        cmd.arg(if dynamic_library {
            "/DLL"
        } else {
            "/SUBSYSTEM:CONSOLE"
        });

        if exports_symbols && !dynamic_library {
            cmd.args(no_export_files(
                driver,
                &linker_found.program,
                &extra_args.driver,
                &extra_args.linker,
            ));
        }

        cmd.args(&runtime.link);
    } else {
        if dynamic_library {
            cmd.arg("-shared");

            // A program that links the library records this name; `@rpath` lets the rpath
            // [`library_args`] adds find it from any working directory (the default is the
            // output path as given, which is relative).
            if target.unwrap_or_else(BuildTarget::host).is_apple()
                && let Some(file) = output.file_name()
            {
                cmd.arg(format!(
                    "-Wl,-install_name,@rpath/{}",
                    file.to_string_lossy()
                ));
            }
        }

        cmd.args(objects).arg("-o").arg(output);

        if let Some(engine) = &fuzzer_engine {
            cmd.arg(engine).arg(if cfg!(target_os = "macos") {
                "-lc++"
            } else {
                "-lstdc++"
            });
        }

        if sanitize.coverage {
            let source = write_temporary_file("c", COVERAGE_RUNTIME)?;

            cmd.args(["-w", "-O1"]).arg(&source);
            coverage_source = Some(source);
        }

        cmd.args(&runtime.link);

        // A Windows image has no time of its link either when a C driver runs the linker.
        match linker {
            Linker::Msvc => {
                cmd.arg("-Wl,/Brepro");
            }
            Linker::MinGw => {
                cmd.arg("-Wl,--no-insert-timestamp");
            }
            Linker::Unix => {}
        }
    }

    if !dynamic_library && let Some(stack) = toolchain.stack_arg(driver) {
        cmd.arg(stack);
    }

    if debug_info && linker == Linker::Msvc {
        let prefix = if msvc_style {
            ""
        } else {
            "-Wl,"
        };

        remove_old_pdb(output)?;
        cmd.args(pdb_args(output).iter().map(|a| format!("{prefix}{a}")));

        // The debugger visualizers go into the PDB, where Visual Studio, WinDbg and cdb load them
        // (docs/targets/debugger-visualizers.md).
        let file = write_temporary_file("natvis", NATVIS)?;

        cmd.arg(format!("{prefix}/NATVIS:{}", file.display()));
        natvis = Some(file);
    }

    for arg in seen.concat() {
        render_link_arg(&mut cmd, &arg, msvc_style);
    }

    // As arguments, not in a response file: link.exe reads one in the ANSI code page too.
    for name in exports {
        let prefix = if msvc_style {
            ""
        } else {
            "-Wl,"
        };

        cmd.arg(format!("{prefix}/EXPORT:{name}"));
    }

    if driver == Driver::C {
        cmd.args(crate::faster_link::lld_arguments(
            &lookup,
            &linker_found,
            unoptimized && !cross && !sanitize.any(),
            &extra_args.driver,
        ));
        cmd.args(extra_args.driver);
    } else {
        cmd.args(extra_args.linker);
    }

    if apple {
        // The stubs of Objective-C calls in linked libraries then share the import of
        // `objc_msgSend` that other code uses. With an import of their own, `ld` places the two in
        // an order that varies from link to link.
        cmd.arg("-Wl,-objc_stubs_small");
    }

    if apple && !dynamic_library {
        add_framework_rpath(&mut cmd);
    }

    #[cfg(target_os = "macos")]
    if linker_found
        .program
        .file_name()
        .is_some_and(|name| name == "cc")
        && linker_found.origin == jaic_toolchain::Origin::System
        && target.is_none()
        && !dynamic_library
        && !sanitize.any()
        && coverage_source.is_none()
    {
        let args: Vec<std::ffi::OsString> = cmd.get_args().map(ToOwned::to_owned).collect();

        // The linker alone, without the driver (`apple_ld`).
        if let Some(mut direct) = crate::apple_ld::direct_command(&args)? {
            direct.env("ZERO_AR_DATE", "1");
            let ld = jaic_toolchain::Found::new(
                PathBuf::from(direct.get_program()),
                jaic_toolchain::Origin::System,
            );

            crate::toolchain::report_linker(&ld, &lookup, target, std::iter::empty());

            let out =
                crate::linker::run_captured(&mut direct).map_err(|e| linker_not_run(&ld, &e))?;

            return if out.status.success() {
                Ok(())
            } else {
                Err(with_library_notes(
                    link_failure(&ld.program, &out),
                    request,
                    &lookup,
                ))
            };
        }
    }

    // Named now that the arguments that choose the linker are known.
    crate::toolchain::report_linker(&linker_found, &lookup, target, cmd.get_args());

    let out = crate::linker::run_captured(&mut cmd);

    for file in [coverage_source, natvis].into_iter().flatten() {
        let _ = std::fs::remove_file(file);
    }

    let out = out.map_err(|e| linker_not_run(&linker_found, &e))?;

    if out.status.success() {
        if !dynamic_library && (linker == Linker::Msvc || linker == Linker::MinGw) {
            stage_import_dlls(&seen.concat(), output)?;
        }

        Ok(())
    } else {
        Err(with_library_notes(
            link_failure(&linker_found.program, &out),
            request,
            &lookup,
        ))
    }
}

/// A link's failure, with what is known about the libraries it did not find.
fn with_library_notes(failure: String, request: &LinkRequest, lookup: &Lookup) -> String {
    let cross = request
        .target
        .filter(|target| *target != BuildTarget::host());
    let notes = if let Some(target) = cross {
        c_libraries::missing_note(
            &failure,
            request.libraries,
            target,
            request.cross_library_dirs,
        )
    } else {
        c_libraries::system_note(&failure, request.libraries, lookup)
    };

    failure + &notes
}

/// Lets the executable `cmd` links open a system framework by its relative path
/// (`dlopen("CoreAudio.framework/CoreAudio")`): those are only in dyld's cache, which dyld looks in
/// for that name through an rpath alone. Added last, so the program's own rpaths are searched
/// first. Not for a dynamic library, whose rpaths are searched before those of the program that
/// loads it.
fn add_framework_rpath(cmd: &mut Command) {
    const FOLDER: &str = "/System/Library/Frameworks";

    let args: Vec<_> = cmd.get_args().map(|arg| arg.to_string_lossy()).collect();
    let named = args.iter().enumerate().any(|(i, arg)| {
        // One argument (`-Wl,-rpath,DIR`, `-rpath=DIR`) or a `-rpath` and then the folder.
        arg.ends_with(FOLDER)
            && (arg.contains("rpath") || args[i.saturating_sub(1)].ends_with("rpath"))
    });

    drop(args);

    if !named {
        cmd.arg(format!("-Wl,-rpath,{FOLDER}"));
    }
}

/// An executable with exports gets an import library and an export file beside it, which
/// nothing links against: the arguments that stop the linker writing them, or none where the
/// link asks for the library itself. `link.exe` writes both; `lld-link` writes only the
/// library. `clang-cl` passes what follows `/link` to `link.exe` unless `-fuse-ld=lld` says
/// otherwise.
///
/// ```ignore
/// let args = no_export_files(Driver::MsvcLink, Path::new("link.exe"), &[], &[]);
/// assert_eq!(args, ["/NOIMPLIB", "/NOEXP"]);
/// ```
fn no_export_files(
    driver: Driver,
    program: &Path,
    driver_args: &[OsString],
    linker_args: &[OsString],
) -> &'static [&'static str] {
    let starts = |arg: &OsString, prefix: &str| {
        arg.to_string_lossy()
            .get(..prefix.len())
            .is_some_and(|start| start.eq_ignore_ascii_case(prefix))
    };

    if driver == Driver::C
        || driver_args
            .iter()
            .chain(linker_args)
            .any(|arg| starts(arg, "/IMPLIB:"))
    {
        return &[];
    }

    let link_exe = if driver == Driver::ClangCl {
        !driver_args.iter().any(|arg| starts(arg, "-fuse-ld=lld"))
    } else {
        program
            .file_stem()
            .is_some_and(|stem| stem.eq_ignore_ascii_case("link"))
    };

    if link_exe {
        &["/NOIMPLIB", "/NOEXP"]
    } else {
        &["/NOIMPLIB"]
    }
}

/// Puts the DLL of every shared library `args` link by path next to `output`, the Windows
/// counterpart of the rpath other platforms record: Windows looks for a DLL in the program's
/// folder first, so the program starts wherever it is run from. A library is shared when its
/// import library (`name.lib`) has a `name.dll` beside it, or when the DLL itself is linked. A
/// DLL that is already there with the same size stays.
///
/// ```ignore
/// // `vendor/lib.lib` and `vendor/lib.dll` linked into `out/program.exe` give `out/lib.dll`.
/// stage_import_dlls(&[LinkArg::File("vendor/lib.lib".into())], Path::new("out/program.exe"))?;
/// ```
fn stage_import_dlls(args: &[LinkArg], output: &Path) -> Result<(), String> {
    let Some(target) = output.parent() else {
        return Ok(());
    };

    for arg in args {
        let LinkArg::File(file) = arg else {
            continue;
        };

        let file = Path::new(file);
        let is = |extension: &str| {
            file.extension()
                .is_some_and(|e| e.eq_ignore_ascii_case(extension))
        };
        let dll = if is("dll") {
            file.to_path_buf()
        } else if is("lib") {
            file.with_extension("dll")
        } else {
            continue;
        };
        let Some(name) = dll.file_name() else {
            continue;
        };
        let to = target.join(name);
        let Ok(length) = std::fs::metadata(&dll).map(|m| m.len()) else {
            continue;
        };

        if to == dll || std::fs::metadata(&to).is_ok_and(|m| m.len() == length) {
            continue;
        }

        let _ = std::fs::remove_file(&to);
        let placed =
            std::fs::hard_link(&dll, &to).or_else(|_| std::fs::copy(&dll, &to).map(|_| ()));

        // Another link into the same folder may have put it there meanwhile.
        if let Err(error) = placed
            && !to.exists()
        {
            return Err(format!(
                "could not place {} next to {}: {error}",
                dll.display(),
                output.display()
            ));
        }
    }

    Ok(())
}

/// The natvis file every PDB carries (`editors/debugger/jai.natvis`).
const NATVIS: &str = include_str!("../../../editors/debugger/jai.natvis");

/// Writes `text` to a new temporary file for one link: links can run at once in one process.
/// The temporary folder is shared, so a file that is already there, or a link someone else put
/// there, is never written through.
fn write_temporary_file(extension: &str, text: &str) -> Result<PathBuf, String> {
    static NEXT: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

    loop {
        let n = NEXT.fetch_add(1, std::sync::atomic::Ordering::Relaxed);
        let path =
            std::env::temp_dir().join(format!("jaic-{}-{n}.{extension}", std::process::id()));
        let written = std::fs::File::create_new(&path)
            .and_then(|mut file| std::io::Write::write_all(&mut file, text.as_bytes()));

        match written {
            Ok(()) => return Ok(path),
            Err(e) if e.kind() == std::io::ErrorKind::AlreadyExists => {}
            Err(e) => return Err(format!("could not write `{}`: {e}", path.display())),
        }
    }
}

#[cfg(test)]
mod temporary_files {
    #[cfg(unix)]
    #[test]
    fn a_link_left_where_a_file_would_go_is_not_written_through() {
        let first = super::write_temporary_file("test", "one").unwrap();
        let name = first.file_name().unwrap().to_string_lossy().into_owned();
        let (stem, _) = name.rsplit_once('-').unwrap();
        let victim = first.with_file_name(format!("{stem}-victim"));

        std::fs::write(&victim, "kept").unwrap();
        // Whatever number comes next, a link is waiting there.
        let planted: Vec<_> = (0..64)
            .map(|n| first.with_file_name(format!("{stem}-{n}.test")))
            .filter(|path| std::os::unix::fs::symlink(&victim, path).is_ok())
            .collect();
        let second = super::write_temporary_file("test", "two").unwrap();

        assert_eq!(std::fs::read_to_string(&victim).unwrap(), "kept");
        assert_eq!(std::fs::read_to_string(&second).unwrap(), "two");

        for path in planted.iter().chain([&first, &second, &victim]) {
            let _ = std::fs::remove_file(path);
        }
    }
}

/// The C runtime a `-coverage` build links (`runtime/coverage.c`).
const COVERAGE_RUNTIME: &str = include_str!("../runtime/coverage.c");

/// The libraries a program links, as linker arguments for a metaprogram that links it itself
/// (`use_custom_link_command`, `Message_Phase.system_libraries` and `.user_libraries`).
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct LinkInputs {
    /// Libraries linked by name: `-lm`, `-framework Metal` (two arguments), `user32.lib`.
    pub system_libraries: Vec<String>,
    /// Library files by path, with the search and run-time directories they need.
    pub user_libraries: Vec<String>,
}

/// [`LinkInputs`] for `libraries` on `target` (`None`: the host), rendered as [`link`] would
/// pass them: `cc`-style arguments, or `name.lib` for an MSVC target.
pub fn link_inputs(
    libraries: &[Library],
    target: Option<BuildTarget>,
    cross_dirs: &[PathBuf],
) -> Result<LinkInputs, String> {
    let toolchain = toolchain_for(target);
    let linker = toolchain.linker;
    let cross = target.is_some_and(|t| t != BuildTarget::host());
    let helpers = uses_compiler_helpers(target, BuildTarget::host());
    let frameworks = framework_dir(target);
    let mut seen: Vec<Vec<LinkArg>> = Vec::new();

    for lib in libraries {
        let args = library_group(
            lib,
            toolchain,
            cross,
            helpers,
            cross_dirs,
            frameworks.as_deref(),
        )?;

        add_group(&mut seen, args);
    }

    order_link_groups(&mut seen, groups_archives(linker, target));
    let mut inputs = LinkInputs::default();

    for arg in seen.concat() {
        match arg {
            LinkArg::Lib(name) if linker == Linker::Msvc => {
                inputs.system_libraries.push(format!("{name}.lib"));
            }
            LinkArg::Lib(name) => inputs.system_libraries.push(format!("-l{name}")),
            LinkArg::Framework(name) => {
                inputs.system_libraries.push("-framework".into());
                inputs.system_libraries.push(name);
            }
            LinkArg::File(path) => inputs.user_libraries.push(path),
            LinkArg::Rpath(dir) => inputs.user_libraries.push(format!("-Wl,-rpath,{dir}")),
            LinkArg::SearchDir(dir) if linker == Linker::Msvc => {
                inputs.user_libraries.push(format!("/LIBPATH:{dir}"));
            }
            LinkArg::SearchDir(dir) => inputs.user_libraries.push(format!("-L{dir}")),
            LinkArg::Option(option) => inputs.user_libraries.push(option),
        }
    }

    // What `link` adds with /DEFAULTLIB. A custom link command often passes /NODEFAULTLIB
    // (to swap in the static runtime), which then needs every one of them named.
    for name in toolchain.runtime_inputs() {
        if !inputs.system_libraries.contains(&name) {
            inputs.system_libraries.push(name);
        }
    }

    Ok(inputs)
}

/// The libFuzzer engine without its `main`, found through the sanitizer driver (`clang
/// --print-file-name`), or a message saying what to install.
fn fuzzer_runtime(driver: &Path) -> Result<PathBuf, String> {
    let shown = jaic::display_path(driver);
    let arch = std::env::consts::ARCH;
    let name = if cfg!(target_os = "macos") {
        "libclang_rt.fuzzer_no_main_osx.a".to_string()
    } else {
        format!("libclang_rt.fuzzer_no_main-{arch}.a")
    };
    let out =
        crate::linker::run_captured(Command::new(driver).arg(format!("--print-file-name={name}")))
            .map_err(|e| format!("could not run `{shown}` to find {name}: {e}"))?;
    let path = PathBuf::from(String::from_utf8_lossy(&out.stdout).trim());

    if path.is_absolute() && path.is_file() {
        Ok(path)
    } else {
        Err(format!(
            "`-sanitize fuzzer` needs {name} from the LLVM that built jaic (`{shown}` did not find it)\nhelp: install compiler-rt (Homebrew `llvm`, or `libclang-rt-23-dev` from apt.llvm.org) so that `clang` finds it"
        ))
    }
}

#[cfg(test)]
mod dll_staging_tests {
    use super::*;

    #[test]
    fn a_linked_import_library_brings_its_dll_next_to_the_program() {
        let root = std::env::temp_dir().join(format!("jaic-dll-staging-{}", std::process::id()));
        let (vendor, out) = (root.join("vendor"), root.join("out"));

        std::fs::create_dir_all(&vendor).unwrap();
        std::fs::create_dir_all(&out).unwrap();
        std::fs::write(vendor.join("shared.lib"), "import").unwrap();
        std::fs::write(vendor.join("shared.dll"), "dll").unwrap();
        std::fs::write(vendor.join("static.lib"), "archive").unwrap();

        let args = [
            LinkArg::File(vendor.join("shared.lib").display().to_string()),
            LinkArg::File(vendor.join("static.lib").display().to_string()),
            LinkArg::Lib("m".into()),
        ];

        stage_import_dlls(&args, &out.join("program.exe")).unwrap();
        stage_import_dlls(&args, &out.join("program.exe")).unwrap();

        assert_eq!(
            std::fs::read_to_string(out.join("shared.dll")).unwrap(),
            "dll"
        );
        assert!(!out.join("static.dll").exists());
        std::fs::remove_dir_all(&root).unwrap();
    }
}

#[cfg(all(test, unix))]
mod coverage_runtime_tests {
    use std::process::Command;
    use std::time::{Duration, Instant};

    use super::COVERAGE_RUNTIME;

    /// How long the driver may run: it finishes at once, so a driver still running after this is
    /// stuck.
    const DRIVER_LIMIT: Duration = Duration::from_secs(120);

    /// What each thread of process `pid` is doing, for the message of a driver that does not end.
    fn thread_states(pid: u32) -> String {
        if cfg!(target_os = "linux") {
            let mut lines = Vec::new();

            match std::fs::read_dir(format!("/proc/{pid}/task")) {
                Ok(tasks) => {
                    for task in tasks.flatten() {
                        let read = |name: &str| {
                            std::fs::read_to_string(task.path().join(name))
                                .unwrap_or_default()
                                .trim()
                                .to_string()
                        };

                        // `stat` is `tid (comm) state ...`: the state follows the last `)`.
                        let stat = read("stat");
                        let state = stat.rsplit_once(')').map_or("?", |(_, rest)| rest.trim());

                        lines.push(format!(
                            "thread {}: state {}, waiting in `{}`",
                            task.file_name().to_string_lossy(),
                            state.split(' ').next().unwrap_or("?"),
                            read("wchan")
                        ));
                    }
                }
                Err(e) => lines.push(format!("could not read /proc/{pid}/task: {e}")),
            }

            lines.join("\n")
        } else {
            // One row per thread: its state, priority and the time it has run.
            match Command::new("ps")
                .args(["-M", "-p", &pid.to_string()])
                .output()
            {
                Ok(out) => String::from_utf8_lossy(&out.stdout).into_owned(),
                Err(e) => format!("could not run `ps -M` for the thread states: {e}"),
            }
        }
    }

    const MARKS_FROM_THREADS: &str = include_str!("../runtime/test/marks_from_threads.c");

    /// Tests marked from eight threads at once each appear once in the report, and
    /// the thread sanitizer sees no race on the marks.
    #[test]
    fn marks_from_several_threads_take_the_lock() {
        let dir = std::env::temp_dir().join(format!("jaic-coverage-marks-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let (runtime, driver, program, report) = (
            dir.join("coverage.c"),
            dir.join("driver.c"),
            dir.join("driver"),
            dir.join("report.cov"),
        );

        std::fs::write(&runtime, COVERAGE_RUNTIME).unwrap();
        std::fs::write(&driver, MARKS_FROM_THREADS).unwrap();

        let built = Command::new("cc")
            .args(["-w", "-O1", "-g", "-fsanitize=thread", "-pthread"])
            .arg(&driver)
            .arg(&runtime)
            .arg("-o")
            .arg(&program)
            .output()
            .unwrap();

        assert!(
            built.status.success(),
            "{}",
            String::from_utf8_lossy(&built.stderr)
        );

        // Standard output and error go to files: nothing reads them while the driver runs.
        let (out_file, err_file) = (dir.join("stdout"), dir.join("stderr"));
        let mut driver_process = Command::new(&program)
            .env("JAIC_COVERAGE_FILE", &report)
            .env("TSAN_OPTIONS", "halt_on_error=1 exitcode=66")
            .stdout(std::fs::File::create(&out_file).unwrap())
            .stderr(std::fs::File::create(&err_file).unwrap())
            .spawn()
            .unwrap();
        let started = Instant::now();
        let status = loop {
            if let Some(status) = driver_process.try_wait().unwrap() {
                break status;
            }

            if started.elapsed() > DRIVER_LIMIT {
                let states = thread_states(driver_process.id());

                driver_process.kill().unwrap();
                driver_process.wait().unwrap();
                panic!(
                    "the driver did not end within {DRIVER_LIMIT:?}; its threads were:\n{states}\nstderr:\n{}",
                    std::fs::read_to_string(&err_file).unwrap_or_default()
                );
            }

            std::thread::sleep(Duration::from_millis(20));
        };

        assert!(
            status.success(),
            "{}",
            std::fs::read_to_string(&err_file).unwrap_or_default()
        );

        let text = std::fs::read_to_string(&report).unwrap();
        let mut tests: Vec<&str> = text
            .lines()
            .filter_map(|l| l.strip_prefix("test "))
            .collect();

        tests.sort_unstable();
        let mut expected: Vec<String> = (0..8)
            .flat_map(|t| (0..200).map(move |i| format!("t{t}-{i}")))
            .collect();

        expected.sort_unstable();
        assert_eq!(tests, expected);
        std::fs::remove_dir_all(&dir).unwrap();
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn an_executable_with_exports_asks_for_no_import_library_or_export_file() {
        let args = |driver, program: &str, driver_args: &[&str], linker_args: &[&str]| {
            let owned = |list: &[&str]| list.iter().map(OsString::from).collect::<Vec<_>>();

            no_export_files(
                driver,
                Path::new(program),
                &owned(driver_args),
                &owned(linker_args),
            )
        };
        let both: &[&str] = &["/NOIMPLIB", "/NOEXP"];
        let library: &[&str] = &["/NOIMPLIB"];

        assert_eq!(args(Driver::MsvcLink, "link.exe", &[], &[]), both);
        assert_eq!(args(Driver::MsvcLink, "lld-link.exe", &[], &[]), library);
        assert_eq!(args(Driver::ClangCl, "clang-cl.exe", &[], &[]), both);
        assert_eq!(
            args(Driver::ClangCl, "clang-cl.exe", &["-fuse-ld=lld"], &[]),
            library
        );
        assert!(args(Driver::MsvcLink, "link.exe", &[], &["/implib:a.lib"]).is_empty());
        assert!(args(Driver::ClangCl, "clang-cl.exe", &["/IMPLIB:a.lib"], &[]).is_empty());
        assert!(args(Driver::C, "cc", &[], &[]).is_empty());
    }

    #[cfg(target_os = "macos")]
    #[test]
    fn a_build_for_either_mac_cpu_links_the_macs_frameworks() {
        for triple in ["x86_64-apple-darwin", "aarch64-apple-darwin"] {
            let target = BuildTarget::parse(triple).unwrap();

            assert!(framework_dir(Some(target)).is_some(), "{triple}");
        }
    }

    /// The crash runtime is declared by three modules, each with its own relative path.
    #[test]
    fn one_library_spelled_two_ways_is_passed_once() {
        let root = std::env::temp_dir().join(format!("jaic-link-once-{}", std::process::id()));
        let dir = root.join("native");

        std::fs::create_dir_all(&dir).unwrap();
        std::fs::write(dir.join("thing.lib"), "").unwrap();
        std::fs::write(dir.join("libthing.a"), "").unwrap();

        let library = |name: &str, base: &Path| Library {
            name: name.into(),
            system: false,
            link_always: false,
            no_dll: false,
            base_dir: base.display().to_string(),
        };
        let libraries = [
            library("native/thing", &root),
            library("../native/thing", &dir),
        ];
        let inputs = link_inputs(&libraries, None, &[]).unwrap();

        std::fs::remove_dir_all(&root).unwrap();
        assert_eq!(
            inputs
                .user_libraries
                .iter()
                .filter(|arg| arg.contains("thing."))
                .count(),
            1,
            "{:?}",
            inputs.user_libraries
        );
    }
}
