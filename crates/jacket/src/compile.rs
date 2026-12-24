//! `jacket build`, `check` and `run`: `jaic` with its arguments untouched.
//!
//! The rule is that `jacket build <args>` is `jaic <args>` byte for byte. `jacket` adds only what
//! the project says and the arguments left open:
//!
//! - no `.jai` file among the arguments: the project's entry file goes first (`[project] entry`,
//!   else the first of `jacket_config::INFERRED_ENTRIES` that exists);
//! - `[project] import-path` becomes `-import_dir`, with a dependency module below its repository root found through its parent folder, and each dependency's own `import-path`
//!   becomes `-package_import_dir <dependency>=<folder>`;
//! - `[experimental]` becomes `-parse_threads`, `-serial_parse` and `-codegen_units`, each only
//!   when the arguments do not already carry that flag ([`project_flags`], which `jacket test`
//!   uses too);
//! - the build profile (`--profile`, `--release`) becomes `-build_settings` with its settings as
//!   data, and its `jaic-flags` as written. jaic gives the settings to the program it writes and
//!   lets the command line's own flags win ([`project_flags`]).
//! - a build that writes output gets `-output_path` and `-intermediate_path` in the project's
//!   output folder, unless the arguments place it ([`placement`], `crate::output`); the profile's
//!   data names the same folders ([`place_profile`]).
//!
//! `check` is `jaic -check <args>`. `run` is `jaic <args>` followed by the program (arguments
//! after `--` go to it); with `-interp` the whole command line, `--` included, is jaic's.
use std::ffi::OsString;
use std::path::{Path, PathBuf};

use jacket_config::profile::Backend;
use jacket_config::profile::Resolved;
use jacket_config::{Files, Loaded};
use jaic_cli_args::arguments::Compiler;

/// What the project contributes to a command line.
pub(crate) struct Context<'a> {
    pub loaded: Option<&'a Loaded>,
    pub cwd: &'a Path,
    pub fs: &'a dyn Files,
    /// The build profile the command selected.
    pub profile: &'a Resolved,
}

/// The `.jai` file the arguments name, if any.
pub(crate) fn named_input(args: &[OsString]) -> Option<&OsString> {
    Compiler::read(args).input().map(|at| &args[at])
}

/// The entry file of the project at hand, absolute.
pub(crate) fn entry(ctx: &Context) -> Option<PathBuf> {
    let base = ctx.loaded.map_or(ctx.cwd, |l| l.dir());
    let project = ctx.loaded.map(|l| &l.config.project);

    jacket_config::first_entry(ctx.fs, base, project)
        // A configured entry that is not there yet is still what the project asks for; jaic
        // says it cannot read it.
        .or_else(|| {
            project
                .and_then(|p| p.entry.0.first())
                .map(|e| base.join(e))
        })
}

/// Whether what is compiled is a library's `module.jai`, which jaic is told about so that the
/// module's `#module_parameters` take their defaults.
fn compiles_module_entry(args: &[OsString], ctx: &Context) -> bool {
    named_input(args)
        .map(PathBuf::from)
        .or_else(|| entry(ctx))
        .is_some_and(|input| jaic::paths::is_module_entry(&input))
}

/// A flag the project supplies.
struct Supplied {
    flag: String,
    value: Option<String>,
    /// The user's arguments override it: any of these (or the flag itself) among them drops it.
    /// `None` for a flag that is repeatable and always added.
    unless: Option<&'static [&'static str]>,
}

/// What the build profile asks of the compiler: its settings as `-build_settings` data (unless the
/// arguments give a profile of their own), then its `jaic-flags`, always.
fn profile_supplied(profile: &Resolved) -> Vec<Supplied> {
    let mut out = vec![Supplied {
        flag: "-build_settings".into(),
        value: Some(profile.data().to_flag()),
        unless: Some(&[]),
    }];

    out.extend(profile.jaic_flags.value.iter().map(|flag| Supplied {
        flag: flag.clone(),
        value: None,
        unless: None,
    }));
    out
}

/// Names the build's output folders in the `-build_settings` data jacket gave `argv`, so a
/// metaprogram's `apply_build_profile` sends its program where `-output_path` sends the
/// top-level one. A profile the arguments gave themselves stays as written.
pub(crate) fn place_profile(
    argv: &mut [OsString],
    profile: &Resolved,
    output: &Path,
    intermediate: Option<&Path>,
) {
    let ours = profile.data();
    let text = ours.to_flag();
    let read = Compiler::read(argv);
    let Some(setting) = read
        .option("-build_settings")
        .filter(|setting| setting.value.as_deref() == Some(text.as_str()))
    else {
        return;
    };
    let at = setting.value_index();
    let inline = setting.inline;
    let mut placed = ours;

    placed.output_path = Some(output.to_string_lossy().into_owned());
    placed.intermediate_path = intermediate.map(|dir| dir.to_string_lossy().into_owned());

    argv[at] = if inline {
        format!("-build_settings={}", placed.to_flag()).into()
    } else {
        placed.to_flag().into()
    };
}

/// What `[project]` and `[experimental]` ask of the compiler, in command-line order.
/// `llvm`: LLVM writes the build, the only one `-codegen_units` divides.
fn supplied(loaded: &Loaded, llvm: bool) -> Result<Vec<Supplied>, String> {
    let mut out: Vec<Supplied> = loaded
        .config
        .project
        .import_dirs(loaded.dir())
        .into_iter()
        .map(|dir| Supplied {
            flag: "-import_dir".into(),
            value: Some(dir.to_string_lossy().into_owned()),
            unless: None,
        })
        .collect();
    // A module below its repository's root is found through its parent folder; a
    // dependency's own import folders reach that dependency's files only.
    let roots = jacket_config::packages::dependency_roots(
        &jacket_config::Disk,
        loaded.dir(),
        &loaded.config,
    )
    .map_err(|error| error.to_string())?;

    for dir in roots.modules {
        out.push(Supplied {
            flag: "-import_dir".into(),
            value: Some(dir.to_string_lossy().into_owned()),
            unless: None,
        });
    }

    for (platform, dir) in roots.bindings.built {
        out.push(Supplied {
            flag: "-bindings_dir".into(),
            value: Some(format!("{platform}={}", dir.display())),
            unless: None,
        });
    }

    for library in roots.bindings.pinned {
        out.push(Supplied {
            flag: "-pinned_binding".into(),
            value: Some(library),
            unless: None,
        });
    }

    for (package, dirs) in roots.packages {
        for dir in dirs {
            out.push(Supplied {
                flag: "-package_import_dir".into(),
                value: Some(format!("{}={}", package.display(), dir.display())),
                unless: None,
            });
        }
    }

    let experimental = &loaded.config.experimental;

    if let Some(n) = experimental.parse_threads {
        out.push(Supplied {
            flag: "-parse_threads".into(),
            value: Some(n.to_string()),
            unless: Some(&[]),
        });
    }

    if experimental.serial_parse == Some(true) {
        out.push(Supplied {
            flag: "-serial_parse".into(),
            value: None,
            unless: Some(&[]),
        });
    }

    if llvm && let Some(n) = experimental.codegen_units {
        out.push(Supplied {
            flag: "-codegen_units".into(),
            value: Some(n.to_string()),
            unless: Some(&["-no_split"]),
        });
    }

    Ok(out)
}

/// The jaic flags whose value is a path. jacket runs jaic in a folder of its own, so a relative
/// value would be read from there.
const PATH_FLAGS: [&str; 5] = [
    "-import_dir",
    "-I",
    "-output_path",
    "-intermediate_path",
    "-emit_ir",
];

/// Makes the path values among the jaic `flags` absolute from `cwd`. A malformed sequence is
/// left as written: jaic diagnoses it when it is started.
pub(crate) fn absolute_flag_paths(flags: &mut [String], cwd: &Path) {
    // The same compiler argument walk owns arity, target filtering and path values.
    if let Ok(parsed) = jaic_cli_args::arguments::target_flags(flags) {
        for value in parsed.values {
            if PATH_FLAGS.contains(&value.name.as_str()) {
                value.replace(flags, cwd.join(&value.value).to_string_lossy().into_owned());
            }
        }
    }
}

/// Whether LLVM writes what `args` build with `profile`: `-backend` or the profile's backend,
/// and without either, an optimized build. What a metaprogram sets for its workspaces is not
/// known here.
fn builds_with_llvm(args: &Compiler, profile: &Resolved) -> bool {
    let data = profile.data();
    let named = args.option("-backend").and_then(|arg| arg.value.as_deref());

    match (named, data.backend) {
        (Some(name), _) => name == "llvm",
        (None, Backend::Llvm) => true,
        (None, Backend::Direct | Backend::Cranelift) => false,
        (None, Backend::Auto) => {
            let has = |flags: &[&str]| flags.iter().any(|flag| args.has(flag));
            let asked = has(&[
                "-O1",
                "-O2",
                "-O3",
                "-o",
                "-optimized",
                "-od",
                "-optimized_debug",
            ]);
            let unoptimized = has(&["-O0", "-very_debug"]);

            asked || (!unoptimized && data.opt_level.0 > 0)
        }
    }
}

/// The flags the project adds in front of `args` (jaic's arguments, user-written): its import
/// folders, each `[experimental]` setting the arguments do not already carry, then each setting
/// of `profile` they do not choose themselves. `build`, `check`, `run` and `test` all take their
/// compiler flags from here.
///
/// Fails when a dependency's `jacket.toml` cannot be read.
pub(crate) fn project_flags(
    args: &[OsString],
    loaded: Option<&Loaded>,
    profile: &Resolved,
) -> Result<Vec<OsString>, String> {
    let read = Compiler::read(args);
    let mut all = match loaded {
        Some(loaded) => supplied(loaded, builds_with_llvm(&read, profile))?,
        None => Vec::new(),
    };
    let mut out: Vec<OsString> = Vec::new();

    all.extend(profile_supplied(profile));

    for supplied in all {
        let given = supplied
            .unless
            .is_some_and(|others| read.has(&supplied.flag) || others.iter().any(|o| read.has(o)));

        if !given {
            out.push(supplied.flag.into());
            out.extend(supplied.value.map(OsString::from));
        }
    }

    Ok(out)
}

/// The command line `jaic` is started with.
pub(crate) fn jaic_argv(
    check: bool,
    args: &[OsString],
    ctx: &Context,
) -> Result<Vec<OsString>, String> {
    let mut argv: Vec<OsString> = Vec::new();

    if check {
        argv.push("-check".into());
    }

    if Compiler::read(args).asks_about_compiler() {
        argv.extend(args.iter().cloned());
        return Ok(argv);
    }

    if named_input(args).is_none()
        && let Some(entry) = entry(ctx)
    {
        argv.push(entry.into_os_string());
    }

    argv.extend(project_flags(args, ctx.loaded, ctx.profile)?);

    if compiles_module_entry(args, ctx) && !Compiler::read(args).has("-module_entry") {
        argv.push("-module_entry".into());
    }

    argv.extend(debug_meta(args));
    Ok(argv)
}

/// `args` with jacket's `--debug-meta[=stdio|PORT]` spelled the way jaic takes it,
/// `-debug_compile_time[=...]`: the build script and everything it runs wait for a debugger.
pub(crate) fn debug_meta(args: &[OsString]) -> Vec<OsString> {
    let flags = Compiler::read(args).foreign("--debug-meta");

    args.iter()
        .enumerate()
        .map(|(i, arg)| match arg.to_str() {
            Some(spelled) if flags.contains(&i) => OsString::from(format!(
                "-debug_compile_time{}",
                &spelled["--debug-meta".len()..]
            )),
            _ => arg.clone(),
        })
        .collect()
}

/// Where a build's output may go into the project's output folder: whether jacket places the
/// executable (`-output_path`) and the intermediates (`-intermediate_path`).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) struct Placement {
    pub output: bool,
    pub intermediate: bool,
}

/// What jacket may place for the jaic command line `argv`: nothing for a command that writes no
/// output (`-check`, `-interp`, `-deps`, `-help`), nothing when the arguments choose the
/// executable's folder (`-output_path`, or `-exe` with a folder), and no intermediates when they
/// name `-intermediate_path`.
pub(crate) fn placement(argv: &[OsString]) -> Placement {
    let read = Compiler::read(argv);
    let writes = !read.asks_about_compiler()
        && !["-check", "-interp", "-deps", "-output_path"]
            .iter()
            .any(|flag| read.has(flag));
    let exe_dir = read
        .option("-exe")
        .and_then(|exe| exe.value.as_deref())
        .is_some_and(|exe| {
            let exe = Path::new(exe);
            exe.is_absolute() || exe.components().count() > 1
        });
    let output = writes && !exe_dir;

    Placement {
        output,
        intermediate: output && !read.has("-intermediate_path"),
    }
}

/// `jacket run`'s arguments split into jaic's and the program's.
pub(crate) fn split_run(args: &[OsString]) -> (&[OsString], &[OsString]) {
    if Compiler::read(args).has("-interp") {
        return (args, &[]);
    }

    match args.iter().position(|a| a == "--") {
        Some(i) => (&args[..i], &args[i + 1..]),
        None => (args, &[]),
    }
}

/// The executables a successful jaic build wrote, in the order written, read from the
/// `JAIC_REPORT_EXE` file `report`. A metaprogram can pick the names, so jacket never guesses
/// them: a missing or empty report, or a path that is not a file, is an error.
pub(crate) fn reported_executables(report: &Path) -> Result<Vec<PathBuf>, String> {
    let text = std::fs::read_to_string(report).map_err(|error| {
        if error.kind() == std::io::ErrorKind::NotFound {
            "jaic did not report the executable it wrote\nnote: the build wrote none; a metaprogram may have turned the output off".to_string()
        } else {
            format!(
                "jaic did not report the executable it wrote: cannot read `{}`: {}",
                report.display(),
                jaic::io_reason(&error)
            )
        }
    })?;
    let mut written: Vec<PathBuf> = Vec::new();

    let reported: Vec<PathBuf> = text
        .lines()
        .filter(|line| !line.trim().is_empty())
        .map(|line| PathBuf::from(line.trim()))
        .collect();
    let Some(last) = reported.last() else {
        return Err(format!(
            "jaic did not report the executable it wrote: `{}` is empty",
            report.display()
        ));
    };

    if !last.is_file() {
        return Err(format!(
            "jaic reported writing `{}`, but there is no such file",
            last.display()
        ));
    }

    // A build may delete a program it wrote and used itself, so an earlier one can be gone.
    for exe in reported {
        if exe.is_file() && !written.contains(&exe) {
            written.push(exe);
        }
    }

    Ok(written)
}

/// The executable a build of one program wrote: the last one reported.
pub(crate) fn reported_executable(report: &Path) -> Result<PathBuf, String> {
    let mut written = reported_executables(report)?;

    Ok(written.pop().expect("the list is not empty"))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_executable_is_the_one_jaic_reported_never_a_guess() {
        let dir = std::env::temp_dir().join(format!("jacket-reported-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let report = dir.join("exe.txt");
        let error = reported_executable(&report).unwrap_err();

        assert!(
            error.starts_with("jaic did not report the executable it wrote\n"),
            "{error}"
        );
        std::fs::write(&report, "").unwrap();
        let error = reported_executable(&report).unwrap_err();

        assert!(error.ends_with("is empty"), "{error}");
        let exe = dir.join("app");

        std::fs::write(&report, format!("{}\n", exe.display())).unwrap();
        let error = reported_executable(&report).unwrap_err();

        assert!(error.contains("but there is no such file"), "{error}");
        std::fs::write(&exe, "").unwrap();
        let other = dir.join("other");

        std::fs::write(&other, "").unwrap();
        std::fs::write(
            &report,
            format!("{0}\n{1}\n{0}\n", exe.display(), other.display()),
        )
        .unwrap();
        assert_eq!(reported_executables(&report).unwrap(), [exe.clone(), other]);
        // A probe the build ran and deleted is no program to choose.
        std::fs::write(&report, format!("/old/one\n{}\n", exe.display())).unwrap();
        assert_eq!(reported_executables(&report).unwrap(), [exe]);
        let _ = std::fs::remove_dir_all(&dir);
    }

    struct Mem(Vec<&'static str>);

    impl Files for Mem {
        fn is_file(&self, path: &Path) -> bool {
            self.0.iter().any(|p| Path::new(p) == path)
        }

        fn read(&self, _: &Path) -> std::io::Result<String> {
            Err(std::io::ErrorKind::NotFound.into())
        }
    }

    fn os(args: &[&str]) -> Vec<OsString> {
        args.iter().map(OsString::from).collect()
    }

    fn argv(
        check: bool,
        args: &[&str],
        loaded: Option<&Loaded>,
        files: Vec<&'static str>,
    ) -> Vec<String> {
        let debug = crate::profile::debug().data().to_flag();
        let mut argv = argv_in(check, args, loaded, files, "debug");

        // Every build hands jaic its profile; these tests are about the rest.
        if let Some(at) = argv
            .windows(2)
            .position(|pair| pair[0] == "-build_settings" && pair[1] == debug)
        {
            argv.drain(at..at + 2);
        }

        argv
    }

    /// [`argv`], building with profile `profile` of `loaded`.
    fn argv_in(
        check: bool,
        args: &[&str],
        loaded: Option<&Loaded>,
        files: Vec<&'static str>,
        profile: &str,
    ) -> Vec<String> {
        let fs = Mem(files);
        let profile = crate::profile::resolve(loaded.map(|l| &l.config), profile).unwrap();
        let ctx = Context {
            loaded,
            cwd: Path::new("/w"),
            fs: &fs,
            profile: &profile,
        };

        // The tests spell paths with `/`; Windows joins with `\`.
        jaic_argv(check, &os(args), &ctx)
            .unwrap()
            .iter()
            .map(|a| a.to_string_lossy().replace('\\', "/"))
            .collect()
    }

    fn loaded(toml: &str) -> Loaded {
        Loaded {
            config: jacket_config::parse(toml).unwrap(),
            location: jacket_config::Location {
                dir: "/w".into(),
            },
            notes: Vec::new(),
            problems: Vec::new(),
            workspace_root: None,
        }
    }

    /// Typical jaic command lines reach jaic exactly as typed.
    #[test]
    fn jaic_arguments_are_forwarded_verbatim() {
        let cases: &[&[&str]] = &[
            &["main.jai"],
            &["main.jai", "-o"],
            &["-o", "main.jai", "-exe", "build/app"],
            &["main.jai", "-x64", "-release", "-import_dir", "vendor"],
            &["first.jai", "+Check", "-", "release", "--", "a"],
            &[
                "build.jai",
                "-plug",
                "Check",
                "-os",
                "windows",
                "-cpu",
                "arm64",
            ],
            &["a.jai", "-add", "x :: 1;", "-run", "print(\"hi\");"],
            &["m.jai", "-interp", "--", "one", "two"],
            &[
                "m.jai",
                "-sanitize",
                "address,undefined",
                "-emit_ir",
                "out.ll",
            ],
            &["-help"],
            &["-version"],
        ];

        for case in cases {
            assert_eq!(argv(false, case, None, vec![]), *case, "build {case:?}");
            let with = loaded("[project]\nentry = [\"x.jai\"]\n");
            let mut want = vec!["-check"];

            want.extend(case.iter());
            assert_eq!(
                argv(true, case, Some(&with), vec!["/w/x.jai"]),
                want,
                "check {case:?}"
            );
        }
    }

    #[test]
    fn the_entry_goes_first_when_no_file_is_named() {
        let with = loaded("[project]\nentry = [\"src/app.jai\", \"other.jai\"]\n");

        assert_eq!(
            argv(false, &["-o"], Some(&with), vec!["/w/src/app.jai"]),
            ["/w/src/app.jai", "-o"]
        );
        // Nothing configured: the first inferred entry that exists.
        assert_eq!(
            argv(false, &[], None, vec!["/w/main.jai", "/w/module.jai"]),
            ["/w/main.jai"]
        );
        assert_eq!(
            argv(false, &["-o"], None, vec!["/w/build.jai", "/w/first.jai"]),
            ["/w/build.jai", "-o"]
        );
        // Nothing to infer: jaic reports the missing file itself.
        assert_eq!(argv(false, &["-o"], None, vec![]), ["-o"]);
        // A file after `-` belongs to the metaprogram, not to jaic.
        assert_eq!(
            argv(false, &["-", "x.jai"], None, vec!["/w/main.jai"]),
            ["/w/main.jai", "-", "x.jai"]
        );
    }

    #[test]
    fn project_settings_become_jaic_flags_unless_given() {
        let with = loaded(
            "[project]\nentry = [\"m.jai\"]\nimport-path = [\"vendor\"]\n[experimental]\nparse-threads = 2\nserial-parse = true\ncodegen-units = 4\n",
        );

        assert_eq!(
            argv(false, &["-O2"], Some(&with), vec!["/w/m.jai"]),
            [
                "/w/m.jai",
                "-import_dir",
                "/w/vendor",
                "-parse_threads",
                "2",
                "-serial_parse",
                "-codegen_units",
                "4",
                "-O2"
            ]
        );
        assert_eq!(
            argv(
                false,
                &["m.jai", "-parse_threads", "8", "-no_split"],
                Some(&with),
                vec![]
            ),
            [
                "-import_dir",
                "/w/vendor",
                "-serial_parse",
                "m.jai",
                "-parse_threads",
                "8",
                "-no_split"
            ]
        );
    }

    #[test]
    fn codegen_units_reach_only_the_builds_llvm_writes() {
        let with = loaded("[experimental]\ncodegen-units = 4\n");
        let passed = |args: &[&str], profile: &Resolved| {
            project_flags(&os(args), Some(&with), profile)
                .unwrap()
                .iter()
                .any(|a| a == "-codegen_units")
        };
        let debug = crate::profile::debug();
        let release = crate::profile::resolve(None, "release").unwrap();

        assert!(!passed(&[], &debug));
        assert!(!passed(&["-backend", "direct"], &release));
        assert!(!passed(&["-O0"], &release));
        assert!(passed(&[], &release));
        assert!(passed(&["-O2"], &debug));
        assert!(passed(&["-backend", "llvm"], &debug));
    }

    #[test]
    fn test_runs_take_the_same_project_flags() {
        let with = loaded(
            "[project]\nimport-path = [\"vendor\"]\n[experimental]\nparse-threads = 2\ncodegen-units = 4\n",
        );
        let debug = crate::profile::debug();
        let data = debug.data().to_flag();
        let flags = |args: &[&str]| -> Vec<String> {
            let mut flags: Vec<String> = project_flags(&os(args), Some(&with), &debug)
                .unwrap()
                .iter()
                .map(|a| a.to_string_lossy().replace('\\', "/"))
                .collect();

            assert_eq!(flags[flags.len() - 2..], ["-build_settings", data.as_str()]);
            flags.truncate(flags.len() - 2);
            flags
        };

        assert_eq!(
            flags(&["-O2"]),
            [
                "-import_dir",
                "/w/vendor",
                "-parse_threads",
                "2",
                "-codegen_units",
                "4"
            ]
        );
        assert_eq!(
            flags(&["-parse_threads=8", "-no_split"]),
            ["-import_dir", "/w/vendor"]
        );
        assert_eq!(
            project_flags(&os(&["-O2"]), None, &debug).unwrap(),
            [OsString::from("-build_settings"), OsString::from(&data)]
        );
    }

    #[test]
    fn the_profile_becomes_data_after_the_projects_flags() {
        let with = loaded(
            "[project]\nentry = [\"m.jai\"]\nimport-path = [\"vendor\"]\n\
             [profile.release]\ndebug-info = false\n\
             [profile.lto]\ninherits = \"release\"\nopt-level = 3\nbackend = \"llvm\"\njaic-flags = [\"-no_inline\"]\n",
        );
        let files = || vec!["/w/m.jai"];
        let data = |name: &str| {
            crate::profile::resolve(Some(&with.config), name)
                .unwrap()
                .data()
                .to_flag()
        };

        assert_eq!(
            argv_in(false, &["-x64"], None, vec!["/w/main.jai"], "debug"),
            [
                "/w/main.jai",
                "-build_settings",
                r#"profile = "debug", opt-level = 0, runtime-checks = true, debug-info = true, backend = "auto", jaic-flags = []"#,
                "-x64"
            ]
        );
        assert_eq!(
            argv_in(false, &[], Some(&with), files(), "release"),
            [
                "/w/m.jai",
                "-import_dir",
                "/w/vendor",
                "-build_settings",
                &data("release")
            ]
        );
        // The profile's own jaic flags follow its data, before the command line's.
        assert_eq!(
            argv_in(false, &["-O1"], Some(&with), files(), "lto"),
            [
                "/w/m.jai",
                "-import_dir",
                "/w/vendor",
                "-build_settings",
                &data("lto"),
                "-no_inline",
                "-O1"
            ]
        );
    }

    #[test]
    fn a_profile_on_the_command_line_wins() {
        let release = crate::profile::resolve(None, "release").unwrap();
        let own = r#"{ profile = "mine" }"#;
        let argv = argv_in(
            false,
            &["-build_settings", own],
            None,
            vec!["/w/main.jai"],
            "release",
        );

        assert_eq!(argv, ["/w/main.jai", "-build_settings", own]);
        // Flags for the metaprogram are not the build's.
        let argv = argv_in(
            false,
            &["-", "-build_settings", own],
            None,
            vec!["/w/main.jai"],
            "release",
        );

        assert_eq!(
            argv[1..3],
            ["-build_settings".to_string(), release.data().to_flag()]
        );
    }

    #[test]
    fn the_profile_names_the_output_folders() {
        let release = crate::profile::resolve(None, "release").unwrap();
        let mut argv = os(&["/w/main.jai", "-build_settings", &release.data().to_flag()]);

        place_profile(
            &mut argv,
            &release,
            Path::new("/w/target/out/host/release"),
            Some(Path::new("/w/target/cache/build/k")),
        );
        let placed = jacket_config::profile::Data::parse(argv[2].to_str().unwrap()).unwrap();

        assert_eq!(
            placed.output_path.as_deref(),
            Some("/w/target/out/host/release")
        );
        assert_eq!(
            placed.intermediate_path.as_deref(),
            Some("/w/target/cache/build/k")
        );
        // A profile the user gave stays as written.
        let own = r#"{ profile = "mine" }"#;
        let mut argv = os(&["/w/main.jai", "-build_settings", own]);

        place_profile(&mut argv, &release, Path::new("/o"), None);
        assert_eq!(argv[2], own);
    }

    #[test]
    fn run_splits_program_arguments_unless_interpreting() {
        let args = os(&["m.jai", "-o", "--", "a", "b"]);
        let (jaic, program) = split_run(&args);

        assert_eq!(jaic, &os(&["m.jai", "-o"])[..]);
        assert_eq!(program, &os(&["a", "b"])[..]);
        let args = os(&["m.jai", "-interp", "--", "a"]);
        let (jaic, program) = split_run(&args);

        assert_eq!(jaic.len(), 4);
        assert!(program.is_empty());
    }

    #[test]
    fn the_output_folder_is_used_only_where_nothing_else_places_the_output() {
        let at = |args: &[&str]| placement(&os(args));
        let both = Placement {
            output: true,
            intermediate: true,
        };
        let none = Placement {
            output: false,
            intermediate: false,
        };

        assert_eq!(at(&["m.jai"]), both);
        assert_eq!(at(&["m.jai", "-exe", "app"]), both);
        assert_eq!(at(&["m.jai", "-exe", "bin/app"]), none);
        assert_eq!(at(&["m.jai", "-output_path", "bin"]), none);
        assert_eq!(at(&["-check", "m.jai"]), none);
        assert_eq!(at(&["m.jai", "-interp"]), none);
        assert_eq!(at(&["m.jai", "-deps"]), none);
        assert_eq!(at(&["-help"]), none);
        assert_eq!(
            at(&["m.jai", "-intermediate_path", "objs"]),
            Placement {
                output: true,
                intermediate: false,
            }
        );
        // A metaprogram's or the program's arguments are not jaic's.
        assert_eq!(at(&["m.jai", "-", "-output_path", "x"]), both);
    }

    #[test]
    fn an_options_value_is_never_read_as_a_flag_or_an_input() {
        let args = |list: &[&str]| -> Vec<OsString> { list.iter().map(OsString::from).collect() };

        // `-interp` here is the value of `-add`, so the build still writes output.
        assert!(placement(&args(&["main.jai", "-add", "-interp"])).output);
        assert!(!placement(&args(&["main.jai", "-interp"])).output);
        // `-check` is `-exe`'s value, a name without a folder.
        assert!(placement(&args(&["main.jai", "-exe", "-check"])).output);
        // `-output_path` as a value does not place the output.
        assert!(placement(&args(&["main.jai", "-add", "-output_path"])).output);
        assert!(placement(&args(&["main.jai", "-import_dir", "-intermediate_path"])).intermediate);
        // `x.jai` after `-add` is its value: no input file is named.
        assert!(named_input(&args(&["-add", "x.jai"])).is_none());
        assert_eq!(
            named_input(&args(&["-add", "x.jai", "app.jai"])),
            Some(&OsString::from("app.jai"))
        );
        // The program's own arguments are not jaic's.
        assert_eq!(
            split_run(&args(&["main.jai", "-add", "-interp", "--", "a"])).1,
            args(&["a"])
        );
    }
}
