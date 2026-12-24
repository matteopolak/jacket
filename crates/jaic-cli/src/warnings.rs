//! The warnings of a compile, as `-A`, `-W`, `-D`, `[lint]` and the `// jailint: allow(...)`
//! comments leave them: of the program jaic was given and of each one its metaprogram builds.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, OnceLock};

use jaic::build::WorkspaceObserver;
use jaic::diagnostics::{Code, Levels};
use jaic::fxhash::HashSet;
use jaic::sema::Compiler;
use jaic_cli_args::options::CliError;

use super::leak::FreeWhenNeeded;

/// What has been shown, so a warning in a module that two of the build's programs import is
/// printed once.
pub(super) type Shown = Arc<Mutex<HashSet<String>>>;

/// How this build judges warnings.
#[derive(Clone)]
pub(super) struct Judge {
    flags: Levels,
    /// The flags with `jacket.toml`'s levels, read before the compile when a rule it could allow
    /// has to be left off.
    settled: Option<Levels>,
    /// The same, read after a compile that had a warning no flag names. Shared, so the file is
    /// read once however many workspaces the build has.
    late: Arc<OnceLock<Option<Levels>>>,
    path: PathBuf,
    quiet: bool,
    set: jaic::meaning::LintSet,
}

/// What [`Judge::report`] printed.
pub(super) struct Judged {
    pub(super) denied: bool,
    /// The codes of the warnings shown.
    pub(super) codes: Vec<Code>,
}

impl Judge {
    /// The rules a flag allows stay off for the compile. A rule no flag names takes its level
    /// from `jacket.toml`, which is read before the compile only when such a rule could be
    /// allowed there, so a rule the file allows does none of its work either.
    pub(super) fn new(flags: &Levels, path: &Path, quiet: bool) -> Result<Self, CliError> {
        let flagged = jaic::meaning::LintSet::from_levels(flags);
        let settled = if flagged.rules().iter().any(|i| !flags.set_by_name(i.name)) {
            project_lint_levels(path)?.map(|s| flags.clone().with_settings(s))
        } else {
            None
        };
        let set = jaic::meaning::LintSet::from_levels(settled.as_ref().unwrap_or(flags));

        Ok(Judge {
            flags: flags.clone(),
            settled,
            late: Arc::default(),
            path: path.to_path_buf(),
            quiet,
            set,
        })
    }

    /// This judge for a workspace a metaprogram builds.
    pub(super) fn for_workspaces(&self) -> Self {
        let mut judge = self.clone();

        judge.set = judge.set.for_one_workspace();
        judge
    }

    /// Turns the rules on in a compiler, before it compiles.
    pub(super) fn enable(&self, compiler: &mut Compiler) {
        jaic::meaning::enable(compiler, &self.set);
    }

    /// Prints what `compiler` found (`compiled`: it compiled), leaving out what `shown` holds
    /// from another compiler. The `Err` is a `jacket.toml` that cannot be read.
    pub(super) fn report(
        &self,
        compiler: &mut Compiler,
        compiled: bool,
        shown: &Shown,
    ) -> Result<Judged, CliError> {
        // A warning a level allows is dropped before its file is read for comments.
        let mut silencer = jaic::suppress::Silencer::default();
        let state = jaic::meaning::State::default();
        let levels = self.settled.as_ref().unwrap_or(&self.flags);
        let mut found =
            jaic::meaning::check(compiler, &self.set, levels, &state, &mut silencer, compiled);

        // After every rule has been through the comments: what no finding used is stale. The
        // compiler's warnings are never judged, so they need not have been through them.
        found.extend(jaic::meaning::judge_suppressions(
            compiler, levels, &state, &silencer,
        ));
        // A warning no flag names takes its level from the file, which is read here if it was
        // not before the compile.
        let levels = if self.settled.is_none()
            && compiler
                .diag
                .warnings
                .iter()
                .any(|w| !self.flags.set_by_flag(w.code))
        {
            self.late_levels()?.unwrap_or(&self.flags)
        } else {
            levels
        };
        let warnings: Vec<_> = compiler
            .diag
            .warnings
            .iter()
            .filter_map(|w| {
                let path = levels
                    .has_overrides()
                    .then(|| {
                        let source = compiler.src.sources.try_get(w.span.file)?;

                        Some(compiler.src.fs.canonical(Path::new(source.path.as_file()?)))
                    })
                    .flatten();
                let leveled = levels.apply_at(w.clone(), path.as_deref())?;

                // A comment silences a warning whatever level it has, so a denied one too.
                (!silencer.silences(compiler, w)).then_some(leveled)
            })
            .collect();

        found.sort_by(|(_, a), (_, b)| (&a.path, a.start).cmp(&(&b.path, b.start)));
        let denied = warnings
            .iter()
            .any(|w| w.severity == jaic::diagnostics::Severity::Error)
            || found
                .iter()
                .any(|(_, l)| l.level == jaic::diagnostics::Level::Deny);

        if !self.quiet || denied {
            let mut texts: Vec<String> = Vec::with_capacity(warnings.len() + found.len());

            for warning in &warnings {
                if !self.quiet || warning.severity == jaic::diagnostics::Severity::Error {
                    texts.push(compiler.render(warning));
                }
            }

            for (file, lint) in &found {
                if !self.quiet || lint.level == jaic::diagnostics::Level::Deny {
                    texts.push(jaic::meaning::render_lint(compiler, *file, lint));
                }
            }

            let mut shown = shown.lock().expect("lock");

            texts.retain(|text| !shown.contains(text));
            shown.extend(texts.iter().cloned());
            // One write for all of them: a project with thousands of warnings makes a system
            // call each otherwise.
            jaic::progress::report_warnings(&texts);
        }

        let codes = warnings
            .iter()
            .map(|w| w.code)
            .filter(|_| !self.quiet)
            .collect();

        Ok(Judged {
            denied,
            codes,
        })
    }

    /// The flags with `jacket.toml`'s levels, if there is a file.
    fn late_levels(&self) -> Result<Option<&Levels>, CliError> {
        if self.late.get().is_none() {
            let levels =
                project_lint_levels(&self.path)?.map(|s| self.flags.clone().with_settings(s));

            self.late.get_or_init(|| levels);
        }

        Ok(self.late.get().and_then(Option::as_ref))
    }
}

/// The observer of the workspaces a metaprogram builds: their warnings are judged and shown as
/// the program's own are.
pub(super) struct WorkspaceWarnings {
    judge: Judge,
    shown: Shown,
    free: FreeWhenNeeded,
}

impl WorkspaceWarnings {
    /// Judges as `judge`, the program's own, does.
    pub(super) fn new(judge: &Judge, shown: Shown) -> Self {
        WorkspaceWarnings {
            judge: judge.for_workspaces(),
            shown,
            free: FreeWhenNeeded::default(),
        }
    }
}

impl WorkspaceObserver for WorkspaceWarnings {
    fn created(&mut self, compiler: &mut Compiler) {
        self.judge.enable(compiler);
        self.free.created(compiler);
    }

    fn checked(&mut self, compiler: &mut Compiler, compiled: bool) -> bool {
        match self.judge.report(compiler, compiled, &self.shown) {
            Ok(judged) => !judged.denied,
            Err(error) => {
                super::parse::print_cli_error(error);
                false
            }
        }
    }

    fn finished(&mut self, compiler: Box<Compiler>, failed: bool) {
        self.free.finished(compiler, failed);
    }
}

/// The `[lint]` levels of the `jacket.toml` nearest the program's main file, if there is one, so
/// `jaic`, `jacket build` and the language server agree on which warnings are shown. Read only
/// when a warning has a level the flags did not decide, so a compile with nothing to say, or
/// with every rule allowed on the command line, never looks for the file.
fn project_lint_levels(path: &Path) -> Result<Option<jaic::lints::LintLevels>, CliError> {
    let dir = path
        .parent()
        .filter(|p| !p.as_os_str().is_empty())
        .unwrap_or(Path::new("."));
    // Without Windows' verbatim prefix, as the paths of the files the levels are asked about.
    let dir = jaic::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
    let Some(location) = jacket_config::locate(&jacket_config::Disk, &dir) else {
        return Ok(None);
    };
    // Not checked: the problems a check finds are `jailint`'s to report, and running them
    // compiles every path pattern of the file.
    let loaded = jacket_config::load_at(&jacket_config::Disk, location)
        .map_err(|e| CliError::new(e.to_string()))?;

    jaic::lints::LintLevels::from_lint(&loaded.config.lint, loaded.dir())
        .map(Some)
        .map_err(|e| CliError::new(format!("in `{}`, {e}", loaded.file().display())))
}
