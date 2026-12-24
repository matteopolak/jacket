//! `jacket dep`: git dependencies pinned in `jacket.toml`. See `docs/tools/dependencies.md`.
//!
//! The submodule's commit (its gitlink) is the lock. Every command takes its git access through
//! [`git::Git`], so unit tests use a fake and never start a process.
mod adopt;
mod bindings;
mod check;
mod claim;
mod commands;
mod dedupe;
pub mod forge;
pub mod git;
mod inspect;
mod listing;
pub mod manifest;
mod missing;
pub mod package;
pub mod policy;
mod reach;
pub mod resolve;
mod snapshot;

pub use reach::not_built;
pub mod spec;
pub mod standing;
mod sync;
pub mod types;
pub mod version;
pub mod view;

use std::io::Write;
use std::path::{Path, PathBuf};
use std::process::ExitCode;

use clap::Subcommand;
use jacket_config::{Config, Disk, FILE_NAME};
pub use view::Held;
use view::View;

#[derive(Subcommand, Debug)]
pub enum Action {
    /// Add a dependency: a git repository as a submodule, or a library jacket builds, and its
    /// entry in `[dependencies]`
    Add {
        /// `user/repo` (GitHub), `host/path` or a URL, with an optional `#Module` for one of several
        /// modules in the repository, and an optional `@range`, `@tag` or `@rev`; or the name of a
        /// library `dep search` lists, with an optional `@range` or `@version`
        #[arg(value_parser = spec::parse)]
        spec: spec::Spec,
        /// The module's name and folder under `modules/` (default: the repository's name)
        #[arg(long)]
        name: Option<String>,
        /// The folder of the repository holding `module.jai`
        #[arg(long, value_name = "PATH")]
        module: Option<String>,
        /// How its tags read as versions: `semver` (default), `calendar` or `integer`
        #[arg(long, value_name = "SCHEME", value_parser = version::Scheme::parse)]
        scheme: Option<version::Scheme>,
        /// Text stripped from tags before they are read (`alpha-`)
        #[arg(long, value_name = "TEXT")]
        tag_prefix: Option<String>,
        /// Record this `min-release-age` on the entry (`0` waives the release-age policy for it)
        #[arg(long, value_name = "AGE", value_parser = types::Age::parse_text)]
        min_release_age: Option<String>,
    },
    /// Remove a dependency: its submodule, folder and entry
    Remove {
        name: String,
    },
    /// Show each dependency's pin and whether it is checked out
    List {
        /// Also name the remote tags that are not versions under the entry's scheme
        #[arg(long)]
        all_tags: bool,
        /// Do not ask the remotes for newer versions
        #[arg(long)]
        offline: bool,
    },
    /// Move dependencies to what their entries now allow
    Update {
        /// One dependency (default: all)
        name: Option<String>,
        /// Pin this tag
        #[arg(long, value_name = "TAG", value_parser = spec::At::parse)]
        to: Option<spec::At>,
        /// Record this `min-release-age` on the entry (`0` waives the release-age policy for it)
        #[arg(long, value_name = "AGE", value_parser = types::Age::parse_text, requires = "name")]
        min_release_age: Option<String>,
    },
    /// Check out every pinned commit, as after a fresh clone, and fetch and build the libraries
    /// the program imports
    Sync {
        /// Build only what this program imports; needs no `jacket.toml`
        #[arg(value_name = "FILE")]
        file: Option<PathBuf>,
        /// Build the libraries for this target too (a name `jacket build --target` takes, or an
        /// LLVM triple); without it, for this machine and every target built before
        #[arg(long = "target", value_name = "TARGET")]
        targets: Vec<String>,
    },
    /// Build every recipe's default version into a folder, as a release ships them
    #[command(hide = true)]
    Fill {
        /// Build only these libraries
        #[arg(value_name = "LIBRARY")]
        names: Vec<String>,
        /// The folder, the installation's `bindings/`
        #[arg(long, value_name = "DIR")]
        out: PathBuf,
        /// Write the declarations read for this target instead, and compile nothing
        #[arg(long = "declarations", value_name = "TRIPLE")]
        targets: Vec<String>,
    },
    /// List the libraries jacket can build, with their tested versions
    Search {
        /// Show those whose name or description has this text
        text: Option<String>,
    },
    /// Verify `jacket.toml` and the gitlinks agree and no tag has moved (for CI)
    Check {
        /// Skip the comparison with the remotes' tags
        #[arg(long)]
        offline: bool,
    },
    /// Adopt the submodules already under the module folders
    Init {
        /// Write a new `[resolver] seed` even if there is one
        #[arg(long)]
        reseed: bool,
    },
}

/// A failure, as `error:` with optional `note:` lines.
#[derive(Debug, PartialEq, Eq)]
pub struct DepError {
    pub message: String,
    /// Printed as `note:` lines after the message; a note's later lines are indented under it.
    pub notes: Vec<String>,
    /// The policy refused a version that may be fine later (too new), not one that is wrong:
    /// the release and how long it waits.
    pub held: Option<Box<Held>>,
}

impl DepError {
    /// An error with no notes.
    pub fn new(message: impl Into<String>) -> Self {
        Self {
            message: message.into(),
            notes: Vec::new(),
            held: None,
        }
    }

    /// Whether the policy refused a version that may be fine later.
    pub fn too_new(&self) -> bool {
        self.held.is_some()
    }

    /// Adds a note line.
    #[must_use]
    pub fn note(mut self, note: impl Into<String>) -> Self {
        self.notes.push(note.into());
        self
    }
}

impl std::fmt::Display for DepError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        f.write_str(&self.message)
    }
}

impl From<crate::git::GitError> for DepError {
    fn from(error: crate::git::GitError) -> Self {
        Self {
            message: error.message,
            notes: error.notes,
            held: None,
        }
    }
}

impl From<String> for DepError {
    fn from(message: String) -> Self {
        Self::new(message)
    }
}

/// The result of a `jacket dep` step.
pub type Result<T> = std::result::Result<T, DepError>;

/// The project a command runs in: the nearest `jacket.toml`, as text and as settings.
pub struct Project {
    /// The folder holding `jacket.toml`.
    pub dir: PathBuf,
    /// The path of `jacket.toml`.
    pub file: PathBuf,
    /// The file's text, which edits start from so that comments and layout survive.
    pub text: String,
    /// `text` parsed. In a workspace, `dependencies` holds `[workspace.dependencies]`: that is
    /// what `dep` manages, as one submodule per entry under the root.
    pub config: Config,
    /// The table of `jacket.toml` the entries live in: `dependencies`, or `workspace.dependencies`
    /// when the file is a workspace root.
    pub table: &'static str,
}

/// `config` as `dep` sees it, and the table its entries are written to: a workspace root's
/// `[workspace.dependencies]` stand in for `[dependencies]`.
fn view(mut config: Config) -> (Config, &'static str) {
    if config.workspace.members.is_empty() {
        return (config, "dependencies");
    }

    config.dependencies = std::mem::take(&mut config.workspace.dependencies);
    (config, "workspace.dependencies")
}

impl Project {
    /// The entries that are git submodules: all but the libraries built from recipes.
    pub(crate) fn submodule_entries(
        &self,
    ) -> impl Iterator<Item = (&String, &jacket_config::Dependency)> {
        self.config
            .dependencies
            .iter()
            .filter(|(_, entry)| !bindings::is(entry))
    }

    /// Reads the nearest `jacket.toml` at or above `cwd`, or the root of the workspace that file
    /// belongs to: a workspace's dependencies are pinned once, at its root.
    ///
    /// Fails when there is none, it cannot be read or parsed, or a `[dependencies]` entry is not
    /// usable (see `check_entries`).
    pub fn open(cwd: &Path) -> Result<Self> {
        let Some(location) = jacket_config::locate(&Disk, cwd) else {
            return Err(
                DepError::new(format!("no {FILE_NAME} at or above {}", cwd.display()))
                    .note("run `jacket init` to create a project"),
            );
        };
        let location = match jacket_config::workspace::root_of(&Disk, &location.dir)
            .map_err(|e| DepError::new(e.to_string()))?
        {
            Some((root, _)) => jacket_config::Location {
                dir: root,
            },
            None => location,
        };
        let file = location.file();
        let text = std::fs::read_to_string(&file)
            .map_err(|e| DepError::new(format!("could not read {}: {e}", file.display())))?;
        let (config, _) = jacket_config::parse_noting(&text)
            .map_err(|e| DepError::new(format!("{}: {e}", file.display())))?;
        let (config, table) = view(config);

        check_entries(&config)?;
        Ok(Self {
            dir: location.dir,
            file,
            text,
            config,
            table,
        })
    }

    /// The project of a single program: the one `file` is in, else a project with no settings in
    /// `file`'s folder, which `jaic` searches for the same records. The second value says whether
    /// there is a `jacket.toml`.
    pub fn of_file(file: &Path) -> Result<(Self, bool)> {
        let dir = file
            .parent()
            .ok_or_else(|| DepError::new(format!("{} is not a file", file.display())))?;

        if jacket_config::locate(&Disk, dir).is_some() {
            return Ok((Self::open(dir)?, true));
        }

        let project = Self {
            dir: dir.to_path_buf(),
            file: dir.join(FILE_NAME),
            text: String::new(),
            config: Config::default(),
            table: "dependencies",
        };

        Ok((project, false))
    }

    /// Checks `text`, writes it to `jacket.toml` and takes it over into `config`. A `text` that
    /// fails the check changes neither the file nor this project.
    pub fn save(&mut self, text: String) -> Result<()> {
        let config = jacket_config::parse_noting(&text).map_err(DepError::new)?.0;
        let (config, table) = view(config);

        check_entries(&config)?;
        std::fs::write(&self.file, &text)
            .map_err(|e| DepError::new(format!("could not write {}: {e}", self.file.display())))?;
        self.config = config;
        self.table = table;
        self.text = text;
        Ok(())
    }
}

/// Refuses an entry that cannot be used: a repository that is not an address, a folder that is
/// not inside the project, or more than one of `version`, `tag` and `rev`. Commands then read
/// each entry into [`spec::Source`], [`types::SubPath`] and [`resolve::Asked`] without a failure
/// they have not already reported.
fn check_entries(config: &Config) -> Result<()> {
    for (name, entry) in &config.dependencies {
        if bindings::is(entry) {
            bindings::check_entry(name, entry)?;
            continue;
        }

        if entry.resolved.is_some() || entry.sha256.is_some() {
            return Err(DepError::new(format!(
                "{name}: `resolved` and `sha256` go with `bindings`"
            )));
        }

        spec::Source::parse(&entry.git).map_err(|e| DepError::new(format!("{name}: {e}")))?;
        commands::path_of(name, entry)?;
        resolve::Asked::of(entry).map_err(|e| DepError::new(format!("{name}: {e}")))?;
    }

    Ok(())
}

/// What a command reads and writes besides the project.
pub struct Ctx<'a> {
    pub git: &'a dyn git::Git,
    pub forge: &'a dyn forge::Forge,
    pub cache: &'a mut forge::Cache,
    /// Unix seconds.
    pub now: i64,
    pub out: &'a mut dyn Write,
    pub err: &'a mut dyn Write,
    /// How results, warnings and errors are painted.
    pub view: View,
    /// Releases the policy held back while choosing versions, for the result to show.
    pub held: Vec<Held>,
    /// Rows made while the command runs (a shared copy added or removed), which its result
    /// prints with its own.
    pub rows: Vec<String>,
    /// Held while a command changes the repository, so an interrupt waits for it to finish or
    /// undo, and until its errors are printed.
    pub finishing: Option<jaic_toolchain::stop_with_parent::FinishFirst>,
}

/// Runs `action` in the project at or above `cwd`, printing to the terminal, and returns the
/// exit status: 0 when it succeeded, 1 when it finished but found a problem (`check`), 2 after
/// printing an error.
pub fn run(action: Action, cwd: &Path) -> ExitCode {
    let (stdout, stderr) = (&mut std::io::stdout(), &mut std::io::stderr());
    let mut cache = forge::Cache::open();
    let now = std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map_or(0, |d| d.as_secs() as i64);
    let mut ctx = Ctx {
        git: &git::RealGit,
        forge: &forge::Http::from_env(),
        cache: &mut cache,
        now,
        out: stdout,
        err: stderr,
        view: View::stdout(),
        held: Vec::new(),
        rows: Vec::new(),
        finishing: None,
    };
    let result = commands::dispatch(action, cwd, &mut ctx);

    if let Err(error) = ctx.cache.save() {
        let _ = writeln!(ctx.err, "{}", ctx.view.warning(&error));
    }

    match result {
        Ok(true) => ExitCode::SUCCESS,
        Ok(false) => ExitCode::from(1),
        Err(error) => {
            let _ = writeln!(ctx.err, "{}", ctx.view.error(&error.message, &error.notes));

            ExitCode::from(2)
        }
    }
}

/// A build with a dependency whose submodule is not checked out cannot find its module: says
/// which, and how to fix it. Nothing is fetched here.
pub fn require_checked_out(config: &Config, dir: &Path) -> std::result::Result<(), String> {
    let mut missing: Vec<String> = Vec::new();

    for (name, entry) in config.dependencies.iter().filter(|(_, e)| !bindings::is(e)) {
        // A workspace dependency's folder is written relative to the member that uses it.
        let (shown, at) = if entry.workspace {
            let path = entry
                .path
                .clone()
                .unwrap_or_else(|| format!("modules/{name}"));
            let at = dir.join(&path);

            (path, at)
        } else {
            let path = commands::path_of(name, entry).map_err(|e| e.message)?;

            (path.to_string(), path.under(dir))
        };

        if !at.join(".git").exists() {
            missing.push(shown);
        }
    }

    if missing.is_empty() {
        return Ok(());
    }

    Err(format!(
        "{} not checked out\nhelp: run `jacket dep sync`",
        missing.join(", ")
    ))
}
