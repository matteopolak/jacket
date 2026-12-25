//! `jacket migrate`: rewrite code written for an older Jai to the current language. See
//! `docs/tools/jacket-migrate.md`.
//!
//! The rewriting is `jailint::migrate`; this is the command around it: a dry run that prints
//! the diff by default, `--apply` to write, and the guard that keeps `--apply` from changing a
//! file version control could not give back.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use jailint::migrate::{self, MIGRATIONS, Plan, Selection};

use crate::cli::MigrateArgs;
use crate::status::Style;

pub(crate) fn run(args: &MigrateArgs, cwd: &Path) -> ExitCode {
    if args.list {
        list();
        return ExitCode::SUCCESS;
    }

    match migrate(args, cwd) {
        Ok(code) => code,
        Err(message) => {
            eprintln!("{}", Style::stderr().tagged("error", &message));
            ExitCode::from(2)
        }
    }
}

fn list() {
    let width = MIGRATIONS.iter().map(|m| m.name.len()).max().unwrap_or(0);

    let list: String = MIGRATIONS
        .iter()
        .map(|m| {
            let note = if m.ambiguous {
                " (only with --only)"
            } else {
                ""
            };

            format!("{:width$}  {}{note}\n", m.name, m.summary)
        })
        .collect();

    jaic::stdout::write_or_exit(&list, 1);
}

fn migrate(args: &MigrateArgs, cwd: &Path) -> Result<ExitCode, String> {
    let paths = if args.paths.is_empty() {
        let loaded = crate::project::load(cwd).map_err(|e| e.to_string())?;
        vec![loaded.map_or_else(|| cwd.to_path_buf(), |l| l.dir().to_path_buf())]
    } else {
        args.paths.clone()
    };

    for path in &paths {
        std::fs::metadata(path)
            .map_err(|e| format!("cannot read `{}`: {}", path.display(), jaic::io_reason(&e)))?;
    }

    let first = jaic::canonicalize(&paths[0]).map_err(|e| {
        format!(
            "cannot resolve `{}`: {}",
            paths[0].display(),
            jaic::io_reason(&e)
        )
    })?;
    let start = if first.is_dir() {
        first
    } else {
        first
            .parent()
            .map_or_else(|| cwd.to_path_buf(), Path::to_path_buf)
    };
    let config = jailint::Config::find_on_disk(&start)?.unwrap_or_else(|| jailint::Config {
        root: cwd.to_path_buf(),
        ..jailint::Config::default()
    });

    // `--apply` needs git to undo its edits: say so before the slower checks and the plan.
    if args.apply {
        git_toplevel(&start)?;
    }

    let stdlib = jaic::default_stdlib_dir();

    if let Some(message) = jaic::missing_stdlib(&stdlib) {
        return Err(message);
    }

    let options = jailint::driver::Options {
        compiler_options: jaic::sema::Options::host(),
        source: None,
        paths,
        import_dirs: Vec::new(),
        stdlib: jaic::canonicalize(&stdlib).unwrap_or_else(|_| stdlib.clone()),
        config,
        jobs: 0,
        verbose: false,
        add_sources: Vec::new(),
        limits: jaic::ide::lint_compile::CheckLimits::default(),
        library: false,
        overlay: std::collections::BTreeMap::new(),
    };
    let selection = Selection {
        only: (!args.only.is_empty()).then(|| args.only.clone()),
    };
    let plan = migrate::plan(options, &selection)?;

    let run = crate::status::Run::begin(
        "migrate",
        if args.apply {
            ""
        } else {
            "dry run"
        },
    );

    show(&plan, cwd)?;
    unbuilt_libraries(&plan, &start, &stdlib);
    let status = if plan.rejected.is_empty() {
        ExitCode::SUCCESS
    } else {
        ExitCode::from(1)
    };

    if plan.files.is_empty() {
        verdict(run, &plan, "nothing to migrate");
        return Ok(status);
    }

    let rewrites: usize = plan.files.iter().map(|f| f.applied.len()).sum();

    if !args.apply {
        run.row("next", "run with --apply to write them");
        verdict(
            run,
            &plan,
            &format!(
                "{rewrites} rewrite(s) in {} file(s); nothing written",
                plan.files.len()
            ),
        );

        return Ok(status);
    }

    let targets: Vec<&Path> = plan.files.iter().map(|f| f.path.as_path()).collect();

    guard(&targets, args)?;

    for file in &plan.files {
        write(&file.path, &file.before, &file.after)?;
    }

    verdict(
        run,
        &plan,
        &format!(
            "migrated {} file(s) ({rewrites} rewrite(s))",
            plan.files.len()
        ),
    );
    Ok(status)
}

/// A rewritten import can name a library jacket builds, which nothing has built yet when the
/// installation does not ship it: say what builds it.
fn unbuilt_libraries(plan: &Plan, start: &Path, stdlib: &Path) {
    const FOLDER: &str = "Extensions/Bindings/";

    let target = jaic::sema::Options::host().target();
    let built = crate::project::load(start)
        .ok()
        .flatten()
        .and_then(|loaded| {
            jacket_config::packages::dependency_roots(
                &jacket_config::Disk,
                loaded.dir(),
                &loaded.config,
            )
            .ok()
        });
    let dirs: Vec<PathBuf> = jaic::project::shipped_bindings_dir(stdlib, target)
        .into_iter()
        .chain(jaic::project::default_bindings_dir(stdlib))
        .chain(
            built
                .iter()
                .flat_map(|roots| roots.bindings.built.iter())
                .filter(|(platform, _)| {
                    Some(platform.as_str()) == target.bindings_platform().as_deref()
                })
                .map(|(_, dir)| dir.clone()),
        )
        .collect();
    let mut missing: Vec<&str> = jaic::moved_modules::MOVED_MODULES
        .iter()
        .filter_map(|row| row.to.strip_prefix(FOLDER))
        .filter(|library| {
            let import = format!("\"{FOLDER}{library}\"");

            plan.files
                .iter()
                .any(|file| file.after.contains(&import) && !file.before.contains(&import))
                && !dirs
                    .iter()
                    .any(|dir| dir.join(FOLDER).join(library).join("module.jai").is_file())
        })
        .collect();

    if missing.is_empty() {
        return;
    }

    missing.sort_unstable();
    eprintln!(
        "{}",
        Style::stderr().tagged(
            "help",
            &format!(
                "jacket builds {}: run `jacket dep sync` before the next build",
                missing.join(" and ")
            )
        )
    );
}

/// The closing line: a failure when a migration was rejected, else `text`.
fn verdict(run: crate::status::Run, plan: &Plan, text: &str) {
    if plan.rejected.is_empty() {
        run.ok(text);
    } else {
        run.failed(text, plan.rejected.len());
    }
}

/// Print the diff of each file, which migrations made it, and what needs a person.
fn show(plan: &Plan, cwd: &Path) -> Result<(), String> {
    for file in &plan.files {
        let shown = crate::shown::path(&file.path, cwd);
        let diff = similar::TextDiff::from_lines(&*file.before, &file.after);

        print!(
            "{}",
            diff.unified_diff()
                .context_radius(3)
                .header(&format!("a/{shown}"), &format!("b/{shown}"))
        );

        for applied in &file.applied {
            let (line, column) = line_column(&file.before, applied.start);

            println!("  {shown}:{line}:{column}: {}", applied.migration);
        }
    }

    let style = Style::stderr();

    for m in &plan.manual {
        eprintln!(
            "{}",
            style.tagged(
                "note",
                &format!(
                    "{}: {}: {}",
                    location(&m.path, m.start, plan, cwd)?,
                    m.migration,
                    m.message
                )
            )
        );
    }

    for path in &plan.skipped {
        eprintln!(
            "{}",
            style.tagged(
                "note",
                &format!(
                    "`{}` is not UTF-8 text; it was left as it is",
                    crate::shown::path(path, cwd)
                )
            )
        );
    }

    for r in &plan.rejected {
        eprintln!(
            "{}",
            style.tagged(
                "error",
                &format!(
                    "`{}` was not applied: its rewrites would make code that compiled fail",
                    r.migration
                )
            )
        );

        for e in &r.errors {
            eprintln!(
                "  {}:{}:{}: error[{}]: {}",
                crate::shown::path(&e.path, cwd),
                e.line,
                e.column,
                e.code,
                e.message
            );
        }
    }

    if !plan.rejected.is_empty() {
        eprintln!(
            "{}",
            style.tagged(
                "help",
                "the other migrations are unaffected; please report the code the rejected one came from"
            )
        );
    }

    if !plan.remaining.is_empty() {
        eprintln!(
            "{}",
            style.tagged(
                "note",
                &format!(
                    "{} error(s) no migration covers remain; `jacket check` shows them",
                    plan.remaining.len()
                )
            )
        );
    }

    Ok(())
}

/// `path:line:column` of `offset` in the text the plan ended with for `path`, which is the file
/// on disk when the plan does not change it.
fn location(path: &Path, offset: usize, plan: &Plan, cwd: &Path) -> Result<String, String> {
    let text = match plan.files.iter().find(|f| f.path == path) {
        Some(file) => file.after.clone(),
        None => std::fs::read_to_string(path)
            .map_err(|e| format!("cannot read `{}`: {}", path.display(), jaic::io_reason(&e)))?,
    };
    let (line, column) = line_column(&text, offset);

    Ok(format!("{}:{line}:{column}", crate::shown::path(path, cwd)))
}

fn line_column(text: &str, offset: usize) -> (usize, usize) {
    let before = text.get(..offset).unwrap_or(text);
    let line = before.matches('\n').count() + 1;
    let column = before.rsplit('\n').next().map_or(0, |l| l.chars().count()) + 1;

    (line, column)
}

/// Refuse to write unless version control can give back every file `--apply` changes: each
/// must be tracked by git with no staged or unstaged changes. `--allow-dirty` and
/// `--allow-no-vcs` lift the two halves.
fn guard(targets: &[&Path], args: &MigrateArgs) -> Result<(), String> {
    // A `#load` can reach another repository, or a submodule, which only its own git can answer
    // for.
    let mut trees: BTreeMap<PathBuf, Vec<&Path>> = BTreeMap::new();

    for target in targets {
        let dir = target.parent().unwrap_or(Path::new("."));

        match git_toplevel(dir)? {
            Some(top) => trees.entry(top).or_default().push(target),
            None if args.allow_no_vcs => {}
            None => {
                return Err(format!(
                    "`{}` is not in a git repository, so these edits could not be undone\nhelp: commit the code to git first, or pass --allow-no-vcs",
                    dir.display()
                ));
            }
        }
    }

    if args.allow_dirty {
        return Ok(());
    }

    let mut list = Vec::new();

    for (top, targets) in &trees {
        let dirty = dirty_files(top, targets)?;

        list.extend(dirty.iter().map(|p| format!("  {}", p.display())));
    }

    if list.is_empty() {
        return Ok(());
    }

    Err(format!(
        "these files have changes git has not committed, which the migration would mix with its own:\n{}\nhelp: commit or stash them first, or pass --allow-dirty",
        list.join("\n")
    ))
}

/// The top of the git work tree holding `dir`, or `None` when it is in none.
fn git_toplevel(dir: &Path) -> Result<Option<PathBuf>, String> {
    use crate::git::{Failure, Repo};

    match Repo::at(dir).top() {
        Ok(top) => Ok(Some(jaic::canonicalize(&top).unwrap_or(top))),
        Err(Failure::Failed {
            said,
        }) if said.contains("not a git repository") => Ok(None),
        Err(Failure::Failed {
            said,
        }) => Err(format!(
            "git could not tell where the repository is: {said}"
        )),
        Err(Failure::Missing) if dir.ancestors().any(|d| d.join(".git").exists()) => {
            Err(crate::prerequisite::missing(
                &jaic_toolchain::package::Need::Git,
                "git",
                "jacket migrate",
            ))
        }
        Err(Failure::Missing) => Ok(None),
        Err(Failure::Unusable(why)) => Err(format!("cannot run git: {why}")),
    }
}

/// The targets with staged or unstaged changes, or untracked by git.
fn dirty_files(top: &Path, targets: &[&Path]) -> Result<Vec<PathBuf>, String> {
    let dirty = crate::git::Repo::at(top)
        .dirty(targets)
        .map_err(|e| e.message)?;
    Ok(dirty.iter().map(|path| top.join(path)).collect())
}

/// Replace `path`'s text, which must still be `before`, with `after`, through a temporary file
/// in the same folder so a failed write leaves the original.
fn write(path: &Path, before: &str, after: &str) -> Result<(), String> {
    let now = std::fs::read_to_string(path)
        .map_err(|e| format!("cannot read `{}`: {}", path.display(), jaic::io_reason(&e)))?;

    if now != before {
        return Err(format!(
            "`{}` changed while migrating; nothing more was written\nhelp: run `jacket migrate` again",
            path.display()
        ));
    }

    jacket_config::fs::write_atomic(path, after)
        .map_err(|e| format!("cannot write `{}`: {}", path.display(), jaic::io_reason(&e)))
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_location_in_a_file_that_cannot_be_read_is_an_error() {
        let plan = Plan::default();
        let missing = Path::new("/nowhere/jacket-migrate/a.jai");
        let error = location(missing, 0, &plan, Path::new("/")).unwrap_err();

        assert!(
            error.starts_with("cannot read `/nowhere/jacket-migrate/a.jai`: "),
            "{error}"
        );
        let dir = std::env::temp_dir().join(format!("jacket-migrate-{}", std::process::id()));

        std::fs::create_dir_all(&dir).unwrap();
        let file = dir.join("a.jai");

        std::fs::write(&file, "a\nbc").unwrap();
        assert_eq!(
            location(&file, 3, &plan, &dir).unwrap(),
            format!("{}:2:2", crate::shown::path(&file, &dir))
        );
        let _ = std::fs::remove_dir_all(&dir);
    }
}
