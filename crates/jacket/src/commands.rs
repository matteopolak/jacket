//! `jacket`'s own commands: `new`, `init`, `config`, `clean`, `explain` and `version`.
use std::path::{Path, PathBuf};
use std::process::{Command, ExitCode, Stdio};

use jacket_config::FILE_NAME;

use crate::cli::{CompletionTool, ConfigAction, ToolchainAction};
use crate::{project, tools};

pub(crate) fn fail(message: impl std::fmt::Display) -> ExitCode {
    crate::status::error(message);
    ExitCode::from(2)
}

// ---- new / init ------------------------------------------------------------------------------

const MANIFEST_BIN: &str = "[project]\nentry = [\"build.jai\"]\n";
const MANIFEST_LIB: &str = "[project]\nentry = [\"module.jai\"]\n";

fn build_jai(name: &str) -> String {
    format!(
        "\
// The build metaprogram: `jacket build` compiles this file, and its #run builds the program.
#import \"Compiler\";
#import \"Extensions/Build_Profile\";

build :: () {{
    // This workspace only runs the build; the program gets one of its own.
    set_build_options_dc(.{{ do_output = false }});

    w := compiler_create_workspace(\"{name}\");
    options := get_build_options(w);
    // The settings of `--release` or `--profile NAME`, and the project's output folder.
    apply_build_profile(*options);
    options.output_executable_name = \"{name}\";
    set_build_options(options, w);

    add_build_file(\"main.jai\", w);
}}

#run build();
"
    )
}

fn main_jai(name: &str) -> String {
    format!("#import \"Basic\";\n\nmain :: () {{\n    print(\"Hello from {name}!\\n\");\n}}\n")
}

fn module_jai(name: &str) -> String {
    format!(
        "// {name}: a library module. Import it with `#import \"{name}\";`.\n\ngreeting :: () -> string {{\n    return \"Hello from {name}!\";\n}}\n"
    )
}

fn write(path: &Path, text: &str) -> Result<(), String> {
    std::fs::write(path, text).map_err(|e| format!("could not write {}: {e}", path.display()))
}

fn scaffold(dir: &Path, name: &str, lib: bool) -> Result<Vec<&'static str>, String> {
    std::fs::create_dir_all(dir).map_err(|e| format!("could not create {}: {e}", dir.display()))?;
    let manifest = if lib {
        format!("{MANIFEST_LIB}\n[package]\nname = \"{name}\"\nversion = \"0.1.0\"\n")
    } else {
        MANIFEST_BIN.to_string()
    };
    let toolchain = format!(
        "\n[toolchain]\nversion = \"{}\"\n",
        env!("CARGO_PKG_VERSION")
    );

    write(&dir.join(FILE_NAME), &format!("{manifest}{toolchain}"))?;
    let mut made = vec![FILE_NAME];

    if lib {
        write(&dir.join("module.jai"), &module_jai(name))?;
        made.push("module.jai");
    } else {
        write(&dir.join("build.jai"), &build_jai(name))?;
        write(&dir.join("main.jai"), &main_jai(name))?;
        made.extend(["build.jai", "main.jai"]);
    }

    Ok(made)
}

fn valid_name(name: &str) -> bool {
    !name.is_empty()
        && name
            .chars()
            .all(|c| c.is_ascii_alphanumeric() || c == '_' || c == '-')
        && !name.starts_with('-')
}

/// Whether `dir` (which may not exist yet) is in no git repository, so one is to be made.
fn needs_repository(dir: &Path) -> Result<bool, String> {
    use crate::git::{Failure, Repo};

    let dir =
        std::path::absolute(dir).map_err(|e| format!("cannot read {}: {e}", dir.display()))?;

    // A `.git` entry is enough: git may refuse to read a repository another user owns.
    if dir.ancestors().any(|d| d.join(".git").exists()) {
        return Ok(false);
    }

    let Some(existing) = dir.ancestors().find(|d| d.is_dir()) else {
        return Ok(true);
    };

    match Repo::at(existing).top() {
        Ok(_) => Ok(false),
        Err(Failure::Failed {
            said,
        }) if said.contains("not a git repository") => Ok(true),
        // A bare repository, or the inside of a `.git` folder: there is no work tree to add to.
        Err(Failure::Failed {
            said,
        }) => Err(format!(
            "git could not tell whether this is in a repository: {said}\nhelp: pass `--no-git` to make the project without one"
        )),
        Err(Failure::Missing) => Err(format!(
            "{}\nhelp: pass `--no-git` to make the project without a repository; `jacket dep` needs one",
            crate::prerequisite::missing(&jaic_toolchain::package::Need::Git, "git", "jacket new")
        )),
        Err(Failure::Unusable(why)) => Err(format!("cannot run git: {why}")),
    }
}

pub(crate) fn new(name: &str, lib: bool, git: bool) -> ExitCode {
    let dir = PathBuf::from(name);
    let Some(last) = dir.file_name() else {
        return fail(format!(
            "`{name}` does not name a new directory\nhelp: `jacket init` creates a project in the current directory"
        ));
    };
    let name = last.to_string_lossy().into_owned();

    if !valid_name(&name) {
        return fail(format!(
            "`{name}` is not a project name\nhelp: use letters, digits, `_` and `-`"
        ));
    }

    if let Some(why) = jacket_config::fs::windows_refuses(&name) {
        return fail(format!("`{name}` is not a project name: {why}"));
    }

    if dir.exists() {
        return fail(format!("`{}` already exists", dir.display()));
    }

    finish_scaffold(&dir, &name, lib, git, true)
}

pub(crate) fn init(lib: bool, git: bool) -> ExitCode {
    let Ok(dir) = std::env::current_dir() else {
        return fail("cannot read the current directory");
    };
    let name = dir
        .file_name()
        .map_or(String::new(), |n| n.to_string_lossy().into_owned());

    if !valid_name(&name) {
        return fail(format!(
            "`{name}` is not a project name\nhelp: use letters, digits, `_` and `-`; `jacket new <name>` makes a directory"
        ));
    }

    if let Some(why) = jacket_config::fs::windows_refuses(&name) {
        return fail(format!("`{name}` is not a project name: {why}"));
    }

    for file in [FILE_NAME, "build.jai", "main.jai", "module.jai"] {
        if dir.join(file).exists() {
            return fail(format!(
                "`{file}` already exists here; `jacket init` does not overwrite"
            ));
        }
    }

    finish_scaffold(&dir, &name, lib, git, false)
}

fn finish_scaffold(dir: &Path, name: &str, lib: bool, git: bool, enter: bool) -> ExitCode {
    // Asked before anything is written, so a failure leaves no half-made project behind.
    let repository = match git.then(|| needs_repository(dir)).transpose() {
        Ok(needed) => needed == Some(true),
        Err(message) => return fail(message),
    };

    let kind = if lib {
        "library"
    } else {
        "program"
    };
    let run = crate::status::Run::begin(name, &format!("new {kind}"));

    let made = scaffold(dir, name, lib).and_then(|mut made| {
        if repository {
            crate::git::Repo::at(dir).init().map_err(|e| e.message)?;
            made.push(".git");
        }

        Ok(made)
    });

    match made {
        Ok(made) => {
            let next = if lib {
                "jacket check"
            } else {
                "jacket run"
            };
            let next = if enter {
                format!("cd {} && {next}", dir.display())
            } else {
                next.to_string()
            };

            for file in &made {
                run.row("created", file);
            }

            run.row("next", &next);
            let verdict = format!("created {}", run.look().bold(name));

            run.ok(&verdict);
            ExitCode::SUCCESS
        }
        Err(message) => {
            run.failed("failed to create", 1);
            fail(message)
        }
    }
}

// ---- config ----------------------------------------------------------------------------------

/// `jacket toolchain`: the targets `--target` accepts, and what this machine has for each.
/// `jacket toolchain check [--tool NAME]... [TARGET]...` fails when something is missing.
pub(crate) fn toolchain(action: Option<ToolchainAction>, cwd: &Path) -> ExitCode {
    let loaded = match project::load(cwd) {
        Ok(loaded) => loaded,
        Err(error) => return fail(error),
    };
    let config = loaded.as_ref().map(|loaded| &loaded.config);
    let lookup = crate::toolchain::lookup();
    let overrides = jaic_toolchain::Overrides::from_env();
    let report = match action {
        None => crate::toolchain::list(config, &lookup, &overrides),
        Some(ToolchainAction::Check {
            tools,
            targets,
        }) => match crate::toolchain::check(&targets, &tools, config, &lookup, &overrides) {
            Ok(report) => report,
            Err(error) => return fail(error),
        },
        Some(ToolchainAction::Add {
            targets,
        }) => {
            return match crate::toolchain::add::add(&targets, config) {
                Ok(()) => ExitCode::SUCCESS,
                Err(error) => fail(error),
            };
        }
        Some(ToolchainAction::List) => {
            jaic::stdout::write_or_exit(&crate::toolchain::add::list(), 1);
            return ExitCode::SUCCESS;
        }
        Some(ToolchainAction::Remove {
            targets,
            all,
        }) => {
            return match crate::toolchain::add::remove(&targets, all, config) {
                Ok(removed) => {
                    let run = crate::status::Run::begin("toolchain", "remove");

                    for path in &removed {
                        run.row("removed", path);
                    }

                    run.ok(&format!("removed {}", removed.len()));

                    ExitCode::SUCCESS
                }
                Err(error) => fail(error),
            };
        }
    };

    jaic::stdout::write_or_exit(&report.text, 1);

    if report.complete {
        ExitCode::SUCCESS
    } else {
        ExitCode::FAILURE
    }
}

pub(crate) fn config(action: ConfigAction, cwd: &Path) -> ExitCode {
    match action {
        ConfigAction::Show => config_show(cwd),
    }
}

fn config_show(cwd: &Path) -> ExitCode {
    let loaded = match project::load(cwd) {
        Ok(Some(loaded)) => loaded,
        Ok(None) => {
            jaic::stdout::write_or_exit(
                &format!(
                    "# no jacket.toml above {}; every setting has its default\n",
                    cwd.display()
                ),
                1,
            );
            return ExitCode::SUCCESS;
        }
        Err(error) => return fail(error),
    };

    match toml::to_string(&loaded.config) {
        Ok(text) => {
            let header = format!(
                "# effective configuration from {}\n# CLI flags override it; settings not listed have \
                 their defaults\n\n",
                loaded.file().display()
            );

            jaic::stdout::write_or_exit(&(header + &text), 1);
            ExitCode::SUCCESS
        }
        Err(error) => fail(error),
    }
}

// ---- clean -----------------------------------------------------------------------------------

/// `jacket clean`: removes the project's output folder (`docs/tools/output-folder.md`), and with
/// `--user-cache` the caches every project shares.
pub(crate) fn clean(args: &crate::cli::CleanArgs, cwd: &Path) -> ExitCode {
    let loaded = match project::load(cwd) {
        Ok(loaded) => loaded,
        Err(error) => return fail(error),
    };
    let project_dir = loaded.as_ref().map_or(cwd, |l| l.dir());
    let config = loaded.as_ref().map(|l| &l.config);
    let mut kinds = Vec::new();

    for name in &args.kind {
        match jacket_output::Kind::from_name(name) {
            Some(kind) => kinds.push(kind),
            None => {
                return fail(format!(
                    "`--kind {name}` is not a kind of output\nhelp: the kinds are `out`, `build`, `run` and `keep`"
                ));
            }
        }
    }

    let folder = match crate::output::folder(project_dir, config, cwd) {
        Ok(folder) => folder,
        Err(error) => return fail(error),
    };
    let shown = crate::shown::path(&folder, cwd);
    let run = crate::status::Run::begin(
        "clean",
        if args.dry_run {
            "dry run"
        } else {
            ""
        },
    );
    let options = jacket_output::CleanOptions {
        kinds: (!kinds.is_empty()).then_some(kinds),
        keep: args.all,
        dry_run: args.dry_run,
    };

    let mut total = 0;
    let mut from = Some(shown.as_str());

    if folder.join(jacket_output::LOCK_DIR).is_dir() {
        let index = match jacket_output::Folder::open(&folder) {
            Ok(index) => index,
            Err(error) => return fail(error),
        };
        let cleaned = match index.clean(&options) {
            Ok(cleaned) => cleaned,
            Err(error) => return fail(error),
        };

        total += report_cleaned(&run, &cleaned, &shown);

        if !args.dry_run && kinds_include_builds(options.kinds.as_deref()) {
            // The compiler's own cache of the library goes with the builds' entries.
            let _ = std::fs::remove_dir_all(folder.join("cache").join(crate::output::MODULE_CACHE));
        }
    } else if args.user_cache {
        run.row("output", &format!("none in {shown}"));
    } else {
        run.ok(&format!("no jacket output in {shown}"));
        return ExitCode::SUCCESS;
    }

    if args.user_cache {
        match clean_user_caches(&run, args.dry_run) {
            Ok(bytes) => total += bytes,
            Err(error) => return fail(error),
        }

        from = None;
    }

    let verb = if args.dry_run {
        "would remove"
    } else {
        "removed"
    };
    let size = jacket_output::size::show(total);

    run.ok(&match from {
        Some(folder) => format!("{verb} {size} from {folder}"),
        None => format!("{verb} {size}"),
    });
    ExitCode::SUCCESS
}

/// Prints a row per kind a clean of the folder `shown` removed (or would), from the index's
/// recorded sizes, and returns the bytes.
fn report_cleaned(run: &crate::status::Run, cleaned: &jacket_output::Cleaned, shown: &str) -> u64 {
    use jacket_output::size::show;

    let mut total = 0;

    for kind in jacket_output::Kind::ALL {
        let (entries, bytes) = cleaned
            .removed
            .iter()
            .filter(|(_, k, _)| *k == kind)
            .fold((0, 0), |(n, b), (_, _, bytes)| (n + 1, b + bytes));

        if entries > 0 {
            total += bytes;
            run.row(
                kind.dir(),
                &format!(
                    "{:<10} {entries} entr{}",
                    show(bytes),
                    if entries == 1 {
                        "y"
                    } else {
                        "ies"
                    }
                ),
            );
        }
    }

    for path in &cleaned.in_use {
        run.row(
            "kept",
            &format!("{shown}/{path} (another jacket is using it)"),
        );
    }

    total
}

/// `--user-cache`: jaic's cache and jacket's (test inputs, the doc theme), shared by every
/// project, a row each. Their sizes come from walking them, since no index covers them. Returns
/// the bytes removed (or that would be).
///
/// jacket's folder goes whole. `JAIC_CACHE_DIR` and `JACKET_TEST_DEPS_DIR` can name any folder,
/// so from those only what the tools write goes.
fn clean_user_caches(run: &crate::status::Run, dry_run: bool) -> Result<u64, String> {
    let jaic = jacket_config::jaic_cache_dir()
        .map_err(|error| format!("cannot find jaic's cache folder: {error}"))?;
    let jacket = jacket_config::user_cache_dir()
        .map_err(|error| format!("cannot find jacket's cache folder: {error}"))?
        .join("jacket");
    let mut total = 0;

    total += clean_entries(
        run,
        "jaic",
        &jaic,
        jacket_config::is_jaic_cache_entry,
        dry_run,
    )?;

    if jacket.exists() {
        total += remove_cached(
            run,
            "jacket",
            &jacket,
            std::slice::from_ref(&jacket),
            dry_run,
        )?;
    }

    if let Some(dir) = jacket_config::env::TEST_DEPS_DIR.non_empty() {
        let dir = PathBuf::from(dir);

        total += clean_entries(run, "test deps", &dir, crate::test::is_deps_entry, dry_run)?;
    }

    // A cache folder of its own has nothing left in it; one with other files stays.
    if !dry_run && jacket_config::env::CACHE_DIR.non_empty().is_none() {
        let _ = std::fs::remove_dir(&jaic);
    }

    Ok(total)
}

/// Removes the entries of `dir` that `ours` names, in one row. Returns their bytes.
fn clean_entries(
    run: &crate::status::Run,
    label: &str,
    dir: &Path,
    ours: fn(&str) -> bool,
    dry_run: bool,
) -> Result<u64, String> {
    let failed = |error: std::io::Error| format!("cannot read {}: {error}", dir.display());
    let entries = match std::fs::read_dir(dir) {
        Ok(entries) => entries,
        Err(error) if error.kind() == std::io::ErrorKind::NotFound => return Ok(0),
        Err(error) => return Err(failed(error)),
    };
    let mut found = Vec::new();

    for entry in entries {
        let entry = entry.map_err(failed)?;

        if entry.file_name().to_str().is_some_and(ours) {
            found.push(entry.path());
        }
    }

    if found.is_empty() {
        return Ok(0);
    }

    remove_cached(run, label, dir, &found, dry_run)
}

/// Removes `paths` (not with `dry_run`), and prints the row of `dir`. Returns their bytes.
fn remove_cached(
    run: &crate::status::Run,
    label: &str,
    dir: &Path,
    paths: &[PathBuf],
    dry_run: bool,
) -> Result<u64, String> {
    let mut bytes = 0;

    for path in paths {
        bytes += jacket_output::measure(path);

        if !dry_run {
            // A link is removed, not what it leads to.
            let removed = if std::fs::symlink_metadata(path).is_ok_and(|meta| meta.is_dir()) {
                std::fs::remove_dir_all(path)
            } else {
                std::fs::remove_file(path)
            };

            removed.map_err(|error| format!("cannot remove {}: {error}", path.display()))?;
        }
    }

    let size = jacket_output::size::show(bytes);

    run.row(label, &format!("{size:<10} {}", dir.display()));
    Ok(bytes)
}

// ---- version ---------------------------------------------------------------------------------

/// The first line a tool prints for its version flag.
fn tool_version(tool: &str) -> String {
    let Ok(program) = tools::locate(tool, "jacket version") else {
        return "not found".into();
    };
    let flag = if tool == tools::JAIC {
        "-version"
    } else {
        "--version"
    };
    let output = Command::new(program)
        .arg(flag)
        .stdin(Stdio::null())
        .output();

    match output {
        Ok(out) if out.status.success() => String::from_utf8_lossy(&out.stdout)
            .lines()
            .next()
            .unwrap_or("")
            .trim()
            .to_string(),
        Ok(_) => "installed (no version reported)".into(),
        Err(e) => format!("cannot run: {e}"),
    }
}

// ---- explain ---------------------------------------------------------------------------------

/// `jacket explain [code]`: what a diagnostic code means, or the list of all of them.
pub(crate) fn explain(code: Option<&str>) -> ExitCode {
    use jaic::diagnostics::Code;
    let Some(name) = code else {
        jaic::stdout::write_or_exit(&explain_list(), 1);
        return ExitCode::SUCCESS;
    };
    // `error[type-mismatch]` pasted whole is fine too.
    let name = name
        .trim()
        .trim_start_matches("error[")
        .trim_start_matches("warning[")
        .trim_end_matches(']');

    if let Some(code) = Code::parse(name) {
        jaic::stdout::write_or_exit(&explain_one(code), 1);
        return ExitCode::SUCCESS;
    }

    if let Some(rule) = jailint::RULES.iter().find(|r| r.name == name) {
        jaic::stdout::write_or_exit(&rule.explanation(), 1);
        return ExitCode::SUCCESS;
    }

    let near = jaic::suggest::closest(
        name,
        Code::ALL
            .iter()
            .map(|code| code.name())
            .chain(jailint::RULES.iter().map(|r| r.name)),
    );

    match near {
        Some(near) => fail(format!(
            "no diagnostic code `{name}`\nhelp: did you mean `{near}`?"
        )),
        None => fail(format!(
            "no diagnostic code `{name}`\nhelp: `jacket explain` lists them all"
        )),
    }
}

fn explain_one(code: jaic::diagnostics::Code) -> String {
    let mut text = format!(
        "{} ({}, {})\n\n{}\n",
        code.name(),
        code.severity().as_str(),
        code.area(),
        wrap(code.summary())
    );

    if let Some(explanation) = code.explanation() {
        text.push('\n');
        text.push_str(&wrap(explanation));
        text.push('\n');
    }

    if let Some(example) = code.example() {
        text.push_str("\nExample:\n\n");

        for line in example.lines() {
            text.push_str(&format!("    {line}\n"));
        }
    }

    text
}

fn explain_list() -> String {
    use jaic::diagnostics::Code;
    let mut areas: Vec<&str> = Vec::new();

    for code in Code::ALL {
        if !areas.contains(&code.area()) {
            areas.push(code.area());
        }
    }

    areas.sort_unstable();
    let width = Code::ALL
        .iter()
        .map(|code| code.name().len())
        .max()
        .unwrap_or(0);
    let mut text = String::new();

    for area in areas {
        text.push_str(&format!("{area}\n"));
        let mut codes: Vec<Code> = Code::ALL
            .iter()
            .copied()
            .filter(|code| code.area() == area)
            .collect();

        codes.sort_by_key(|code| code.name());

        for code in codes {
            text.push_str(&format!("  {:width$}  {}\n", code.name(), code.summary()));
        }

        text.push('\n');
    }

    text.push_str("lint rules\n");
    let mut rules: Vec<_> = jailint::RULES.iter().collect();

    rules.sort_by_key(|r| r.name);
    let width = rules.iter().map(|r| r.name.len()).max().unwrap_or(0);

    for rule in rules {
        text.push_str(&format!("  {:width$}  {}\n", rule.name, rule.summary()));
    }

    text.push_str("\n`jacket explain <code>` says more about one.\n");
    text
}

/// Breaks `text` at 90 columns, keeping its own line breaks.
fn wrap(text: &str) -> String {
    let mut out = Vec::new();

    for paragraph in text.split('\n') {
        let mut line = String::new();

        for word in paragraph.split_whitespace() {
            if !line.is_empty() && line.len() + 1 + word.len() > 90 {
                out.push(std::mem::take(&mut line));
            }

            if !line.is_empty() {
                line.push(' ');
            }

            line.push_str(word);
        }

        out.push(line);
    }

    out.join("\n")
}

/// `jacket completions`: the script for `tool` in `shell` on standard output.
pub(crate) fn completions(shell: argdef::Shell, tool: CompletionTool) -> ExitCode {
    use clap::CommandFactory;

    match tool {
        CompletionTool::Jacket => {
            let shell = match shell {
                argdef::Shell::Bash => clap_complete::Shell::Bash,
                argdef::Shell::Zsh => clap_complete::Shell::Zsh,
                argdef::Shell::Fish => clap_complete::Shell::Fish,
            };
            let mut command = crate::cli::Cli::command();

            // Into memory first: `generate` panics when its writer fails.
            let mut script = Vec::new();

            clap_complete::generate(shell, &mut command, "jacket", &mut script);
            jaic::stdout::write_or_exit(&String::from_utf8_lossy(&script), 1);
        }
        CompletionTool::Jaic => {
            jaic::stdout::write_or_exit(
                &<jaic_cli_args::cli::Cli as argdef::Args>::spec().completions(shell),
                1,
            );
        }
    }

    ExitCode::SUCCESS
}

/// Print the version of jacket and of each tool it runs.
pub(crate) fn version() -> ExitCode {
    let lines: String = std::iter::once(format!("jacket {}\n", env!("CARGO_PKG_VERSION")))
        .chain(
            tools::ALL
                .iter()
                .map(|tool| format!("{tool}: {}\n", tool_version(tool))),
        )
        .collect();

    jaic::stdout::write_or_exit(&lines, 1);
    ExitCode::SUCCESS
}

/// Whether a `jacket clean` that is limited to `kinds` (all, when `None`) removes builds.
fn kinds_include_builds(kinds: Option<&[jacket_output::Kind]>) -> bool {
    kinds.is_none_or(|kinds| kinds.contains(&jacket_output::Kind::Build))
}
