//! The linter's settings: the `[lint]` section of `jacket.toml`.
//!
//! ```toml
//! [lint]
//! exclude = ["tests/corpus/**"]
//! max-nesting = 6
//!
//! [lint.rules]
//! float_equality = "warn"
//! lossy_xx = "allow"
//!
//! [[lint.overrides]]
//! paths = ["tests/**"]
//! rules = { float_equality = "allow" }
//!
//! [lint.portability]
//! targets = ["linux", "macos", "windows"]
//! portable = ["stdlib/**"]
//!
//! [lint.portability.platforms]
//! "stdlib/POSIX/**" = ["linux", "macos"]
//! ```
//!
//! Anything the schema does not know under `[lint]` is an error, so a typo does not silently
//! keep a rule on.
use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex};

use jacket_config::{Disk, Files, Lint, PathPattern};
pub use jaic::diagnostics::Level;
use jaic::diagnostics::{Code, Severity};
use jaic::fxhash::HashMap;
pub use jaic::lints::{COMPILER, Category, LintLevels, Override};
use jaic::target::{TargetCpu, TargetOs};

/// The linter's settings for one `jacket.toml` (or none), merged with the command-line flags.
///
/// A setting left as `None` falls back to the matching `DEFAULT_*` constant when a rule reads it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Config {
    /// Whether the lifetime rules need a problem on every path (`must`) or on any path
    /// (`strict`); `None` leaves it to the rules' default.
    pub lifetime_mode: Option<jacket_config::LifetimeMode>,
    /// Invocation-level setting, preserved across nested configuration discovery.
    pub flag_lifetime_mode: Option<jacket_config::LifetimeMode>,
    /// The rule levels: `[lint.rules]`, `[[lint.overrides]]` and the command-line flags, resolved
    /// by `jaic::lints` so every tool answers alike.
    pub levels: LintLevels,
    /// `--max-nesting` from the command line: it wins over every `jacket.toml`.
    pub flag_max_nesting: Option<usize>,
    /// Each file uses the nearest `jacket.toml` above it (see [`Configs`]); `--config` leaves
    /// this off so that one file settles everything.
    pub discover: bool,
    /// Patterns of paths not to lint, relative to `root`.
    pub exclude: Vec<PathPattern>,
    /// How many blocks deep code may nest before `excessive_nesting` fires.
    pub max_nesting: Option<usize>,
    /// The score above which `cognitive_complexity` fires.
    pub max_complexity: Option<usize>,
    /// The parameter count above which `too_many_arguments` fires.
    pub max_arguments: Option<usize>,
    /// The `bool` parameter count above which `excessive_bools` fires.
    pub max_bools: Option<usize>,
    /// The size in bytes above which `large_stack_array` fires.
    pub max_stack_array_bytes: Option<usize>,
    /// The bytes of fixed-size locals above which `freestanding` reports a stack frame.
    pub max_frame_bytes: Option<usize>,
    /// Numbers `magic_number` lets through, besides its built-in ones.
    pub magic_number_allow: Vec<f64>,
    /// Whole numbers below this magnitude are not magic.
    pub magic_number_min: Option<f64>,
    /// `magic_number` also checks files in `tests` folders.
    pub magic_number_in_tests: Option<bool>,
    /// Directory of the configuration file (or the working directory).
    pub root: PathBuf,
    /// Which code `platform_leak` holds to every operating system.
    pub portability: Portability,
    /// The file the settings came from, if any.
    pub source: Option<PathBuf>,
    /// `[project] import-path` of the file the settings came from, as absolute folders.
    pub import_dirs: Vec<PathBuf>,
    /// The folders each dependency's own files search: its package folder and `import-path`.
    pub package_imports: Vec<(PathBuf, Vec<PathBuf>)>,
    /// The builds of the project's libraries, per target.
    pub bindings: jacket_config::bindings::Roots,
}

/// The settings of every file in a run: each file uses the nearest `jacket.toml` above it,
/// whichever roots were listed, with the command-line levels on top. When the base [`Config`] is
/// not `discover`ing (`--config`), it holds for every file.
pub struct Configs {
    base: Arc<Config>,
    /// Settings by the directory they were asked for.
    found: Mutex<HashMap<PathBuf, Arc<Config>>>,
    /// Errors of the nested files, for the caller to report.
    errors: Mutex<Vec<String>>,
}

impl Configs {
    /// Starts a run's settings from `base`; nested `jacket.toml` files are read when first asked for.
    pub fn new(base: &Config) -> Configs {
        Configs {
            base: Arc::new(base.clone()),
            found: Mutex::default(),
            errors: Mutex::default(),
        }
    }

    /// The settings of the run's first root (or the file given with `--config`).
    pub fn base(&self) -> &Config {
        &self.base
    }

    /// The settings that hold for the file or directory at `path`.
    pub fn at(&self, path: &Path) -> Arc<Config> {
        if !self.base.discover {
            return self.base.clone();
        }

        let dir = if path.is_dir() {
            Some(path)
        } else {
            path.parent()
        };
        let Some(dir) = dir else {
            return self.base.clone();
        };
        let mut found = self.found.lock().expect("configs lock");

        if let Some(config) = found.get(dir) {
            return config.clone();
        }

        let config = self.load_near(dir, &mut found);

        found.insert(dir.to_path_buf(), config.clone());
        config
    }

    fn load_near(&self, dir: &Path, found: &mut HashMap<PathBuf, Arc<Config>>) -> Arc<Config> {
        let Some(location) = jacket_config::locate(&Disk, dir) else {
            return self.base.clone();
        };

        if location.dir == self.base.root {
            return self.base.clone();
        }

        if let Some(config) = found.get(&location.dir) {
            return config.clone();
        }

        let loaded = jacket_config::load_at_checked(&Disk, location.clone(), CHECKS)
            .map_err(|e| e.to_string())
            .and_then(Config::from_loaded);
        let config = match loaded {
            Ok(config) => self.base.invocation_over(config),
            Err(e) => {
                self.errors.lock().expect("configs lock").push(e);
                self.base.clone()
            }
        };

        found.insert(location.dir, config.clone());
        config
    }

    /// Whether `path` is excluded by the run's settings or those nearest to it.
    pub fn excluded(&self, path: &Path) -> bool {
        self.base.excluded(path) || self.at(path).excluded(path)
    }

    /// Records a problem the run cannot go on past, for the caller to report with the others.
    pub fn fail(&self, message: String) {
        self.errors.lock().expect("configs lock").push(message);
    }

    /// Nested configuration files that could not be read; their files used the base settings.
    pub fn take_errors(&self) -> Vec<String> {
        std::mem::take(&mut self.errors.lock().expect("configs lock"))
    }
}

/// The operating systems `platform_leak` checks portable code on when `targets` is left out.
pub const DEFAULT_PORTABILITY_TARGETS: [TargetOs; 3] =
    [TargetOs::Linux, TargetOs::MacOS, TargetOs::Windows];

/// `[lint.portability]`: the code that must build on every operating system it is built for.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Portability {
    /// The systems portable code is built for; empty means [`DEFAULT_PORTABILITY_TARGETS`].
    pub targets: Vec<TargetOs>,
    /// Patterns relative to `Config::root` of the code that must build on every target.
    pub portable: Vec<PathPattern>,
    /// The CPUs the code is built for; empty means [`DEFAULT_PORTABILITY_CPUS`].
    pub cpus: Vec<TargetCpu>,
    /// Patterns of files that build only on the listed systems and CPUs.
    pub platforms: Vec<(PathPattern, Platforms)>,
}

impl Portability {
    /// The CPUs the code is checked on.
    pub fn cpus(&self) -> &[TargetCpu] {
        if self.cpus.is_empty() {
            &DEFAULT_PORTABILITY_CPUS
        } else {
            &self.cpus
        }
    }

    /// The systems portable code is checked on.
    pub fn targets(&self) -> &[TargetOs] {
        if self.targets.is_empty() {
            &DEFAULT_PORTABILITY_TARGETS
        } else {
            &self.targets
        }
    }
}

/// The CPUs `unportable_asm` checks when `cpus` is left out.
pub const DEFAULT_PORTABILITY_CPUS: [TargetCpu; 2] = [TargetCpu::X64, TargetCpu::Arm64];

/// Where a file builds: an entry of `[lint.portability.platforms]` or a `platforms(...)` comment.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Platforms {
    /// The systems; none for a file no target builds.
    pub systems: Vec<TargetOs>,
    /// The CPUs; empty means every CPU.
    pub cpus: Vec<TargetCpu>,
}

impl Platforms {
    /// The list `names` states. One that names only CPUs builds on every system.
    fn of(names: impl IntoIterator<Item = Result<Platform, String>>) -> Result<Self, String> {
        let mut listed = Platforms::default();

        for name in names {
            match name? {
                Platform::Os(os) => listed.systems.push(os),
                Platform::Cpu(cpu) => listed.cpus.push(cpu),
            }
        }

        if listed.systems.is_empty() && !listed.cpus.is_empty() {
            listed.systems = DEFAULT_PORTABILITY_TARGETS.to_vec();
        }

        Ok(listed)
    }

    /// Whether the file builds for `cpu`.
    pub fn builds_for(&self, cpu: TargetCpu) -> bool {
        !self.systems.is_empty() && (self.cpus.is_empty() || self.cpus.contains(&cpu))
    }
}

/// One name of a list.
enum Platform {
    Os(TargetOs),
    Cpu(TargetCpu),
}

/// Where a `// jailint: platforms(linux, x64)` comment in the first lines of a file (before any
/// code) restricts it to; names that are neither a system nor a CPU are ignored.
pub fn file_platforms(text: &str) -> Option<Platforms> {
    let mut rest = text;

    loop {
        rest = rest.trim_start();

        // A licence in a block comment may come first.
        if let Some(inside) = rest.strip_prefix("/*") {
            rest = after_block_comment(inside)?;
            continue;
        }

        let (line, following) = rest.split_once('\n').unwrap_or((rest, ""));

        rest = following;

        let comment = line.strip_prefix("//")?;
        let Some(rest) = comment.trim().strip_prefix("jailint:") else {
            continue;
        };
        let Some(list) = rest.trim().strip_prefix("platforms") else {
            continue;
        };
        let inner = list.trim().strip_prefix('(')?;
        let inner = &inner[..inner.find(')')?];
        let names = inner
            .split(',')
            .filter_map(|name| platform(name.trim()))
            .map(Ok);

        return Platforms::of(names).ok();
    }
}

/// What follows the block comment `inside` is the rest of; `None` when nothing closes it. Block
/// comments nest.
fn after_block_comment(inside: &str) -> Option<&str> {
    let mut open = 1;
    let mut at = 0;

    while open > 0 {
        let next = at
            + inside[at..]
                .find("/*")
                .unwrap_or(usize::MAX - at)
                .min(inside[at..].find("*/")?);

        open = if inside[next..].starts_with("/*") {
            open + 1
        } else {
            open - 1
        };
        at = next + 2;
    }

    Some(&inside[at..])
}

/// The operating system or CPU a portability setting names.
fn platform(name: &str) -> Option<Platform> {
    system(name)
        .map(Platform::Os)
        .or_else(|| cpu(name).map(Platform::Cpu))
}

/// The operating system a `platform_leak` setting names.
fn system(name: &str) -> Option<TargetOs> {
    DEFAULT_PORTABILITY_TARGETS
        .into_iter()
        .find(|os| jaic::target::os_name(*os) == name)
}

/// The name of a CPU in a portability setting.
pub(crate) fn cpu_name(cpu: TargetCpu) -> &'static str {
    match cpu {
        TargetCpu::X64 => "x64",
        TargetCpu::Arm64 => "arm64",
        _ => "wasm32",
    }
}

fn cpu(name: &str) -> Option<TargetCpu> {
    [TargetCpu::X64, TargetCpu::Arm64, TargetCpu::Wasm]
        .into_iter()
        .find(|&cpu| cpu_name(cpu) == name)
}

/// The nesting depth `excessive_nesting` allows when nothing sets it.
pub const DEFAULT_MAX_NESTING: usize = 6;

/// The cognitive complexity `cognitive_complexity` allows when nothing sets it.
pub const DEFAULT_MAX_COMPLEXITY: usize = 25;

/// The parameters `too_many_arguments` allows when nothing sets it.
pub const DEFAULT_MAX_ARGUMENTS: usize = 7;

/// The `bool` parameters `excessive_bools` allows when nothing sets it.
pub const DEFAULT_MAX_BOOLS: usize = 3;

/// The bytes a local array may take for `large_stack_array` when nothing sets it (64 KiB).
pub const DEFAULT_MAX_STACK_ARRAY_BYTES: usize = 64 * 1024;

/// The bytes of fixed-size locals a procedure may hold for `freestanding` when nothing sets
/// `[lint.freestanding] max-frame-bytes`.
pub const DEFAULT_MAX_FRAME_BYTES: usize = 1024;

/// Whole numbers below this magnitude are not magic when nothing sets `magic-number-min`.
pub const DEFAULT_MAGIC_NUMBER_MIN: f64 = 3.0;

/// The numbers `magic_number` lets through.
#[derive(Clone, Debug)]
pub struct MagicNumbers {
    /// Allowed exactly (and negated).
    pub allow: Vec<f64>,
    /// Whole numbers below this magnitude are allowed.
    pub min: f64,
    /// Files in `tests` folders are checked too.
    pub in_tests: bool,
}

impl Default for MagicNumbers {
    fn default() -> Self {
        MagicNumbers {
            allow: Vec::new(),
            min: DEFAULT_MAGIC_NUMBER_MIN,
            in_tests: false,
        }
    }
}

impl Config {
    /// The deepest block nesting `excessive_nesting` accepts.
    pub fn max_nesting(&self) -> usize {
        self.max_nesting.unwrap_or(DEFAULT_MAX_NESTING)
    }

    /// The numbers `magic_number` lets through.
    pub fn magic_numbers(&self) -> MagicNumbers {
        MagicNumbers {
            allow: self.magic_number_allow.clone(),
            min: self.magic_number_min.unwrap_or(DEFAULT_MAGIC_NUMBER_MIN),
            in_tests: self.magic_number_in_tests.unwrap_or(false),
        }
    }

    /// The level of `rule` outside every override: a flag, else its own setting, else its
    /// category's, else the category default.
    pub fn level(&self, rule: &crate::RuleInfo) -> Level {
        self.levels.level(rule.lint(), None)
    }

    /// The level of `rule` in the file at `path`: as [`Config::level`], with the last
    /// `[[lint.overrides]]` entry matching `path` that names the rule or its category taking
    /// the place of `[lint.rules]`.
    pub fn level_at(&self, rule: &crate::RuleInfo, path: &Path) -> Level {
        self.levels.level(rule.lint(), Some(path))
    }

    /// The level of the compiler's warning `code` in the file at `path`: set by its name or by
    /// `compiler` for any, in the same places and order as a rule's level.
    pub fn compiler_level(&self, code: Code, path: &Path) -> Level {
        let info = jaic::lints::resolve(code.name())
            .unwrap_or_else(|| panic!("`{}` is not a registered compiler warning", code.name()));

        self.levels.level(info, Some(path))
    }

    /// Settings from a `[lint]` section whose paths are relative to `root`.
    pub fn from_lint(lint: &Lint, root: &Path) -> Result<Config, String> {
        if let Some(i) = lint
            .exclude
            .iter()
            .position(|p| p.as_str().trim_matches('/').is_empty())
        {
            return Err(format!(
                "`exclude` entry {} is empty and would match nothing\nhelp: write a path or glob such as \"tests/**\", or remove the entry",
                i + 1
            ));
        }

        let mut config = Config {
            root: root.to_path_buf(),
            exclude: lint.exclude.clone(),
            max_nesting: lint.max_nesting,
            max_complexity: lint.max_complexity,
            max_arguments: lint.max_arguments,
            max_bools: lint.max_bools,
            max_stack_array_bytes: lint.max_stack_array_bytes,
            max_frame_bytes: lint.freestanding.as_ref().and_then(|f| f.max_frame_bytes),
            magic_number_allow: lint.magic_number_allow.clone(),
            magic_number_min: lint.magic_number_min,
            magic_number_in_tests: lint.magic_number_in_tests,
            lifetime_mode: lint.lifetimes.as_ref().map(|l| l.mode),
            ..Config::default()
        };

        config.levels = LintLevels::from_lint(lint, root)?;
        config.portability = portability(&lint.portability)?;

        Ok(config)
    }

    /// Whether the file at `path` is held to every target: it matches a `portable` glob.
    pub fn is_portable(&self, path: &Path) -> bool {
        let text = self.relative(path);
        self.portability.portable.iter().any(|p| p.is_match(&text))
    }

    /// Whether the file at `path` builds on `os` as the configuration says: the `platforms` glob
    /// that matches it most specifically (the most characters that are not `*` or `?`) lists
    /// `os`, or none matches. Globs of equal specificity must all list it. (A `platforms(...)`
    /// comment in the file restricts it further; see [`file_platforms`].)
    pub fn builds_on(&self, path: &Path, os: TargetOs) -> bool {
        let text = self.relative(path);
        let matching = || {
            self.portability
                .platforms
                .iter()
                .filter(|(pattern, _)| pattern.is_match(&text))
        };
        let best = matching().map(|(pattern, _)| pattern.specificity()).max();

        matching()
            .filter(|(pattern, _)| Some(pattern.specificity()) == best)
            .all(|(_, listed)| listed.systems.contains(&os))
    }

    /// Whether the file at `path` is built for `cpu` as the configuration says, by the same
    /// globs as [`Config::builds_on`].
    pub fn builds_for(&self, path: &Path, cpu: TargetCpu) -> bool {
        let text = self.relative(path);
        let matching = || {
            self.portability
                .platforms
                .iter()
                .filter(|(pattern, _)| pattern.is_match(&text))
        };
        let best = matching().map(|(pattern, _)| pattern.specificity()).max();

        matching()
            .filter(|(pattern, _)| Some(pattern.specificity()) == best)
            .all(|(_, listed)| listed.builds_for(cpu))
    }

    /// The settings of the nearest config directory above `start`; `Ok(None)` when there is
    /// none. `files` is the disk, or an editor's buffers over it.
    pub fn find(files: &dyn Files, start: &Path) -> Result<Option<Config>, String> {
        match jacket_config::load_checked(files, start, CHECKS) {
            Ok(Some(loaded)) => Self::from_loaded(loaded).map(Some),
            Ok(None) => Ok(None),
            Err(e) => Err(e.to_string()),
        }
    }

    /// Settings of the `jacket.toml` (or another file in its format) at `path`.
    pub fn load(path: &Path) -> Result<Config, String> {
        // Paths checked against `exclude` are canonical, so the root must be too.
        let dir = match path.parent() {
            Some(dir) if !dir.as_os_str().is_empty() => dir,
            _ => Path::new("."),
        };
        let dir = &jaic::canonicalize(dir).unwrap_or_else(|_| dir.to_path_buf());
        let text = std::fs::read_to_string(path).map_err(|e| {
            format!(
                "could not read config `{}`: {}",
                path.display(),
                jaic::io_reason(&e)
            )
        })?;
        let parsed =
            jacket_config::parse(&text).map_err(|e| format!("in `{}`, {e}", path.display()))?;
        let mut config = Self::from_lint(&parsed.lint, dir)
            .map_err(|e| format!("in `{}`, {e}", path.display()))?;

        config.source = Some(path.to_path_buf());
        Ok(config)
    }

    /// `config` with this run's command-line levels on top.
    fn invocation_over(&self, mut config: Config) -> Arc<Config> {
        config.levels.flags.clone_from(&self.levels.flags);
        config.levels.deny_warnings = self.levels.deny_warnings;
        config.discover = true;

        if self.flag_lifetime_mode.is_some() {
            config.flag_lifetime_mode = self.flag_lifetime_mode;
            config.lifetime_mode = self.flag_lifetime_mode;
        }

        if self.flag_max_nesting.is_some() {
            config.max_nesting = self.flag_max_nesting;
            config.flag_max_nesting = self.flag_max_nesting;
        }

        Arc::new(config)
    }

    fn from_loaded(loaded: jacket_config::Loaded) -> Result<Config, String> {
        let source = loaded.file();

        if let Some(problem) = loaded.problems.first() {
            return Err(format!("in `{}`, {problem}", source.display()));
        }

        let mut config = Config::from_lint(&loaded.config.lint, loaded.dir())
            .map_err(|e| format!("in `{}`, {e}", source.display()))?;

        config.source = Some(source);
        config.import_dirs = loaded.config.project.import_dirs(loaded.dir());
        let roots = jacket_config::packages::dependency_roots(
            &jacket_config::Disk,
            loaded.dir(),
            &loaded.config,
        )
        .map_err(|e| e.to_string())?;

        config.import_dirs.extend(roots.modules);
        config.package_imports = roots.packages;
        config.bindings = roots.bindings;
        Ok(config)
    }

    /// The nearest settings on disk above `start`.
    pub fn find_on_disk(start: &Path) -> Result<Option<Config>, String> {
        Self::find(&Disk, start)
    }

    /// Whether `path` matches an `exclude` pattern.
    pub fn excluded(&self, path: &Path) -> bool {
        let text = self.relative(path);
        self.exclude.iter().any(|p| p.is_match(&text))
    }

    /// `path` relative to `root`, with `/` separators, for matching globs.
    fn relative(&self, path: &Path) -> String {
        jacket_config::relative_text(path, &self.root)
    }
}

/// The check of `[lint]` that `jacket_config` runs as a file is loaded: rule, category and
/// operating-system names must exist, paths must make sense.
fn check_lint(config: &jacket_config::Config, dir: &Path) -> Result<(), String> {
    Config::from_lint(&config.lint, dir).map(|_| ())
}

/// The checks a tool that reads `[lint]` passes to `jacket_config::load_checked`.
pub const CHECKS: &[jacket_config::Check] = &[check_lint];

/// Checked `[lint.portability]` settings.
fn portability(settings: &jacket_config::Portability) -> Result<Portability, String> {
    let unknown_system = |name: &str, key: &str| {
        format!(
            "unknown operating system \"{name}\" in `{key}`\nhelp: use \"linux\", \"macos\" or \"windows\""
        )
    };
    let unknown_cpu = |name: &str, key: &str| {
        format!("unknown CPU \"{name}\" in `{key}`\nhelp: use \"x64\", \"arm64\" or \"wasm32\"")
    };
    let mut out = Portability {
        targets: settings
            .targets
            .iter()
            .map(|name| {
                system(name).ok_or_else(|| unknown_system(name, "lint.portability.targets"))
            })
            .collect::<Result<_, _>>()?,
        cpus: settings
            .cpus
            .iter()
            .map(|name| cpu(name).ok_or_else(|| unknown_cpu(name, "lint.portability.cpus")))
            .collect::<Result<_, _>>()?,
        portable: settings.portable.clone(),
        platforms: Vec::new(),
    };

    for (pattern, names) in &settings.platforms {
        let key = format!("lint.portability.platforms.\"{pattern}\"");
        let listed = Platforms::of(
            names
                .iter()
                .map(|name| platform(name).ok_or_else(|| unknown_system(name, &key))),
        )?;

        out.platforms.push((pattern.clone(), listed));
    }

    Ok(out)
}

/// The compiler's warnings, which settings and flags name as they name rules. The linter's own
/// diagnostics (`lint-incomplete`) are not among them.
pub fn compiler_warnings() -> impl Iterator<Item = Code> {
    Code::ALL
        .iter()
        .copied()
        .filter(|c| c.severity() == Severity::Warning && c.area() != "tools")
}

#[cfg(test)]
mod tests {
    use super::*;

    fn parse(text: &str) -> Result<Config, String> {
        let parsed = jacket_config::parse(text)?;
        Config::from_lint(&parsed.lint, Path::new("/r"))
    }

    #[test]
    fn parses_rules_and_excludes() {
        let text = "[lint]\n# settings\nexclude = [\n  \"tests/**\", # fixtures\n  \"a.jai\",\n]\n\n[lint.rules]\nfloat_equality = \"deny\" # strict\n";
        let config = parse(text).unwrap();

        assert_eq!(
            config
                .exclude
                .iter()
                .map(PathPattern::as_str)
                .collect::<Vec<_>>(),
            ["tests/**", "a.jai"]
        );
        assert_eq!(config.level(rule("float_equality")), Level::Deny);
        assert_eq!(config.level(rule("lossy_xx")), Level::Allow);
    }

    fn rule(name: &str) -> &'static crate::RuleInfo {
        crate::RULES.iter().find(|r| r.name == name).unwrap()
    }

    #[test]
    fn categories_set_their_rules_unless_a_rule_says_otherwise() {
        let text =
            "[lint.rules]\npedantic = \"warn\"\nlossy_xx = \"allow\"\ncorrectness = \"warn\"\n";
        let config = parse(text).unwrap();

        assert_eq!(config.level(rule("float_equality")), Level::Warn);
        assert_eq!(config.level(rule("lossy_xx")), Level::Allow);
        assert_eq!(config.level(rule("double_free")), Level::Warn);
        // `unused_import` belongs to jaic, so it is read from the registry, not from `RULES`.
        let unused_import = jaic::lints::lint("unused_import").unwrap();

        assert_eq!(config.levels.level(unused_import, None), Level::Warn);
        let defaults = parse("").unwrap();

        assert_eq!(defaults.level(rule("double_free")), Level::Deny);
        assert!(parse("[lint.rules]\npedantc = \"warn\"").is_err_and(|e| e.contains("pedantic")));
    }

    #[test]
    fn compiler_warnings_take_levels_like_rules() {
        let text = "[lint.rules]\ncompiler = \"allow\"\nformat-missing-argument = \"deny\"\n\n[[lint.overrides]]\npaths = [\"tests/**\"]\nrules = { format-extra-argument = \"allow\" }\n\n[[lint.overrides]]\npaths = [\"tests/strict\"]\nrules = { format-missing-argument = \"warn\" }\n";
        let mut config = parse(text).unwrap();
        let at = |c: &Config, code: Code, p: &str| c.compiler_level(code, Path::new(p));
        let lenient = Code::FormatMissingArgument;

        assert_eq!(at(&config, lenient, "/r/src/a.jai"), Level::Deny);
        assert_eq!(at(&config, lenient, "/r/tests/a.jai"), Level::Deny);
        assert_eq!(at(&config, lenient, "/r/tests/strict/a.jai"), Level::Warn);
        assert_eq!(
            at(&config, Code::FormatExtraArgument, "/r/src/a.jai"),
            Level::Allow
        );
        assert_eq!(
            at(&config, Code::FormatExtraArgument, "/r/tests/a.jai"),
            Level::Allow
        );
        config
            .levels
            .flags
            .insert("format-extra-argument".into(), Level::Warn);
        config.levels.deny_warnings = true;
        assert_eq!(
            at(&config, Code::FormatExtraArgument, "/r/src/a.jai"),
            Level::Deny
        );
        // The linter's own diagnostics are not settings.
        assert!(parse("[lint.rules]\nlint-incomplete = \"allow\"\n").is_err());
    }

    #[test]
    fn overrides_set_levels_under_their_paths() {
        let text = "[lint.rules]\nfloat_equality = \"warn\"\n\n[[lint.overrides]]\npaths = [\"tests/**\"]\nrules = { float_equality = \"allow\", pedantic = \"warn\" }\n\n[[lint.overrides]]\npaths = [\"tests/strict\"]\nrules = { float_equality = \"deny\" }\n";
        let mut config = parse(text).unwrap();
        let at = |c: &Config, r: &str, p: &str| c.level_at(rule(r), Path::new(p));

        assert_eq!(
            at(&config, "float_equality", "/r/stdlib/a.jai"),
            Level::Warn
        );
        assert_eq!(
            at(&config, "float_equality", "/r/tests/a.jai"),
            Level::Allow
        );
        assert_eq!(
            at(&config, "float_equality", "/r/tests/strict/a.jai"),
            Level::Deny
        );
        assert_eq!(at(&config, "lossy_xx", "/r/tests/a.jai"), Level::Warn);
        assert_eq!(at(&config, "lossy_xx", "/r/stdlib/a.jai"), Level::Allow);
        // Command-line levels win everywhere.
        config
            .levels
            .flags
            .insert("float_equality".into(), Level::Deny);
        assert_eq!(at(&config, "float_equality", "/r/tests/a.jai"), Level::Deny);
        assert!(parse("[[lint.overrides]]\nrules = { lossy_xx = \"warn\" }\n").is_err());
        assert!(
            parse("[[lint.overrides]]\npaths = [\"a\"]\nrules = { lossy = \"warn\" }\n").is_err()
        );
    }

    #[test]
    fn lifetime_mode_survives_discovery_with_flag_precedence() {
        let strict = parse("[lint.lifetimes]\nmode = \"strict\"\n").unwrap();

        assert_eq!(
            strict.lifetime_mode,
            Some(jacket_config::LifetimeMode::Strict)
        );
        assert!(parse("[lint.lifetimes]\nmode = \"optimistic\"\n").is_err());
        let base = Config {
            flag_lifetime_mode: Some(jacket_config::LifetimeMode::Must),
            ..Config::default()
        };
        let merged = base.invocation_over(strict);

        assert_eq!(
            merged.lifetime_mode,
            Some(jacket_config::LifetimeMode::Must)
        );
        assert_eq!(
            merged.flag_lifetime_mode,
            Some(jacket_config::LifetimeMode::Must)
        );
    }

    #[test]
    fn portability_settings() {
        let text = "[lint.portability]\nportable = [\"lib/**\"]\n[lint.portability.platforms]\n\"lib/posix/**\" = [\"linux\", \"macos\"]\n\"lib/posix/mac/**\" = [\"macos\"]\n\"lib/posix/win*.jai\" = [\"windows\"]\n";
        let config = parse(text).unwrap();

        assert_eq!(config.portability.targets(), DEFAULT_PORTABILITY_TARGETS);
        assert!(config.is_portable(Path::new("/r/lib/a.jai")));
        assert!(!config.is_portable(Path::new("/r/app/a.jai")));
        let on = |p: &str, os| config.builds_on(Path::new(p), os);

        assert!(on("/r/lib/a.jai", TargetOs::Windows));
        assert!(on("/r/lib/posix/a.jai", TargetOs::Linux));
        assert!(!on("/r/lib/posix/a.jai", TargetOs::Windows));
        assert!(!on("/r/lib/posix/mac/a.jai", TargetOs::Linux));
        assert!(on("/r/lib/posix/mac/a.jai", TargetOs::MacOS));
        // The more specific glob decides, whatever order they are written in.
        assert!(on("/r/lib/posix/win32.jai", TargetOs::Windows));
        assert!(!on("/r/lib/posix/win32.jai", TargetOs::Linux));
        assert!(
            parse("[lint.portability]\ntargets = [\"beos\"]\n").is_err_and(|e| e.contains("beos"))
        );
        assert!(parse("[lint.portability.platforms]\n\"a\" = [\"wasm\"]\n").is_err());
        assert!(parse("[lint.portability]\ncpus = [\"x86\"]\n").is_err());
    }

    #[test]
    fn platforms_comment_must_come_before_code() {
        assert_eq!(
            file_platforms("// notes\n// jailint: platforms(linux, macos, beos)\nx :: 1;\n")
                .map(|listed| listed.systems),
            Some(vec![TargetOs::Linux, TargetOs::MacOS])
        );
        assert_eq!(
            file_platforms("// jailint: platforms()\n"),
            Some(Platforms::default())
        );
        assert_eq!(
            file_platforms("// jailint: platforms(x64)\n"),
            Some(Platforms {
                systems: DEFAULT_PORTABILITY_TARGETS.to_vec(),
                cpus: vec![TargetCpu::X64],
            })
        );
        assert_eq!(
            file_platforms("x :: 1;\n// jailint: platforms(linux)\n"),
            None
        );
        assert_eq!(file_platforms("// jailint: allow(a)\n"), None);
        assert_eq!(
            file_platforms(
                "/* licence\n /* nested */\n */\n// jailint: platforms(linux)\nx :: 1;\n"
            )
            .map(|listed| listed.systems),
            Some(vec![TargetOs::Linux])
        );
        assert_eq!(
            file_platforms("/* never closed\n// jailint: platforms(linux)\n"),
            None
        );
    }

    #[test]
    fn rejects_unknown_rules_and_levels() {
        assert!(parse("[lint.rules]\nno_such_rule = \"warn\"").is_err());
        assert!(parse("[lint.rules]\nlossy_xx = \"loud\"").is_err());
        assert!(parse("[lint]\nverbose = true\n").is_err_and(|e| e.contains("`lint.verbose`")));
    }

    #[test]
    fn rejects_empty_excludes() {
        assert!(
            parse("[lint]\nexclude = [\"a.jai\", \"\"]\n").is_err_and(|e| e.contains("entry 2"))
        );
        assert!(parse("[lint]\nexclude = [\"/\"]\n").is_err());
    }

    #[test]
    fn rejects_invalid_patterns_with_their_line() {
        let error = parse("[lint]\nmax-nesting = 3\nexclude = [\"a[\"]\n").unwrap_err();

        assert!(
            error.contains("line 3") && error.contains("`a[`"),
            "{error}"
        );
        assert!(parse("[[lint.overrides]]\npaths = [\"{a\"]\nrules = {}\n").is_err());
        let config = parse(
            "[[lint.overrides]]\npaths = [\"src/*.{jai,c}\"]\nrules = { lossy_xx = \"deny\" }\n",
        )
        .unwrap();
        let at = |p: &str| config.level_at(rule("lossy_xx"), Path::new(p));

        assert_eq!(at("/r/src/a.c"), Level::Deny);
        assert_eq!(at("/r/src/a.h"), Level::Allow);
    }
}
