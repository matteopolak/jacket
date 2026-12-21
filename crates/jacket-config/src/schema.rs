//! The `jacket.toml` schema. Every section is optional and every key in it too. Keys the schema
//! does not know are errors (see [`crate::parse`]), never kept.
use std::collections::BTreeMap;
use std::path::{Path, PathBuf};

use serde::{Deserialize, Serialize};

use crate::pattern::PathPattern;
pub use crate::test_setup::TestSetup;
pub use crate::workspace::Workspace;

/// The settings of a `jacket.toml`: one field per table, each empty when the table is absent.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Config {
    /// `[project]`: what to build.
    #[serde(default, skip_serializing_if = "Project::is_empty")]
    pub project: Project,
    /// `[toolchain]`: the release the project is written for.
    #[serde(default, skip_serializing_if = "Toolchain::is_empty")]
    pub toolchain: Toolchain,
    /// `[lint]`: settings of `jailint`.
    #[serde(default, skip_serializing_if = "Lint::is_empty")]
    pub lint: Lint,
    /// `[format]`: settings of `jaifmt`.
    #[serde(default, skip_serializing_if = "Format::is_empty")]
    pub format: Format,
    /// `[experimental]`: performance and debugging knobs.
    #[serde(default, skip_serializing_if = "Experimental::is_empty")]
    pub experimental: Experimental,
    /// `[output]`: the folder jacket writes build output to, and its size limit.
    #[serde(default, skip_serializing_if = "Output::is_empty")]
    pub output: Output,
    /// `[postgres]`: settings of the Postgres module.
    #[serde(default, skip_serializing_if = "Postgres::is_empty")]
    pub postgres: Postgres,
    /// `[test]`: settings of `jacket test`.
    #[serde(default, skip_serializing_if = "Test::is_empty")]
    pub test: Test,
    /// `[doc]`: the site `jacket doc` writes.
    #[serde(default, skip_serializing_if = "Doc::is_empty")]
    pub doc: Doc,
    /// Named build targets (`[target.pico]`) that `--target` selects.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub target: BTreeMap<String, Target>,
    /// Git dependencies (`[dependencies.jaison]`), each a submodule pinned by its commit.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub dependencies: BTreeMap<String, Dependency>,
    /// How `jacket dep` picks versions.
    #[serde(default, skip_serializing_if = "Resolver::is_empty")]
    pub resolver: Resolver,
    /// What this project is, when other projects depend on it.
    #[serde(default, skip_serializing_if = "Package::is_empty")]
    pub package: Package,
    /// Build profiles (`[profile.release]`) that `--profile` selects. The built-in ones exist
    /// without a table (`crate::profile`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub profile: BTreeMap<String, crate::profile::Profile>,
    /// `[workspace]`: the member packages of a repository, and the settings they share.
    #[serde(default, skip_serializing_if = "Workspace::is_empty")]
    pub workspace: Workspace,
}

/// One `[dependencies]` entry: where the module comes from and what was asked for. The
/// submodule's commit is what builds; this records the request.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Dependency {
    /// `user/repo` (GitHub), `host/path` (HTTPS), or a full URL or `git@...` address.
    #[serde(default)]
    pub git: String,
    /// A version range (`^1.2`, `>=1.0, <2.0`); the newest allowed tag is pinned.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// An exact tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag: Option<String>,
    /// A commit, for a repository with no usable tags.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rev: Option<String>,
    /// The submodule folder, relative to the project. Default `modules/<name>`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The folder of the repository that holds `module.jai`. Default: its `[package] module`,
    /// else the root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// How tags are read: `semver` (default), `calendar` or `integer`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub scheme: Option<String>,
    /// A fixed text stripped from tags before they are read (`alpha-`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tag_prefix: Option<String>,
    /// Replaces `[resolver] min_release_age` for this entry (`"0"` waives it and the jitter).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_release_age: Option<String>,
    /// Written by `jacket dep` under `[resolver] dedupe`: another package asks for this one and
    /// it is shared, so it is removed with the last package that needs it.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub shared: bool,
    /// `{ workspace = true }`: take this entry from `[workspace.dependencies]`. The other keys
    /// may not be set, except `version`, which narrows the pinned one.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub workspace: bool,
}

/// `[resolver]`: the release-age policy and the experimental shared-dependency mode.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Resolver {
    /// How long ago a version must have been published (`3d`, `12h`, `0`). Default:
    /// [`Resolver::DEFAULT_MIN_RELEASE_AGE`]; `0` turns the policy off, and the jitter with it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub min_release_age: Option<String>,
    /// Adds a per-version offset in `[0, jitter]` to the age, so a bad release reaches projects
    /// in stages. Default: [`Resolver::DEFAULT_RELEASE_AGE_JITTER`]; ignored when
    /// `min-release-age` is `0`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub release_age_jitter: Option<String>,
    /// Random text the jitter is hashed from, written by `jacket dep init` and the first
    /// `jacket dep add`. Without one the jitter is hashed from the package and version alone.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub seed: Option<String>,
    /// Solve every package's ranges together and share one copy per compatible version group (default `true`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dedupe: Option<bool>,
}

impl Resolver {
    /// `min-release-age` when none is set.
    pub const DEFAULT_MIN_RELEASE_AGE: &'static str = "2w";
    /// `release-age-jitter` when none is set.
    pub const DEFAULT_RELEASE_AGE_JITTER: &'static str = "3d";

    /// Whether no key is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// `[package]`: this project as a dependency of others.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Package {
    /// The import name. Default: the repository's name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The version this tree is; `jacket dep add` warns when it differs from the tag.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
    /// The folder holding `module.jai`. Default: the repository root.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub module: Option<String>,
    /// The jacket versions this package builds with (`>=0.40`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub jacket_version: Option<String>,
    /// The operating systems it supports.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub platforms: Vec<String>,
    /// More module folders searched for this package's files only.
    #[serde(default, skip_serializing_if = "is_empty_strings")]
    pub import_path: Strings,
    /// `false` keeps a workspace member internal: the workspace's own files import it, but
    /// `jacket dep add` refuses it and no list of the repository's modules shows it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub publish: Option<bool>,
}

impl Package {
    /// Whether no key is set.
    pub fn is_empty(&self) -> bool {
        *self == Self::default()
    }
}

/// One `[target.<name>]`: what `--target <name>` builds for and how it runs the result.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Target {
    /// The LLVM target triple (`aarch64-none-elf`). A board supplies it when this is left out.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub triple: Option<String>,
    /// A board module under `Extensions/Embedded/Boards` (`Qemu_Virt_Aarch64`) that configures
    /// the build: memory map, linker script and startup code.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub board: Option<String>,
    /// The command that runs the built program, with `{exe}` standing for its path
    /// (`qemu-system-aarch64 -M virt -kernel {exe}`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub runner: Option<String>,
    /// The program's stack in bytes, for a target that reserves it at link time.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub stack_size: Option<u64>,
    /// The symbol the program starts at, when it is not the linker's default.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub entry: Option<String>,
    /// Whether the linker drops what nothing uses (`ld.lld`'s `--gc-sections`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub gc_sections: Option<bool>,
}

/// A string or a list of strings (`entry = "main.jai"` is a list of one).
#[derive(Clone, Debug, Default, PartialEq, Serialize)]
pub struct Strings(pub Vec<String>);

impl<'de> Deserialize<'de> for Strings {
    fn deserialize<D: serde::Deserializer<'de>>(d: D) -> Result<Self, D::Error> {
        #[derive(Deserialize)]
        #[serde(untagged, expecting = "a string or an array of strings")]
        enum One {
            One(String),
            Many(Vec<String>),
        }

        Ok(Strings(match One::deserialize(d)? {
            One::One(one) => vec![one],
            One::Many(many) => many,
        }))
    }
}

/// `[project]`: the entry files and module folders of a build.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Project {
    /// The files given to `jaic` (a metaprogram, or the program), relative to the file.
    #[serde(default, skip_serializing_if = "is_empty_strings")]
    pub entry: Strings,
    /// More module folders, as `-import_dir` adds.
    #[serde(default, skip_serializing_if = "is_empty_strings")]
    pub import_path: Strings,
}

impl Project {
    /// The `import_path` folders for a `jacket.toml` in `base`: each joined onto `base`, in
    /// the order written (an absolute entry stays as it is).
    pub fn import_dirs(&self, base: &Path) -> Vec<PathBuf> {
        self.import_path
            .0
            .iter()
            .map(|dir| base.join(dir))
            .collect()
    }
}

/// `[toolchain]`: the release the project is written for.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Toolchain {
    /// The `x.y.z` release the project is written for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub version: Option<String>,
}

/// Whether lifetime diagnostics require an invalidation on every path or any path.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize, Serialize)]
#[serde(rename_all = "lowercase")]
pub enum LifetimeMode {
    /// On every path.
    #[default]
    Must,
    /// On any path.
    Strict,
}

impl std::str::FromStr for LifetimeMode {
    type Err = String;

    fn from_str(s: &str) -> Result<Self, Self::Err> {
        match s {
            "must" => Ok(Self::Must),
            "strict" => Ok(Self::Strict),
            _ => Err("expected `must` or `strict`".into()),
        }
    }
}

/// Settings of the lifetime rules.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Lifetimes {
    /// Whether a diagnostic needs an invalidation on every path or on any path.
    #[serde(default)]
    pub mode: LifetimeMode,
}

/// Settings of the `freestanding` rule.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Freestanding {
    /// How many bytes of fixed-size locals a procedure's stack frame may hold before
    /// `freestanding` reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_frame_bytes: Option<usize>,
}

/// `[lint]`: settings of `jailint`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Lint {
    /// Settings of the lifetime rules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub lifetimes: Option<Lifetimes>,
    /// Limits for the `freestanding` rule.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub freestanding: Option<Freestanding>,
    /// Patterns of paths not to lint, relative to the file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub exclude: Vec<PathPattern>,
    /// How many blocks deep code may nest before `excessive_nesting` fires.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_nesting: Option<usize>,
    /// The score above which `cognitive_complexity` reports a procedure.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_complexity: Option<usize>,
    /// How many parameters a procedure may take before `too_many_arguments` reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_arguments: Option<usize>,
    /// How many `bool` parameters a procedure may take before `excessive_bools` reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_bools: Option<usize>,
    /// How many bytes a local fixed array may take before `large_stack_array` reports it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_stack_array_bytes: Option<usize>,
    /// Numbers `magic_number` never reports, besides its built-in ones.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub magic_number_allow: Vec<f64>,
    /// Whole numbers smaller than this in magnitude are not magic (`magic_number`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magic_number_min: Option<f64>,
    /// `magic_number` also checks the bodies of `@test` and `@bench` procedures.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub magic_number_in_tests: Option<bool>,
    /// Rule name and level text (`allow`, `warn`, `deny`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, String>,
    /// Rule levels for some paths (`[[lint.overrides]]`); a later entry wins over an earlier one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub overrides: Vec<LintOverride>,
    /// Which code must build on every operating system (`platform_leak`).
    #[serde(default, skip_serializing_if = "Portability::is_empty")]
    pub portability: Portability,
}

/// The code that is meant to build on every operating system, for `platform_leak`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct Portability {
    /// The operating systems portable code is built for: `linux`, `macos`, `windows`. Left out,
    /// all three.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub targets: Vec<String>,
    /// Patterns (relative to the file) of the code that must build on every target.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub portable: Vec<PathPattern>,
    /// Globs of files that build only on the operating systems listed (none: on no target). When
    /// several match a file, the most specific one (the most characters besides `*` and `?`)
    /// decides.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub platforms: BTreeMap<PathPattern, Vec<String>>,
}

/// Rule levels for the files under some paths.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct LintOverride {
    /// Patterns of the files these levels apply to, relative to the file.
    #[serde(default)]
    pub paths: Vec<PathPattern>,
    /// Rule or category name and level text, as in `[lint.rules]`.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub rules: BTreeMap<String, String>,
}

/// `[format]`: settings of `jaifmt`. Names, ranges and defaults are in [`FORMAT_SETTINGS`]; a
/// field left `None` takes the default.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Format {
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub indent_width: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_indent: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub case_body_indent: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_blank_lines: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_width: Option<i64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub brace_style: Option<String>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_lines_between_items: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_line_after_declarations: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_lines_around_blocks: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_line_between_cases: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_line_before_comments: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_line_after_guards: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub blank_line_before_return: Option<bool>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub format_doc_examples: Option<bool>,
    /// Glob patterns of paths not to format, relative to the file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub ignore: Vec<String>,
}

/// How a `[format]` setting is typed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Kind {
    /// An integer from `min` to `max`.
    Int {
        min: i64,
        max: i64,
    },
    /// `true` or `false`.
    Flag,
    /// One of these strings.
    Choice(&'static [&'static str]),
    /// A list of path patterns.
    Globs,
}

/// What a `[format]` setting is when the file does not set it.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Fallback {
    /// This integer.
    Int(i64),
    /// The value of `indent_width`.
    IndentWidth,
    /// This flag.
    Flag(bool),
    /// This string.
    Choice(&'static str),
    /// An empty list.
    Empty,
}

/// One `[format]` key: the authority for its type, range and default. `jaifmt` reads the same
/// keys standalone, and a test keeps `stdlib/Extensions/Jai_Format` in step with this table.
#[derive(Clone, Copy, Debug)]
pub struct Setting {
    /// The key, as `jacket.toml` spells it (`indent-width`).
    pub name: &'static str,
    /// Its type and allowed values.
    pub kind: Kind,
    /// What it is when unset.
    pub default: Fallback,
}

const fn int(name: &'static str, min: i64, max: i64, default: Fallback) -> Setting {
    Setting {
        name,
        kind: Kind::Int {
            min,
            max,
        },
        default,
    }
}

const fn flag(name: &'static str, default: bool) -> Setting {
    Setting {
        name,
        kind: Kind::Flag,
        default: Fallback::Flag(default),
    }
}

/// Every `[format]` key, in the order `jaifmt` lists them.
pub const FORMAT_SETTINGS: &[Setting] = &[
    int("indent-width", 1, 16, Fallback::Int(4)),
    int("case-indent", 0, 16, Fallback::IndentWidth),
    int("case-body-indent", 0, 16, Fallback::IndentWidth),
    int("max-blank-lines", 0, 100, Fallback::Int(2)),
    int("max-width", 10, 10000, Fallback::Int(100)),
    Setting {
        name: "brace-style",
        kind: Kind::Choice(&["same_line", "preserve"]),
        default: Fallback::Choice("same_line"),
    },
    flag("blank-lines-between-items", true),
    flag("blank-line-after-declarations", false),
    flag("blank-lines-around-blocks", false),
    flag("blank-line-between-cases", false),
    flag("blank-line-before-comments", false),
    flag("blank-line-after-guards", false),
    flag("blank-line-before-return", false),
    flag("format-doc-examples", true),
    Setting {
        name: "ignore",
        kind: Kind::Globs,
        default: Fallback::Empty,
    },
];

/// The `[format]` keys that `[doc.format]` can override.
pub(crate) const DOC_FORMAT_KEYS: &[&str] = &[
    "indent-width",
    "case-indent",
    "case-body-indent",
    "max-blank-lines",
    "max-width",
    "brace-style",
    "blank-lines-between-items",
    "blank-line-after-declarations",
    "blank-lines-around-blocks",
    "blank-line-between-cases",
    "blank-line-before-comments",
    "blank-line-after-guards",
    "blank-line-before-return",
];

const FORMAT_KEYS: &[&str] = &[
    "indent-width",
    "case-indent",
    "case-body-indent",
    "max-blank-lines",
    "max-width",
    "brace-style",
    "blank-lines-between-items",
    "blank-line-after-declarations",
    "blank-lines-around-blocks",
    "blank-line-between-cases",
    "blank-line-before-comments",
    "blank-line-after-guards",
    "blank-line-before-return",
    "format-doc-examples",
    "ignore",
];

impl Format {
    /// Why a value is out of range, worded as `jaifmt` words it.
    pub fn validate(&self) -> Result<(), String> {
        for setting in FORMAT_SETTINGS {
            match (setting.kind, self.raw(setting.name)) {
                (
                    Kind::Int {
                        min,
                        max,
                    },
                    Raw::Int(Some(v)),
                ) if !(min..=max).contains(&v) => {
                    return Err(format!(
                        "{} must be an integer from {min} to {max}",
                        setting.name
                    ));
                }
                (Kind::Choice(choices), Raw::Text(Some(v))) if !choices.contains(&v) => {
                    let quoted: Vec<String> = choices.iter().map(|c| format!("\"{c}\"")).collect();
                    return Err(format!("{} must be {}", setting.name, quoted.join(" or ")));
                }
                _ => {}
            }
        }

        Ok(())
    }

    /// Why `[doc.format]` (this table, read as one) is wrong: a value out of range, or a key
    /// that only makes sense for the file itself.
    pub fn validate_doc(&self) -> Result<(), String> {
        if !self.ignore.is_empty() {
            return Err("doc.format cannot set ignore".into());
        }

        if self.format_doc_examples.is_some() {
            return Err("doc.format cannot set format-doc-examples".into());
        }

        self.validate()
    }

    /// The settings this table sets, as the name and a TOML-literal value, in `jaifmt`'s order.
    /// Only the keys of `DOC_FORMAT_KEYS`.
    pub fn overrides(&self) -> Vec<(&'static str, String)> {
        let mut out = Vec::new();

        for setting in FORMAT_SETTINGS {
            if !DOC_FORMAT_KEYS.contains(&setting.name) {
                continue;
            }

            let text = match self.raw(setting.name) {
                Raw::Int(Some(v)) => v.to_string(),
                Raw::Flag(Some(v)) => v.to_string(),
                Raw::Text(Some(v)) => format!("\"{v}\""),
                _ => continue,
            };

            out.push((setting.name, text));
        }

        out
    }

    /// Every setting but `ignore` with its default filled in, as the name and a TOML-literal
    /// value (`4`, `true`, `"same_line"`).
    pub fn resolved(&self) -> Vec<(&'static str, String)> {
        let Fallback::Int(default_indent) = FORMAT_SETTINGS[0].default else {
            unreachable!("indent_width has an integer default");
        };
        let indent = self.indent_width.unwrap_or(default_indent);
        let mut out = Vec::new();

        for setting in FORMAT_SETTINGS {
            let text = match (self.raw(setting.name), setting.default) {
                (Raw::Int(Some(v)), _) | (Raw::Int(None), Fallback::Int(v)) => v.to_string(),
                (Raw::Int(None), _) => indent.to_string(),
                (Raw::Flag(Some(v)), _) | (Raw::Flag(None), Fallback::Flag(v)) => v.to_string(),
                (Raw::Text(Some(v)), _) | (Raw::Text(None), Fallback::Choice(v)) => {
                    format!("\"{v}\"")
                }
                _ => continue,
            };

            out.push((setting.name, text));
        }

        out
    }

    fn raw(&self, name: &str) -> Raw<'_> {
        match name {
            "indent-width" => Raw::Int(self.indent_width),
            "case-indent" => Raw::Int(self.case_indent),
            "case-body-indent" => Raw::Int(self.case_body_indent),
            "max-blank-lines" => Raw::Int(self.max_blank_lines),
            "max-width" => Raw::Int(self.max_width),
            "brace-style" => Raw::Text(self.brace_style.as_deref()),
            "blank-lines-between-items" => Raw::Flag(self.blank_lines_between_items),
            "blank-line-after-declarations" => Raw::Flag(self.blank_line_after_declarations),
            "blank-lines-around-blocks" => Raw::Flag(self.blank_lines_around_blocks),
            "blank-line-between-cases" => Raw::Flag(self.blank_line_between_cases),
            "blank-line-before-comments" => Raw::Flag(self.blank_line_before_comments),
            "blank-line-after-guards" => Raw::Flag(self.blank_line_after_guards),
            "blank-line-before-return" => Raw::Flag(self.blank_line_before_return),
            "format-doc-examples" => Raw::Flag(self.format_doc_examples),
            _ => Raw::None,
        }
    }
}

enum Raw<'a> {
    Int(Option<i64>),
    Flag(Option<bool>),
    Text(Option<&'a str>),
    None,
}

/// Performance and debugging knobs; none changes what a program means.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Experimental {
    /// Threads that parse files ahead of the checker (`-parse_threads`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub parse_threads: Option<usize>,
    /// Parse on the checking thread (`-serial_parse`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub serial_parse: Option<bool>,
    /// Object files a native build is split into (`-codegen_units`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub codegen_units: Option<usize>,
}

/// The project's output folder (`docs/tools/output-folder.md`).
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Output {
    /// The folder, relative to the file (default `target`). `JACKET_TARGET_DIR` overrides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub dir: Option<String>,
    /// The size the folder is kept under (`5 GiB`, `500 MB`; `0`: no limit).
    /// `JACKET_TARGET_MAX_SIZE` overrides it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub max_size: Option<String>,
}

/// The site `jacket doc` writes. Paths and patterns are relative to the file.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Doc {
    /// Canonical origin of the published site.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub url: Option<String>,
    /// Social preview image: a URL or a file relative to jacket.toml.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub og_image: Option<String>,
    /// Social site name; defaults to name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub site_name: Option<String>,
    /// Preferred version; other versions use noindex.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub canonical_version: Option<String>,
    /// Theme files that replace or extend the embedded documentation theme, relative to jacket.toml.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub theme: Option<String>,
    /// The library: a module (a folder with `module.jai`) or a folder of modules.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub path: Option<String>,
    /// The name in the header and page titles. Default: the library's folder name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
    /// The first breadcrumb on every page, linking to the front page. Default: the library's
    /// folder name (`stdlib` for the standard library).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub breadcrumb: Option<String>,
    /// A Markdown file for the front page, relative to jacket.toml. Without one the front page
    /// shows the name and description.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub home: Option<String>,
    /// The front page's description for search engines and link previews.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub description: Option<String>,
    /// An `.svg` or `.png` for the header, and the tab icon unless `icon` is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub logo: Option<String>,
    /// An `.svg` or `.png` for the browser tab when it should differ from the logo.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub icon: Option<String>,
    /// The repository web address, for Source links (`https://github.com/o/r`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub repo: Option<String>,
    /// The playground address examples open in [default: the site's own playground page].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub playground: Option<String>,
    /// A file of the releases items first appeared in (see `jacket doc`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub since: Option<String>,
    /// Headings the modules are listed under, in order; a module goes under the last one that
    /// matches it.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub category: Vec<DocCategory>,
    /// Folding groups inside each heading, in order; a module goes in the last one that
    /// matches it. When there are any, every module must be in one.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub group: Vec<DocGroup>,
    /// The heading of the extra pages, and the header link to them. Default: `Guides`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pages_title: Option<String>,
    /// Markdown files rendered as extra pages, listed under `pages_title` in the sidebar.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub page: Vec<DocPage>,
    /// Markdown files split into one page per `###` heading, each its own sidebar heading.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub section: Vec<DocSection>,
    /// A book: a contents file whose links name its chapters in order, with a header link and a
    /// sidebar of its own.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub book: Option<DocBook>,
    /// A spec: the same shape as a book, with a header link and sidebar of its own, but its Jai
    /// blocks are not editors unless they say `editor`, and its sidebar groups start folded.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub spec: Option<DocBook>,
    /// Files published as they are at the site root under their own names (`install.sh`),
    /// relative to jacket.toml.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub files: Vec<String>,
    /// Markdown files that are not published, whose `console` blocks are run and checked like a
    /// guide's; a block with `svg=NAME` is also written as `NAME.svg` beside the file.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub console_files: Vec<String>,
    /// `[format]` settings that differ for the examples in doc comments; a key left out is the
    /// file's `[format]` value. `ignore` and `format-doc-examples` are not allowed here.
    #[serde(default, skip_serializing_if = "Format::is_empty")]
    pub format: Format,
}

/// A heading of `[doc]`, with the badge its modules and their items carry.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct DocCategory {
    /// The heading.
    pub name: String,
    /// Patterns of module folders.
    #[serde(default)]
    pub modules: Vec<PathPattern>,
    /// The badge text; none for no badge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub badge: Option<String>,
    /// What the badge says on hover. Default: the name.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub tip: Option<String>,
    /// The badge colour (`#1f7a8c`), and the one for dark themes (default: `color`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color: Option<String>,
    /// The badge colour for dark themes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub color_dark: Option<String>,
}

/// A folding group of modules inside a heading of `[doc]`.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct DocGroup {
    /// The group's title.
    pub name: String,
    /// Patterns of module folders.
    #[serde(default)]
    pub modules: Vec<PathPattern>,
}

/// A Markdown file rendered as an extra page of the site.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct DocPage {
    /// The Markdown file.
    pub file: String,
    /// Its name in the sidebar and title.
    pub name: String,
}

/// A sidebar heading made from one Markdown file: the text before its first `##` is the
/// overview page, each `##` a folding group and each `###` a page of its own.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct DocSection {
    /// The Markdown file.
    pub file: String,
    /// The sidebar heading; its folder is this as a slug (`Lint rules` is `lint-rules/`).
    pub name: String,
}

/// A book of `[doc]`: the contents file's `##` headings are its parts and its links to Markdown
/// files its chapters, in order. Its pages get a sidebar of their own, and their Jai blocks are
/// editors.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
pub struct DocBook {
    /// The contents file, rendered as the book's first page.
    pub file: String,
    /// The header link, sidebar heading and folder of the book. Default: `Learn`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub name: Option<String>,
}

/// Read by the Postgres module while it compiles typed queries, not by `jacket`; environment
/// variables (`JACKET_PG_MANAGED`, `JACKET_PG_MANAGED_VERSION`) win over these.
#[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
#[serde(rename_all = "kebab-case")]
pub struct Postgres {
    /// Describe queries in a managed server when no database URL is set.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed: Option<bool>,
    /// The pinned PostgreSQL release the managed server runs, such as `"17.6.0"`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub managed_version: Option<String>,
}

/// A setting that a profile can lay over another: an optional value, or a list where an empty
/// one means "not set".
trait Layered: Clone {
    fn unset(&self) -> bool;

    /// `over` when it is set, else `base`.
    fn laid_over(over: &Self, base: &Self) -> Self {
        if over.unset() {
            base.clone()
        } else {
            over.clone()
        }
    }
}

impl<T: Clone> Layered for Option<T> {
    fn unset(&self) -> bool {
        self.is_none()
    }
}

impl<T: Clone> Layered for Vec<T> {
    fn unset(&self) -> bool {
        self.is_empty()
    }
}

/// Defines [`Test`] (`[test]`) and [`TestRun`] (each `[test.profile.<name>]`) from one list of
/// the settings they share, and [`TestRun::overlaid`] over that list. (Not `#[serde(flatten)]`:
/// flattening hides unknown keys from the warnings.)
macro_rules! test_settings {
    ($($(#[$doc:meta])* $name:ident: $ty:ty,)*) => {
        /// Run-wide settings of `jacket test`. Options of a single test are notes on it, never
        /// here.
        #[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
        #[serde(rename_all = "kebab-case")]
        pub struct Test {
            /// Where the tests are, relative to the file: folders, or path patterns that match
            /// every folder below them with a `tests/` folder or a `module.jai`. Default: this
            /// folder.
            #[serde(default, skip_serializing_if = "is_empty_strings")]
            pub paths: Strings,
            /// Programs that make files tests read (`[[test.setup]]`), run before the tests that
            /// need them. They belong to the project, not to a profile.
            #[serde(default, skip_serializing_if = "Vec::is_empty")]
            pub setup: Vec<TestSetup>,
            $(
                $(#[$doc])*
                #[serde(default, skip_serializing_if = "skip_unset")]
                pub $name: $ty,
            )*
            /// Named sets of settings (`[test.profile.ci]`) that `--profile` lays over these.
            #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
            pub profile: BTreeMap<String, TestRun>,
        }

        /// The settings `[test]` and each `[test.profile.<name>]` share; each matches a flag.
        #[derive(Clone, Debug, Default, PartialEq, Deserialize, Serialize)]
        #[serde(rename_all = "kebab-case")]
        pub struct TestRun {
            $(
                $(#[$doc])*
                #[serde(default, skip_serializing_if = "skip_unset")]
                pub $name: $ty,
            )*
        }

        impl Test {
            /// The `[test]` settings themselves, without `paths` and the profiles.
            pub fn run(&self) -> TestRun {
                TestRun { $($name: self.$name.clone(),)* }
            }
        }

        impl TestRun {
            /// These settings with `over`'s set ones in their place.
            #[must_use]
            pub fn overlaid(&self, over: &TestRun) -> TestRun {
                TestRun { $($name: Layered::laid_over(&over.$name, &self.$name),)* }
            }
        }
    };
}

fn skip_unset<T: Layered>(value: &T) -> bool {
    value.unset()
}

test_settings! {
    /// Tests run at once (`-j`). Default: the machine's threads.
    jobs: Option<usize>,
    /// Seconds before a test is killed, unless it has its own `@timeout`; 0 for no limit.
    timeout: Option<u64>,
    /// Seconds after which a running test is reported as slow; 0 for never.
    slow: Option<u64>,
    /// Times a failed test is run again (`--retries`).
    retries: Option<u32>,
    /// Stop starting tests after the first failure (`--fail-fast`).
    fail_fast: Option<bool>,
    /// A test that passes only on a retry fails the run.
    flaky_fails: Option<bool>,
    /// The command that runs a test program built for another target (`--runner`).
    runner: Option<String>,
    /// Capabilities this machine has, for tests with `@needs` (`--needs`).
    needs: Vec<String>,
}

fn is_empty_strings(s: &Strings) -> bool {
    s.0.is_empty()
}

macro_rules! is_empty {
    ($($t:ty),*) => {$(impl $t {
    /// Whether no key is set.
    pub fn is_empty(&self) -> bool { *self == Self::default() } })*};
}

is_empty!(
    Project,
    Toolchain,
    Lint,
    Format,
    Experimental,
    Output,
    Portability,
    Postgres,
    Test,
    Doc
);

/// The keys each table accepts, to suggest the near one for a misspelling. A test keeps these in
/// step with the structs.
pub fn known_keys(table: &str) -> &'static [&'static str] {
    match table {
        "" => &[
            "project",
            "toolchain",
            "lint",
            "format",
            "experimental",
            "output",
            "postgres",
            "test",
            "doc",
            "target",
            "dependencies",
            "resolver",
            "package",
            "profile",
            "workspace",
        ],
        "workspace" => &[
            "members",
            "modules",
            "package",
            "toolchain",
            "lint",
            "format",
            "experimental",
            "output",
            "postgres",
            "test",
            "doc",
            "resolver",
            "target",
            "profile",
            "dependencies",
        ],
        inherited if inherited.starts_with("workspace.") => {
            known_keys(&inherited["workspace.".len()..])
        }
        "resolver" => &["min-release-age", "release-age-jitter", "seed", "dedupe"],
        "package" => &[
            "name",
            "version",
            "module",
            "jacket-version",
            "platforms",
            "import-path",
            "publish",
        ],
        dependency if dependency.starts_with("dependencies.") => &[
            "git",
            "version",
            "tag",
            "rev",
            "path",
            "module",
            "scheme",
            "tag-prefix",
            "min-release-age",
            "shared",
            "workspace",
        ],
        "project" => &["entry", "import-path"],
        "toolchain" => &["version"],
        "lint" => &[
            "lifetimes",
            "freestanding",
            "exclude",
            "max-nesting",
            "max-complexity",
            "max-arguments",
            "max-bools",
            "max-stack-array-bytes",
            "magic-number-allow",
            "magic-number-min",
            "magic-number-in-tests",
            "rules",
            "overrides",
            "portability",
        ],
        "lint.lifetimes" => &["mode"],
        "lint.freestanding" => &["max-frame-bytes"],
        "lint.portability" => &["targets", "portable", "platforms"],
        "format" => FORMAT_KEYS,
        "experimental" => &["parse-threads", "serial-parse", "codegen-units"],
        "output" => &["dir", "max-size"],
        "postgres" => &["managed", "managed-version"],
        "test" => &[
            "paths",
            "setup",
            "jobs",
            "timeout",
            "slow",
            "retries",
            "fail-fast",
            "flaky-fails",
            "runner",
            "needs",
            "profile",
        ],
        "doc" => &[
            "url",
            "og-image",
            "site-name",
            "canonical-version",
            "theme",
            "path",
            "name",
            "breadcrumb",
            "home",
            "description",
            "logo",
            "icon",
            "repo",
            "playground",
            "since",
            "category",
            "group",
            "pages-title",
            "console-files",
            "page",
            "section",
            "book",
            "spec",
            "files",
            "format",
        ],
        "doc.format" => DOC_FORMAT_KEYS,
        "doc.category" => &["name", "modules", "badge", "tip", "color", "color-dark"],
        "doc.group" => &["name", "modules"],
        "test.setup" => &[
            "name",
            "run",
            "args",
            "mentions",
            "below",
            "outputs",
            "root",
            "before-build",
            "env",
        ],
        "doc.page" => &["file", "name"],
        "doc.section" => &["file", "name"],
        "doc.book" | "doc.spec" => &["file", "name"],
        profile if profile.starts_with("test.profile.") => TEST_RUN_KEYS,
        profile if profile.starts_with("profile.") => crate::profile::KEYS,
        target if target.starts_with("target.") => &["triple", "board", "runner"],
        _ => &[],
    }
}

const TEST_RUN_KEYS: &[&str] = &[
    "jobs",
    "timeout",
    "slow",
    "retries",
    "fail-fast",
    "flaky-fails",
    "runner",
    "needs",
];

/// Likely spellings of a section's key, written at the top level of the file: the spelling, the
/// section and the key it means.
pub(crate) const ALIASES: &[(&str, &str, &str)] = &[
    ("build_files", "project", "entry"),
    ("build_file", "project", "entry"),
    ("entries", "project", "entry"),
    ("entry_files", "project", "entry"),
    ("import_dir", "project", "import-path"),
    ("import_dirs", "project", "import-path"),
    ("import_paths", "project", "import-path"),
];

/// Keys whose spelling changed beyond `_` becoming `-`: the table, the old key and the new one.
pub(crate) const RENAMED: &[(&str, &str, &str)] =
    &[("package", "requires_jacket", "jacket-version")];

/// Where a top-level key was meant: the section and key, found by exact name or by alias.
pub(crate) fn misplaced_home(key: &str) -> Option<(&'static str, &'static str)> {
    let kebab = key.replace('_', "-");
    let section = [
        "project",
        "toolchain",
        "lint",
        "format",
        "experimental",
        "output",
        "postgres",
        "test",
        "doc",
    ]
    .into_iter()
    .find_map(|table| {
        known_keys(table)
            .iter()
            .find(|k| **k == kebab)
            .map(|k| (table, *k))
    });

    section.or_else(|| {
        ALIASES
            .iter()
            .find(|(a, ..)| *a == key)
            .map(|(_, table, key)| (*table, *key))
    })
}

/// The known name nearest to a misspelled `wanted`: a case-only difference first, then the
/// fewest edits (a swap of neighbours counts one), within a third of the name's length.
pub(crate) fn closest<'a>(wanted: &str, known: &[&'a str]) -> Option<&'a str> {
    let limit = (wanted.chars().count() / 3).max(1);

    known
        .iter()
        .copied()
        .filter(|name| *name != wanted)
        .filter_map(|name| {
            let d = if name.eq_ignore_ascii_case(wanted)
                || name
                    .replace('-', "_")
                    .eq_ignore_ascii_case(&wanted.replace('-', "_"))
            {
                0
            } else {
                edits(wanted, name)
            };
            (d <= limit).then_some((d, name))
        })
        .min()
        .map(|(_, name)| name)
}

/// Optimal-string-alignment distance.
fn edits(a: &str, b: &str) -> usize {
    let (a, b): (Vec<char>, Vec<char>) = (a.chars().collect(), b.chars().collect());
    let mut d = vec![vec![0usize; b.len() + 1]; a.len() + 1];

    for (i, row) in d.iter_mut().enumerate() {
        row[0] = i;
    }

    for (j, cell) in d[0].iter_mut().enumerate() {
        *cell = j;
    }

    for i in 1..=a.len() {
        for j in 1..=b.len() {
            let cost = usize::from(a[i - 1] != b[j - 1]);

            d[i][j] = (d[i - 1][j] + 1)
                .min(d[i][j - 1] + 1)
                .min(d[i - 1][j - 1] + cost);

            if i > 1 && j > 1 && a[i - 1] == b[j - 2] && a[i - 2] == b[j - 1] {
                d[i][j] = d[i][j].min(d[i - 2][j - 2] + 1);
            }
        }
    }

    d[a.len()][b.len()]
}

/// Every table of the file, with `<name>` where the table's name is the user's.
pub fn tables() -> Vec<String> {
    [
        "",
        "project",
        "toolchain",
        "lint",
        "lint.lifetimes",
        "lint.freestanding",
        "lint.portability",
        "format",
        "experimental",
        "output",
        "postgres",
        "test",
        "test.profile.<name>",
        "doc",
        "doc.format",
        "doc.category",
        "doc.group",
        "doc.page",
        "doc.section",
        "doc.book",
        "doc.spec",
        "target.<name>",
        "dependencies.<name>",
        "resolver",
        "package",
        "profile.<name>",
        "workspace",
    ]
    .map(String::from)
    .to_vec()
}

/// What `key` of `table` is for, in a line or two.
pub fn describe(table: &str, key: &str) -> Option<&'static str> {
    crate::docs::describe(table, key)
}

/// What `table` holds (`lint.portability`).
pub fn describe_table(table: &str) -> Option<&'static str> {
    crate::docs::describe_table(table)
}
